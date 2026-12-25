//! Replays `.tlog`s recorded from SITL by `tools/fixtures/record_tlog.py`
//! through the core, and checks that what the core decodes matches what
//! pymavlink (an independent decoder) saw: vehicle type, the sequence of mode
//! names, and the armed flag.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gcs_core::core::Input;
use gcs_core::{Core, CoreConfig};
use gcs_proto::tlog::TlogReader;
use gcs_types::{LinkConfig, LinkRequest, StreamProfile, VehicleClass};

const LINK: u32 = 1;
const HEARTBEAT_ID: u32 = 0;
const TICK: Duration = Duration::from_millis(100);

struct Replayed {
    class: Option<VehicleClass>,
    mav_type: u32,
    modes: Vec<String>,
    armed_seen: bool,
    vehicles: usize,
    warnings: usize,
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn replay(name: &str) -> Replayed {
    let path = fixture(&format!("{name}.tlog"));
    let records: Vec<_> = TlogReader::new(BufReader::new(File::open(&path).expect("fixture missing")))
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(!records.is_empty());

    let mut core = Core::new(CoreConfig::default());
    let start = Instant::now();
    let request = LinkRequest {
        config: LinkConfig::Replay {
            path: path.to_string_lossy().into_owned(),
            speed: 1.0,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    };
    core.handle(Input::OpenLink { id: LINK, request }, start);
    core.handle(Input::Opened { id: LINK }, start);

    let first_us = records[0].unix_time_us;
    let mut next_tick = start;
    let mut out = Replayed {
        class: None,
        mav_type: 0,
        modes: Vec::new(),
        armed_seen: false,
        vehicles: 0,
        warnings: 0,
    };
    for record in records {
        let now = start + Duration::from_micros(record.unix_time_us - first_us);
        while next_tick <= now {
            core.handle(Input::Tick, next_tick);
            next_tick += TICK;
        }
        let is_heartbeat = record.frame.message_id() == HEARTBEAT_ID;
        let bytes = record.frame.bytes().len();
        core.handle(
            Input::Received {
                id: LINK,
                bytes,
                crc_errors: 0,
                frames: vec![record.frame],
            },
            now,
        );
        if is_heartbeat {
            let snapshot = core.snapshot(now);
            let Some(vehicle) = snapshot.vehicles.first() else {
                continue;
            };
            let mode = vehicle
                .mode_name
                .clone()
                .unwrap_or_else(|| format!("Mode({})", vehicle.custom_mode));
            if out.modes.last() != Some(&mode) {
                out.modes.push(mode);
            }
            out.armed_seen |= vehicle.armed;
            out.mav_type = vehicle.mav_type;
        }
    }
    let end = next_tick;
    let snapshot = core.snapshot(end);
    out.class = snapshot.vehicles.first().map(|v| v.class);
    out.vehicles = snapshot.vehicles.len();
    out.warnings = snapshot.warnings.len();
    out
}

fn expected(name: &str) -> serde_json::Value {
    let text =
        std::fs::read_to_string(fixture(&format!("{name}.expected.json"))).expect("expected.json missing");
    serde_json::from_str(&text).expect("expected.json is not JSON")
}

fn check(name: &str, class: VehicleClass) {
    let got = replay(name);
    let want = expected(name);
    let want_modes: Vec<String> = want["modes"]
        .as_array()
        .expect("modes is a list")
        .iter()
        .map(|m| m.as_str().expect("a mode is a string").to_owned())
        .collect();
    assert_eq!(got.vehicles, 1, "{name}: one vehicle");
    assert_eq!(got.class, Some(class), "{name}: class");
    assert_eq!(
        u64::from(got.mav_type),
        want["mav_type"].as_u64().expect("mav_type is a number"),
        "{name}: MAV_TYPE"
    );
    assert_eq!(
        got.modes, want_modes,
        "{name}: mode names in order (pymavlink mode_string_v10)"
    );
    assert_eq!(
        got.armed_seen,
        want["armed_seen"].as_bool().expect("armed_seen is a bool"),
        "{name}: armed flag"
    );
    assert_eq!(got.warnings, 0, "{name}: no warnings");
}

#[test]
fn copter_matches_pymavlink() {
    check("copter", VehicleClass::Copter);
}

#[test]
fn plane_matches_pymavlink() {
    check("plane", VehicleClass::Plane);
}

#[test]
fn quadplane_is_recognised_from_q_enable() {
    check("quadplane", VehicleClass::QuadPlane);
}

#[test]
fn rover_matches_pymavlink() {
    check("rover", VehicleClass::Rover);
}
