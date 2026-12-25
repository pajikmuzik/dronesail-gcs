//! Parameter download (<https://mavlink.io/en/services/parameter.html>) as a
//! pure state machine, the `param.pck` decoder and the `.param` file writer.
//!
//! **FTP first.** ArduPilot serves all parameters as one virtual file,
//! `@PARAM/param.pck` (`libraries/AP_Filesystem/AP_Filesystem_Param.cpp`,
//! d0846bf). Read over MAVLink FTP it takes about a second where the
//! one-message-per-parameter protocol takes many. With `?withdefaults=1` the
//! file also carries the default of every parameter that differs from it.
//!
//! **Fallback.** A vehicle without FTP (no `MAV_PROTOCOL_CAPABILITY_FTP`, or
//! an FTP read that fails) is asked with `PARAM_REQUEST_LIST`. It answers with
//! one `PARAM_VALUE` per parameter, each carrying its index and the total
//! count. After a quiet period the missing indices are asked for one by one
//! with `PARAM_REQUEST_READ`.
//!
//! **Unsolicited values.** ArduPilot also sends `PARAM_VALUE` when a value
//! changes for another reason: another GCS set it, or a `REQUEST_DATA_STREAM`
//! changed the `SRx_*` rates (found in M1). Those carry index 65535 or a real
//! index; only values with a valid index count towards the list, and the core
//! applies all of them to the list it keeps.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    FILE_TRANSFER_PROTOCOL_DATA, MavMessage, MavParamType, PARAM_REQUEST_LIST_DATA, PARAM_REQUEST_READ_DATA,
    PARAM_VALUE_DATA,
};
use gcs_types::{Param, ParamError, ParamFileEntry, ParamSource, ParamStage, ParamTransfer, ParamType};
use mavlink::types::CharArray;

use crate::ftp::{self, FileRead, Packet};

/// The parameter file, with defaults (ignored by firmware without them).
pub const PARAM_FILE: &str = "@PARAM/param.pck?withdefaults=1";
/// `param.pck` magic numbers: without and with default values.
const PCK_MAGIC: u16 = 0x671b;
const PCK_MAGIC_WITH_DEFAULTS: u16 = 0x671c;
const PCK_HEADER_LEN: usize = 6;
/// `PARAM_VALUE.param_index` of a value sent without an index.
const NO_INDEX: u16 = u16::MAX;
/// Silence in list mode after which missing values are asked for.
pub const LIST_QUIET: Duration = Duration::from_millis(1000);
/// `PARAM_REQUEST_LIST` resends while no value has come.
pub const LIST_REQUEST_RETRIES: u8 = 3;
/// Missing indices asked for in one round.
pub const MISSING_BATCH: usize = 20;
/// Rounds in a row without a new value before the download gives up.
pub const MAX_STALLED_ROUNDS: u8 = 5;

/// Why `param.pck` could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PckError {
    #[error("file shorter than its header")]
    TooShort,
    #[error("unknown magic number {0:#06x}")]
    BadMagic(u16),
    #[error("unknown parameter type {0}")]
    BadType(u8),
    #[error("file ends inside parameter {0}")]
    Truncated(usize),
    #[error("file holds {found} parameters, header says {expected}")]
    Count { expected: u16, found: usize },
}

/// A decoded `param.pck`.
#[derive(Debug, Clone, PartialEq)]
pub struct PckFile {
    pub params: Vec<Param>,
    pub has_defaults: bool,
}

/// `ap_var_type` → our type and its size in bytes.
fn pck_type(t: u8) -> Option<(ParamType, usize)> {
    Some(match t {
        1 => (ParamType::Int8, 1),
        2 => (ParamType::Int16, 2),
        3 => (ParamType::Int32, 4),
        4 => (ParamType::Float, 4),
        _ => return None,
    })
}

fn read_value(t: ParamType, b: &[u8]) -> f64 {
    match t {
        ParamType::Int8 => f64::from(b[0] as i8),
        ParamType::Int16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
        ParamType::Int32 => f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        ParamType::Float => clean_f32(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
    }
}

/// The shortest decimal that reads back as `v`: 0.1, not 0.10000000149.
pub fn clean_f32(v: f32) -> f64 {
    if !v.is_finite() {
        return f64::from(v);
    }
    format!("{v}").parse().unwrap_or(f64::from(v))
}

/// Decodes `param.pck`. Layout (from `AP_Filesystem_Param.cpp`):
///
/// ```text
/// header:  u16 magic, u16 num_params, u16 total_params   (little endian)
/// each:    u8  type:4 | flags:4      (flags bit 0: a default follows)
///          u8  common_len:4 | (name_len - 1):4
///          name_len bytes            (appended to the first common_len
///                                     bytes of the previous name)
///          value                     (1, 2 or 4 bytes; then the default)
/// ```
/// Zero bytes between entries are padding (no value crosses a read block).
/// With defaults, a parameter without the flag is at its default.
pub fn decode_pck(bytes: &[u8]) -> Result<PckFile, PckError> {
    if bytes.len() < PCK_HEADER_LEN {
        return Err(PckError::TooShort);
    }
    let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
    let has_defaults = match magic {
        PCK_MAGIC => false,
        PCK_MAGIC_WITH_DEFAULTS => true,
        other => return Err(PckError::BadMagic(other)),
    };
    let expected = u16::from_le_bytes([bytes[2], bytes[3]]);
    let mut params = Vec::with_capacity(usize::from(expected));
    let mut name: Vec<u8> = Vec::new();
    let mut pos = PCK_HEADER_LEN;
    while params.len() < usize::from(expected) {
        while bytes.get(pos) == Some(&0) {
            pos += 1;
        }
        let Some(&head) = bytes.get(pos) else {
            break;
        };
        let index = params.len();
        let (param_type, len) = pck_type(head & 0x0f).ok_or(PckError::BadType(head & 0x0f))?;
        let with_default = head >> 4 & 1 == 1;
        let lens = *bytes.get(pos + 1).ok_or(PckError::Truncated(index))?;
        let common = usize::from(lens & 0x0f);
        let new = usize::from(lens >> 4) + 1;
        pos += 2;
        let value_len = len * if with_default { 2 } else { 1 };
        let end = pos + new + value_len;
        if end > bytes.len() || common > name.len() {
            return Err(PckError::Truncated(index));
        }
        name.truncate(common);
        name.extend_from_slice(&bytes[pos..pos + new]);
        pos += new;
        let value = read_value(param_type, &bytes[pos..pos + len]);
        let default_value = if with_default {
            Some(read_value(param_type, &bytes[pos + len..pos + 2 * len]))
        } else {
            has_defaults.then_some(value)
        };
        pos = end;
        params.push(Param {
            name: String::from_utf8_lossy(&name).into_owned(),
            value,
            param_type,
            index: index as u16,
            default_value,
        });
    }
    if params.len() != usize::from(expected) {
        return Err(PckError::Count {
            expected,
            found: params.len(),
        });
    }
    Ok(PckFile { params, has_defaults })
}

/// `PARAM_VALUE` → a parameter. ArduPilot only reports the signed types and
/// `REAL32`; the unsigned ones are mapped to the signed type of their size.
pub fn from_param_value(v: &PARAM_VALUE_DATA) -> Param {
    use MavParamType as T;
    let param_type = match v.param_type {
        T::MAV_PARAM_TYPE_INT8 | T::MAV_PARAM_TYPE_UINT8 => ParamType::Int8,
        T::MAV_PARAM_TYPE_INT16 | T::MAV_PARAM_TYPE_UINT16 => ParamType::Int16,
        T::MAV_PARAM_TYPE_INT32 | T::MAV_PARAM_TYPE_UINT32 => ParamType::Int32,
        _ => ParamType::Float,
    };
    let value = if param_type.is_integer() {
        f64::from(v.param_value).round()
    } else {
        clean_f32(v.param_value)
    };
    Param {
        name: param_name(v),
        value,
        param_type,
        index: v.param_index,
        default_value: None,
    }
}

pub fn param_name(v: &PARAM_VALUE_DATA) -> String {
    v.param_id.to_str().unwrap_or_default().to_owned()
}

/// A value as written in a `.param` file: integers without a decimal point,
/// floats as the shortest decimal of their 32-bit value.
pub fn format_value(p: &Param) -> String {
    if p.param_type.is_integer() {
        format!("{}", p.value as i64)
    } else {
        format!("{}", p.value as f32)
    }
}

/// A Mission Planner style `.param` file: `#` comment lines, then one
/// `NAME,VALUE` line per parameter, sorted by name. Mission Planner,
/// QGroundControl and MAVProxy all read it.
pub fn write_param_file(params: &[Param], comments: &[String]) -> String {
    let mut sorted: Vec<&Param> = params.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = String::new();
    for c in comments {
        out.push_str("# ");
        out.push_str(c);
        out.push('\n');
    }
    for p in sorted {
        out.push_str(&p.name);
        out.push(',');
        out.push_str(&format_value(p));
        out.push('\n');
    }
    out
}

/// Reads a `.param` file in any of the common layouts:
/// - Mission Planner: `NAME,VALUE`;
/// - MAVProxy: `NAME VALUE` (whitespace), optionally followed by a comment;
/// - QGroundControl: `SYSID COMPID NAME VALUE TYPE`, tab-separated.
///
/// `#` starts a comment. A name given twice keeps its last value, in the
/// place of its first.
pub fn read_param_file(text: &str) -> (Vec<ParamFileEntry>, Vec<u32>) {
    let mut entries: Vec<ParamFileEntry> = Vec::new();
    let mut by_name: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut skipped = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|f| !f.is_empty())
            .collect();
        let parsed = match fields[..] {
            [name, value] => Some((name, value)),
            [_, _, name, value, _] => Some((name, value)),
            _ => None,
        }
        .and_then(|(name, value)| {
            let ok = !name.is_empty()
                && name.len() <= MAX_NAME_LEN
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let value: f64 = value.parse().ok().filter(|v: &f64| v.is_finite())?;
            ok.then(|| (name.to_owned(), value))
        });
        match parsed {
            Some((name, value)) => match by_name.get(&name) {
                Some(&at) => entries[at].value = value,
                None => {
                    by_name.insert(name.clone(), entries.len());
                    entries.push(ParamFileEntry { name, value });
                }
            },
            None => skipped.push(u32::try_from(i + 1).unwrap_or(u32::MAX)),
        }
    }
    (entries, skipped)
}

/// ArduPilot parameter names have at most 16 characters (`AP_MAX_NAME_SIZE`).
const MAX_NAME_LEN: usize = 16;

/// What the pilot asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamOp {
    /// Download every parameter from the vehicle, over FTP if it can.
    Download,
    /// Download with `PARAM_REQUEST_LIST` even if the vehicle has FTP (for
    /// a vehicle whose FTP misbehaves, and to test the fallback).
    DownloadWithoutFtp,
    /// The list downloaded last, kept up to date.
    Get,
}

/// A finished download.
#[derive(Debug, Clone, PartialEq)]
pub struct Downloaded {
    pub params: Vec<Param>,
    pub source: ParamSource,
    pub has_defaults: bool,
}

/// What the caller must do after feeding the download.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub send: Vec<MavMessage>,
    pub done: Option<Result<Downloaded, ParamError>>,
}

#[derive(Debug)]
struct ListState {
    count: Option<u16>,
    values: BTreeMap<u16, Param>,
    last_rx: Instant,
    list_requests: u8,
    stalled_rounds: u8,
    received_at_round: usize,
    /// Where the next batch of re-requests starts, so indices that never
    /// answer do not keep the ones after them from being asked for.
    next_missing: u16,
}

impl ListState {
    fn new(now: Instant) -> Self {
        Self {
            count: None,
            values: BTreeMap::new(),
            last_rx: now,
            list_requests: 0,
            stalled_rounds: 0,
            received_at_round: 0,
            next_missing: 0,
        }
    }
}

#[derive(Debug)]
enum Phase {
    Ftp(FileRead),
    List(ListState),
}

/// Downloads every parameter of one vehicle.
#[derive(Debug)]
pub struct Download {
    target: (u8, u8),
    phase: Phase,
}

impl Download {
    /// Starts over FTP when `use_ftp`, else with `PARAM_REQUEST_LIST`.
    pub fn start(target: (u8, u8), use_ftp: bool, ftp_session: u8, now: Instant) -> (Self, Vec<MavMessage>) {
        if use_ftp {
            let (read, open) = FileRead::start(PARAM_FILE, ftp_session, now);
            let download = Self {
                target,
                phase: Phase::Ftp(read),
            };
            (download, vec![open.to_message(target)])
        } else {
            let download = Self {
                target,
                phase: Phase::List(ListState::new(now)),
            };
            (download, vec![list_request(target)])
        }
    }

    pub fn progress(&self) -> ParamTransfer {
        match &self.phase {
            Phase::Ftp(read) => ParamTransfer {
                stage: ParamStage::Ftp,
                done: read.received(),
                total: read.expected_len(),
            },
            Phase::List(list) => ParamTransfer {
                stage: ParamStage::List,
                done: list.values.len() as u32,
                total: list.count.map(u32::from),
            },
        }
    }

    pub fn on_ftp(&mut self, data: &FILE_TRANSFER_PROTOCOL_DATA, now: Instant) -> Outcome {
        let Phase::Ftp(read) = &mut self.phase else {
            return Outcome::default();
        };
        let step = read.on_packet(&Packet::decode(&data.payload), now);
        self.apply_ftp(step, now)
    }

    pub fn on_param_value(&mut self, v: &PARAM_VALUE_DATA, now: Instant) -> Outcome {
        let Phase::List(list) = &mut self.phase else {
            return Outcome::default();
        };
        if v.param_index == NO_INDEX || v.param_index >= v.param_count {
            return Outcome::default();
        }
        list.count = Some(v.param_count);
        list.last_rx = now;
        list.values.insert(v.param_index, from_param_value(v));
        if list.values.len() >= usize::from(v.param_count) {
            let params = std::mem::take(&mut list.values).into_values().collect();
            return done(Ok(Downloaded {
                params,
                source: ParamSource::List,
                has_defaults: false,
            }));
        }
        Outcome::default()
    }

    pub fn tick(&mut self, now: Instant) -> Outcome {
        let target = self.target;
        match &mut self.phase {
            Phase::Ftp(read) => {
                let step = read.tick(now);
                self.apply_ftp(step, now)
            }
            Phase::List(list) => {
                if now.duration_since(list.last_rx) < LIST_QUIET {
                    return Outcome::default();
                }
                list.last_rx = now;
                let Some(count) = list.count else {
                    list.list_requests += 1;
                    if list.list_requests > LIST_REQUEST_RETRIES {
                        return done(Err(ParamError::TimedOut {
                            received: 0,
                            total: None,
                        }));
                    }
                    return Outcome {
                        send: vec![list_request(target)],
                        done: None,
                    };
                };
                if list.values.len() == list.received_at_round {
                    list.stalled_rounds += 1;
                } else {
                    list.stalled_rounds = 0;
                    list.received_at_round = list.values.len();
                }
                if list.stalled_rounds > MAX_STALLED_ROUNDS {
                    return done(Err(ParamError::TimedOut {
                        received: list.values.len() as u32,
                        total: Some(u32::from(count)),
                    }));
                }
                let missing: Vec<u16> = (0..count).filter(|i| !list.values.contains_key(i)).collect();
                // Go round the missing indices batch by batch, wrapping at the end.
                let start = missing.iter().position(|&i| i >= list.next_missing).unwrap_or(0);
                let batch: Vec<u16> = missing
                    .iter()
                    .cycle()
                    .skip(start)
                    .take(MISSING_BATCH.min(missing.len()))
                    .copied()
                    .collect();
                // An index is below `count` (a u16), so `+ 1` cannot overflow.
                list.next_missing = batch.last().map_or(0, |&i| i + 1);
                let send = batch.into_iter().map(|i| read_request(target, i)).collect();
                Outcome { send, done: None }
            }
        }
    }

    fn apply_ftp(&mut self, step: ftp::Step, now: Instant) -> Outcome {
        let mut outcome = Outcome {
            send: step.send.iter().map(|p| p.to_message(self.target)).collect(),
            done: None,
        };
        match step.done {
            None => outcome,
            Some(Ok(bytes)) => match decode_pck(&bytes) {
                Ok(file) => {
                    outcome.done = Some(Ok(Downloaded {
                        params: file.params,
                        source: ParamSource::Ftp,
                        has_defaults: file.has_defaults,
                    }));
                    outcome
                }
                Err(error) => {
                    tracing::warn!(%error, "param.pck could not be decoded; asking one by one");
                    outcome.send.extend(self.start_list(now));
                    outcome
                }
            },
            Some(Err(error)) => {
                tracing::info!(?error, "parameter file not read over FTP; asking one by one");
                outcome.send.extend(self.start_list(now));
                outcome
            }
        }
    }

    fn start_list(&mut self, now: Instant) -> Vec<MavMessage> {
        self.phase = Phase::List(ListState::new(now));
        vec![list_request(self.target)]
    }
}

fn done(result: Result<Downloaded, ParamError>) -> Outcome {
    Outcome {
        send: Vec::new(),
        done: Some(result),
    }
}

fn list_request(target: (u8, u8)) -> MavMessage {
    MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
        target_system: target.0,
        target_component: target.1,
    })
}

fn read_request(target: (u8, u8), index: u16) -> MavMessage {
    MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
        param_index: index as i16,
        target_system: target.0,
        target_component: target.1,
        param_id: CharArray::from(""),
    })
}

#[cfg(test)]
mod tests;
