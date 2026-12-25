//! Reads a real flight and compares every field with a second reader,
//! `tools/logs/bin_reference.py`.
//!
//! `copter-flight.bin` is cut from an ArduCopter 4.8-dev SITL flight (take-off,
//! two fly-to targets, RTL, landing). Whole logs can be compared as well:
//!
//! ```text
//! tools/logs/bin_reference.py expect LOG.BIN > expected.json
//! GCS_LOG=LOG.BIN GCS_LOG_EXPECTED=expected.json \
//!   cargo test -p gcs-log --test dataflash -- --ignored whole_log
//! ```

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use gcs_log::{Log, OpenError};
use gcs_types::{LogCsvContent, LogEventKind, LogFieldRef, LogFormat, VehicleClass};
use serde_json::Value;

const FLIGHT: &[u8] = include_bytes!("fixtures/copter-flight.bin");
const EXPECTED: &str = include_str!("fixtures/copter-flight.expected.json");

fn flight() -> Log {
    Log::open("flight.bin", FLIGHT.to_vec()).unwrap()
}

fn field(message: &str, field: &str) -> LogFieldRef {
    LogFieldRef {
        message: message.into(),
        field: field.into(),
    }
}

fn close(a: f64, b: f64, size: f64) -> bool {
    (a - b).abs() <= 1e-9 * size.abs().max(1.0)
}

/// Every field: unit, number of values, sum, lowest and highest.
fn compare(log: &Log, expected: &Value) {
    let summary = log.summary();
    assert!(close(
        summary.duration_s,
        expected["duration_s"].as_f64().unwrap(),
        1.0
    ));
    let fields = expected["fields"].as_object().unwrap();
    let mut compared = 0;
    for message in &summary.messages {
        assert_eq!(
            u64::from(message.count),
            expected["counts"][&message.name].as_u64().unwrap(),
            "{}",
            message.name
        );
        for info in &message.fields {
            let name = format!("{}.{}", message.name, info.name);
            let want = &fields[&name];
            assert_eq!(info.unit.as_deref(), want["unit"].as_str(), "{name}");
            let series = log
                .series(&field(&message.name, &info.name), None, usize::MAX)
                .unwrap();
            assert!(series.times_s.is_sorted(), "{name}");
            let values: Vec<f64> = series.values.into_iter().flatten().collect();
            assert_eq!(values.len() as u64, want["n"].as_u64().unwrap(), "{name}");
            compared += 1;
            if values.is_empty() {
                continue;
            }
            let sum: f64 = values.iter().sum();
            let size: f64 = values.iter().map(|v| v.abs()).sum();
            let low = values.iter().copied().fold(f64::INFINITY, f64::min);
            let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!(close(sum, want["sum"].as_f64().unwrap(), size), "{name}: {sum}");
            assert!(close(low, want["min"].as_f64().unwrap(), low), "{name}: {low}");
            assert!(close(high, want["max"].as_f64().unwrap(), high), "{name}: {high}");
        }
    }
    assert_eq!(compared, fields.len(), "fields the reader left out");
}

#[test]
fn every_field_matches_the_second_reader() {
    compare(&flight(), &serde_json::from_str(EXPECTED).unwrap());
}

#[test]
#[ignore = "needs GCS_LOG and GCS_LOG_EXPECTED"]
fn whole_log() {
    let data = std::fs::read(std::env::var("GCS_LOG").unwrap()).unwrap();
    let expected = std::fs::read_to_string(std::env::var("GCS_LOG_EXPECTED").unwrap()).unwrap();
    let began = std::time::Instant::now();
    let log = Log::open("whole.bin", data).unwrap();
    println!("opened in {:?}", began.elapsed());
    let began = std::time::Instant::now();
    let biggest = log.summary().messages.iter().max_by_key(|m| m.count).unwrap();
    let plotted = field(&biggest.name, &biggest.fields[0].name);
    log.series(&plotted, None, 2000).unwrap();
    println!("{} samples plotted in {:?}", biggest.count, began.elapsed());
    assert_eq!(log.summary().damaged_bytes, 0);
    compare(&log, &serde_json::from_str(&expected).unwrap());
}

#[test]
fn tells_the_story_of_the_flight() {
    let log = flight();
    let s = log.summary();
    assert_eq!(s.format, LogFormat::Dataflash);
    assert_eq!(s.vehicle_class, Some(VehicleClass::Copter));
    assert_eq!(s.firmware.as_deref(), Some("ArduCopter V4.8.0-dev (d0846bf0)"));
    assert_eq!(s.damaged_bytes, 0);
    let modes: Vec<_> = s.modes.iter().map(|m| m.name.as_deref().unwrap()).collect();
    assert_eq!(modes, ["GUIDED", "RTL"]);
    assert_eq!(s.modes.last().unwrap().span.end_s, s.duration_s);

    let armed = s.armed.as_ref().unwrap();
    // Logging starts just after arming, so the log only tells of disarming:
    // it was armed from the start.
    assert_eq!((armed.len(), armed[0].start_s), (1, 0.0));
    assert!(armed[0].end_s - armed[0].start_s > 30.0);
    let has = |what: &LogEventKind| s.events.iter().any(|e| e.what == *what);
    assert!(has(&LogEventKind::Event { id: 28 }) && has(&LogEventKind::Event { id: 11 }));
    assert!(has(&LogEventKind::Text {
        text: "Disarming motors".into(),
        severity: None
    }));

    // It flew near the simulator's start and came back.
    let (first, last) = (s.track.first().unwrap(), s.track.last().unwrap());
    assert!((first.lat_deg + 35.363).abs() < 0.01 && (first.lon_deg - 149.165).abs() < 0.01);
    assert!((first.lat_deg - last.lat_deg).abs() < 1e-5);
    let top = s
        .track
        .iter()
        .filter_map(|p| p.alt_rel_m)
        .fold(f32::MIN, f32::max);
    assert!((28.0..32.0).contains(&top), "{top}");
    assert!(first.yaw_deg.is_some());
    // The simulator runs on the date of the computer.
    let year_2020 = 1_577_836_800_000.0;
    assert!(s.start_unix_ms.unwrap() > year_2020);
}

#[test]
fn plots_roll_against_roll_rate() {
    let log = flight();
    let units = |m: &str, f: &str| {
        let message = log.summary().messages.iter().find(|x| x.name == m).unwrap();
        message.fields.iter().find(|x| x.name == f).unwrap().unit.clone()
    };
    assert_eq!(units("ATT", "Roll").as_deref(), Some("deg"));
    assert_eq!(units("RATE", "R").as_deref(), Some("deg/s"));

    let whole = log.series(&field("ATT", "Roll"), None, 200).unwrap();
    assert!(whole.thinned && whole.times_s.len() <= 210);
    // Zoomed in, every sample is there, plus one on each side.
    let window = (40.0, 45.0);
    let part = log.series(&field("ATT", "Roll"), Some(window), 2000).unwrap();
    assert!(!part.thinned);
    assert!(part.times_s.first().unwrap() < &window.0 && part.times_s.last().unwrap() > &window.1);
    let inside = part.times_s.len() - 2;
    assert!((45..=55).contains(&inside), "{inside} samples at 10 Hz");
    assert!(log.series(&field("ATT", "Nope"), None, 10).is_none());
}

fn csv(log: &Log, content: &LogCsvContent, window: Option<(f64, f64)>) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let rows = log.write_csv(content, window, &mut out).unwrap().unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<Vec<String>> = text
        .split_terminator("\r\n")
        .map(|l| l.split(',').map(str::to_owned).collect())
        .collect();
    assert_eq!(lines.len() as u64, rows + 1);
    lines
}

#[test]
fn exports_fields_side_by_side_without_inventing_values() {
    let log = flight();
    let content = LogCsvContent::Fields {
        fields: vec![field("ATT", "Roll"), field("GPS[0]", "Spd")],
    };
    let lines = csv(&log, &content, Some((40.0, 42.0)));
    assert_eq!(
        lines[0],
        ["time_s", "unix_time_s", "ATT.Roll (deg)", "GPS[0].Spd (m/s)"]
    );
    let filled = |column: usize| lines[1..].iter().filter(|l| !l[column].is_empty()).count();
    assert!((18..=22).contains(&filled(2)), "{}", filled(2));
    assert!((8..=12).contains(&filled(3)), "{}", filled(3));
    let times: Vec<f64> = lines[1..].iter().map(|l| l[0].parse().unwrap()).collect();
    assert!(times.is_sorted());
}

#[test]
fn exports_a_whole_message_with_its_texts() {
    let log = flight();
    let content = LogCsvContent::Message {
        message: "MODE".into(),
    };
    let lines = csv(&log, &content, None);
    assert_eq!(
        lines[0],
        ["time_s", "unix_time_s", "TimeUS", "Mode", "ModeNum", "Rsn"]
    );
    let missing = LogCsvContent::Message {
        message: "NOPE".into(),
    };
    assert!(log.write_csv(&missing, None, &mut Vec::new()).unwrap().is_none());
}

#[test]
fn damage_is_skipped_and_counted() {
    let whole = flight();
    // 300 bytes are missing in the middle and 50 are garbage further on.
    let mut data = FLIGHT.to_vec();
    let middle = data.len() / 2;
    data.drain(middle..middle + 300);
    for b in &mut data[middle + 20_000..middle + 20_050] {
        *b = 0x55;
    }
    let log = Log::open("damaged.bin", data).unwrap();
    let s = log.summary();
    assert!(
        s.damaged_bytes > 0 && s.damaged_bytes < 1000,
        "{}",
        s.damaged_bytes
    );
    assert_eq!(s.modes.len(), 2);
    assert!((s.duration_s - whole.summary().duration_s).abs() < 0.2);
    let count = |l: &Log| -> BTreeMap<String, u32> {
        let messages = l.summary().messages.iter();
        messages.map(|m| (m.name.clone(), m.count)).collect()
    };
    let (before, after) = (count(&whole), count(&log));
    for (name, n) in before {
        assert!(n - after[&name] < 10, "{name}: {n} → {}", after[&name]);
    }
    // No values from half a message.
    let roll = log.series(&field("ATT", "Roll"), None, usize::MAX).unwrap();
    assert!(roll.values.iter().flatten().all(|v| v.abs() < 60.0));
}

#[test]
fn a_cut_off_end_is_not_damage() {
    let log = Log::open("cut.bin", FLIGHT[..FLIGHT.len() - 7].to_vec()).unwrap();
    assert_eq!(log.summary().damaged_bytes, 0);
}

#[test]
fn refuses_other_files() {
    for data in [
        &b""[..],
        b"PK\x03\x04 not a log",
        b"\xa3\x95",
        b"\xa3\x95\x80 short",
    ] {
        assert_eq!(Log::open("x", data.to_vec()).unwrap_err(), OpenError::NotALog);
    }
}

/// "FMT" for a message of a time and one number.
fn fmt(id: u8, format: &[u8], labels: &[u8]) -> Vec<u8> {
    let size: usize = format.iter().map(|c| if *c == b'Q' { 8 } else { 4 }).sum();
    let mut m = vec![0xa3, 0x95, 128, id, 3 + size as u8];
    for (text, len) in [(&b"TEST"[..], 4), (format, 16), (labels, 64)] {
        let mut text = text.to_vec();
        text.resize(len, 0);
        m.extend(text);
    }
    m
}

#[test]
fn a_flood_of_layouts_is_limited() {
    // Two layouts in turn stay two.
    let mut data = Vec::new();
    for i in 0..5000u64 {
        let label: &[u8] = if i % 2 == 0 { b"TimeUS,A" } else { b"TimeUS,B" };
        data.extend(fmt(200, b"Qf", label));
        data.extend([0xa3, 0x95, 200]);
        data.extend((1_000_000 + i).to_le_bytes());
        data.extend((i as f32).to_le_bytes());
    }
    let log = Log::open("a", data).unwrap();
    let test: Vec<_> = log
        .summary()
        .messages
        .iter()
        .filter(|m| m.name.starts_with("TEST"))
        .map(|m| (m.count, m.fields[0].name.clone()))
        .collect();
    assert_eq!(test, [(2500, "A".to_owned()), (2500, "B".to_owned())]);

    // Ever new ones stop at some point.
    let mut data = Vec::new();
    for i in 0..5000u64 {
        data.extend(fmt(200, b"Qf", format!("TimeUS,F{i}").as_bytes()));
        data.extend([0xa3, 0x95, 200]);
        data.extend((1_000_000 + i).to_le_bytes());
        data.extend([0; 4]);
    }
    assert!(Log::open("a", data).unwrap().summary().messages.len() <= 1000);
}

/// Cut and garbled logs must open or be refused, never crash.
#[test]
fn garbled_logs_do_not_crash() {
    let telemetry: &[u8] = include_bytes!("../../gcs-core/tests/fixtures/rover.tlog");
    let mut seed = 1u32;
    let mut random = move || {
        // xorshift: the same bytes in every run.
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    for source in [FLIGHT, telemetry] {
        let source = &source[..source.len().min(60_000)];
        for _ in 0..150 {
            let mut data = source[..random() % source.len()].to_vec();
            for _ in 0..random() % 40 {
                if !data.is_empty() {
                    let at = random() % data.len();
                    data[at] = random() as u8;
                }
            }
            let Ok(log) = Log::open("a", data) else { continue };
            for m in &log.summary().messages {
                for f in &m.fields {
                    log.series(&field(&m.name, &f.name), Some((1.0, 5.0)), 100)
                        .unwrap();
                }
                let content = LogCsvContent::Message {
                    message: m.name.clone(),
                };
                log.write_csv(&content, None, &mut Vec::new()).unwrap();
            }
        }
    }
}
