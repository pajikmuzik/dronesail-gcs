use super::*;
use crate::ftp::MAX_DATA;
use crate::ftp::tests::FakeVehicle;

const TARGET: (u8, u8) = (1, 1);

/// (name, type, value, default if it differs)
type Entry = (&'static str, ParamType, f64, Option<f64>);

fn entries() -> Vec<Entry> {
    vec![
        ("ATC_RAT_PIT_P", ParamType::Float, 0.135, Some(0.135 * 2.0)),
        ("ATC_RAT_RLL_P", ParamType::Float, 0.1, None),
        ("BATT_CAPACITY", ParamType::Int32, 5200.0, Some(3300.0)),
        ("FRAME_CLASS", ParamType::Int8, 1.0, None),
        ("FRAME_TYPE", ParamType::Int8, -1.0, Some(1.0)),
        ("RC1_MIN", ParamType::Int16, 1100.0, None),
        ("SERIAL1_BAUD", ParamType::Int32, 57.0, None),
        ("SERIAL1_PROTOCOL", ParamType::Int8, 2.0, None),
    ]
}

fn type_code(t: ParamType) -> (u8, usize) {
    match t {
        ParamType::Int8 => (1, 1),
        ParamType::Int16 => (2, 2),
        ParamType::Int32 => (3, 4),
        ParamType::Float => (4, 4),
    }
}

fn value_bytes(t: ParamType, v: f64) -> Vec<u8> {
    match t {
        ParamType::Int8 => vec![v as i8 as u8],
        ParamType::Int16 => (v as i16).to_le_bytes().to_vec(),
        ParamType::Int32 => (v as i32).to_le_bytes().to_vec(),
        ParamType::Float => (v as f32).to_le_bytes().to_vec(),
    }
}

/// Packs like `AP_Filesystem_Param::pack_param`: shared name prefixes,
/// padding so no value crosses a `block`-byte read, defaults when asked.
fn pack(entries: &[Entry], with_defaults: bool, block: usize) -> Vec<u8> {
    let magic = if with_defaults {
        PCK_MAGIC_WITH_DEFAULTS
    } else {
        PCK_MAGIC
    };
    let mut out = Vec::new();
    out.extend_from_slice(&magic.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut last = String::new();
    for &(name, t, value, default) in entries {
        let mut common = name
            .bytes()
            .zip(last.bytes())
            .take_while(|(a, b)| a == b)
            .count()
            .min(15);
        if common == name.len() {
            common -= 1;
        }
        let tail = &name.as_bytes()[common..];
        let (code, len) = type_code(t);
        let add_default = with_defaults && default.is_some();
        let packed = 2 + tail.len() + len * if add_default { 2 } else { 1 };
        if len > 1 {
            let m = (out.len() + packed) % block;
            if m > 0 && m < len {
                out.extend(std::iter::repeat_n(0, len - m));
            }
        }
        out.push(code | u8::from(add_default) << 4);
        out.push(common as u8 | ((tail.len() as u8 - 1) << 4));
        out.extend_from_slice(tail);
        out.extend(value_bytes(t, value));
        if add_default {
            out.extend(value_bytes(t, default.unwrap_or(value)));
        }
        last = name.to_owned();
    }
    out
}

#[test]
fn decodes_a_file_with_defaults() {
    let file = decode_pck(&pack(&entries(), true, MAX_DATA)).expect("decodes");
    assert!(file.has_defaults);
    assert_eq!(file.params.len(), 8);
    let p = &file.params[1];
    assert_eq!(p.name, "ATC_RAT_RLL_P");
    assert_eq!(p.value, 0.1, "clean decimal, not 0.10000000149");
    assert_eq!(
        p.default_value,
        Some(0.1),
        "no default sent: value is the default"
    );
    assert_eq!(p.index, 1);
    assert_eq!(file.params[0].default_value, Some(0.27));
    let frame_type = &file.params[4];
    assert_eq!((frame_type.value, frame_type.default_value), (-1.0, Some(1.0)));
    assert_eq!(file.params[2].param_type, ParamType::Int32);
    assert_eq!(file.params[7].name, "SERIAL1_PROTOCOL");
}

#[test]
fn decodes_a_file_without_defaults() {
    let file = decode_pck(&pack(&entries(), false, MAX_DATA)).expect("decodes");
    assert!(!file.has_defaults);
    assert!(file.params.iter().all(|p| p.default_value.is_none()));
    assert_eq!(file.params[5].value, 1100.0);
}

#[test]
fn skips_padding_between_entries() {
    // A tiny block size forces padding before most multi-byte values.
    let bytes = pack(&entries(), true, 7);
    assert!(
        bytes.len() > pack(&entries(), true, MAX_DATA).len(),
        "padding added"
    );
    let file = decode_pck(&bytes).expect("decodes");
    let names: Vec<_> = file.params.iter().map(|p| p.name.as_str()).collect();
    let expected: Vec<_> = entries().iter().map(|e| e.0).collect();
    assert_eq!(names, expected);
}

#[test]
fn rejects_broken_files() {
    assert_eq!(decode_pck(&[0x1b]), Err(PckError::TooShort));
    assert_eq!(decode_pck(&[0, 0, 0, 0, 0, 0]), Err(PckError::BadMagic(0)));
    let bytes = pack(&entries(), false, MAX_DATA);
    assert!(matches!(
        decode_pck(&bytes[..bytes.len() - 2]),
        Err(PckError::Truncated(7))
    ));
    let mut short = bytes.clone();
    short[2] = 9; // header claims one more
    assert_eq!(
        decode_pck(&short),
        Err(PckError::Count {
            expected: 9,
            found: 8
        })
    );
}

#[test]
fn writes_a_sorted_param_file() {
    let file = decode_pck(&pack(&entries(), false, MAX_DATA)).expect("decodes");
    let mut params = file.params;
    params.reverse();
    let text = write_param_file(&params, &["DroneSail GCS".to_owned()]);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "# DroneSail GCS");
    assert_eq!(lines[1], "ATC_RAT_PIT_P,0.135");
    assert_eq!(lines[2], "ATC_RAT_RLL_P,0.1");
    assert_eq!(lines[3], "BATT_CAPACITY,5200");
    assert_eq!(lines[5], "FRAME_TYPE,-1");
    assert_eq!(lines.len(), 9);
}

fn value_msg(name: &str, value: f32, index: u16, count: u16, t: MavParamType) -> PARAM_VALUE_DATA {
    PARAM_VALUE_DATA {
        param_value: value,
        param_count: count,
        param_index: index,
        param_id: CharArray::from(name),
        param_type: t,
    }
}

#[test]
fn maps_param_values() {
    let p = from_param_value(&value_msg("X", 0.2, 3, 9, MavParamType::MAV_PARAM_TYPE_REAL32));
    assert_eq!((p.value, p.param_type, p.index), (0.2, ParamType::Float, 3));
    let p = from_param_value(&value_msg(
        "Y",
        57.000_004,
        0,
        9,
        MavParamType::MAV_PARAM_TYPE_INT32,
    ));
    assert_eq!((p.value, p.param_type), (57.0, ParamType::Int32));
}

/// Feeds FTP requests to a fake vehicle until the download ends, or until
/// it sends anything that is not FTP: then every message of that batch is
/// returned, so a test sees all of them.
fn run_ftp(download: &mut Download, first: Vec<MavMessage>, vehicle: &mut FakeVehicle) -> Outcome {
    let mut now = Instant::now();
    let mut queue = first;
    for _ in 0..1000 {
        if queue
            .iter()
            .any(|m| !matches!(m, MavMessage::FILE_TRANSFER_PROTOCOL(_)))
        {
            return Outcome {
                send: queue,
                done: None,
            };
        }
        let mut replies = Vec::new();
        for m in queue.drain(..) {
            let MavMessage::FILE_TRANSFER_PROTOCOL(d) = m else {
                unreachable!("checked above");
            };
            assert_eq!((d.target_system, d.target_component), TARGET);
            replies.extend(vehicle.handle(&Packet::decode(&d.payload)));
        }
        for r in replies {
            let data = FILE_TRANSFER_PROTOCOL_DATA {
                target_network: 0,
                target_system: 255,
                target_component: 190,
                payload: r.encode(),
            };
            let out = download.on_ftp(&data, now);
            if out.done.is_some() {
                return out;
            }
            queue.extend(out.send);
        }
        if queue.is_empty() {
            now += ftp::REPLY_TIMEOUT;
            let out = download.tick(now);
            if out.done.is_some() {
                return out;
            }
            queue.extend(out.send);
        }
    }
    panic!("download did not finish");
}

#[test]
fn downloads_over_ftp() {
    let now = Instant::now();
    let (mut download, first) = Download::start(TARGET, true, 3, now);
    assert_eq!(download.progress().stage, ParamStage::Ftp);
    let mut vehicle = FakeVehicle::new(pack(&entries(), true, MAX_DATA));
    let out = run_ftp(&mut download, first, &mut vehicle);
    let result = out.done.expect("done").expect("ok");
    assert_eq!(result.source, ParamSource::Ftp);
    assert!(result.has_defaults);
    assert_eq!(result.params.len(), 8);
}

#[test]
fn falls_back_to_the_list_when_ftp_fails() {
    let now = Instant::now();
    let (mut download, first) = Download::start(TARGET, true, 3, now);
    let mut vehicle = FakeVehicle::new(Vec::new());
    vehicle.exists = false;
    let out = run_ftp(&mut download, first, &mut vehicle);
    assert!(out.done.is_none());
    assert!(matches!(out.send[..], [MavMessage::PARAM_REQUEST_LIST(_)]));
    assert_eq!(download.progress().stage, ParamStage::List);
}

#[test]
fn falls_back_when_param_pck_is_garbage() {
    let now = Instant::now();
    let (mut download, first) = Download::start(TARGET, true, 3, now);
    let mut vehicle = FakeVehicle::new(vec![1, 2, 3, 4, 5, 6, 7, 8]);
    let out = run_ftp(&mut download, first, &mut vehicle);
    assert!(matches!(out.send[..], [MavMessage::PARAM_REQUEST_LIST(_)]));
}

#[test]
fn list_download_asks_again_for_missing_indices() {
    let t0 = Instant::now();
    let (mut d, first) = Download::start(TARGET, false, 0, t0);
    assert!(matches!(first[..], [MavMessage::PARAM_REQUEST_LIST(_)]));
    let real = MavParamType::MAV_PARAM_TYPE_REAL32;
    // Indices 0, 2 and 4 of 5 arrive; 0 twice; an unsolicited one too.
    for i in [0, 2, 0, 4] {
        assert_eq!(
            d.on_param_value(&value_msg("P", i as f32, i, 5, real), t0),
            Outcome::default()
        );
    }
    d.on_param_value(&value_msg("SR0_POSITION", 2.0, NO_INDEX, 5, real), t0);
    assert_eq!(d.progress().done, 3);
    assert_eq!(d.progress().total, Some(5));
    assert_eq!(d.tick(t0 + LIST_QUIET / 2), Outcome::default(), "still streaming");
    let out = d.tick(t0 + LIST_QUIET);
    let asked: Vec<i16> = out
        .send
        .iter()
        .map(|m| match m {
            MavMessage::PARAM_REQUEST_READ(r) => r.param_index,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(asked, vec![1, 3]);
    d.on_param_value(&value_msg("P1", 1.0, 1, 5, real), t0 + LIST_QUIET);
    let out = d.on_param_value(&value_msg("P3", 3.0, 3, 5, real), t0 + LIST_QUIET);
    let result = out.done.expect("done").expect("ok");
    assert_eq!(result.source, ParamSource::List);
    let indices: Vec<u16> = result.params.iter().map(|p| p.index).collect();
    assert_eq!(indices, vec![0, 1, 2, 3, 4]);
}

#[test]
fn list_download_moves_past_indices_that_never_answer() {
    let t0 = Instant::now();
    let (mut d, _) = Download::start(TARGET, false, 0, t0);
    let real = MavParamType::MAV_PARAM_TYPE_REAL32;
    let count = (MISSING_BATCH + 5) as u16;
    d.on_param_value(&value_msg("LAST", 0.0, count - 1, count, real), t0);
    let asked = |out: Outcome| -> Vec<u16> {
        out.send
            .iter()
            .map(|m| match m {
                MavMessage::PARAM_REQUEST_READ(r) => r.param_index as u16,
                other => panic!("unexpected {other:?}"),
            })
            .collect()
    };
    let batch = MISSING_BATCH as u16;
    // The first batch never answers; the next one starts after it, wraps,
    // and the indices after the dead ones still arrive.
    assert_eq!(asked(d.tick(t0 + LIST_QUIET)), (0..batch).collect::<Vec<_>>());
    let second = asked(d.tick(t0 + LIST_QUIET * 2));
    assert_eq!(second[..4], [batch, batch + 1, batch + 2, batch + 3]);
    assert_eq!(second[4..], (0..batch - 4).collect::<Vec<_>>()[..]);
    for i in batch..count - 1 {
        d.on_param_value(&value_msg("P", 0.0, i, count, real), t0 + LIST_QUIET * 2);
    }
    assert_eq!(d.progress().done, 5);
}

#[test]
fn list_download_repeats_the_request_then_gives_up() {
    let t0 = Instant::now();
    let (mut d, _) = Download::start(TARGET, false, 0, t0);
    let mut t = t0;
    for _ in 0..LIST_REQUEST_RETRIES {
        t += LIST_QUIET;
        let out = d.tick(t);
        assert!(matches!(out.send[..], [MavMessage::PARAM_REQUEST_LIST(_)]));
    }
    t += LIST_QUIET;
    assert_eq!(
        d.tick(t).done,
        Some(Err(ParamError::TimedOut {
            received: 0,
            total: None
        }))
    );
}

#[test]
fn list_download_gives_up_when_values_stop_coming() {
    let t0 = Instant::now();
    let (mut d, _) = Download::start(TARGET, false, 0, t0);
    let real = MavParamType::MAV_PARAM_TYPE_REAL32;
    d.on_param_value(&value_msg("A", 1.0, 0, 3, real), t0);
    let mut t = t0;
    let mut result = None;
    for _ in 0..20 {
        t += LIST_QUIET;
        if let Some(r) = d.tick(t).done {
            result = Some(r);
            break;
        }
    }
    assert_eq!(
        result,
        Some(Err(ParamError::TimedOut {
            received: 1,
            total: Some(3)
        }))
    );
}

#[test]
fn reads_param_files_in_every_common_layout() {
    let text = "\
# Mission Planner
ATC_RAT_RLL_P,0.135
BATT_CAPACITY,5200
# MAVProxy, with a trailing comment
RTL_ALT 2000   # cm
# QGroundControl
1\t1\tFS_THR_ENABLE\t1\t2
not a parameter line
BAD-NAME,1
VALUE_IS_TEXT,abc
BATT_CAPACITY,6000
";
    let (entries, skipped) = read_param_file(text);
    let got: Vec<(&str, f64)> = entries.iter().map(|e| (e.name.as_str(), e.value)).collect();
    assert_eq!(
        got,
        vec![
            ("ATC_RAT_RLL_P", 0.135),
            ("BATT_CAPACITY", 6000.0),
            ("RTL_ALT", 2000.0),
            ("FS_THR_ENABLE", 1.0),
        ]
    );
    assert_eq!(skipped, vec![8, 9, 10]);
}

#[test]
fn a_written_param_file_reads_back() {
    let params = entries_as_params();
    let text = write_param_file(&params, &["from a test".to_owned()]);
    let (entries, skipped) = read_param_file(&text);
    assert!(skipped.is_empty());
    assert_eq!(entries.len(), params.len());
    for e in &entries {
        let p = params.iter().find(|p| p.name == e.name).expect("same names");
        assert_eq!(e.value, p.value, "{}", e.name);
    }
}

fn entries_as_params() -> Vec<Param> {
    entries()
        .into_iter()
        .enumerate()
        .map(|(i, (name, param_type, value, _))| Param {
            name: name.to_owned(),
            value: if param_type.is_integer() {
                value
            } else {
                clean_f32(value as f32)
            },
            param_type,
            index: i as u16,
            default_value: None,
        })
        .collect()
}
