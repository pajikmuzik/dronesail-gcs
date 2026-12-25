//! Reads the `.tlog` recordings of the transport tests.

#![allow(clippy::unwrap_used)]

use gcs_log::Log;
use gcs_types::{LogCsvContent, LogEventKind, LogFieldRef, LogFormat, VehicleClass};

const COPTER: &[u8] = include_bytes!("../../gcs-core/tests/fixtures/copter.tlog");
const ROVER: &[u8] = include_bytes!("../../gcs-core/tests/fixtures/rover.tlog");

fn field(message: &str, field: &str) -> LogFieldRef {
    LogFieldRef {
        message: message.into(),
        field: field.into(),
    }
}

fn values(log: &Log, message: &str, name: &str) -> Vec<f64> {
    let series = log.series(&field(message, name), None, usize::MAX).unwrap();
    series.values.into_iter().flatten().collect()
}

#[test]
fn reads_a_recording() {
    let log = Log::open("copter.tlog", COPTER.to_vec()).unwrap();
    let s = log.summary();
    assert_eq!((s.format, s.damaged_bytes), (LogFormat::Telemetry, 0));
    assert_eq!(s.vehicle_class, Some(VehicleClass::Copter));
    assert!(s.duration_s > 1.0 && s.start_unix_ms.is_some());
    assert!(!s.modes.is_empty() && s.armed.is_some() && !s.track.is_empty());
    assert!(s.modes.iter().all(|m| m.name.is_some()));
    assert!(s.events.iter().any(|e| matches!(
        &e.what,
        LogEventKind::Text { severity: Some(_), text } if !text.is_empty()
    )));

    // Scaled from 1e-7 degrees and from millimetres.
    let lat = values(&log, "GLOBAL_POSITION_INT", "lat");
    assert!(lat.iter().all(|v| (-90.0..=90.0).contains(v)));
    // It starts before the first GPS fix, which sends 0, 0.
    let first_fix = lat.iter().find(|v| **v != 0.0).unwrap();
    assert!((first_fix - s.track[0].lat_deg).abs() < 1e-9);
    let volts = values(&log, "BATTERY_STATUS[0]", "voltages[0]");
    assert!(!volts.is_empty() && volts.iter().all(|v| (5.0..60.0).contains(v)));
    // Cells that do not exist are sent as 65535: no value, not 65 V.
    assert!(values(&log, "BATTERY_STATUS[0]", "voltages[9]").is_empty());
}

#[test]
fn rover_modes_have_names() {
    let log = Log::open("rover.tlog", ROVER.to_vec()).unwrap();
    assert_eq!(log.summary().vehicle_class, Some(VehicleClass::Rover));
    assert!(log.summary().modes.iter().all(|m| m.name.is_some()));
}

#[test]
fn reads_on_after_damage() {
    let whole = Log::open("a", COPTER.to_vec()).unwrap();
    let mut data = COPTER.to_vec();
    let middle = data.len() / 2;
    data.drain(middle..middle + 33);
    let log = Log::open("b", data).unwrap();
    let s = log.summary();
    assert!(
        s.damaged_bytes > 0 && s.damaged_bytes < 1000,
        "{}",
        s.damaged_bytes
    );
    assert!((s.duration_s - whole.summary().duration_s).abs() < 0.5);

    let cut = Log::open("c", COPTER[..COPTER.len() - 5].to_vec()).unwrap();
    assert_eq!(cut.summary().damaged_bytes, 0);
}

#[test]
fn exports_a_message_as_sent_with_units_applied() {
    let log = Log::open("copter.tlog", COPTER.to_vec()).unwrap();
    let mut out = Vec::new();
    let content = LogCsvContent::Message {
        message: "GLOBAL_POSITION_INT".into(),
    };
    log.write_csv(&content, None, &mut out).unwrap().unwrap();
    let text = String::from_utf8(out).unwrap();
    let mut lines = text.split("\r\n");
    assert_eq!(
        lines.next().unwrap(),
        "time_s,unix_time_s,time_boot_ms,lat,lon,alt,relative_alt,vx,vy,vz,hdg"
    );
    let fix: Vec<&str> = lines
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|row| row[3] != "0")
        .unwrap();
    let lat: f64 = fix[3].parse().unwrap();
    assert!((lat - log.summary().track[0].lat_deg).abs() < 1e-7);
}

/// Where the records of a recording start.
fn records(data: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    while let Some(head) = data.get(starts[starts.len() - 1] + 8..) {
        let at = starts[starts.len() - 1];
        let len = match head {
            [0xfd, len, flags, ..] => 12 + usize::from(*len) + if flags & 1 != 0 { 13 } else { 0 },
            [0xfe, len, ..] => 8 + usize::from(*len),
            _ => break,
        };
        starts.push(at + 8 + len);
    }
    starts.pop();
    starts
}

fn shift_time(data: &mut [u8], at: usize, by_us: u64) {
    let time = u64::from_be_bytes(data[at..at + 8].try_into().unwrap());
    data[at..at + 8].copy_from_slice(&(time + by_us).to_be_bytes());
}

const TWO_DAYS_US: u64 = 48 * 3600 * 1_000_000;

fn total(log: &Log) -> u32 {
    log.summary().messages.iter().map(|m| m.count).sum()
}

#[test]
fn a_long_pause_does_not_end_the_log() {
    let whole = Log::open("a", COPTER.to_vec()).unwrap();
    let mut data = COPTER.to_vec();
    let starts = records(COPTER);
    for at in &starts[starts.len() / 2..] {
        shift_time(&mut data, *at, TWO_DAYS_US);
    }
    let log = Log::open("b", data).unwrap();
    assert_eq!((total(&log), log.summary().damaged_bytes), (total(&whole), 0));
    assert!(log.summary().duration_s > 48.0 * 3600.0);
}

#[test]
fn one_damaged_time_costs_one_record() {
    let whole = Log::open("a", COPTER.to_vec()).unwrap();
    let starts = records(COPTER);
    for damaged in [0, starts.len() / 2] {
        let mut data = COPTER.to_vec();
        shift_time(&mut data, starts[damaged], 100 * TWO_DAYS_US);
        let log = Log::open("b", data).unwrap();
        let s = log.summary();
        assert!(total(&log) + 1 >= total(&whole), "{}", total(&log));
        assert_eq!(s.damaged_bytes as usize, starts[damaged + 1] - starts[damaged]);
        assert!(s.duration_s < 3600.0);
    }
}

#[test]
fn says_when_the_rest_is_unreadable() {
    let mut data = COPTER.to_vec();
    let middle = records(COPTER)[1000];
    data[middle..].fill(0);
    let log = Log::open("a", data).unwrap();
    assert_eq!(log.summary().damaged_bytes as usize, COPTER.len() - middle);
}
