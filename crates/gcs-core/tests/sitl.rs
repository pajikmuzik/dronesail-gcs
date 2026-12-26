//! Acceptance tests against a running ArduPilot SITL (`tools/sitl/start-*.sh`:
//! TCP 5760 plus UDP out to 14550). Ignored by default; run with
//!
//! ```sh
//! GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_discovery
//! ```
//!
//! `GCS_SITL_CLASS` is the expected vehicle class: copter, plane, quad_plane
//! or rover. `GCS_SITL_TCP_PORT` picks the SITL TCP port (default 5760), so a
//! second SITL instance can be used while the app holds the first.
//! `GCS_SITL_DUMP` (sitl_params only) names a JSON file for the snapshot,
//! the parameter list and the console messages. `sitl_link_loss` waits for SITL to be killed and
//! restarted by the caller (see `tools/sitl/acceptance.sh`).

use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gcs_core::missions::MissionOp;
use gcs_core::params::ParamOp;
use gcs_core::{CoreConfig, DriverConfig, GcsHandle};
use gcs_proto::MavlinkVersion;
use gcs_proto::codec::{FrameHeader, encode};
use gcs_proto::dialect::{COMMAND_LONG_DATA, MavCmd, MavMessage, MavParamType, PARAM_SET_DATA};
use gcs_types::{
    AccelPose, AccelStage, ActionResult, ActionUnavailable, CompassStage, FileChange, FileChangeResult,
    FileDownloadResult, FileError, FileListResult, FileRemoval, GcsSnapshot, GcsWarning, LinkConfig,
    LinkRequest, LinkState, LogDownloadResult, LogError, LogListResult, MissionFrame, MissionItem,
    MissionResult, MissionType, OutputConfig, ParamResult, StreamGroup, StreamProfile, UpdateBlocker,
    VehicleAction, VehicleCalibration, VehicleClass, VehicleInfo,
};
use mavlink::types::CharArray;
use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::time::timeout;

const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(40);

fn expected_class() -> VehicleClass {
    match std::env::var("GCS_SITL_CLASS").as_deref().unwrap_or("copter") {
        "copter" => VehicleClass::Copter,
        "plane" => VehicleClass::Plane,
        "quad_plane" => VehicleClass::QuadPlane,
        "rover" => VehicleClass::Rover,
        other => panic!("unknown GCS_SITL_CLASS {other}"),
    }
}

fn tcp_port() -> u16 {
    std::env::var("GCS_SITL_TCP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(5760)
}

fn tcp() -> LinkRequest {
    tcp_on(tcp_port())
}

/// SITL's SERIAL1, two ports above SERIAL0: a second GCS.
fn second_tcp() -> LinkRequest {
    tcp_on(tcp_port() + 2)
}

fn tcp_on(port: u16) -> LinkRequest {
    LinkRequest {
        config: LinkConfig::Tcp {
            host: "127.0.0.1".into(),
            port,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    }
}

fn udp() -> LinkRequest {
    LinkRequest {
        config: LinkConfig::UdpListen {
            bind_host: "127.0.0.1".into(),
            port: 14550,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    }
}

fn start() -> GcsHandle {
    GcsHandle::spawn(DriverConfig {
        core: CoreConfig::default(),
        tlog_dir: None,
    })
}

async fn wait_for(
    rx: &mut watch::Receiver<GcsSnapshot>,
    limit: Duration,
    what: &str,
    condition: impl Fn(&GcsSnapshot) -> bool,
) -> GcsSnapshot {
    let found = timeout(limit, rx.wait_for(|s| condition(s)))
        .await
        .map(|r| r.map(|s| s.clone()));
    match found {
        Ok(Ok(snapshot)) => snapshot,
        _ => panic!("timed out waiting for {what}; last snapshot: {:#?}", *rx.borrow()),
    }
}

fn all_connected(s: &GcsSnapshot) -> bool {
    !s.links.is_empty() && s.links.iter().all(|l| l.state == LinkState::Connected)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_discovery() {
    let class = expected_class();
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    gcs.open_link(udp()).unwrap();

    // One vehicle seen on both links, of the right class, with a mode name
    // and a firmware version (AUTOPILOT_VERSION answered).
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s)
            && s.vehicles.len() == 1
            && s.vehicles[0].links.len() == 2
            && s.vehicles[0].class == class
            && s.vehicles[0].firmware_version.is_some()
    })
    .await;
    let vehicle = &snapshot.vehicles[0];
    println!(
        "vehicle: {:?} mav_type {} mode {:?} armed {} fw {:?} peripherals {:?}",
        vehicle.class,
        vehicle.mav_type,
        vehicle.mode_name,
        vehicle.armed,
        vehicle.firmware_version,
        vehicle.peripherals
    );
    assert!(vehicle.mode_name.is_some(), "mode decoded");
    assert!(!vehicle.armed, "SITL starts disarmed");
    assert_eq!(vehicle.system_id, 1);

    // Telemetry rates were accepted (no legacy fallback), and traffic flows
    // at a rate that shows the requested messages arrive.
    tokio::time::sleep(Duration::from_secs(6)).await;
    let snapshot = rx.borrow().clone();
    assert!(
        !snapshot
            .warnings
            .iter()
            .any(|w| matches!(w, GcsWarning::StreamRatesFallback { .. })),
        "{:?}",
        snapshot.warnings
    );
    for link in &snapshot.links {
        println!(
            "link {}: {:?} rx {:?} B/s, quality {:?}%, lost {:?}, crc {:?}",
            link.name,
            link.state,
            link.stats.rx_bytes_per_s,
            link.stats.quality_pct,
            link.stats.lost_frames,
            link.stats.crc_errors
        );
        assert!(
            link.stats.quality_pct.is_some_and(|q| q > 95.0),
            "{}: {:?}",
            link.name,
            link.stats
        );
    }
    // The Normal profile comes to about 1.2 kB/s (heartbeats included).
    let tcp_rate = snapshot.links[0].stats.rx_bytes_per_s;
    assert!(tcp_rate > 800.0, "TCP rx {tcp_rate} B/s: rates not applied?");

    // Forwarding: an output gets the vehicle's traffic.
    let tool = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let port = tool.local_addr().unwrap().port();
    gcs.add_output(OutputConfig::UdpSend {
        host: "127.0.0.1".into(),
        port,
    })
    .unwrap();
    let mut buf = [0u8; 2048];
    let (n, _) = timeout(Duration::from_secs(3), tool.recv_from(&mut buf))
        .await
        .expect("no forwarded data")
        .unwrap();
    assert!(
        n > 0 && (buf[0] == 0xFD || buf[0] == 0xFE),
        "MAVLink frame forwarded"
    );
    let forwarded = wait_for(&mut rx, Duration::from_secs(3), "output counters", |s| {
        s.outputs.first().is_some_and(|o| o.tx_frames > 10.0)
    })
    .await;
    println!("output: {:?}", forwarded.outputs[0]);
}

/// Connect, wait for SITL to die, check loss is reported within ~3 s, then
/// wait for SITL to come back and check both links recover.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL that the caller kills and restarts"]
async fn sitl_link_loss() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    gcs.open_link(udp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "both links connected", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    println!("connected; waiting for SITL to stop");

    // UDP has no connection to drop: only the missing heartbeat tells.
    let mut last_udp_rx: Option<Instant> = None;
    let lost = timeout(Duration::from_secs(120), async {
        loop {
            rx.changed().await.unwrap();
            let s = rx.borrow().clone();
            let udp = &s.links[1];
            if udp.stats.last_rx_age_ms.is_some_and(|age| age < 300) {
                last_udp_rx = Some(Instant::now());
            }
            if udp.state == LinkState::LinkLost {
                return s;
            }
        }
    })
    .await
    .expect("SITL was not stopped");
    let detected_after = last_udp_rx.map(|t| t.elapsed()).unwrap();
    println!(
        "UDP link lost {:.1} s after its last data; TCP is {:?}; vehicle stale: {}",
        detected_after.as_secs_f32(),
        lost.links[0].state,
        lost.vehicles.first().is_some_and(|v| v.stale)
    );
    assert!(
        detected_after <= Duration::from_millis(3600),
        "{detected_after:?}"
    );
    assert!(matches!(
        lost.links[0].state,
        LinkState::Reconnecting | LinkState::LinkLost
    ));

    let back = wait_for(&mut rx, Duration::from_secs(120), "recovery", all_connected).await;
    println!(
        "recovered: {:?}",
        back.links.iter().map(|l| l.state).collect::<Vec<_>>()
    );
    assert_eq!(back.vehicles.len(), 1);
}

// ---- M2: flight actions ---------------------------------------------------------

/// Metres between two points (equirectangular; fine for a few hundred metres).
fn distance_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0_f64;
    let x = (lon2 - lon1).to_radians() * ((lat1 + lat2) / 2.0).to_radians().cos();
    let y = (lat2 - lat1).to_radians();
    r * x.hypot(y)
}

fn first_vehicle(s: &GcsSnapshot) -> Option<&VehicleInfo> {
    s.vehicles.first()
}

fn alt_rel(s: &GcsSnapshot) -> f32 {
    first_vehicle(s)
        .and_then(|v| v.telemetry.position.as_ref())
        .map_or(f32::NAN, |p| p.alt_rel_m)
}

fn position(s: &GcsSnapshot) -> Option<(f64, f64)> {
    first_vehicle(s)
        .and_then(|v| v.telemetry.position.as_ref())
        .and_then(|p| p.lat_deg.zip(p.lon_deg))
}

// Helpers of acceptance tests: they report to the console and fail loudly.
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn act(gcs: &GcsHandle, action: VehicleAction) -> ActionResult {
    let result = gcs.vehicle_action(1, action).await.unwrap();
    println!("{action:?} -> {result:?}");
    result
}

/// Arms, retrying while the EKF settles; prints the vehicle's pre-arm reasons.
#[allow(clippy::print_stdout)]
async fn arm(gcs: &GcsHandle) {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        match act(gcs, VehicleAction::Arm).await {
            ActionResult::Accepted => return,
            other => {
                let reasons: Vec<String> = gcs
                    .message_backlog()
                    .iter()
                    .rev()
                    .take(3)
                    .map(|m| m.text.clone())
                    .collect();
                assert!(
                    Instant::now() < deadline,
                    "arming kept failing: {other:?} {reasons:?}"
                );
                println!("  not yet: {reasons:?}");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

/// The M2 acceptance flight, driven through the same actions as the UI:
/// copter: arm, takeoff 20 m, fly to a point 80 m away, climb to 30 m, RTL
/// (which lands and disarms); plane: TAKEOFF mode, fly to, RTL; rover: drive
/// to a point, hold, RTL. Run against a fresh SITL, ideally with a speedup:
///
/// ```sh
/// GCS_SITL_CLASS=copter GCS_SITL_TCP_PORT=5810 \
///   cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_flight
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_flight() {
    let class = expected_class();
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();

    // Wait for an absolute position estimate: Rover arms without one (in
    // MANUAL), but then cannot switch to GUIDED ("Flight mode change failed").
    let snapshot = wait_for(
        &mut rx,
        Duration::from_secs(90),
        "a vehicle with a position",
        |s| {
            all_connected(s)
                && first_vehicle(s).is_some_and(|v| {
                    v.class == class
                        && v.telemetry.home.is_some()
                        && v.telemetry.ekf.as_ref().is_some_and(|e| e.flags.pos_horiz_abs)
                })
                && position(s).is_some()
        },
    )
    .await;
    let (lat0, lon0) = position(&snapshot).unwrap();
    wait_for(&mut rx, Duration::from_secs(30), "free for an update", |s| {
        s.update_blocker.is_none()
    })
    .await;
    let flyer = class != VehicleClass::Rover;

    // Refused locally, before anything is sent: takeoff and fly-to need an armed vehicle.
    if flyer {
        assert_eq!(
            act(&gcs, VehicleAction::Takeoff { alt_rel_m: 20.0 }).await,
            ActionResult::Unavailable {
                reason: ActionUnavailable::NotArmed
            }
        );
    }

    // Copter arms in GUIDED, so it does not disarm itself in a manual mode
    // at zero throttle.
    if class == VehicleClass::Copter {
        assert_eq!(
            act(&gcs, VehicleAction::SetMode { custom_mode: 4 }).await,
            ActionResult::Accepted
        );
    }
    // Rover refuses to arm in RTL ("Mode not armable"), where an earlier run
    // may have left it.
    if class == VehicleClass::Rover {
        assert_eq!(act(&gcs, VehicleAction::Hold).await, ActionResult::Accepted);
    }
    arm(&gcs).await;
    wait_for(&mut rx, Duration::from_secs(5), "armed", |s| {
        first_vehicle(s).is_some_and(|v| v.armed)
    })
    .await;

    let cruise_alt = match class {
        VehicleClass::Copter | VehicleClass::QuadPlane => {
            assert_eq!(
                act(&gcs, VehicleAction::Takeoff { alt_rel_m: 20.0 }).await,
                ActionResult::Accepted
            );
            wait_for(&mut rx, Duration::from_secs(60), "takeoff to 20 m", |s| {
                alt_rel(s) > 18.5
            })
            .await;
            20.0
        }
        VehicleClass::Plane => {
            // TAKEOFF mode climbs to TKOFF_ALT.
            assert_eq!(
                act(&gcs, VehicleAction::Takeoff { alt_rel_m: 0.0 }).await,
                ActionResult::Accepted
            );
            wait_for(&mut rx, Duration::from_secs(90), "plane climb", |s| {
                alt_rel(s) > 30.0
            })
            .await;
            60.0
        }
        _ => 0.0,
    };

    // Fly (or drive) to a point north-east: 80 m, or about 450 m for a plane,
    // which circles its target at its loiter radius.
    let scale = if class == VehicleClass::Plane { 5.5 } else { 1.0 };
    let (lat1, lon1) = (lat0 + 0.0005 * scale, lon0 + 0.0008 * scale);
    println!("fly-to target {:.0} m away", distance_m(lat0, lon0, lat1, lon1));
    assert_eq!(
        act(
            &gcs,
            VehicleAction::FlyTo {
                lat_deg: lat1,
                lon_deg: lon1,
                alt_rel_m: cruise_alt
            }
        )
        .await,
        ActionResult::Accepted
    );
    let s = wait_for(&mut rx, Duration::from_secs(5), "guided target", |s| {
        first_vehicle(s).is_some_and(|v| v.telemetry.guided_target.is_some())
    })
    .await;
    println!("mode after fly-to: {:?}", first_vehicle(&s).unwrap().mode_name);
    let reach = if class == VehicleClass::Plane { 120.0 } else { 6.0 };
    wait_for(
        &mut rx,
        Duration::from_secs(90),
        "reaching the fly-to point",
        |s| position(s).is_some_and(|(lat, lon)| distance_m(lat, lon, lat1, lon1) < reach),
    )
    .await;

    if class == VehicleClass::Copter {
        assert_eq!(
            act(&gcs, VehicleAction::ChangeAltitude { alt_rel_m: 30.0 }).await,
            ActionResult::Accepted
        );
        wait_for(&mut rx, Duration::from_secs(40), "climb to 30 m", |s| {
            alt_rel(s) > 28.5
        })
        .await;
    }
    if class == VehicleClass::Rover {
        assert_eq!(act(&gcs, VehicleAction::Hold).await, ActionResult::Accepted);
        wait_for(&mut rx, Duration::from_secs(5), "HOLD", |s| {
            first_vehicle(s).is_some_and(|v| v.mode_name.as_deref() == Some("HOLD"))
        })
        .await;
    }

    assert_eq!(
        act(&gcs, VehicleAction::ReturnToLaunch).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(5), "RTL mode", |s| {
        first_vehicle(s).is_some_and(|v| v.mode_name.as_deref() == Some("RTL"))
    })
    .await;
    match class {
        VehicleClass::Copter => {
            // Copter RTL returns, lands and disarms by itself.
            wait_for(&mut rx, Duration::from_secs(180), "landed and disarmed", |s| {
                first_vehicle(s).is_some_and(|v| !v.armed)
            })
            .await;
            wait_for(
                &mut rx,
                Duration::from_secs(10),
                "free for an update again",
                |s| s.update_blocker.is_none(),
            )
            .await;
            let (lat, lon) = position(&rx.borrow()).unwrap();
            let off = distance_m(lat, lon, lat0, lon0);
            println!("landed {off:.1} m from the start");
            assert!(off < 5.0);
        }
        _ => {
            wait_for(&mut rx, Duration::from_secs(120), "back at home", |s| {
                position(s).is_some_and(|(lat, lon)| distance_m(lat, lon, lat0, lon0) < reach.max(10.0))
            })
            .await;
            // Rover/plane do not disarm by themselves: disarm (rover) or leave the
            // plane loitering over home.
            if class == VehicleClass::Rover {
                assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
            }
        }
    }
    let messages: Vec<String> = gcs.message_backlog().iter().map(|m| m.text.clone()).collect();
    println!("messages: {messages:#?}");
}

fn item(
    command: u16,
    frame: MissionFrame,
    params: [Option<f32>; 4],
    lat_deg: f64,
    lon_deg: f64,
    alt_m: f32,
) -> MissionItem {
    let [param1, param2, param3, param4] = params;
    MissionItem {
        command,
        frame,
        param1,
        param2,
        param3,
        param4,
        lat_deg,
        lon_deg,
        alt_m,
        autocontinue: true,
    }
}

/// Offsets a point by metres north and east.
fn offset(lat: f64, lon: f64, north_m: f64, east_m: f64) -> (f64, f64) {
    let r = 6_371_000.0_f64;
    (
        lat + (north_m / r).to_degrees(),
        lon + (east_m / (r * lat.to_radians().cos())).to_degrees(),
    )
}

#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn round_trip(gcs: &GcsHandle, mission_type: MissionType, items: Vec<MissionItem>) {
    let sent = items.len();
    let started = Instant::now();
    let result = gcs
        .mission(1, MissionOp::Upload(mission_type, items))
        .await
        .unwrap();
    println!("{mission_type:?} upload of {sent} in {:?}", started.elapsed());
    match &result {
        MissionResult::Done { items, differences } => {
            assert_eq!(items.len(), sent);
            for d in differences {
                println!("  stored differently: {d:?}");
            }
        }
        MissionResult::Failed { error } => panic!("{mission_type:?} upload failed: {error:?}"),
    }
    let read = gcs.mission(1, MissionOp::Download(mission_type)).await.unwrap();
    match read {
        MissionResult::Done { items, .. } => assert_eq!(items.len(), sent, "{mission_type:?} download"),
        MissionResult::Failed { error } => panic!("{mission_type:?} download failed: {error:?}"),
    }
}

/// The M3 transfer acceptance test: uploads, verifies and downloads a
/// mission, a fence and rally points, and clears each of them.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_missions
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_missions() {
    let class = expected_class();
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle with a position", |s| {
        position(s).is_some()
    })
    .await;
    let (lat, lon) = position(&snapshot).unwrap();
    let at = |n: f64, e: f64| offset(lat, lon, n, e);
    let rel = MissionFrame::Relative;
    let plain = MissionFrame::Mission;
    let zero = [Some(0.0); 4];

    let mut mission = vec![item(16, MissionFrame::Amsl, zero, lat, lon, 0.0)]; // home
    if class != VehicleClass::Rover {
        mission.push(item(
            22,
            rel,
            [Some(10.0), Some(0.0), Some(0.0), None],
            0.0,
            0.0,
            30.0,
        )); // TAKEOFF
    }
    let (a, b, c) = (at(100.0, 0.0), at(100.0, 100.0), at(0.0, 100.0));
    mission.push(item(16, rel, zero, a.0, a.1, 30.0));
    mission.push(item(
        178,
        plain,
        [Some(1.0), Some(8.0), Some(-1.0), Some(0.0)],
        0.0,
        0.0,
        0.0,
    )); // DO_CHANGE_SPEED
    mission.push(item(
        16,
        rel,
        [Some(2.0), Some(0.0), Some(0.0), None],
        b.0,
        b.1,
        40.0,
    ));
    mission.push(item(
        19,
        rel,
        [Some(5.0), Some(0.0), Some(30.0), Some(0.0)],
        c.0,
        c.1,
        35.5,
    )); // LOITER_TIME
    mission.push(item(
        177,
        plain,
        [Some(2.0), Some(1.0), Some(0.0), Some(0.0)],
        0.0,
        0.0,
        0.0,
    )); // DO_JUMP
    // RTL with every param unset, as a .plan file may have it. ArduPilot
    // refuses NaN there (`AP_Mission::sanity_check_params`).
    mission.push(item(20, plain, [None; 4], 0.0, 0.0, 0.0));
    let home = mission[0].clone();
    round_trip(&gcs, MissionType::Mission, mission).await;

    // Only home: the mission is gone, and a second time no copy of home
    // appears behind the vehicle's own (`AP_Mission::add_cmd`).
    for _ in 0..2 {
        let result = gcs
            .mission(1, MissionOp::Upload(MissionType::Mission, vec![home.clone()]))
            .await
            .unwrap();
        match result {
            MissionResult::Done { items, .. } => assert!(items.len() <= 1, "{items:?}"),
            MissionResult::Failed { error } => panic!("home-only upload failed: {error:?}"),
        }
    }

    let vertex = |n: f64, e: f64| {
        let p = at(n, e);
        item(
            5001,
            MissionFrame::Amsl,
            [Some(4.0), Some(0.0), Some(0.0), Some(0.0)],
            p.0,
            p.1,
            0.0,
        )
    };
    let (exc, ret) = (at(50.0, 50.0), at(-20.0, 0.0));
    let fence = vec![
        item(5000, rel, zero, ret.0, ret.1, 20.0), // return point
        vertex(-300.0, -300.0),
        vertex(300.0, -300.0),
        vertex(300.0, 300.0),
        vertex(-300.0, 300.0),
        item(
            5004,
            MissionFrame::Amsl,
            [Some(25.0), Some(0.0), Some(0.0), Some(0.0)],
            exc.0,
            exc.1,
            0.0,
        ),
    ];
    round_trip(&gcs, MissionType::Fence, fence).await;

    let (r1, r2) = (at(-50.0, -50.0), at(60.0, -40.0));
    let rally = vec![
        item(5100, rel, zero, r1.0, r1.1, 25.0),
        item(5100, rel, zero, r2.0, r2.1, 30.0),
    ];
    round_trip(&gcs, MissionType::Rally, rally).await;

    round_trip(&gcs, MissionType::Fence, Vec::new()).await;
    round_trip(&gcs, MissionType::Rally, Vec::new()).await;
}

/// Copter GUIDED mode number (`modes.rs`): Copter arms in it without
/// disarming itself at zero throttle before the mission starts.
const COPTER_GUIDED: u32 = 4;
/// Where `tools/sitl/common.sh` puts SITL by default (ArduPilot's own default).
const SITL_HOME: (f64, f64) = (-35.363_261, 149.165_230);

/// The M3 survey flight. The mission is the plan editor's survey generator
/// output for the default SITL location (`surveyFixture.spec.ts` keeps the
/// fixture equal to it): home, TAKEOFF, the survey, RTL. The test uploads
/// it, checks that Start mission is refused while disarmed, arms, starts it
/// with MISSION_START and follows MISSION_CURRENT through every survey
/// waypoint until RTL lands and disarms. Copter at the default location:
///
/// ```sh
/// SITL_SPEEDUP=5 tools/sitl/start-copter.sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_survey
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL Copter at the default location"]
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn sitl_survey() {
    assert_eq!(
        expected_class(),
        VehicleClass::Copter,
        "the survey flight is a Copter test"
    );
    let plan = gcs_core::plan_files::parse(include_str!("fixtures/plans/survey-sitl.waypoints")).unwrap();
    let mission = plan.mission.unwrap();
    let count = u16::try_from(mission.len()).unwrap();
    let rtl_seq = count - 1;

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let snapshot = wait_for(
        &mut rx,
        Duration::from_secs(90),
        "a vehicle with a position",
        |s| {
            all_connected(s)
                && first_vehicle(s).is_some_and(|v| {
                    v.telemetry.home.is_some()
                        && v.telemetry.ekf.as_ref().is_some_and(|e| e.flags.pos_horiz_abs)
                })
                && position(s).is_some()
        },
    )
    .await;
    let (lat0, lon0) = position(&snapshot).unwrap();
    let off = distance_m(lat0, lon0, SITL_HOME.0, SITL_HOME.1);
    assert!(
        off < 50.0,
        "SITL is {off:.0} m from the default location; the survey would be elsewhere"
    );

    // Refused locally while disarmed, before anything is sent.
    assert_eq!(
        act(&gcs, VehicleAction::StartMission).await,
        ActionResult::Unavailable {
            reason: ActionUnavailable::NotArmed
        }
    );
    round_trip(&gcs, MissionType::Mission, mission).await;
    // MISSION_CURRENT.total excludes home (ArduPilot: num_commands - 1).
    wait_for(
        &mut rx,
        Duration::from_secs(10),
        "MISSION_CURRENT with the new count",
        |s| {
            first_vehicle(s)
                .and_then(|v| v.telemetry.mission.as_ref())
                .is_some_and(|m| m.total.is_none_or(|t| t == count - 1))
        },
    )
    .await;

    assert_eq!(
        act(
            &gcs,
            VehicleAction::SetMode {
                custom_mode: COPTER_GUIDED
            }
        )
        .await,
        ActionResult::Accepted
    );
    arm(&gcs).await;
    // The core checks the HEARTBEAT's armed flag, like the UI's button.
    wait_for(&mut rx, Duration::from_secs(5), "armed", |s| {
        first_vehicle(s).is_some_and(|v| v.armed)
    })
    .await;
    assert_eq!(
        act(&gcs, VehicleAction::StartMission).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(5), "AUTO mode", |s| {
        first_vehicle(s).is_some_and(|v| v.mode_name.as_deref() == Some("AUTO"))
    })
    .await;

    // Follow the current item until the copter has landed and disarmed.
    let started = Instant::now();
    let mut seen = std::collections::BTreeSet::new();
    let mut last_seq = None;
    loop {
        let (armed, seq) = {
            let s = rx.borrow_and_update();
            let v = first_vehicle(&s).unwrap();
            (v.armed, v.telemetry.mission.as_ref().map(|m| m.seq))
        };
        if let Some(seq) = seq {
            seen.insert(seq);
            if last_seq != Some(seq) {
                println!("{:>6.1} s  current item {seq}", started.elapsed().as_secs_f32());
            }
            last_seq = Some(seq);
        }
        if !armed && seen.contains(&rtl_seq) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(900),
            "the survey did not finish; seen {seen:?}"
        );
        timeout(Duration::from_secs(5), rx.changed()).await.ok();
    }
    let missing: Vec<u16> = (2..=rtl_seq).filter(|s| !seen.contains(s)).collect();
    assert!(missing.is_empty(), "items never current: {missing:?}");
    let (lat, lon) = position(&rx.borrow()).unwrap();
    let off = distance_m(lat, lon, lat0, lon0);
    println!(
        "survey flown in {:?}; landed {off:.1} m from the start",
        started.elapsed()
    );
    assert!(off < 5.0);
}

/// Downloads all parameters over FTP, then with `PARAM_REQUEST_LIST`, and
/// checks the plan's limits (M4: < 5 s over FTP, < 30 s over the list).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_params() {
    use gcs_core::params::ParamOp;
    use gcs_types::{ParamResult, ParamSource};

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    // Wait for AUTOPILOT_VERSION, so the FTP capability is known.
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;

    let mut lists = Vec::new();
    for (op, source, limit) in [
        (ParamOp::Download, ParamSource::Ftp, Duration::from_secs(5)),
        (
            ParamOp::DownloadWithoutFtp,
            ParamSource::List,
            Duration::from_secs(30),
        ),
    ] {
        let started = Instant::now();
        let result = timeout(limit * 2, gcs.params(1, op))
            .await
            .expect("answer")
            .unwrap();
        let elapsed = started.elapsed();
        let ParamResult::Done { list } = result else {
            panic!("{op:?} failed: {result:?}");
        };
        eprintln!(
            "{op:?}: {} parameters in {elapsed:?} (core: {} ms), defaults: {}",
            list.params.len(),
            list.duration_ms,
            list.has_defaults
        );
        assert_eq!(list.source, source);
        assert!(elapsed < limit, "{op:?} took {elapsed:?}");
        assert!(list.params.len() > 300, "too few parameters");
        // SYSID_THISMAV was renamed MAV_SYSID in ArduPilot 4.7.
        let sysid = list
            .params
            .iter()
            .find(|p| p.name == "SYSID_THISMAV" || p.name == "MAV_SYSID");
        assert_eq!(sysid.map(|p| p.value), Some(1.0));
        lists.push(list);
    }
    // Both ways give the same names, indices and values.
    let (ftp, list) = (&lists[0], &lists[1]);
    assert_eq!(ftp.params.len(), list.params.len());
    for (a, b) in ftp.params.iter().zip(&list.params) {
        assert_eq!((&a.name, a.index, a.param_type), (&b.name, b.index, b.param_type));
        assert!(
            (a.value - b.value).abs() <= 1e-6 * a.value.abs().max(1.0),
            "{}: FTP {} vs list {}",
            a.name,
            a.value,
            b.value
        );
    }
    assert!(ftp.has_defaults, "ArduPilot 4.x sends defaults over FTP");

    // `GCS_SITL_DUMP=<file>` saves the FTP list and the vehicle snapshot as
    // JSON, for previewing the Parameters page with real data.
    if let Ok(path) = std::env::var("GCS_SITL_DUMP") {
        let snapshot = rx.borrow().clone();
        let messages = gcs.message_backlog();
        let dump = serde_json::json!({ "snapshot": snapshot, "params": ftp, "messages": messages });
        std::fs::write(&path, dump.to_string()).expect("dump written");
        eprintln!("wrote {path}");
    }
}

/// M4.3: the pre-arm bit of `SYS_STATUS`, the sensor list and
/// `RUN_PREARM_CHECKS`. Right after boot the checks fail (EKF, GPS), and the
/// command must bring the `PreArm:` reasons at once instead of within 30 s.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running, disarmed SITL"]
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn sitl_prearm() {
    use gcs_types::PrearmState;

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let s = wait_for(
        &mut rx,
        DISCOVERY_TIMEOUT,
        "SYS_STATUS with the pre-arm bit",
        |s| {
            first_vehicle(s)
                .and_then(|v| v.telemetry.health.as_ref())
                .is_some_and(|h| h.prearm.is_some())
        },
    )
    .await;
    let health = first_vehicle(&s).unwrap().telemetry.health.clone().unwrap();
    println!("prearm: {:?}, unhealthy: {:?}", health.prearm, health.unhealthy);
    for sensor in &health.sensors {
        println!(
            "  {:<24} enabled {:<5} healthy {}",
            sensor.name, sensor.enabled, sensor.healthy
        );
    }
    assert!(!health.sensors.is_empty(), "SITL reports its sensors");
    assert!(
        health.sensors.iter().all(|s| s.name != "PREARM_CHECK"),
        "the pre-arm bit is not a sensor"
    );
    assert!(
        health
            .sensors
            .iter()
            .any(|s| s.name == "3D_GYRO" && s.enabled && s.healthy),
        "SITL's gyro is healthy"
    );

    let prearm_texts = |since_ms: f64| -> Vec<String> {
        gcs.message_backlog()
            .into_iter()
            .filter(|m| m.text.starts_with("PreArm: ") && m.last_unix_ms >= since_ms)
            .map(|m| m.text)
            .collect()
    };
    let before_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as f64;
    let asked = Instant::now();
    assert_eq!(
        act(&gcs, VehicleAction::RunPrearmChecks).await,
        ActionResult::Accepted
    );

    let failing = first_vehicle(&rx.borrow())
        .and_then(|v| v.telemetry.health.as_ref())
        .and_then(|h| h.prearm)
        == Some(PrearmState::Failing);
    if failing {
        // ArduPilot sends the reasons while handling the command.
        let deadline = asked + Duration::from_secs(3);
        let mut texts = prearm_texts(before_ms);
        while texts.is_empty() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
            texts = prearm_texts(before_ms);
        }
        println!("reasons after {:?}: {texts:?}", asked.elapsed());
        assert!(
            !texts.is_empty(),
            "no PreArm reasons within 3 s of RUN_PREARM_CHECKS"
        );
    } else {
        println!("checks pass; the vehicle sends no reasons");
    }
}

/// M4.2: one write per change, verified by the vehicle's echo (ADR 0007).
/// Steps `BATT_CAPACITY` (int32) and `BATT_LOW_VOLT` (float), checks each
/// echo, refuses bad values before sending, then puts every value back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_param_write() {
    use gcs_core::params::ParamOp;
    use gcs_types::{InvalidValue, ParamError, ParamResult, ParamSetResult, ParamType};

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("download failed");
    };
    let value_of = |name: &str| {
        list.params
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .clone()
    };
    let set = |name: &str, value: f64| gcs.param_set(1, name.to_string(), value, false);

    // A step the type can hold, so the write always changes the value.
    for (name, step) in [("BATT_CAPACITY", 100.0), ("BATT_LOW_VOLT", 0.1)] {
        let old = value_of(name);
        let new_value = old.value + step;
        let started = Instant::now();
        let result = timeout(Duration::from_secs(5), set(name, new_value))
            .await
            .expect("answer")
            .unwrap();
        eprintln!("{name}: {} -> {new_value} in {:?}", old.value, started.elapsed());
        let ParamSetResult::Done { param } = result else {
            panic!("{name} write failed: {result:?}");
        };
        // The core reports a float as the shortest decimal of its 32-bit value.
        let stored = if old.param_type == ParamType::Float {
            (new_value as f32).to_string().parse::<f64>().unwrap()
        } else {
            new_value
        };
        assert_eq!(param.value, stored, "{name} echo");

        // The core's list follows the echo.
        let ParamResult::Done { list: after } = gcs.params(1, ParamOp::Get).await.unwrap() else {
            panic!("get failed");
        };
        let now = after.params.iter().find(|p| p.name == name).unwrap();
        assert_eq!(now.value, stored, "{name} in the list");

        // Writing the same value again needs no round trip.
        let again = timeout(Duration::from_millis(200), set(name, new_value))
            .await
            .expect("an equal value answers at once")
            .unwrap();
        assert!(matches!(again, ParamSetResult::Done { .. }), "{again:?}");

        // Put it back.
        let back = timeout(Duration::from_secs(5), set(name, old.value))
            .await
            .expect("answer")
            .unwrap();
        let ParamSetResult::Done { param } = back else {
            panic!("{name} revert failed: {back:?}");
        };
        assert_eq!(param.value, old.value, "{name} reverted");
    }

    // Refused before anything is sent.
    let unknown = set("GCS_NO_SUCH", 1.0).await.unwrap();
    assert_eq!(
        unknown,
        ParamSetResult::Failed {
            error: ParamError::UnknownParam
        }
    );
    let fraction = set("BATT_CAPACITY", 1.5).await.unwrap();
    assert_eq!(
        fraction,
        ParamSetResult::Failed {
            error: ParamError::InvalidValue {
                reason: InvalidValue::NotInteger
            }
        }
    );
    let nan = set("BATT_LOW_VOLT", f64::NAN).await.unwrap();
    assert_eq!(
        nan,
        ParamSetResult::Failed {
            error: ParamError::InvalidValue {
                reason: InvalidValue::NotFinite
            }
        }
    );
}

/// M4.R1: the sensor messages arrive only while asked for. Turned on, IMU 1
/// reads about 1 g down at rest and SITL's compass reports a field; turned
/// off, they go back to the vehicle's own rate.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_sensor_streams
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_sensor_streams() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    let system_id = snapshot.vehicles[0].system_id;
    // Let the profile go out first, then look at what arrives on its own.
    tokio::time::sleep(Duration::from_secs(5)).await;
    let before = rx.borrow().vehicles[0].telemetry.imus.clone();
    println!("IMUs before asking: {before:?}");

    gcs.set_page_streams(system_id, StreamGroup::Sensors, true)
        .unwrap();
    let snapshot = wait_for(&mut rx, Duration::from_secs(15), "IMU and compass", |s| {
        let t = &s.vehicles[0].telemetry;
        t.imus.iter().any(|i| i.index == 0 && i.age_ms < 1000) && !t.compasses.is_empty()
    })
    .await;
    let t = &snapshot.vehicles[0].telemetry;
    println!(
        "IMUs: {:?}\ncompasses: {:?}\ngps2: {:?}",
        t.imus, t.compasses, t.gps2
    );
    let accel = t.imus[0].accel_mps2.expect("IMU 1 has an accelerometer");
    assert!(
        (accel[2] + 9.81).abs() < 1.0,
        "at rest Z reads about -1 g, got {accel:?}"
    );
    let field = t.compasses[0].field_ut;
    let strength = field.iter().map(|c| c * c).sum::<f32>().sqrt();
    assert!(
        (15.0..80.0).contains(&strength),
        "an Earth-like field in µT, got {field:?}"
    );

    gcs.set_page_streams(system_id, StreamGroup::Sensors, false)
        .unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    let imu = rx.borrow().vehicles[0].telemetry.imus.first().copied();
    println!("IMU 1 four seconds after turning off: {imu:?}");
    if before.is_empty() {
        assert!(
            imu.is_some_and(|i| i.age_ms > 3000),
            "the vehicle stopped sending RAW_IMU"
        );
    }
}

/// Outputs 1–4 of the first vehicle, in µs.
fn motor_outputs(s: &GcsSnapshot) -> Vec<Option<u16>> {
    first_vehicle(s)
        .and_then(|v| v.telemetry.servo.as_ref())
        .map(|o| o.outputs_us.iter().take(4).copied().collect())
        .unwrap_or_default()
}

/// Motors of outputs 1–4 above idle (20 % of 1000–2000 µs is 1200 µs).
fn spinning(s: &GcsSnapshot) -> usize {
    motor_outputs(s)
        .iter()
        .flatten()
        .filter(|&&us| us >= 1150)
        .count()
}

/// Renews the hold every 300 ms for `period`, as the Motors page does.
async fn renew_for(gcs: &GcsHandle, action: VehicleAction, period: Duration) {
    let end = Instant::now() + period;
    while Instant::now() < end {
        assert_eq!(act(gcs, action).await, ActionResult::Accepted);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// M4.R4b (ADR 0010): a held motor test spins motor A alone (output 3 on
/// SITL's quad +) far past the 1.5 s timeout of one command, changes motor
/// and throttle without stopping, and stops within 1.5 s when the page
/// stops renewing it; ALL spins every motor together; Disarm and the E-stop
/// stop it at once; and a test is refused while armed, without reaching the
/// vehicle (which would accept it).
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_motor_hold
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
#[allow(clippy::print_stdout)]
async fn sitl_motor_hold() {
    let hold = |motor, count, throttle_pct| VehicleAction::MotorTestHold {
        motor,
        count,
        throttle_pct,
    };
    let renew = |motor, count, throttle_pct| VehicleAction::MotorTestUpdate {
        motor,
        count,
        throttle_pct,
    };
    let stopped = |s: &GcsSnapshot| spinning(s) == 0 && first_vehicle(s).is_some_and(|v| !v.armed);

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    let system_id = snapshot.vehicles[0].system_id;
    gcs.set_page_streams(system_id, StreamGroup::Outputs, true)
        .unwrap();
    wait_for(&mut rx, Duration::from_secs(15), "servo outputs", |s| {
        motor_outputs(s).len() == 4
    })
    .await;

    // Motor A, held for 4 s, then B harder, without a stop between them.
    assert_eq!(act(&gcs, hold(1, 1, 20.0)).await, ActionResult::Accepted);
    renew_for(&gcs, renew(1, 1, 20.0), Duration::from_secs(4)).await;
    let a = motor_outputs(&rx.borrow().clone());
    // The app must not be replaced now (ADR 0035).
    assert_eq!(rx.borrow().update_blocker, Some(UpdateBlocker::MotorTest));
    println!("motor A held: {a:?}");
    renew_for(&gcs, renew(2, 1, 30.0), Duration::from_secs(1)).await;
    let b = motor_outputs(&rx.borrow().clone());
    println!("motor B held: {b:?}");
    assert_eq!(a.iter().flatten().filter(|&&us| us >= 1150).count(), 1);
    assert_eq!(b.iter().flatten().filter(|&&us| us >= 1250).count(), 1);
    // A test leaves the other motors as they are: A must have been put to 0 %.
    assert_eq!(b.iter().flatten().filter(|&&us| us > 1000).count(), 1);

    // The page is gone: nobody renews.
    let gone = Instant::now();
    wait_for(&mut rx, Duration::from_secs(4), "lapsed hold stops", |s| {
        spinning(s) == 0
    })
    .await;
    println!("stopped {:?} after the last renewal", gone.elapsed());
    assert!(gone.elapsed() < Duration::from_secs(2));
    wait_for(&mut rx, Duration::from_secs(3), "disarmed", stopped).await;
    assert_eq!(
        act(&gcs, renew(1, 1, 20.0)).await,
        ActionResult::Unavailable {
            reason: ActionUnavailable::MotorTestEnded
        }
    );

    // ALL: every motor spins together, follows the throttle, and M2 alone
    // stops the other three.
    let all_at = |us: u16| {
        move |s: &GcsSnapshot| {
            let outputs = motor_outputs(s);
            outputs.len() == 4 && outputs.iter().all(|&o| o == Some(us))
        }
    };
    let alone = |s: &GcsSnapshot| motor_outputs(s).iter().flatten().filter(|&&us| us > 1000).count() == 1;
    let mut rx2 = gcs.subscribe();
    let mut renew_until = async |action: VehicleAction, what: &str, ok: &dyn Fn(&GcsSnapshot) -> bool| {
        let from = Instant::now();
        while !ok(&rx2.borrow_and_update().clone()) {
            assert!(from.elapsed() < Duration::from_secs(3), "{what}");
            assert_eq!(act(&gcs, action).await, ActionResult::Accepted);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        println!("{what} after {:?}", from.elapsed());
    };
    assert_eq!(act(&gcs, hold(1, 4, 20.0)).await, ActionResult::Accepted);
    renew_until(renew(1, 4, 20.0), "all four at 1200", &all_at(1200)).await;
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        assert_eq!(act(&gcs, renew(1, 4, 20.0)).await, ActionResult::Accepted);
        assert!(all_at(1200)(&rx.borrow().clone()), "all stay up");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    renew_until(renew(1, 4, 30.0), "all four at 1300", &all_at(1300)).await;
    renew_until(renew(2, 1, 20.0), "one left", &alone).await;
    renew_until(renew(1, 4, 20.0), "all four up again", &all_at(1200)).await;
    let pressed = Instant::now();
    assert_eq!(
        act(&gcs, VehicleAction::MotorTestStop).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(3), "all stopped", |s| {
        spinning(s) == 0
    })
    .await;
    println!("all four stopped after {:?}", pressed.elapsed());
    assert!(pressed.elapsed() < Duration::from_secs(1));
    wait_for(&mut rx, Duration::from_secs(3), "disarmed", stopped).await;

    // The app's window is no longer in front (ADR 0033): stopped at once, and
    // a page that goes on renewing doesn't start it again.
    assert_eq!(act(&gcs, hold(1, 1, 20.0)).await, ActionResult::Accepted);
    renew_for(&gcs, renew(1, 1, 20.0), Duration::from_millis(1500)).await;
    assert_eq!(spinning(&rx.borrow().clone()), 1);
    let left = Instant::now();
    gcs.stop_motor_tests().unwrap();
    wait_for(&mut rx, Duration::from_secs(3), "stopped, not in front", |s| {
        spinning(s) == 0
    })
    .await;
    println!("not in front: stopped after {:?}", left.elapsed());
    assert!(left.elapsed() < Duration::from_secs(1));
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        assert_ne!(act(&gcs, renew(1, 1, 20.0)).await, ActionResult::Accepted);
        assert_eq!(spinning(&rx.borrow().clone()), 0);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_for(&mut rx, Duration::from_secs(3), "disarmed", stopped).await;

    // ArduPilot does nothing on a disarm during a motor test (it takes
    // itself for disarmed): another GCS cannot end it that way.
    let other = start();
    let mut other_rx = other.subscribe();
    other.open_link(second_tcp()).unwrap();
    wait_for(&mut other_rx, DISCOVERY_TIMEOUT, "second GCS", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    assert_eq!(act(&gcs, hold(1, 1, 20.0)).await, ActionResult::Accepted);
    renew_for(&gcs, renew(1, 1, 20.0), Duration::from_millis(1500)).await;
    assert_eq!(
        act(&other, VehicleAction::EmergencyStop).await,
        ActionResult::Accepted
    );
    renew_for(&gcs, renew(1, 1, 20.0), Duration::from_millis(1500)).await;
    println!(
        "after another GCS's E-stop: {:?}",
        motor_outputs(&rx.borrow().clone())
    );
    assert_eq!(
        act(&gcs, VehicleAction::MotorTestStop).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(3), "stopped", stopped).await;

    // Our own Disarm and E-stop stop the motor themselves, at once, and no
    // keep-alive starts it again.
    for action in [VehicleAction::Disarm, VehicleAction::EmergencyStop] {
        assert_eq!(act(&gcs, hold(1, 1, 20.0)).await, ActionResult::Accepted);
        renew_for(&gcs, renew(1, 1, 20.0), Duration::from_millis(1500)).await;
        let pressed = Instant::now();
        assert_eq!(act(&gcs, action).await, ActionResult::Accepted);
        wait_for(&mut rx, Duration::from_secs(3), "motor stopped", |s| {
            spinning(s) == 0
        })
        .await;
        println!("{action:?} stopped it after {:?}", pressed.elapsed());
        assert!(pressed.elapsed() < Duration::from_secs(1));
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            assert!(!matches!(
                act(&gcs, renew(1, 1, 20.0)).await,
                ActionResult::Accepted
            ));
            assert_eq!(spinning(&rx.borrow().clone()), 0);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        wait_for(&mut rx, Duration::from_secs(3), "disarmed", stopped).await;
    }

    // Right after arming, before a heartbeat shows it: refused.
    arm(&gcs).await;
    assert_eq!(
        act(&gcs, hold(1, 1, 20.0)).await,
        ActionResult::Unavailable {
            reason: ActionUnavailable::Armed
        }
    );
    assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
    gcs.set_page_streams(system_id, StreamGroup::Outputs, false)
        .unwrap();
}

/// M4.R4c (ADR 0011): what the guided motor mapping relies on. Exchanging two
/// `SERVOn_FUNCTION` works without a reboot, within the 1.5 s the page waits;
/// half-way through the vehicle refuses to arm; and written back, the motors
/// are where they were.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_motor_mapping
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
#[allow(clippy::print_stdout)]
async fn sitl_motor_mapping() {
    use gcs_core::params::ParamOp;
    use gcs_types::{ParamResult, ParamSetResult};
    /// `APPLY_WAIT_MS` of the page.
    const APPLY_WAIT: Duration = Duration::from_millis(1500);

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("download failed");
    };
    let function = |output: usize| {
        let name = format!("SERVO{output}_FUNCTION");
        list.params
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .value
    };
    let set = async |output: usize, value: f64| {
        let result = gcs
            .param_set(1, format!("SERVO{output}_FUNCTION"), value, false)
            .await
            .unwrap();
        assert!(matches!(result, ParamSetResult::Done { .. }), "{result:?}");
    };
    gcs.set_page_streams(1, StreamGroup::Outputs, true).unwrap();
    wait_for(&mut rx, Duration::from_secs(15), "servo outputs", |s| {
        motor_outputs(s).len() == 4
    })
    .await;

    // Spins one motor by test order as the page does; the output that moved.
    let probe_rx = gcs.subscribe();
    let probe = async |motor: u8| {
        let (count, throttle_pct) = (1, 20.0);
        let mut rx = probe_rx.clone();
        let hold = VehicleAction::MotorTestHold {
            motor,
            count,
            throttle_pct,
        };
        assert_eq!(act(&gcs, hold).await, ActionResult::Accepted);
        let renew = VehicleAction::MotorTestUpdate {
            motor,
            count,
            throttle_pct,
        };
        renew_for(&gcs, renew, Duration::from_secs(1)).await;
        let outputs = motor_outputs(&rx.borrow().clone());
        assert_eq!(spinning(&rx.borrow().clone()), 1, "{outputs:?}");
        assert_eq!(
            act(&gcs, VehicleAction::MotorTestStop).await,
            ActionResult::Accepted
        );
        wait_for(&mut rx, Duration::from_secs(3), "stopped", |s| {
            spinning(s) == 0 && first_vehicle(s).is_some_and(|v| !v.armed)
        })
        .await;
        outputs
            .iter()
            .position(|&o| o.is_some_and(|us| us >= 1150))
            .unwrap()
            + 1
    };

    let (a, b) = (probe(1).await, probe(2).await);
    let (fa, fb) = (function(a), function(b));
    println!("motor A on output {a} (function {fa}), motor B on output {b} (function {fb})");
    assert_ne!(a, b);
    // It can arm, so a refusal below is about the motors.
    arm(&gcs).await;
    assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
    wait_for(&mut rx, Duration::from_secs(3), "disarmed", |s| {
        first_vehicle(s).is_some_and(|v| !v.armed)
    })
    .await;

    set(a, fb).await;
    tokio::time::sleep(APPLY_WAIT).await;
    let half = act(&gcs, VehicleAction::Arm).await;
    // The vehicle sends its reason after the refusal.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (texts, _) = gcs.subscribe_messages();
    let last: Vec<&str> = texts.iter().rev().take(4).map(|m| m.text.as_str()).collect();
    println!("the vehicle says {last:?}");
    let reason = texts.iter().find(|m| m.text.contains("SERVOx_FUNCTION"));
    println!("half written: {half:?}, {:?}", reason.map(|m| &m.text));

    set(b, fa).await;
    tokio::time::sleep(APPLY_WAIT).await;
    let swapped = (probe(1).await, probe(2).await);

    set(a, fa).await;
    set(b, fb).await;
    tokio::time::sleep(APPLY_WAIT).await;
    let restored = (probe(1).await, probe(2).await);
    println!("swapped {swapped:?}, restored {restored:?}");

    assert!(matches!(half, ActionResult::Rejected { .. }), "{half:?}");
    assert!(reason.is_some());
    assert_eq!(swapped, (b, a), "no reboot needed");
    assert_eq!(restored, (a, b));
}

/// M4.R4d: the MAVLink inspector sees SITL's heartbeat at about 1 Hz with
/// its fields and names, and this GCS's own heartbeat as sent; closed, the
/// feed ends.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_inspector
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
#[allow(clippy::print_stdout)]
async fn sitl_inspector() {
    use gcs_types::{FieldValue, MessageDirection, MessageKey};
    let gcs = start();
    let mut rx = gcs.subscribe();
    let link_id = gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    let (session, feed) = gcs.open_inspector().unwrap();
    gcs.inspect_message(Some(MessageKey {
        direction: MessageDirection::Received,
        link_id,
        system_id: 1,
        component_id: 1,
        message_id: 0,
    }))
    .unwrap();
    tokio::time::sleep(Duration::from_secs(7)).await;
    let (id, s) = feed.borrow().clone().expect("open");
    assert_eq!(id, session);
    for source in &s.sources {
        println!(
            "{:?} link {} {}:{} {:?} {:?}: {} kinds",
            source.direction,
            source.link_id,
            source.system_id,
            source.component_id,
            source.component,
            source.mav_type,
            source.messages.len()
        );
    }
    let rate = |direction, system_id: Option<u8>| {
        let source = s
            .sources
            .iter()
            .find(|x| x.direction == direction && system_id.is_none_or(|id| x.system_id == id))
            .expect("source");
        let heartbeat = source.messages.iter().find(|m| m.message_id == 0).unwrap();
        (source.mav_type.clone(), heartbeat.rate_hz.unwrap())
    };
    let (mav_type, vehicle_hz) = rate(MessageDirection::Received, Some(1));
    let (gcs_type, gcs_hz) = rate(MessageDirection::Sent, None);
    println!("heartbeats: vehicle {vehicle_hz:.2} Hz, GCS {gcs_hz:.2} Hz");
    assert_eq!(mav_type.as_deref(), Some("MAV_TYPE_QUADROTOR"));
    assert_eq!(gcs_type.as_deref(), Some("MAV_TYPE_GCS"));
    assert!((0.9..=1.1).contains(&vehicle_hz) && (0.8..=1.1).contains(&gcs_hz));
    let fields = s.detail.expect("picked").fields.expect("decoded");
    println!("{fields:?}");
    assert!(fields.iter().any(|f| f.name == "base_mode"
        && matches!(&f.value, FieldValue::Flags { hex, names } if hex.starts_with("0x") && !names.is_empty())));

    gcs.close_inspector(session).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(feed.borrow().is_none());
}

/// Turns the simulated vehicle by hand over SITL's second port. Needs the
/// `calibration` frame, which takes its attitude from servos 5 to 8
/// (`SIM_Calibration.cpp`).
struct Hand {
    stream: std::net::TcpStream,
    sequence: u8,
}

impl Hand {
    fn new() -> Self {
        let stream = std::net::TcpStream::connect(("127.0.0.1", tcp_port() + 2)).expect("SITL's second port");
        // Unread bytes would block the simulator's port.
        let mut incoming = stream.try_clone().expect("clone socket");
        std::thread::spawn(move || std::io::copy(&mut incoming, &mut std::io::sink()));
        Self { stream, sequence: 0 }
    }

    fn send(&mut self, message: &MavMessage) {
        let header = FrameHeader {
            system_id: 254,
            component_id: 190,
            sequence: self.sequence,
        };
        self.sequence = self.sequence.wrapping_add(1);
        let frame = encode(header, message, MavlinkVersion::V2);
        self.stream.write_all(frame.bytes()).expect("send to SITL");
    }

    fn servo(&mut self, channel: u8, pwm: f32) {
        self.send(&MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            command: MavCmd::MAV_CMD_DO_SET_SERVO,
            param1: f32::from(channel),
            param2: pwm,
            target_system: 1,
            target_component: 1,
            ..Default::default()
        }));
    }

    fn set_param(&mut self, name: &str, value: f32) {
        self.send(&MavMessage::PARAM_SET(PARAM_SET_DATA {
            param_value: value,
            target_system: 1,
            target_component: 1,
            param_id: CharArray::from(name),
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
        }));
    }

    async fn turn_to(&mut self, roll_deg: f32, pitch_deg: f32) {
        self.servo(6, 1500.0 + roll_deg / 180.0 * 500.0);
        self.servo(7, 1500.0 + pitch_deg / 180.0 * 500.0);
        self.servo(8, 1500.0);
        self.servo(5, 1150.0);
        tokio::time::sleep(Duration::from_secs(3)).await;
    }

    /// Turns on and on through many attitudes.
    fn tumble(&mut self) {
        self.servo(5, 1250.0);
    }
}

async fn param(gcs: &GcsHandle, name: &str) -> f64 {
    match gcs.params(1, ParamOp::Download).await.expect("driver alive") {
        ParamResult::Done { list } => {
            list.params
                .iter()
                .find(|p| p.name == name)
                .expect("known parameter")
                .value
        }
        other => panic!("{other:?}"),
    }
}

/// Level, accelerometer and compass calibration, with the vehicle turned by
/// the test. Start SITL with a fresh EEPROM and the calibration frame:
///
/// ```sh
/// arducopter -I5 --model calibration --speedup 4 -w --defaults <…>/default_params/copter.parm
/// GCS_SITL_TCP_PORT=5810 cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_calibration
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL with the calibration frame"]
#[allow(clippy::print_stdout)]
async fn sitl_calibration() {
    let accel = |s: &GcsSnapshot| first_vehicle(s).and_then(|v| v.calibration.accel);
    let compass = |s: &GcsSnapshot| first_vehicle(s).and_then(|v| v.calibration.compass.clone());
    let compass_at = |stage| move |s: &GcsSnapshot| compass(s).is_some_and(|c| c.stage == stage);
    let page = |gcs: &GcsHandle, on| gcs.set_page_streams(1, StreamGroup::Calibration, on).unwrap();

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    let mut hand = Hand::new();
    for (name, value) in [
        ("SIM_ACC1_BIAS_X", 0.7),
        ("SIM_ACC2_BIAS_X", -0.4),
        ("SIM_MAG1_OFS_X", 120.0),
        ("SIM_MAG1_OFS_Y", -80.0),
        ("COMPASS_OFS_X", 0.0),
        ("COMPASS_OFS_Y", 0.0),
    ] {
        hand.set_param(name, value);
    }

    // Level: stored at once, and the vehicle reports the new trim itself.
    hand.turn_to(4.0, 0.0).await;
    let before = param(&gcs, "AHRS_TRIM_X").await;
    let revision = rx.borrow().vehicles[0].param_revision;
    assert_eq!(
        act(&gcs, VehicleAction::CalibrateLevel).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(5), "new trim reported", |s| {
        s.vehicles[0].param_revision != revision
    })
    .await;
    let after = param(&gcs, "AHRS_TRIM_X").await;
    println!("AHRS_TRIM_X {before} -> {after}");
    assert!((after - before).abs() > 0.05, "4° is 0.07 rad");

    // Accelerometer: the vehicle asks, the test turns it.
    hand.turn_to(0.0, 0.0).await;
    assert_eq!(
        act(&gcs, VehicleAction::StartAccelCalibration).await,
        ActionResult::Accepted
    );
    for (pose, roll, pitch) in [
        (AccelPose::Level, 0.0, 0.0),
        (AccelPose::LeftSide, -90.0, 0.0),
        (AccelPose::RightSide, 90.0, 0.0),
        (AccelPose::NoseDown, 0.0, -90.0),
        (AccelPose::NoseUp, 0.0, 90.0),
        (AccelPose::Back, 180.0, 0.0),
    ] {
        wait_for(&mut rx, Duration::from_secs(10), "next pose", |s| {
            accel(s).is_some_and(|a| a.stage == AccelStage::Waiting && a.pose == Some(pose))
        })
        .await;
        assert_eq!(
            act(&gcs, VehicleAction::StartAccelCalibration).await,
            ActionResult::Unavailable {
                reason: ActionUnavailable::Calibrating
            }
        );
        hand.turn_to(roll, pitch).await;
        assert_eq!(
            act(&gcs, VehicleAction::ConfirmAccelPose { pose }).await,
            ActionResult::Accepted
        );
    }
    let end = wait_for(&mut rx, Duration::from_secs(10), "accel result", |s| {
        accel(s).is_some_and(|a| matches!(a.stage, AccelStage::Succeeded | AccelStage::Failed))
    })
    .await;
    println!("accel: {:?}", accel(&end));
    assert_eq!(accel(&end).unwrap().stage, AccelStage::Succeeded);
    let offset = param(&gcs, "INS_ACCOFFS_X").await;
    println!("INS_ACCOFFS_X {offset}");
    assert!((offset - 0.7).abs() < 0.05);

    // Compass, cancelled on the way.
    page(&gcs, true);
    let start = VehicleAction::StartCompassCalibration;
    assert_eq!(act(&gcs, start).await, ActionResult::Accepted);
    hand.tumble();
    let some = wait_for(&mut rx, Duration::from_secs(60), "progress", |s| {
        compass(s).is_some_and(|c| c.compasses.iter().any(|c| c.completion_pct > 10))
    })
    .await;
    println!("compass: {:?}", compass(&some));
    let cancel = VehicleAction::CancelCompassCalibration;
    assert_eq!(act(&gcs, cancel).await, ActionResult::Accepted);
    wait_for(
        &mut rx,
        Duration::from_secs(2),
        "cancelled",
        compass_at(CompassStage::Cancelled),
    )
    .await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(
        compass_at(CompassStage::Cancelled)(&rx.borrow()),
        "the vehicle fell silent"
    );

    // Again, with the page left while it runs. Nothing is stored by itself.
    assert_eq!(act(&gcs, start).await, ActionResult::Accepted);
    // The snapshot follows the reply by up to a quarter of a second.
    wait_for(
        &mut rx,
        Duration::from_secs(2),
        "running again",
        compass_at(CompassStage::Running),
    )
    .await;
    page(&gcs, false);
    let review = wait_for(&mut rx, Duration::from_secs(150), "compass results", |s| {
        compass(s).is_some_and(|c| c.stage != CompassStage::Running)
    })
    .await;
    println!("compass: {:#?}", compass(&review));
    assert_eq!(compass(&review).unwrap().stage, CompassStage::Review);
    let first = compass(&review).unwrap().compasses[0];
    assert_eq!(param(&gcs, "COMPASS_OFS_X").await, 0.0, "not stored yet");
    assert_eq!(
        act(&gcs, VehicleAction::SaveCompassCalibration).await,
        ActionResult::Accepted
    );
    let stored = param(&gcs, "COMPASS_OFS_X").await as f32;
    let found = first.result.unwrap().offsets_mgauss[0];
    println!("COMPASS_OFS_X {stored}, reported {found}");
    assert!((stored - found).abs() < 0.1);
    assert!(compass_at(CompassStage::Saved)(&rx.borrow()));

    // A reboot ends the story.
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    wait_for(&mut rx, Duration::from_secs(40), "a fresh start", |s| {
        first_vehicle(s).is_some_and(|v| v.calibration == VehicleCalibration::default())
    })
    .await;
}

/// A rangefinder and a flow sensor turned on: their other parameters are
/// listed as soon as the type is set, their data comes after a reboot, and
/// only while the page asks for it. Start SITL with a fresh EEPROM:
///
/// ```sh
/// arducopter -I6 --model quad -w --defaults <…>/default_params/copter.parm
/// GCS_SITL_TCP_PORT=5820 cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_ranging
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL with a fresh EEPROM"]
#[allow(clippy::print_stdout)]
async fn sitl_ranging() {
    /// `RangeFinder::Type::SIM` and `AP_OpticalFlow::Type::SITL`.
    const RANGEFINDER_SIM: f32 = 100.0;
    const FLOW_SITL: f32 = 10.0;

    async fn names(gcs: &GcsHandle) -> Vec<String> {
        match gcs.params(1, ParamOp::Download).await.expect("driver alive") {
            ParamResult::Done { list } => list.params.into_iter().map(|p| p.name).collect(),
            other => panic!("{other:?}"),
        }
    }
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| {
        all_connected(s) && s.vehicles.len() == 1
    })
    .await;
    let has = |list: &[String], name: &str| list.iter().any(|n| n == name);
    // SITL boots once connected; a type written before `RangeFinder::init`
    // would still be found.
    tokio::time::sleep(Duration::from_secs(20)).await;

    let before = names(&gcs).await;
    for (kind, detail) in [("RNGFND1_TYPE", "RNGFND1_MAX"), ("FLOW_TYPE", "FLOW_FXSCALER")] {
        assert!(has(&before, kind), "{kind} is always listed");
        assert!(!has(&before, detail), "{detail} is hidden while off");
    }

    let mut hand = Hand::new();
    hand.set_param("SIM_FLOW_ENABLE", 1.0);
    hand.set_param("RNGFND1_TYPE", RANGEFINDER_SIM);
    hand.set_param("FLOW_TYPE", FLOW_SITL);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let after = names(&gcs).await;
    println!("{} parameters, then {}", before.len(), after.len());
    assert!(has(&after, "RNGFND1_MAX") && has(&after, "FLOW_FXSCALER"));

    gcs.set_page_streams(1, StreamGroup::Ranging, true).unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    let telemetry = rx.borrow().vehicles[0].telemetry.clone();
    println!("before the reboot: {:?}", telemetry.rangefinders);
    assert!(telemetry.rangefinders.is_empty(), "found only at boot");

    let reboots = rx.borrow().vehicles[0].reboots;
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    wait_for(&mut rx, Duration::from_secs(40), "the reboot", |s| {
        first_vehicle(s).is_some_and(|v| v.reboots == reboots + 1)
    })
    .await;
    let live = wait_for(&mut rx, Duration::from_secs(40), "distance and flow", |s| {
        first_vehicle(s)
            .is_some_and(|v| !v.telemetry.rangefinders.is_empty() && v.telemetry.optical_flow.is_some())
    })
    .await;
    let t = &live.vehicles[0].telemetry;
    println!("{:?}\n{:?}", t.rangefinders, t.optical_flow);
    assert_eq!(t.rangefinders[0].index, 0);
    assert_eq!(live.vehicles[0].reboots, reboots + 1, "counted once");

    gcs.set_page_streams(1, StreamGroup::Ranging, false).unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let t = rx.borrow().vehicles[0].telemetry.clone();
    println!("five seconds after the page closed: {:?}", t.rangefinders);
}

/// M4.R6: the firmware has every setting of the PID Tuning page under its
/// newest name, and takes the starting values for 10 in propellers and a 4S
/// `LiPo` (the page's `initialTune`), one verified write each. Puts every
/// value back.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_tuning
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL Copter"]
async fn sitl_tuning() {
    use gcs_types::ParamSetResult;

    const STARTING_VALUES: [(&str, f64); 21] = [
        ("MOT_THST_EXPO", 0.6),
        ("MOT_THST_HOVER", 0.2),
        ("MOT_BAT_VOLT_MAX", 16.8),
        ("MOT_BAT_VOLT_MIN", 13.2),
        ("ATC_THR_MIX_MAN", 0.1),
        ("INS_GYRO_FILTER", 42.0),
        ("INS_ACCEL_FILTER", 10.0),
        ("ATC_RAT_RLL_FLTT", 21.0),
        ("ATC_RAT_RLL_FLTE", 0.0),
        ("ATC_RAT_RLL_FLTD", 21.0),
        ("ATC_RAT_PIT_FLTT", 21.0),
        ("ATC_RAT_PIT_FLTE", 0.0),
        ("ATC_RAT_PIT_FLTD", 21.0),
        ("ATC_RAT_YAW_FLTT", 21.0),
        ("ATC_RAT_YAW_FLTE", 2.0),
        ("ATC_ACC_R_MAX", 1167.0),
        ("ATC_ACC_P_MAX", 1167.0),
        ("ATC_ACC_Y_MAX", 270.0),
        ("BATT_LOW_VOLT", 14.4),
        ("BATT_CRT_VOLT", 14.0),
        ("BATT_ARM_VOLT", 14.7),
    ];
    const RATE: [&str; 11] = [
        "P", "I", "D", "FF", "D_FF", "IMAX", "PDMX", "SMAX", "FLTT", "FLTE", "FLTD",
    ];
    const OTHERS: [&str; 34] = [
        "ATC_ANG_RLL_P",
        "ATC_ANG_PIT_P",
        "ATC_ANG_YAW_P",
        "ATC_INPUT_TC",
        "ATC_ANGLE_MAX",
        "ATC_RATE_R_MAX",
        "ATC_RATE_P_MAX",
        "ATC_RATE_Y_MAX",
        "PSC_D_POS_P",
        "PSC_D_VEL_P",
        "PSC_D_ACC_P",
        "PSC_D_ACC_I",
        "PSC_D_ACC_D",
        "PSC_D_ACC_FLTE",
        "PSC_D_VEL_I",
        "PSC_D_JERK",
        "PSC_NE_POS_P",
        "PSC_NE_VEL_P",
        "PSC_NE_VEL_I",
        "PSC_NE_VEL_D",
        "PSC_NE_JERK",
        "LOIT_SPEED_MS",
        "LOIT_ACC_MAX_M",
        "LOIT_BRK_ACC_M",
        "LOIT_BRK_JRK_M",
        "LOIT_BRK_DELAY",
        "LOIT_ANG_MAX",
        "WP_SPD",
        "WP_SPD_UP",
        "WP_SPD_DN",
        "WP_ACC",
        "WP_RADIUS_M",
        "WP_ACC_Z",
        "WP_JERK",
    ];

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("download failed");
    };
    let value_of = |name: &str| list.params.iter().find(|p| p.name == name).map(|p| p.value);

    let rate = ["RLL", "PIT", "YAW"]
        .iter()
        .flat_map(|axis| RATE.iter().map(move |s| format!("ATC_RAT_{axis}_{s}")));
    let missing: Vec<String> = rate
        .chain(OTHERS.iter().map(ToString::to_string))
        .chain(STARTING_VALUES.iter().map(|(name, _)| (*name).to_string()))
        .filter(|name| value_of(name).is_none())
        .collect();
    assert!(missing.is_empty(), "not on this firmware: {missing:?}");

    let set = async |name: &str, value: f64| {
        let result = timeout(
            Duration::from_secs(5),
            gcs.param_set(1, name.to_string(), value, false),
        )
        .await
        .expect("answer")
        .unwrap();
        let ParamSetResult::Done { param } = result else {
            panic!("{name} = {value}: {result:?}");
        };
        assert!(
            (param.value - value).abs() < 1e-4,
            "{name}: {value} became {}",
            param.value
        );
    };
    for (name, value) in STARTING_VALUES {
        eprintln!("{name}: {:?} -> {value}", value_of(name));
        set(name, value).await;
    }
    for (name, _) in STARTING_VALUES {
        set(name, value_of(name).unwrap()).await;
    }
}

/// Turns the OSD on (without an OSD chip), reads both parameter menus, and
/// sets lines. Leaves the vehicle's lines as they were.
#[tokio::test]
#[ignore = "needs ArduPilot SITL"]
async fn sitl_osd_menu() {
    use gcs_types::{OsdMenuError, OsdMenuKind, OsdMenuLine, OsdMenuOp, OsdMenuResult};

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;

    assert!(matches!(
        gcs.params(1, ParamOp::Download).await.unwrap(),
        ParamResult::Done { .. }
    ));

    let mut before = Vec::new();
    for screen in [5, 6] {
        let OsdMenuResult::Done { lines } = gcs.osd_menu(1, screen, OsdMenuOp::Read).await.unwrap() else {
            panic!("reading menu {screen} failed");
        };
        eprintln!("menu {screen}: {lines:#?}");
        assert_eq!(lines.len(), 9);
        before.push(lines);
    }
    assert!(matches!(
        gcs.osd_menu(1, 4, OsdMenuOp::Read).await.unwrap(),
        OsdMenuResult::Failed {
            error: OsdMenuError::NoSuchScreen
        }
    ));

    let line = |param: &str, kind, min, max, increment| OsdMenuLine {
        param: param.to_string(),
        kind,
        min,
        max,
        increment,
    };
    let set = |to: OsdMenuLine| {
        gcs.osd_menu(
            1,
            5,
            OsdMenuOp::Set {
                line: 9,
                to,
                held: false,
            },
        )
    };
    let own = line("RTL_ALT_M", OsdMenuKind::Number, 5.0, 60.0, 2.5);
    let done = set(own.clone()).await.unwrap();
    assert_eq!(
        done,
        OsdMenuResult::Done {
            lines: vec![Some(own)]
        }
    );
    // The parameter list follows without another download.
    timeout(Duration::from_secs(5), async {
        loop {
            let ParamResult::Done { list } = gcs.params(1, ParamOp::Get).await.unwrap() else {
                panic!("no parameter list");
            };
            let step = list.params.iter().find(|p| p.name == "OSD5_PARAM9_INCR");
            if step.is_some_and(|p| p.value == 2.5) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("OSD5_PARAM9_INCR in the list");

    for (param, kind) in [
        ("FLTMODE1", OsdMenuKind::FlightMode),
        ("RC7_OPTION", OsdMenuKind::AuxFunction),
        // 16 characters: no room for a terminator in the message.
        ("SERIAL1_PROTOCOL", OsdMenuKind::SerialProtocol),
        ("SERIAL1_PROTOCOL", OsdMenuKind::Number),
    ] {
        let result = set(line(param, kind, 0.0, 0.0, 0.0)).await.unwrap();
        eprintln!("{param} as {kind:?}: {result:?}");
    }
    assert!(matches!(
        set(line("NO_SUCH_PARAM", OsdMenuKind::Number, 0.0, 1.0, 0.1))
            .await
            .unwrap(),
        OsdMenuResult::Failed {
            error: OsdMenuError::UnknownParam
        }
    ));

    // An automatic range outlives a restart; the range of the line before
    // it (step 2.5) must not come back.
    assert!(matches!(
        set(line("RTL_ALT_M", OsdMenuKind::Number, 5.0, 60.0, 2.5))
            .await
            .unwrap(),
        OsdMenuResult::Done { .. }
    ));
    let auto = set(line("ATC_RAT_RLL_P", OsdMenuKind::Number, 0.0, 0.0, 0.0))
        .await
        .unwrap();
    let OsdMenuResult::Done { lines: chosen } = auto else {
        panic!("automatic range: {auto:?}");
    };
    // ArduPilot saves in the background.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let reboots = rx.borrow().vehicles[0].reboots;
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    wait_for(&mut rx, Duration::from_secs(40), "the reboot", |s| {
        first_vehicle(s).is_some_and(|v| v.reboots == reboots + 1)
    })
    .await;
    let OsdMenuResult::Done { lines } = gcs.osd_menu(1, 5, OsdMenuOp::Read).await.unwrap() else {
        panic!("reading the menu after the reboot failed");
    };
    eprintln!("line 9 before {chosen:?}, after {:?}", lines[8]);
    assert_eq!(lines[8], chosen[0]);

    if let Some(old) = before[0][8].clone() {
        assert!(matches!(set(old).await.unwrap(), OsdMenuResult::Done { .. }));
    }
}

/// What the OSD page relies on: a position is two ordinary parameters, and a
/// screen that is off leaves its parameters out of the list
/// (`AP_PARAM_FLAG_ENABLE`), so the list has to be read again.
/// Needs SITL started with `OSD_TYPE` 5 and `OSD2_ENABLE` 1 in its defaults.
#[tokio::test]
#[ignore = "needs SITL with the OSD on"]
async fn sitl_osd_screens() {
    use gcs_types::ParamSetResult;

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;

    let values = || async {
        let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
            panic!("no parameter list");
        };
        list.params
            .into_iter()
            .map(|p| (p.name, p.value))
            .collect::<std::collections::HashMap<_, _>>()
    };
    let set = |name: &'static str, value: f64| {
        let gcs = &gcs;
        async move {
            let result = gcs.param_set(1, name.to_string(), value, false).await.unwrap();
            assert!(
                matches!(result, ParamSetResult::Done { .. }),
                "{name}: {result:?}"
            );
        }
    };

    let before = values().await;
    let (x, y) = (before["OSD2_ALTITUDE_X"], before["OSD2_ALTITUDE_Y"]);
    set("OSD2_ALTITUDE_X", 11.0).await;
    set("OSD2_ALTITUDE_Y", 5.0).await;

    set("OSD2_ENABLE", 0.0).await;
    let off = values().await;
    assert!(off.contains_key("OSD2_ENABLE"));
    assert!(!off.contains_key("OSD2_ALTITUDE_X"));
    assert!(off.contains_key("OSD1_ALTITUDE_X"));

    set("OSD2_ENABLE", 1.0).await;
    let on = values().await;
    assert_eq!((on["OSD2_ALTITUDE_X"], on["OSD2_ALTITUDE_Y"]), (11.0, 5.0));

    set("OSD2_ALTITUDE_X", x).await;
    set("OSD2_ALTITUDE_Y", y).await;
}

/// Lists the logs, downloads the largest one below 30 MB and compares it with
/// the file SITL wrote. `GCS_SITL_LOG_DIR` is SITL's `logs` folder; a
/// disarmed vehicle with at least one closed log is needed.
/// `GCS_SITL_LOW_BANDWIDTH=1` asks for little telemetry, for a link that is
/// slowed down to a radio's speed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
async fn sitl_logs() {
    const MAX_BYTES: u32 = 30_000_000;
    let gcs = start();
    let mut rx = gcs.subscribe();
    let mut link = tcp();
    if std::env::var_os("GCS_SITL_LOW_BANDWIDTH").is_some() {
        link.stream_profile = StreamProfile::LowBandwidth;
    }
    gcs.open_link(link).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle", |s| {
        all_connected(s) && !s.vehicles.is_empty()
    })
    .await;

    let LogListResult::Done { logs } = gcs.list_logs(1).await.unwrap() else {
        panic!("no list of logs");
    };
    for log in &logs {
        println!("log {}: {} bytes, {:?}", log.id, log.size_bytes, log.time_utc_s);
    }
    let log = *logs
        .iter()
        .filter(|l| l.size_bytes < MAX_BYTES)
        .max_by_key(|l| l.size_bytes)
        .expect("a log to download");

    // A cancelled download leaves nothing behind.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.bin");
    let running = {
        let (gcs, path) = (gcs.clone(), path.clone());
        tokio::spawn(async move { gcs.download_log(1, log, path).await })
    };
    wait_for(&mut rx, Duration::from_secs(5), "the first bytes", |s| {
        s.vehicles[0].log_transfer.is_some_and(|t| t.done > 0)
    })
    .await;
    gcs.cancel_logs(1).unwrap();
    assert_eq!(
        running.await.unwrap().unwrap(),
        LogDownloadResult::Failed {
            error: LogError::Cancelled
        }
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

    let began = Instant::now();
    let result = gcs.download_log(1, log, path.clone()).await.unwrap();
    let seconds = began.elapsed().as_secs_f64();
    let LogDownloadResult::Done { bytes, shorter, .. } = result else {
        panic!("{result:?}");
    };
    println!(
        "{bytes} bytes in {seconds:.1} s, {:.0} kB/s",
        f64::from(bytes) / seconds / 1000.0
    );
    assert_eq!((bytes, shorter), (log.size_bytes, false));
    if let Ok(logs) = std::env::var("GCS_SITL_LOG_DIR") {
        let original = std::fs::read(format!("{logs}/{:08}.BIN", log.id)).unwrap();
        let ours = std::fs::read(&path).unwrap();
        assert!(
            ours == original[..ours.len()],
            "the download differs from the log"
        );
        println!("identical to SITL's file");
    }
}

/// The file browser (ADR 0016): folders, a log over FTP compared with the
/// same log over the log protocol, upload, replace, rename, delete, and what
/// is refused while armed. `GCS_SITL_FILES_DIR` is SITL's working directory,
/// to compare with the real files.
#[tokio::test]
#[ignore = "needs a running SITL with a finished log under 5 MB"]
async fn sitl_files() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle", |s| {
        all_connected(s) && !s.vehicles.is_empty()
    })
    .await;
    let list = async |path: &str| match gcs.list_files(1, path.into()).await.unwrap() {
        FileListResult::Done { files } => files,
        FileListResult::Failed { error } => panic!("{path}: {error:?}"),
    };
    let change = async |change| gcs.change_files(1, change).await.unwrap();

    for path in ["/", "/logs", "@SYS", "@ROMFS", "@MAV_LOG"] {
        println!("{path}");
        for f in list(path).await {
            println!("  {} {:?} {:?}", f.path, f.size_bytes, f.modified_utc_s);
        }
    }

    // The same log, over both protocols.
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| dir.path().join(name);
    let LogListResult::Done { logs } = gcs.list_logs(1).await.unwrap() else {
        panic!("no list of logs");
    };
    let log = *logs
        .iter()
        .filter(|l| l.size_bytes < 5_000_000)
        .max_by_key(|l| l.size_bytes)
        .expect("a log to download");
    let path = format!("/logs/{:08}.BIN", log.id);
    let began = Instant::now();
    let result = gcs.download_file(1, path.clone(), file("ftp.bin")).await.unwrap();
    let FileDownloadResult::Done { bytes, .. } = result else {
        panic!("{result:?}");
    };
    println!(
        "{path}: {bytes} bytes over FTP in {:.1} s",
        began.elapsed().as_secs_f64()
    );
    gcs.download_log(1, log, file("log.bin")).await.unwrap();
    let ours = std::fs::read(file("ftp.bin")).unwrap();
    assert!(ours.starts_with(&std::fs::read(file("log.bin")).unwrap()));

    // Written only when read, so not as long as listed. SITL has no threads
    // to show, and says so by not finding the file.
    for name in ["threads.txt", "uarts.txt", "storage.bin"] {
        let path = format!("@SYS/{name}");
        let result = gcs.download_file(1, path, file(name)).await.unwrap();
        println!("@SYS/{name}: {result:?}");
    }
    let missing = gcs.download_file(1, "/no.txt".into(), file("no")).await.unwrap();
    assert_eq!(
        missing,
        FileDownloadResult::Failed {
            error: FileError::NotFound
        }
    );
    assert!(!file("no").exists());

    // Upload, read back, replace.
    let folder = || FileChange::CreateFolder {
        path: "/gcs_test".into(),
    };
    assert_eq!(change(folder()).await, FileChangeResult::Done);
    let failed = |error| FileChangeResult::Failed { error, done: 0 };
    assert_eq!(change(folder()).await, failed(FileError::Exists));
    let script = "/gcs_test/hello.lua";
    let mut data: Vec<u8> = (0..20_000u32).map(|i| (i * 31 % 251) as u8).collect();
    for replace in [false, true] {
        let began = Instant::now();
        let result = gcs
            .upload_file(1, script.into(), data.clone(), replace)
            .await
            .unwrap();
        assert_eq!(result, FileChangeResult::Done);
        println!(
            "uploaded {} bytes in {:.1} s",
            data.len(),
            began.elapsed().as_secs_f64()
        );
        let name = format!("back-{replace}.lua");
        gcs.download_file(1, script.into(), file(&name)).await.unwrap();
        assert!(std::fs::read(file(&name)).unwrap() == data);
        if let Ok(root) = std::env::var("GCS_SITL_FILES_DIR") {
            assert!(std::fs::read(format!("{root}{script}")).unwrap() == data);
        }
        data.truncate(500);
    }
    let again = gcs.upload_file(1, script.into(), vec![1], false).await.unwrap();
    assert_eq!(again, failed(FileError::Exists));

    // A cancelled upload leaves the old file and nothing else.
    let running = {
        let gcs = gcs.clone();
        tokio::spawn(async move { gcs.upload_file(1, script.into(), vec![5; 2_000_000], true).await })
    };
    wait_for(&mut rx, Duration::from_secs(5), "the first bytes", |s| {
        s.vehicles[0].file_transfer.as_ref().is_some_and(|t| t.done > 0)
    })
    .await;
    gcs.cancel_files(1).unwrap();
    assert_eq!(running.await.unwrap().unwrap(), failed(FileError::Cancelled));
    assert_eq!(list("/gcs_test").await.len(), 1);

    let to = "/gcs_test/renamed.lua";
    let rename = FileChange::Rename {
        from: script.into(),
        to: to.into(),
    };
    assert_eq!(change(rename).await, FileChangeResult::Done);
    let sub = "/gcs_test/sub";
    assert_eq!(
        change(FileChange::CreateFolder { path: sub.into() }).await,
        FileChangeResult::Done
    );
    let inside = format!("{sub}/a.txt");
    gcs.upload_file(1, inside, vec![], false).await.unwrap();
    let full = FileChange::Remove {
        items: vec![FileRemoval {
            path: sub.into(),
            is_dir: true,
        }],
    };
    let refused = change(full).await;
    println!("removing a folder that is not empty: {refused:?}");
    assert!(matches!(
        refused,
        FileChangeResult::Failed {
            error: FileError::Refused { .. },
            ..
        }
    ));

    // An empty file is a file too.
    let empty = gcs
        .download_file(1, format!("{sub}/a.txt"), file("empty.txt"))
        .await
        .unwrap();
    println!("an empty file: {empty:?}");
    assert_eq!(std::fs::read(file("empty.txt")).unwrap(), b"");

    let FileListResult::Done { files } = gcs.search_files(1, vec!["/gcs_test".into()]).await.unwrap() else {
        panic!("no search");
    };
    let mut names: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["/gcs_test/renamed.lua", "/gcs_test/sub", "/gcs_test/sub/a.txt"]
    );
    let mut items = vec![FileRemoval {
        path: "/gcs_test".into(),
        is_dir: true,
    }];
    items.extend(files.into_iter().map(|f| FileRemoval {
        path: f.path,
        is_dir: f.is_dir,
    }));
    assert_eq!(change(FileChange::Remove { items }).await, FileChangeResult::Done);
    assert!(!list("/").await.iter().any(|f| f.name == "gcs_test"));

    // Scripts are restarted only while disarmed; so are changes.
    assert_eq!(
        act(&gcs, VehicleAction::RestartScripts).await,
        ActionResult::Accepted
    );
    assert_eq!(act(&gcs, VehicleAction::ForceArm).await, ActionResult::Accepted);
    assert_eq!(
        act(&gcs, VehicleAction::RestartScripts).await,
        ActionResult::Unavailable {
            reason: ActionUnavailable::Armed
        }
    );
    assert_eq!(change(folder()).await, failed(FileError::Armed));
    wait_for(&mut rx, Duration::from_secs(5), "armed", |s| s.vehicles[0].armed).await;
    assert!(!list("/").await.is_empty(), "folders may be read");
    assert_eq!(
        act(&gcs, VehicleAction::EmergencyStop).await,
        ActionResult::Accepted
    );
}

/// An uploaded script runs after "Restart scripts", without a reboot.
#[tokio::test]
#[ignore = "needs a running SITL; turns scripting on"]
async fn sitl_script_upload() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    let ready = |s: &GcsSnapshot| all_connected(s) && s.vehicles.first().is_some_and(|v| !v.stale);
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle", ready).await;
    let params = gcs.params(1, ParamOp::Download).await.unwrap();
    assert!(matches!(params, ParamResult::Done { .. }), "{params:?}");
    println!(
        "{:?}",
        gcs.param_set(1, "SCR_ENABLE".into(), 1.0, false).await.unwrap()
    );
    // A reboot shows as the vehicle's clock going back, so its time, sent once a
    // second, must have come at least once before.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the reboot", |s| {
        ready(s) && s.vehicles[0].reboots > 0
    })
    .await;
    tokio::time::sleep(Duration::from_secs(5)).await;

    let texts = || -> Vec<String> { gcs.message_backlog().into_iter().map(|m| m.text).collect() };
    let path = "/scripts/gcs_hello.lua";
    let script = b"gcs:send_text(6, 'hello from the GCS upload')".to_vec();
    let result = gcs.upload_file(1, path.into(), script, true).await.unwrap();
    assert_eq!(result, FileChangeResult::Done, "{:?}", texts());
    let said_hello = || texts().iter().any(|t| t.contains("hello from the GCS upload"));
    assert!(!said_hello(), "not before the restart");
    assert_eq!(
        act(&gcs, VehicleAction::RestartScripts).await,
        ActionResult::Accepted
    );
    let began = Instant::now();
    while !said_hello() {
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", texts());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    println!("runs {:.1} s after the restart", began.elapsed().as_secs_f64());
    let items = vec![FileRemoval {
        path: path.into(),
        is_dir: false,
    }];
    assert_eq!(
        gcs.change_files(1, FileChange::Remove { items }).await.unwrap(),
        FileChangeResult::Done
    );
}

/// ArduPilot takes the restart into the bootloader while disarmed. SITL has no
/// bootloader, so it just starts again.
#[tokio::test]
#[ignore = "needs a running SITL"]
async fn sitl_bootloader_restart() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    let link = gcs.open_link(tcp()).unwrap();
    let ready = |s: &GcsSnapshot| {
        all_connected(s) && first_vehicle(s).is_some_and(|v| !v.stale && v.firmware_version.is_some())
    };
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle", ready).await;
    println!("board id: {:?}", snapshot.vehicles[0].board_id);
    // Its clock must have come at least once, or the restart is not noticed.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let answer = act(&gcs, VehicleAction::RebootToBootloader { link }).await;
    // The answer can get lost with the restart.
    assert!(matches!(
        answer,
        ActionResult::Accepted | ActionResult::TimedOut { .. }
    ));
    wait_for(&mut rx, Duration::from_secs(40), "the restart", |s| {
        ready(s) && s.vehicles[0].reboots > 0
    })
    .await;
}

/// Once the vehicle's clock came, holds what it sends for a while, then delivers all of it at once,
/// as an operating system's USB buffer does after a cable came back.
/// Tells how many `SYSTEM_TIME` messages it held.
#[allow(clippy::unwrap_used)]
async fn late_link(vehicle_port: u16, hold: Duration) -> (u16, tokio::sync::oneshot::Receiver<usize>) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    /// Start of a MAVLink 2 `SYSTEM_TIME` (id 2) frame from system 1, component 1.
    fn system_times(bytes: &[u8]) -> usize {
        bytes
            .windows(10)
            .filter(|w| w[0] == 0xfd && w[5..] == [1, 1, 2, 0, 0])
            .count()
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, told) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (gcs, _) = listener.accept().await.unwrap();
        let vehicle = tokio::net::TcpStream::connect(("127.0.0.1", vehicle_port))
            .await
            .unwrap();
        let (mut from_gcs, mut to_gcs) = gcs.into_split();
        let (mut from_vehicle, mut to_vehicle) = vehicle.into_split();
        tokio::spawn(async move { tokio::io::copy(&mut from_gcs, &mut to_vehicle).await });
        // The vehicle sends its clock here once the ground station asked for it.
        let mut seen = Vec::new();
        while system_times(&seen) == 0 {
            let old = seen.len();
            assert!(from_vehicle.read_buf(&mut seen).await.unwrap() > 0);
            to_gcs.write_all(&seen[old..]).await.unwrap();
        }
        let mut held = Vec::new();
        let _ = timeout(hold, async {
            while from_vehicle.read_buf(&mut held).await.unwrap() > 0 {}
        })
        .await;
        let _ = tell.send(system_times(&held));
        to_gcs.write_all(&held).await.unwrap();
        let _ = tokio::io::copy(&mut from_vehicle, &mut to_gcs).await;
    });
    (port, told)
}

/// Old messages on one link are not a reboot; a real one still counts, once.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running ArduPilot SITL"]
async fn sitl_late_messages() {
    const HOLD: Duration = Duration::from_secs(8);
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "a vehicle", |s| {
        all_connected(s) && first_vehicle(s).is_some_and(|v| !v.starting)
    })
    .await;
    let reboots = rx.borrow().vehicles[0].reboots;

    let (port, held) = late_link(tcp_port() + 2, HOLD).await;
    gcs.open_link(tcp_on(port)).unwrap();
    let held = timeout(DISCOVERY_TIMEOUT, held)
        .await
        .expect("the clock on both links")
        .unwrap();
    assert!(held >= 4, "only {held} old clock messages were held");
    println!("{held} old clock messages delivered at once");
    wait_for(&mut rx, Duration::from_secs(5), "both links", |s| {
        first_vehicle(s).is_some_and(|v| v.links.len() == 2)
    })
    .await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(rx.borrow().vehicles[0].reboots, reboots, "no reboot happened");

    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    let at = Instant::now();
    wait_for(&mut rx, Duration::from_secs(40), "the reboot", |s| {
        first_vehicle(s).is_some_and(|v| v.reboots > reboots)
    })
    .await;
    println!("reboot seen after {:.1} s", at.elapsed().as_secs_f32());
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(rx.borrow().vehicles[0].reboots, reboots + 1, "counted once");
}

/// What a [`radio`] loses while set.
#[derive(Default)]
struct Faults {
    /// Every `SYSTEM_TIME`, so that nothing tells of a reboot.
    no_clock: AtomicBool,
    /// Everything from the vehicle; commands to it still arrive.
    no_downlink: AtomicBool,
    /// Everything to the vehicle.
    no_uplink: AtomicBool,
    /// The next data from the vehicle comes with [`FALSE_HEARTBEAT`]; cleared then.
    false_heartbeat: AtomicBool,
}

/// Received over ELRS: damaged data whose checksum is valid by chance. It reads as a signed
/// heartbeat of system 0 with a generic autopilot.
const FALSE_HEARTBEAT: [u8; 26] = [
    0xfd, 0x01, 0x01, 0xc1, 0, 0, 0, 0, 0, 0, 0xd3, 0x16, 0x81, 0x38, 0x3c, 0x2c, 0x90, 0x39, 0x53, 0x64,
    0x4d, 0x3a, 0, 0, 0, 0,
];

/// A radio between the ground station and the vehicle: its ground side stays connected while the
/// vehicle restarts, so only the vehicle's heartbeats pause. It loses what `faults` says.
#[allow(clippy::unwrap_used)]
async fn radio(vehicle_port: u16, faults: Arc<Faults>) -> u16 {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut gcs, _) = listener.accept().await.unwrap();
        loop {
            let Ok(mut vehicle) = tokio::net::TcpStream::connect(("127.0.0.1", vehicle_port)).await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let (mut up, mut down) = ([0; 2048], [0; 2048]);
            let mut waiting = Vec::new();
            loop {
                tokio::select! {
                    n = gcs.read(&mut up) => match n {
                        Ok(n) if n > 0 => {
                            if !faults.no_uplink.load(Ordering::Relaxed)
                                && vehicle.write_all(&up[..n]).await.is_err()
                            {
                                break;
                            }
                        }
                        _ => return, // the ground station closed its side
                    },
                    n = vehicle.read(&mut down) => match n {
                        Ok(n) if n > 0 => {
                            if faults.false_heartbeat.swap(false, Ordering::Relaxed) {
                                gcs.write_all(&FALSE_HEARTBEAT).await.unwrap();
                            }
                            waiting.extend_from_slice(&down[..n]);
                            let passed = pass_frames(&mut waiting, faults.no_clock.load(Ordering::Relaxed));
                            if !faults.no_downlink.load(Ordering::Relaxed) {
                                gcs.write_all(&passed).await.unwrap();
                            }
                        }
                        _ => break, // the vehicle restarts
                    },
                }
            }
        }
    });
    port
}

/// Takes the whole MAVLink 2 frames out of `waiting`, without `SYSTEM_TIME` if `no_clock`.
/// <https://mavlink.io/en/guide/serialization.html>
fn pass_frames(waiting: &mut Vec<u8>, no_clock: bool) -> Vec<u8> {
    const MAGIC_V2: u8 = 0xFD;
    const HEADER: usize = 10;
    const CRC: usize = 2;
    const SYSTEM_TIME_ID: [u8; 3] = [2, 0, 0];
    let mut passed = Vec::new();
    loop {
        // Anything else (the vehicle signs nothing here) goes on unchanged.
        let start = waiting.iter().position(|&b| b == MAGIC_V2);
        passed.extend(waiting.drain(..start.unwrap_or(waiting.len())));
        if waiting.len() < HEADER {
            return passed;
        }
        let length = HEADER + usize::from(waiting[1]) + CRC;
        if waiting.len() < length {
            return passed;
        }
        let frame: Vec<u8> = waiting.drain(..length).collect();
        if !(no_clock && frame[7..HEADER] == SYSTEM_TIME_ID) {
            passed.extend(frame);
        }
    }
}

/// A reboot that is noticed only during a motor test which began after it (ADR 0023): the motor
/// stops at once, not when the vehicle's own 1.5 s are over.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running ArduPilot Copter SITL"]
async fn sitl_reboot_noticed_during_a_motor_test() {
    let (motor, count, throttle_pct) = (1, 1, 20.0);
    let gcs = start();
    let mut rx = gcs.subscribe();
    let faults = Arc::new(Faults::default());
    let port = radio(tcp_port(), faults.clone()).await;
    gcs.open_link(tcp_on(port)).unwrap();
    let ready = |s: &GcsSnapshot| motor_outputs(s).len() == 4 && spinning(s) == 0;
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| s.vehicles.len() == 1).await;
    gcs.set_page_streams(snapshot.vehicles[0].system_id, StreamGroup::Outputs, true)
        .unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "servo outputs", |s| {
        ready(s) && !s.vehicles[0].starting
    })
    .await;
    // The clock before the reboot must have come.
    tokio::time::sleep(Duration::from_secs(5)).await;

    faults.no_clock.store(true, Ordering::Relaxed);
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    let fresh = |s: &GcsSnapshot| {
        s.vehicles[0]
            .telemetry
            .servo
            .as_ref()
            .is_some_and(|o| o.age_ms < 1_000)
    };
    wait_for(&mut rx, Duration::from_secs(20), "the restart", |s| !fresh(s)).await;
    wait_for(&mut rx, Duration::from_secs(60), "outputs after it", |s| {
        fresh(s) && ready(s)
    })
    .await;
    assert_eq!(rx.borrow().vehicles[0].reboots, 0, "not noticed yet");

    let hold = VehicleAction::MotorTestHold {
        motor,
        count,
        throttle_pct,
    };
    let renew = VehicleAction::MotorTestUpdate {
        motor,
        count,
        throttle_pct,
    };
    assert_eq!(act(&gcs, hold).await, ActionResult::Accepted);
    renew_for(&gcs, renew, Duration::from_secs(3)).await;
    assert_eq!(spinning(&rx.borrow()), 1);

    faults.no_clock.store(false, Ordering::Relaxed);
    let deadline = Instant::now() + Duration::from_secs(15);
    let ended = ActionResult::Unavailable {
        reason: ActionUnavailable::MotorTestEnded,
    };
    let mut spinning_at_last = 0;
    loop {
        assert!(Instant::now() < deadline, "the reboot is never noticed");
        let result = act(&gcs, renew).await;
        if result == ended {
            break;
        }
        assert_eq!(result, ActionResult::Accepted);
        spinning_at_last = spinning(&rx.borrow());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let noticed = Instant::now();
    assert_eq!(spinning_at_last, 1, "the motor ran until then");
    wait_for(&mut rx, Duration::from_secs(4), "the motor stops", |s| {
        spinning(s) == 0
    })
    .await;
    println!("stopped {:?} after the reboot was noticed", noticed.elapsed());
    assert!(
        noticed.elapsed() < Duration::from_millis(900),
        "only by its timeout"
    );
    wait_for(&mut rx, Duration::from_secs(2), "the reboot counted", |s| {
        s.vehicles[0].reboots == 1
    })
    .await;
}

/// The vehicle goes unheard during a motor test, but still hears the ground station (ADR 0024): the
/// hold ends, the motor runs on until its 1.5 s are over, and Stop, Disarm and the E-stop still
/// stop it at once. A second ground station on another port watches the motor.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running ArduPilot Copter SITL"]
async fn sitl_stop_while_the_vehicle_is_unheard() {
    let (motor, count, throttle_pct) = (1, 1, 20.0);
    let hold = VehicleAction::MotorTestHold {
        motor,
        count,
        throttle_pct,
    };
    let renew = VehicleAction::MotorTestUpdate {
        motor,
        count,
        throttle_pct,
    };
    let ended = ActionResult::Unavailable {
        reason: ActionUnavailable::MotorTestEnded,
    };
    let faults = Arc::new(Faults::default());
    let port = radio(tcp_port(), faults.clone()).await;
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp_on(port)).unwrap();
    let watcher = start();
    let mut seen = watcher.subscribe();
    watcher.open_link(second_tcp()).unwrap();
    let snapshot = wait_for(&mut seen, DISCOVERY_TIMEOUT, "discovery", |s| {
        s.vehicles.len() == 1
    })
    .await;
    watcher
        .set_page_streams(snapshot.vehicles[0].system_id, StreamGroup::Outputs, true)
        .unwrap();
    wait_for(&mut seen, DISCOVERY_TIMEOUT, "servo outputs", |s| {
        motor_outputs(s).len() == 4 && spinning(s) == 0 && !s.vehicles[0].starting
    })
    .await;

    for stop in [
        VehicleAction::MotorTestStop,
        VehicleAction::Disarm,
        VehicleAction::EmergencyStop,
    ] {
        wait_for(&mut rx, DISCOVERY_TIMEOUT, "heard and disarmed", |s| {
            first_vehicle(s).is_some_and(|v| !v.armed && !v.stale && !v.starting)
        })
        .await;
        assert_eq!(act(&gcs, hold).await, ActionResult::Accepted);
        renew_for(&gcs, renew, Duration::from_secs(3)).await;
        assert_eq!(spinning(&seen.borrow()), 1);

        faults.no_downlink.store(true, Ordering::Relaxed);
        let deadline = Instant::now() + Duration::from_secs(5);
        while act(&gcs, renew).await != ended {
            assert!(Instant::now() < deadline, "the hold never ends");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(spinning(&seen.borrow()), 1, "the motor runs on");
        let pressed = Instant::now();
        // A disarm goes unanswered here, so its result comes later.
        let (_, stopped) = tokio::join!(act(&gcs, stop), async {
            wait_for(&mut seen, Duration::from_secs(4), "the motor stops", |s| {
                spinning(s) == 0
            })
            .await;
            pressed.elapsed()
        });
        println!("{stop:?}: stopped after {stopped:?}");
        assert!(stopped < Duration::from_millis(700), "only by its timeout");
        faults.no_downlink.store(false, Ordering::Relaxed);
        // The vehicle's disarm must be heard before the next hold.
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// A radio that loses up to three keep-alives in a row again and again, and passes damaged data on as a
/// message of system 0 (ADR 0025): the motor runs on, and the vehicle stays the only one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running ArduPilot Copter SITL"]
async fn sitl_motor_hold_over_a_bad_radio() {
    let (motor, count, throttle_pct) = (1, 1, 20.0);
    let hold = VehicleAction::MotorTestHold {
        motor,
        count,
        throttle_pct,
    };
    let renew = VehicleAction::MotorTestUpdate {
        motor,
        count,
        throttle_pct,
    };
    let faults = Arc::new(Faults::default());
    let port = radio(tcp_port(), faults.clone()).await;
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp_on(port)).unwrap();
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "discovery", |s| s.vehicles.len() == 1).await;
    let vehicle = snapshot.vehicles[0].system_id;
    gcs.set_page_streams(vehicle, StreamGroup::Outputs, true).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "servo outputs", |s| {
        motor_outputs(s).len() == 4 && spinning(s) == 0 && !s.vehicles[0].starting
    })
    .await;

    assert_eq!(act(&gcs, hold).await, ActionResult::Accepted);
    renew_for(&gcs, renew, Duration::from_secs(2)).await;
    let mut lowest = usize::MAX;
    for _ in 0..8 {
        // Two or three keep-alives, 0.3 s apart, fall into it.
        faults.false_heartbeat.store(true, Ordering::Relaxed);
        for lost in [true, false] {
            faults.no_uplink.store(lost, Ordering::Relaxed);
            let end = Instant::now() + Duration::from_millis(if lost { 850 } else { 1100 });
            while Instant::now() < end {
                assert_eq!(act(&gcs, renew).await, ActionResult::Accepted, "the test ended");
                lowest = lowest.min(spinning(&rx.borrow()));
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        assert!(
            !faults.false_heartbeat.load(Ordering::Relaxed),
            "it was passed on"
        );
        let ids: Vec<u8> = rx.borrow().vehicles.iter().map(|v| v.system_id).collect();
        assert_eq!(ids, [vehicle]);
    }
    assert_eq!(lowest, 1, "the motor never stopped");
    assert_eq!(
        act(&gcs, VehicleAction::MotorTestStop).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(2), "the motor stops", |s| {
        spinning(s) == 0
    })
    .await;
}

/// A restart behind a radio, on a vehicle that sends only heartbeats by itself: its own rates
/// (`MAV1_*`, `SR0_*` in older firmware) are 0, as by default on Copter, not on Plane and Rover.
/// The link never drops and no `SYSTEM_TIME` tells of the reboot, so the values come back only
/// when the ground station asks again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running ArduPilot SITL whose own message rates are 0 (Copter)"]
async fn sitl_restart_behind_a_radio() {
    const FRESH_MS: u32 = 1_500;
    let gcs = start();
    let mut rx = gcs.subscribe();
    let port = radio(tcp_port(), Arc::default()).await;
    gcs.open_link(tcp_on(port)).unwrap();
    let fresh = |s: &GcsSnapshot| {
        first_vehicle(s)
            .and_then(|v| v.telemetry.attitude.as_ref())
            .is_some_and(|a| a.age_ms < FRESH_MS)
    };
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "live values", |s| {
        fresh(s) && first_vehicle(s).is_some_and(|v| !v.starting)
    })
    .await;
    // A reboot is told by the clock going back, so it must have come before.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    let at = Instant::now();
    wait_for(&mut rx, Duration::from_secs(20), "the restart", |s| !fresh(s)).await;
    wait_for(
        &mut rx,
        Duration::from_secs(60),
        "live values after the restart",
        |s| fresh(s) && s.vehicles[0].reboots == 1,
    )
    .await;
    println!("live values back after {:.1} s", at.elapsed().as_secs_f32());
    assert!(
        at.elapsed() > Duration::from_secs(10),
        "so soon only because the vehicle sends them by itself: this proves nothing"
    );
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert!(fresh(&rx.borrow()), "they keep coming");
    assert_eq!(rx.borrow().vehicles[0].reboots, 1, "counted once");
    assert_eq!(rx.borrow().warnings, vec![], "no false warning");
}

/// A setting written without the hold right after arming, before the app can
/// know that the vehicle is armed (ADR 0028). Leaves the vehicle disarmed.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_write_right_after_arming
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running SITL"]
#[allow(clippy::print_stdout)]
async fn sitl_write_right_after_arming() {
    use gcs_types::{ParamError, ParamSetResult};
    const NAME: &str = "BATT_CAPACITY";
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    let ParamResult::Done { .. } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("download failed");
    };
    let old = param(&gcs, NAME).await;
    let write = async |value: f64, held: bool| {
        let started = Instant::now();
        let result = gcs.param_set(1, NAME.into(), value, held).await.unwrap();
        println!("{value} held {held}: {result:?} after {:?}", started.elapsed());
        result
    };

    // Several times, as the heartbeat may come at any moment after arming.
    let mut unnoticed = 0;
    for _ in 0..4 {
        arm(&gcs).await;
        unnoticed += u32::from(first_vehicle(&rx.borrow()).is_some_and(|v| !v.armed));
        let result = write(old + 100.0, false).await;
        assert_eq!(
            result,
            ParamSetResult::Failed {
                error: ParamError::Armed
            }
        );
        assert!((param(&gcs, NAME).await - old).abs() < 0.5, "nothing was written");
        assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
        wait_for(&mut rx, Duration::from_secs(5), "disarmed", |s| {
            first_vehicle(s).is_some_and(|v| !v.armed)
        })
        .await;
    }
    println!("the app still took the vehicle for disarmed in {unnoticed} of 4 writes");
    assert!(unnoticed > 0);

    // Held while armed, and without the hold when disarmed: both are written.
    arm(&gcs).await;
    assert!(matches!(
        write(old + 100.0, true).await,
        ParamSetResult::Done { .. }
    ));
    assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
    assert!(matches!(write(old, false).await, ParamSetResult::Done { .. }));
}

/// Two vehicles on one UDP link: both are asked for live values. Needs two
/// SITL instances with system IDs 1 and 2, both with
/// `--serial1=udpclient:127.0.0.1:14550`.
///
/// ```sh
/// GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_two_vehicles_on_one_link
/// ```
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs two running SITLs"]
#[allow(clippy::print_stdout)]
async fn sitl_two_vehicles_on_one_link() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(udp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "two vehicles", |s| {
        s.vehicles.len() == 2
    })
    .await;
    let snapshot = wait_for(&mut rx, Duration::from_secs(10), "live values of both", |s| {
        s.vehicles
            .iter()
            .all(|v| v.telemetry.attitude.is_some() && v.telemetry.position.is_some())
    })
    .await;
    let mut ids: Vec<u8> = snapshot.vehicles.iter().map(|v| v.system_id).collect();
    ids.sort_unstable();
    println!("live values from vehicles {ids:?}");
    assert_eq!(ids, [1, 2]);
}

/// M7.2: what the first-setup guide proposes for a receiver, the switches,
/// the ESCs and the failsafes exists under these names and is confirmed by
/// the vehicle's echo; then every value goes back (ADR 0029).
/// `GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_first_setup_values`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a running, disarmed SITL Copter"]
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn sitl_first_setup_values() {
    use gcs_types::ParamSetResult;

    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("download failed");
    };

    let wanted = [
        // Receiver: ELRS in MAVLink mode on a port this test does not use.
        ("SERIAL4_PROTOCOL", 2.0),
        ("SERIAL4_BAUD", 460.0),
        ("RSSI_TYPE", 5.0),
        // Switches: arm on 7, motor emergency stop on 8.
        ("RC7_OPTION", 153.0),
        ("RC8_OPTION", 31.0),
        // DShot600.
        ("MOT_PWM_TYPE", 6.0),
        // Every failsafe lands.
        ("FS_THR_ENABLE", 3.0),
        ("FS_GCS_ENABLE", 5.0),
        ("BATT_FS_LOW_ACT", 1.0),
        ("BATT_FS_CRT_ACT", 1.0),
        ("FS_EKF_ACTION", 1.0),
    ];
    let mut before = Vec::new();
    for (name, value) in wanted {
        let old = list
            .params
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .value;
        before.push((name, old));
        let result = gcs.param_set(1, name.into(), value, false).await.unwrap();
        let ParamSetResult::Done { param } = result else {
            panic!("{name}: {result:?}");
        };
        println!("{name}: {old} -> {}", param.value);
        assert_eq!(param.value, value, "{name}");
    }
    // A fresh read, not the core's own list.
    let ParamResult::Done { list: after } = gcs.params(1, ParamOp::Download).await.unwrap() else {
        panic!("second download failed");
    };
    for (name, value) in wanted {
        let now = after.params.iter().find(|p| p.name == name).unwrap().value;
        assert_eq!(now, value, "{name} read back");
    }
    for (name, old) in before {
        let result = gcs.param_set(1, name.into(), old, false).await.unwrap();
        assert!(
            matches!(&result, ParamSetResult::Done { param } if param.value == old),
            "{name} not put back: {result:?}"
        );
    }
}

/// The radio of the QuickTune test: SITL reads its channels over UDP.
struct TuneRadio {
    socket: std::net::UdpSocket,
    port: u16,
}

impl TuneRadio {
    /// Loiter on the mode switch, the QuickTune switch on 9.
    fn switch(&self, us: u16) {
        self.send(1500, us);
    }

    /// The throttle low, or the vehicle refuses to arm.
    fn on_ground(&self) {
        self.send(1000, 1000);
    }

    #[allow(clippy::unwrap_used)]
    fn send(&self, throttle_us: u16, us: u16) {
        let mut channels = [1500_u16; 16];
        channels[2] = throttle_us;
        channels[4] = 1700;
        channels[6] = 1000;
        channels[7] = 1000;
        channels[8] = us;
        let packet: Vec<u8> = channels.iter().flat_map(|c| c.to_le_bytes()).collect();
        self.socket.send_to(&packet, ("127.0.0.1", self.port)).unwrap();
    }
}

/// Waits for a console message newer than `from` messages that holds `text`.
#[allow(clippy::print_stdout)]
async fn said(gcs: &GcsHandle, from: &mut Vec<String>, text: &str, limit: Duration) {
    let began = Instant::now();
    let mut messages = gcs.subscribe_messages().1;
    let find = |all: &[String]| all.iter().position(|t| t.contains(text));
    loop {
        if let Some(at) = find(from) {
            println!("{:5.1} s  {}", began.elapsed().as_secs_f64(), from[at]);
            from.drain(..=at);
            return;
        }
        let left = limit
            .checked_sub(began.elapsed())
            .unwrap_or_else(|| panic!("no \"{text}\"; got {from:?}"));
        if let Ok(Ok(new)) = timeout(left, messages.recv()).await {
            from.extend(new.into_iter().map(|m| m.text));
        }
    }
}

/// M7.2: installs ArduPilot's QuickTune script the way the app does, then
/// tunes in Loiter, once saved and once put back. The caller gives the
/// downloaded script (no network here) and a fresh card and EEPROM:
///
/// ```sh
/// arducopter --model + --speedup 5 --defaults copter.parm
/// GCS_QUICKTUNE=VTOL-quicktune.lua cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_quicktune
/// ```
///
/// `GCS_QUICKTUNE_OLD=4.5.7.lua` first replaces that one while it runs.
/// `GCS_QUICKTUNE_VERSION=4.5.7` flies the script of that release instead.
/// `GCS_QUICKTUNE_MESSAGES=tune.jsonl` keeps what the vehicle said from the
/// first tune on, for the test of the panel (`tuneMessages.spec.ts`).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a fresh SITL Copter and the downloaded script"]
#[allow(clippy::print_stdout, clippy::unwrap_used, clippy::too_many_lines)]
async fn sitl_quicktune() {
    use gcs_core::quicktune;
    use gcs_types::QuickTuneOffer;

    const GAINS: [&str; 6] = [
        "ATC_RAT_RLL_P",
        "ATC_RAT_RLL_D",
        "ATC_RAT_PIT_P",
        "ATC_RAT_PIT_D",
        "ATC_RAT_YAW_P",
        "ATC_RAT_YAW_D",
    ];
    let script = std::fs::read(std::env::var("GCS_QUICKTUNE").expect("GCS_QUICKTUNE")).unwrap();
    let radio = TuneRadio {
        socket: std::net::UdpSocket::bind("127.0.0.1:0").unwrap(),
        port: tcp_port() - 5760 + 5501,
    };
    radio.on_ground();

    let gcs = start();
    let mut rx = gcs.subscribe();
    let link = gcs.open_link(tcp()).unwrap();
    let ready = |s: &GcsSnapshot| {
        all_connected(s) && first_vehicle(s).is_some_and(|v| !v.stale && v.firmware_version.is_some())
    };
    let snapshot = wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", ready).await;
    // The simulator is newer than the older scripts: this flies them on it.
    let offer = match std::env::var("GCS_QUICKTUNE_VERSION") {
        Ok(version) => quicktune::offer_for(Some(&version)),
        Err(_) => quicktune::offer(first_vehicle(&snapshot).unwrap()),
    };
    println!("{:?}: {offer:?}", snapshot.vehicles[0].firmware_version);
    let QuickTuneOffer::Script { script: offered } = offer else {
        panic!("no script");
    };
    assert!(offered.known && quicktune::is_script(&offered, &script));

    let set = async |name: &str, value: f64| {
        let result = gcs.param_set(1, name.into(), value, false).await.unwrap();
        assert!(
            matches!(&result, gcs_types::ParamSetResult::Done { param } if param.value == value),
            "{name}: {result:?}"
        );
    };
    let names = async || -> Vec<String> {
        match gcs.params(1, ParamOp::Download).await.unwrap() {
            ParamResult::Done { list } => list.params.into_iter().map(|p| p.name).collect(),
            other => panic!("{other:?}"),
        }
    };
    let gains = async || {
        let ParamResult::Done { list } = gcs.params(1, ParamOp::Download).await.unwrap() else {
            panic!("download failed");
        };
        GAINS.map(|g| list.params.iter().find(|p| p.name == g).unwrap().value)
    };

    // Scripting on, and the reboot it needs.
    assert!(!names().await.iter().any(|n| n.starts_with("QUIK_")));
    set("SCR_ENABLE", 1.0).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the reboot", |s| {
        ready(s) && s.vehicles[0].reboots > 0 && !s.vehicles[0].starting
    })
    .await;
    radio.on_ground();

    // A newer script over one that ran: the parameter table can't grow before a reboot.
    if let Ok(old) = std::env::var("GCS_QUICKTUNE_OLD") {
        let mut log = Vec::new();
        let restart_scripts = async || {
            assert_eq!(
                act(&gcs, VehicleAction::RestartScripts).await,
                ActionResult::Accepted
            );
        };
        let loaded = "Quicktune for multicopter loaded";
        let limit = Duration::from_secs(20);
        let old = std::fs::read(old).unwrap();
        assert_eq!(quicktune::install(&gcs, 1, old, false).await.unwrap(), Ok(()));
        restart_scripts().await;
        said(&gcs, &mut log, loaded, limit).await;
        assert_eq!(
            quicktune::install(&gcs, 1, script.clone(), true).await.unwrap(),
            Ok(())
        );
        log.clear();
        restart_scripts().await;
        said(&gcs, &mut log, "Lua: ", limit).await;
        println!("replaced without a reboot: {log:?}");
        let before = rx.borrow().vehicles[0].reboots;
        assert_eq!(act(&gcs, VehicleAction::Reboot).await, ActionResult::Accepted);
        wait_for(&mut rx, DISCOVERY_TIMEOUT, "the second reboot", |s| {
            ready(s) && s.vehicles[0].reboots > before && !s.vehicles[0].starting
        })
        .await;
        radio.on_ground();
        log.clear();
        restart_scripts().await;
        said(&gcs, &mut log, loaded, limit).await;
        println!("after a reboot: {log:?}");
    }

    // The link is lost in the middle: it ends with an error, and a second try works.
    let (first, ()) = tokio::join!(quicktune::install(&gcs, 1, script.clone(), false), async {
        tokio::time::sleep(Duration::from_millis(60)).await;
        gcs.close(link).unwrap();
    });
    println!("link lost: {first:?}");
    assert!(matches!(first, Ok(Err(_))), "{first:?}");
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the vehicle again", ready).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let second = quicktune::install(&gcs, 1, script.clone(), false).await.unwrap();
    println!("second try: {second:?}");
    if second == Err(FileError::Exists) {
        // What the first try left behind.
        assert_eq!(
            quicktune::install(&gcs, 1, script.clone(), true).await.unwrap(),
            Ok(())
        );
    } else {
        assert_eq!(second, Ok(()));
    }
    assert_eq!(
        quicktune::install(&gcs, 1, script, false).await.unwrap(),
        Err(FileError::Exists),
        "never replaced without a yes"
    );

    let mut log = Vec::new();
    assert_eq!(
        act(&gcs, VehicleAction::RestartScripts).await,
        ActionResult::Accepted
    );
    said(
        &gcs,
        &mut log,
        "Quicktune for multicopter loaded",
        Duration::from_secs(20),
    )
    .await;
    let own: Vec<String> = names()
        .await
        .into_iter()
        .filter(|n| n.starts_with("QUIK_"))
        .collect();
    println!("{own:?}");
    assert!(own.iter().any(|n| n == "QUIK_ENABLE"));
    set("QUIK_ENABLE", 1.0).await;
    set("RC9_OPTION", 300.0).await;

    // Fly in Loiter.
    wait_for(&mut rx, Duration::from_secs(90), "a position", |s| {
        first_vehicle(s).is_some_and(|v| {
            v.telemetry.home.is_some() && v.telemetry.ekf.as_ref().is_some_and(|e| e.flags.pos_horiz_abs)
        })
    })
    .await;
    assert_eq!(
        act(&gcs, VehicleAction::SetMode { custom_mode: 4 }).await,
        ActionResult::Accepted
    );
    arm(&gcs).await;
    wait_for(&mut rx, Duration::from_secs(5), "armed", |s| {
        first_vehicle(s).is_some_and(|v| v.armed)
    })
    .await;
    assert_eq!(
        act(&gcs, VehicleAction::Takeoff { alt_rel_m: 20.0 }).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(60), "20 m", |s| alt_rel(s) > 18.5).await;
    radio.switch(1000);
    assert_eq!(
        act(&gcs, VehicleAction::SetMode { custom_mode: 5 }).await,
        ActionResult::Accepted
    );
    tokio::time::sleep(Duration::from_secs(2)).await;

    let before = gains().await;
    // The app's own list, without asking the vehicle.
    let known = async || {
        let ParamResult::Done { list } = gcs.params(1, ParamOp::Get).await.unwrap() else {
            panic!("no list");
        };
        GAINS.map(|g| list.params.iter().find(|p| p.name == g).unwrap().value)
    };
    let mut feed = gcs.subscribe_messages().1;
    let heard = tokio::spawn(async move {
        let mut lines = String::new();
        // Until the switch puts the second tune back.
        while !lines.contains("Tuning: reverted") {
            for m in feed.recv().await.unwrap() {
                lines += &serde_json::to_string(&m).unwrap();
                lines.push('\n');
            }
        }
        lines
    });
    radio.switch(1500);
    said(&gcs, &mut log, "Tuning: starting tune", Duration::from_secs(30)).await;
    said(&gcs, &mut log, "Tuning: DONE", Duration::from_secs(400)).await;
    assert_eq!(
        known().await,
        before,
        "gains are reported only when they are saved"
    );
    radio.switch(2000);
    said(&gcs, &mut log, "Tuning: saved", Duration::from_secs(10)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let reported = known().await;
    let tuned = gains().await;
    println!("before {before:?}\ntuned  {tuned:?}");
    assert_ne!(tuned, before);
    assert_eq!(reported, tuned, "every saved gain was reported");

    // Again, but put back.
    radio.switch(1000);
    tokio::time::sleep(Duration::from_secs(2)).await;
    radio.switch(1500);
    said(&gcs, &mut log, "Tuning: starting tune", Duration::from_secs(30)).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_ne!(gains().await, tuned, "a tune changes the gains at once");
    radio.switch(1000);
    said(&gcs, &mut log, "Tuning: reverted", Duration::from_secs(10)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(gains().await, tuned);
    if let Ok(path) = std::env::var("GCS_QUICKTUNE_MESSAGES") {
        std::fs::write(path, heard.await.unwrap()).unwrap();
    }
    assert_eq!(
        act(&gcs, VehicleAction::EmergencyStop).await,
        ActionResult::Accepted
    );
}

/// The guide's failsafe values land a flying Copter. `GCS_FAILSAFE` picks what
/// is lost: `radio`, `battery`, `position`, `app` (with the default
/// `FS_OPTIONS`, which keeps flying in Loiter), `app-always` (the choice the
/// guide offers), `radio-guided-on` (Guided with the option to fly on) or
/// `radio-guided` (after the guide cleared that option). Each needs a freshly started SITL at normal speed, because
/// the app's heartbeat runs in real time.
///
/// `GCS_FAILSAFE=radio GCS_SITL_CLASS=copter cargo test -p gcs-core --test sitl -- --ignored --nocapture sitl_first_setup_failsafes`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a freshly started SITL Copter"]
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn sitl_first_setup_failsafes() {
    const LOITER: u32 = 5;
    const GUIDED: u32 = 4;
    /// `FS_GCS_TIMEOUT` is 5 s, `BATT_LOW_TIMER` 10 s.
    const REACTION: Duration = Duration::from_secs(20);
    let lost = std::env::var("GCS_FAILSAFE").expect("GCS_FAILSAFE");
    let options = match lost.as_str() {
        "app-always" => 0.0,
        // Bit 2: no radio failsafe in Guided. The guide offers to clear it.
        "radio-guided-on" => 20.0,
        _ => 16.0,
    };
    let (flown, flown_name) = if lost.starts_with("radio-guided") {
        (GUIDED, "GUIDED")
    } else {
        (LOITER, "LOITER")
    };
    let radio = TuneRadio {
        socket: std::net::UdpSocket::bind("127.0.0.1:0").unwrap(),
        port: tcp_port() - 5760 + 5501,
    };
    radio.on_ground();

    let gcs = start();
    let mut rx = gcs.subscribe();
    let link = gcs.open_link(tcp()).unwrap();
    let set = async |name: &str, value: f64, armed: bool| {
        let result = gcs.param_set(1, name.into(), value, armed).await.unwrap();
        assert!(
            matches!(&result, gcs_types::ParamSetResult::Done { .. }),
            "{name}: {result:?}"
        );
    };
    wait_for(&mut rx, Duration::from_secs(90), "a position", |s| {
        first_vehicle(s).is_some_and(|v| {
            v.telemetry.home.is_some() && v.telemetry.ekf.as_ref().is_some_and(|e| e.flags.pos_horiz_abs)
        })
    })
    .await;
    let list = gcs.params(1, ParamOp::Download).await.unwrap();
    assert!(matches!(list, ParamResult::Done { .. }), "{list:?}");
    // As in `failsafes.ts`.
    for (name, value) in [
        ("FS_THR_ENABLE", 3.0),
        ("FS_GCS_ENABLE", 5.0),
        ("BATT_FS_LOW_ACT", 1.0),
        ("BATT_FS_CRT_ACT", 1.0),
        ("FS_EKF_ACTION", 1.0),
        ("FS_OPTIONS", options),
        ("BATT_LOW_VOLT", 10.8),
        ("BATT_CRT_VOLT", 10.0),
    ] {
        set(name, value, false).await;
    }

    assert_eq!(
        act(&gcs, VehicleAction::SetMode { custom_mode: 4 }).await,
        ActionResult::Accepted
    );
    arm(&gcs).await;
    wait_for(&mut rx, Duration::from_secs(5), "armed", |s| {
        first_vehicle(s).is_some_and(|v| v.armed)
    })
    .await;
    assert_eq!(
        act(&gcs, VehicleAction::Takeoff { alt_rel_m: 20.0 }).await,
        ActionResult::Accepted
    );
    wait_for(&mut rx, Duration::from_secs(60), "20 m", |s| alt_rel(s) > 18.5).await;
    radio.switch(1000);
    // The mode switch is read now and picks Loiter; the app's choice comes after it.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        act(&gcs, VehicleAction::SetMode { custom_mode: flown }).await,
        ActionResult::Accepted
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mode = |s: &GcsSnapshot| {
        first_vehicle(s)
            .and_then(|v| v.mode_name.clone())
            .map(|m| m.to_uppercase())
    };
    assert_eq!(mode(&rx.borrow()).as_deref(), Some(flown_name));

    let began = Instant::now();
    match lost.as_str() {
        "radio" | "radio-guided" | "radio-guided-on" => set("SIM_RC_FAIL", 1.0, true).await,
        "battery" => set("SIM_BATT_VOLTAGE", 10.4, true).await,
        "position" => set("SIM_GPS1_ENABLE", 0.0, true).await,
        "app" | "app-always" => {
            gcs.close(link).unwrap();
            tokio::time::sleep(Duration::from_secs(10)).await;
            gcs.open_link(tcp()).unwrap();
            wait_for(&mut rx, DISCOVERY_TIMEOUT, "the vehicle again", |s| {
                all_connected(s) && first_vehicle(s).is_some_and(|v| !v.stale)
            })
            .await;
        }
        other => panic!("unknown GCS_FAILSAFE {other}"),
    }
    if matches!(lost.as_str(), "app" | "radio-guided-on") {
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(mode(&rx.borrow()).as_deref(), Some(flown_name), "keeps flying");
        println!("{lost}: still in {flown_name}");
    } else {
        wait_for(&mut rx, REACTION, "Land", |s| mode(s).as_deref() == Some("LAND")).await;
        println!("{lost}: Land after {:.1} s", began.elapsed().as_secs_f64());
        wait_for(&mut rx, Duration::from_secs(90), "the landing", |s| {
            first_vehicle(s).is_some_and(|v| !v.armed)
        })
        .await;
        println!("{lost}: disarmed after {:.1} s", began.elapsed().as_secs_f64());
    }
    for m in gcs.message_backlog() {
        if m.text.to_lowercase().contains("failsafe") {
            println!("  {}", m.text);
        }
    }
}

/// M7.2: does a Copter with no compass arm in Stabilize? Start SITL with a
/// defaults file holding `COMPASS_ENABLE 0` and `EK3_SRC1_YAW 0` (ADR 0029).
/// Waits until the vehicle arms or 90 s pass, prints the reasons it gave,
/// and disarms.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a SITL Copter started without a compass"]
#[allow(clippy::print_stdout, clippy::unwrap_used)]
async fn sitl_first_setup_no_compass() {
    let gcs = start();
    let mut rx = gcs.subscribe();
    gcs.open_link(tcp()).unwrap();
    wait_for(&mut rx, DISCOVERY_TIMEOUT, "the firmware version", |s| {
        first_vehicle(s).is_some_and(|v| v.firmware_version.is_some())
    })
    .await;
    assert_eq!(param(&gcs, "COMPASS_ENABLE").await, 0.0, "SITL has a compass");

    let started = Instant::now();
    let mut result = act(&gcs, VehicleAction::Arm).await;
    while result != ActionResult::Accepted && started.elapsed() < Duration::from_secs(90) {
        tokio::time::sleep(Duration::from_secs(5)).await;
        result = act(&gcs, VehicleAction::Arm).await;
    }
    println!(
        "arming without a compass: {result:?} after {:?}",
        started.elapsed()
    );
    let mode = first_vehicle(&rx.borrow()).map(|v| v.mode_name.clone());
    println!("mode: {mode:?}");
    for m in gcs.message_backlog() {
        if m.text.contains("rm: ") {
            println!("  {}", m.text);
        }
    }
    if result == ActionResult::Accepted {
        assert_eq!(act(&gcs, VehicleAction::Disarm).await, ActionResult::Accepted);
    }
}
