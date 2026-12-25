//! ArduPilot DataFlash logs (`.bin`).
//!
//! The format (`libraries/AP_Logger/LogStructure.h`, d0846bf): each message is
//! `A3 95 <type>` and a payload of fixed length. `FMT` messages define the
//! types: name, length, one format character and one label per field. `FMTU`
//! adds a unit and a multiplier per field, whose meanings are in `UNIT` and
//! `MULT`. So a log describes itself, and nothing here depends on the
//! firmware version.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use gcs_types::LogField;

use crate::{Source, Topic};

const MAGIC: [u8; 2] = [0xA3, 0x95];
const HEADER_LEN: usize = 3;
/// The type of `FMT` itself, the only one known from the start.
const FMT_TYPE: u8 = 128;
const FMT_LEN: usize = 89;
/// Unit id of the field that tells sensors apart.
const INSTANCE_UNIT: u8 = b'#';
/// Two messages in a row more than a day apart: the time is damaged.
const MAX_STEP_US: u64 = 24 * 3600 * 1_000_000;

/// One field of a message type.
#[derive(Debug, Clone)]
pub(crate) struct Field {
    pub name: String,
    /// Format character.
    kind: u8,
    /// From the start of the message, header included.
    offset: usize,
    /// Stored value × scale = value in `unit`.
    scale: f64,
    unit: Option<String>,
    instance: bool,
}

/// One message type, from its `FMT`.
#[derive(Debug, Clone)]
pub(crate) struct Format {
    pub name: String,
    length: usize,
    pub fields: Vec<Field>,
    /// The time stamp: its field and how many microseconds one step is.
    time: Option<(usize, u64)>,
}

/// Size in bytes of a field.
fn size(kind: u8) -> Option<usize> {
    Some(match kind {
        b'b' | b'B' | b'M' => 1,
        b'h' | b'H' | b'c' | b'C' | b'g' => 2,
        b'i' | b'I' | b'f' | b'n' | b'e' | b'E' | b'L' => 4,
        b'd' | b'q' | b'Q' => 8,
        b'N' => 16,
        b'a' | b'Z' => 64,
        _ => return None,
    })
}

/// Scale that belongs to the format character itself.
fn own_scale(kind: u8) -> f64 {
    match kind {
        b'c' | b'C' | b'e' | b'E' => 0.01,
        b'L' => 1e-7,
        _ => 1.0,
    }
}

fn is_text(kind: u8) -> bool {
    matches!(kind, b'n' | b'N' | b'Z')
}

fn take<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at + N)?.try_into().ok()
}

/// IEEE half precision, written as `g` by some boards.
fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f64::from(bits & 0x3ff) / 1024.0;
    sign * match exponent {
        0 => fraction * 2f64.powi(-14),
        31 if fraction == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        e => (1.0 + fraction) * 2f64.powi(e - 15),
    }
}

impl Field {
    /// The stored number; `None` for texts, arrays and damaged offsets.
    fn raw(&self, data: &[u8], row: usize) -> Option<f64> {
        let at = row + self.offset;
        Some(match self.kind {
            b'b' => f64::from(i8::from_le_bytes(take(data, at)?)),
            b'B' | b'M' => f64::from(*data.get(at)?),
            b'h' | b'c' => f64::from(i16::from_le_bytes(take(data, at)?)),
            b'H' | b'C' => f64::from(u16::from_le_bytes(take(data, at)?)),
            b'g' => half(u16::from_le_bytes(take(data, at)?)),
            b'i' | b'e' | b'L' => f64::from(i32::from_le_bytes(take(data, at)?)),
            b'I' | b'E' => f64::from(u32::from_le_bytes(take(data, at)?)),
            b'f' => f64::from(f32::from_le_bytes(take(data, at)?)),
            b'd' => f64::from_le_bytes(take(data, at)?),
            b'q' => i64::from_le_bytes(take(data, at)?) as f64,
            b'Q' => u64::from_le_bytes(take(data, at)?) as f64,
            _ => return None,
        })
    }

    fn value(&self, data: &[u8], row: usize) -> f64 {
        self.raw(data, row).map_or(f64::NAN, |v| v * self.scale)
    }

    fn bytes<'a>(&self, data: &'a [u8], row: usize) -> &'a [u8] {
        let at = row + self.offset;
        let len = size(self.kind).unwrap_or(0);
        data.get(at..at + len).unwrap_or(&[])
    }

    /// A text without its padding.
    fn text(&self, data: &[u8], row: usize) -> String {
        let bytes = self.bytes(data, row);
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    }

    /// For export: texts as they are, numbers without false digits.
    fn export(&self, data: &[u8], row: usize) -> String {
        match self.kind {
            k if is_text(k) => self.text(data, row),
            b'a' => {
                let items: Vec<String> = self
                    .bytes(data, row)
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b).to_string())
                    .collect();
                items.join(" ")
            }
            // 64-bit counters do not fit into a float.
            b'Q' if self.scale == 1.0 => {
                take(data, row + self.offset).map_or_else(String::new, |b| u64::from_le_bytes(b).to_string())
            }
            _ => number_text(self.value(data, row), self.kind == b'f' && self.scale == 1.0),
        }
    }

    fn plottable(&self) -> bool {
        !is_text(self.kind) && self.kind != b'a' && !self.instance
    }
}

/// A number as short as it can be written without losing anything; scaled
/// values are rounded to 9 decimals to hide the error of the multiplication.
pub(crate) fn number_text(value: f64, single: bool) -> String {
    if !value.is_finite() {
        String::new()
    } else if single {
        (value as f32).to_string()
    } else {
        ((value * 1e9).round() / 1e9).to_string()
    }
}

fn padded(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    text.is_ascii().then(|| text.to_owned())
}

impl Format {
    fn of_fmt() -> Self {
        Self {
            name: "FMT".to_owned(),
            length: FMT_LEN,
            fields: Vec::new(),
            time: None,
        }
    }

    /// Reads one `FMT`: type, length, name[4], format[16], labels[64].
    fn parse(message: &[u8]) -> Option<(u8, Self)> {
        let body = message.get(HEADER_LEN..FMT_LEN)?;
        let (id, length) = (body[0], usize::from(body[1]));
        let name = padded(&body[2..6])?;
        let kinds = padded(&body[6..22])?;
        let labels = padded(&body[22..86])?;
        if length < HEADER_LEN || name.is_empty() {
            return None;
        }
        let mut offset = HEADER_LEN;
        let mut fields = Vec::new();
        for (kind, label) in kinds.bytes().zip(labels.split(',')) {
            // An unknown character hides the fields after it as well.
            let Some(size) = size(kind) else { break };
            if offset + size > length {
                break;
            }
            fields.push(Field {
                name: label.trim().to_owned(),
                kind,
                offset,
                scale: own_scale(kind),
                unit: None,
                instance: false,
            });
            offset += size;
        }
        // Older firmware (before 3.3) wrote milliseconds.
        let time = fields
            .iter()
            .enumerate()
            .find_map(|(i, f)| match (f.name.as_str(), f.kind) {
                ("TimeUS", b'Q') => Some((i, 1)),
                ("TimeMS", b'I') => Some((i, 1000)),
                _ => None,
            });
        Some((
            id,
            Self {
                name,
                length,
                fields,
                time,
            },
        ))
    }

    fn time_us(&self, data: &[u8], row: usize) -> Option<u64> {
        let (field, step) = self.time?;
        let field = &self.fields[field];
        let at = row + field.offset;
        match field.kind {
            b'Q' => Some(u64::from_le_bytes(take(data, at)?)),
            _ => Some(u64::from(u32::from_le_bytes(take(data, at)?)) * step),
        }
    }

    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    fn same_layout(&self, other: &Self) -> bool {
        self.name == other.name
            && self.length == other.length
            && self
                .fields
                .iter()
                .map(|f| (&f.name, f.kind))
                .eq(other.fields.iter().map(|f| (&f.name, f.kind)))
    }
}

/// The messages of one type, in file order.
#[derive(Debug, Default)]
struct Found {
    rows: Vec<u32>,
    times_us: Vec<u64>,
}

/// A DataFlash log. `data` is empty until [`Dataflash::with_data`]: reading
/// borrows the file, so it need not be copied.
#[derive(Debug)]
pub(crate) struct Dataflash {
    data: Vec<u8>,
    formats: Vec<Format>,
    topics: Vec<Topic>,
    /// The format of each topic.
    topic_format: Vec<usize>,
    pub damaged_bytes: u32,
}

impl Dataflash {
    /// `None` if this is not a DataFlash log.
    pub fn read(data: &[u8]) -> Option<Self> {
        if !data.starts_with(&MAGIC) {
            return None;
        }
        let mut scan = Scan::new(data);
        scan.run();
        let Scan {
            mut formats,
            found,
            ids,
            damaged,
            ..
        } = scan;
        if formats.len() < 2 {
            return None;
        }
        apply_units(data, &mut formats, &found, &ids);

        let start_us = found
            .iter()
            .flat_map(|f| f.times_us.iter().copied())
            .min()
            .unwrap_or(0);
        let mut topics = Vec::new();
        let mut topic_format = Vec::new();
        let mut names: HashMap<String, u32> = HashMap::new();
        for (index, (format, found)) in formats.iter().zip(found).enumerate() {
            if found.times_us.is_empty() {
                continue;
            }
            for (instance, rows, times_us) in by_instance(data, format, found) {
                let base = match instance {
                    Some(i) => format!("{}[{i}]", format.name),
                    None => format.name.clone(),
                };
                // The same name with another layout, after a script changed it.
                let n = names.entry(base.clone()).or_insert(0);
                *n += 1;
                let name = if *n == 1 { base } else { format!("{base} ({n})") };
                let times: Vec<f64> = times_us.iter().map(|t| (t - start_us) as f64 / 1e6).collect();
                let fields = plottable(format)
                    .map(|(_, f)| LogField {
                        name: f.name.clone(),
                        unit: f.unit.clone(),
                    })
                    .collect();
                topics.push(Topic::new(name, fields, times, rows));
                topic_format.push(index);
            }
        }
        Some(Self {
            data: Vec::new(),
            formats,
            topics,
            topic_format,
            damaged_bytes: u32::try_from(damaged).unwrap_or(u32::MAX),
        })
    }

    pub fn with_data(mut self, data: Vec<u8>) -> Self {
        self.data = data;
        self
    }

    pub fn topics(&self) -> &[Topic] {
        &self.topics
    }

    /// The messages of a type by name, all sensors, with a reader for their
    /// fields.
    pub fn messages<'a>(&'a self, data: &'a [u8], name: &'a str) -> impl Iterator<Item = Message<'a>> + 'a {
        self.topics
            .iter()
            .zip(&self.topic_format)
            .map(|(topic, format)| (topic, &self.formats[*format]))
            .filter(move |(_, format)| format.name == name)
            .flat_map(move |(topic, format)| {
                topic
                    .times
                    .iter()
                    .zip(&topic.rows)
                    .map(move |(time, row)| Message {
                        time_s: *time,
                        data,
                        row: *row as usize,
                        format,
                    })
            })
    }
}

/// One message, read by field name.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Message<'a> {
    pub time_s: f64,
    data: &'a [u8],
    row: usize,
    format: &'a Format,
}

impl Message<'_> {
    /// Scaled to its unit.
    pub fn number(&self, field: &str) -> Option<f64> {
        let v = self.format.field(field)?.value(self.data, self.row);
        v.is_finite().then_some(v)
    }

    /// As stored, for numbers that identify something.
    pub fn raw(&self, field: &str) -> Option<f64> {
        self.format.field(field)?.raw(self.data, self.row)
    }

    pub fn text(&self, field: &str) -> Option<String> {
        let field = self.format.field(field).filter(|f| is_text(f.kind))?;
        Some(field.text(self.data, self.row))
    }
}

fn plottable(format: &Format) -> impl Iterator<Item = (usize, &Field)> {
    let time = format.time.map(|(i, _)| i);
    format
        .fields
        .iter()
        .enumerate()
        .filter(move |(i, f)| Some(*i) != time && f.plottable())
}

/// Splits messages by sensor, if the type has a field for it.
fn by_instance(data: &[u8], format: &Format, found: Found) -> Vec<(Option<String>, Vec<u32>, Vec<u64>)> {
    let Some(field) = format.fields.iter().find(|f| f.instance) else {
        return vec![(None, found.rows, found.times_us)];
    };
    let mut split: BTreeMap<(u64, String), (Vec<u32>, Vec<u64>)> = BTreeMap::new();
    for (row, time) in found.rows.into_iter().zip(found.times_us) {
        let at = row as usize;
        let key = match field.raw(data, at) {
            Some(n) => (n.max(0.0) as u64, number_text(n, false)),
            None => (0, field.text(data, at)),
        };
        let entry = split.entry(key).or_default();
        entry.0.push(row);
        entry.1.push(time);
    }
    split
        .into_iter()
        .map(|((_, name), (rows, times))| (Some(name), rows, times))
        .collect()
}

/// Gives the fields the units and multipliers the log defines.
fn apply_units(data: &[u8], formats: &mut [Format], found: &[Found], ids: &Definitions) {
    let rows_of = |name: &str| -> Vec<(usize, usize)> {
        formats
            .iter()
            .zip(found)
            .enumerate()
            .filter(|(_, (f, _))| f.name == name)
            .flat_map(|(i, (_, found))| found.rows.iter().map(move |r| (i, *r as usize)))
            .collect()
    };
    let id = |format: &Format, row: usize| {
        format
            .field("Id")
            .and_then(|f| f.bytes(data, row).first().copied())
    };

    let mut units: HashMap<u8, String> = HashMap::new();
    for (f, row) in rows_of("UNIT") {
        if let (Some(id), Some(label)) = (id(&formats[f], row), formats[f].field("Label")) {
            units.insert(id, label.text(data, row));
        }
    }
    let mut multipliers: HashMap<u8, f64> = HashMap::new();
    for (f, row) in rows_of("MULT") {
        if let (Some(id), Some(mult)) = (id(&formats[f], row), formats[f].field("Mult")) {
            multipliers.insert(id, mult.value(data, row));
        }
    }
    let mut updates = Vec::new();
    for (f, row) in rows_of("FMTU") {
        let format = &formats[f];
        let (Some(kind), Some(unit_ids), Some(mult_ids)) = (
            format.field("FmtType"),
            format.field("UnitIds"),
            format.field("MultIds"),
        ) else {
            continue;
        };
        // It describes the layout that is valid where it stands.
        let target = kind
            .bytes(data, row)
            .first()
            .and_then(|id| ids.get(id))
            .and_then(|list| list.iter().rfind(|(at, _)| *at <= row).or(list.first()));
        if let Some((_, target)) = target {
            updates.push((*target, unit_ids.text(data, row), mult_ids.text(data, row)));
        }
    }
    for (target, unit_ids, mult_ids) in updates {
        for (field, unit) in formats[target].fields.iter_mut().zip(unit_ids.bytes()) {
            field.instance = unit == INSTANCE_UNIT;
            field.unit = units
                .get(&unit)
                .filter(|u| !field.instance && !u.is_empty() && u.as_str() != "UNKNOWN")
                .cloned();
        }
        for (field, mult) in formats[target].fields.iter_mut().zip(mult_ids.bytes()) {
            // A multiplier applies to the stored number and replaces the
            // "× 100" of the format character. "None" (0) and "unknown" (1)
            // do not: `BAT.Temp` is stored in hundredths and says "unknown".
            if let Some(m) = multipliers.get(&mult).filter(|m| **m != 0.0 && **m != 1.0) {
                field.scale = *m;
            }
        }
    }
}

/// Type → where in the file each of its layouts starts to be valid.
type Definitions = HashMap<u8, Vec<(usize, usize)>>;

/// Damaged logs only: real ones have a few hundred at most.
const MAX_FORMATS: usize = 1000;

/// Walks through the file once.
struct Scan<'a> {
    data: &'a [u8],
    formats: Vec<Format>,
    found: Vec<Found>,
    ids: Definitions,
    /// Type → its latest format.
    table: [Option<usize>; 256],
    damaged: usize,
    last_us: Option<u64>,
}

impl<'a> Scan<'a> {
    fn new(data: &'a [u8]) -> Self {
        let mut table = [None; 256];
        table[usize::from(FMT_TYPE)] = Some(0);
        Self {
            data,
            formats: vec![Format::of_fmt()],
            found: vec![Found::default()],
            ids: HashMap::new(),
            table,
            damaged: 0,
            last_us: None,
        }
    }

    fn magic_at(&self, at: usize) -> bool {
        self.data.get(at..at + 2) == Some(&MAGIC)
    }

    fn run(&mut self) {
        let len = self.data.len();
        let mut pos = 0;
        while pos + HEADER_LEN <= len {
            match self.message_at(pos) {
                Ok(next) => pos = next,
                // The log ends in the middle of a message, as it does when
                // the vehicle loses power. Nothing is damaged.
                Err(Skip::CutOff) => break,
                Err(Skip::Damaged) => {
                    let rest = &self.data[pos + 1..];
                    let step = rest.iter().position(|b| *b == MAGIC[0]).unwrap_or(rest.len()) + 1;
                    self.damaged += step;
                    pos += step;
                }
            }
        }
    }

    /// Reads the message at `pos` and returns where the next one starts.
    fn message_at(&mut self, pos: usize) -> Result<usize, Skip> {
        if !self.magic_at(pos) {
            return Err(Skip::Damaged);
        }
        let format_index = self.table[usize::from(self.data[pos + 2])].ok_or(Skip::Damaged)?;
        let format = &self.formats[format_index];
        let end = pos + format.length;
        if end > self.data.len() {
            // Unless another message follows, this is the end of the log.
            let cut = !(pos + 1..self.data.len()).any(|at| self.magic_at(at));
            return Err(if cut { Skip::CutOff } else { Skip::Damaged });
        }
        // Bytes are missing if no message follows: the values would be wrong.
        if end + 2 <= self.data.len() && !self.magic_at(end) {
            return Err(Skip::Damaged);
        }
        let time = format.time_us(self.data, pos);
        if let (Some(time), Some(last)) = (time, self.last_us)
            && time > last.saturating_add(MAX_STEP_US)
        {
            return Err(Skip::Damaged);
        }
        if format_index == 0 {
            if let Some((id, format)) = Format::parse(&self.data[pos..end]) {
                self.define(pos, id, format);
            }
            return Ok(end);
        }
        let found = &mut self.found[format_index];
        if let Some(time) = time {
            self.last_us = Some(time);
            found.times_us.push(time);
        }
        if time.is_some() || format.time.is_none() {
            // The file is below 4 GB (`MAX_FILE_BYTES`).
            found.rows.push(pos as u32);
        }
        Ok(end)
    }

    fn define(&mut self, pos: usize, id: u8, format: Format) {
        // The log repeats FMT itself and, on some boards, all of them.
        if id == FMT_TYPE {
            return;
        }
        let known = self.ids.entry(id).or_default();
        let index = known
            .iter()
            .map(|(_, index)| *index)
            .find(|i| self.formats[*i].same_layout(&format));
        let current = self.table[usize::from(id)];
        if index.is_some() && index == current {
            return;
        }
        if index.is_none() && self.formats.len() >= MAX_FORMATS {
            // The old layout would give wrong values.
            self.table[usize::from(id)] = None;
            return;
        }
        let index = index.unwrap_or(self.formats.len());
        if index == self.formats.len() {
            self.formats.push(format);
            self.found.push(Found::default());
        }
        known.push((pos, index));
        self.table[usize::from(id)] = Some(index);
    }
}

enum Skip {
    Damaged,
    CutOff,
}

impl Source for Dataflash {
    fn topics(&self) -> &[Topic] {
        &self.topics
    }

    fn numbers(&self, topic: usize, field: usize, rows: Range<usize>) -> Vec<f64> {
        let format = &self.formats[self.topic_format[topic]];
        let Some((_, field)) = plottable(format).nth(field) else {
            return vec![f64::NAN; rows.len()];
        };
        self.topics[topic].rows[rows]
            .iter()
            .map(|row| field.value(&self.data, *row as usize))
            .collect()
    }

    fn text_columns(&self, topic: usize) -> Vec<String> {
        let format = &self.formats[self.topic_format[topic]];
        format.fields.iter().map(|f| f.name.clone()).collect()
    }

    fn text_row(&self, topic: usize, row: usize) -> Vec<String> {
        let format = &self.formats[self.topic_format[topic]];
        let row = self.topics[topic].rows[row] as usize;
        format.fields.iter().map(|f| f.export(&self.data, row)).collect()
    }
}
