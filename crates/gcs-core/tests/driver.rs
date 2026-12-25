//! The driver end to end: a fake vehicle on a real TCP socket.

use std::time::Duration;

use gcs_core::{CoreConfig, DriverConfig, GcsHandle};
use gcs_proto::MavlinkVersion;
use gcs_proto::codec::{FrameHeader, decode, encode};
use gcs_proto::dialect::{HEARTBEAT_DATA, MavAutopilot, MavCmd, MavMessage, MavModeFlag, MavState, MavType};
use gcs_proto::frame::FrameSplitter;
use gcs_proto::tlog::TlogReader;
use gcs_types::{GcsSnapshot, LinkConfig, LinkRequest, LinkState, StreamProfile, VehicleClass};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(5);

fn heartbeat(sequence: u8) -> Vec<u8> {
    let message = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 4, // GUIDED
        mavtype: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED,
        system_status: MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    });
    encode(
        FrameHeader {
            system_id: 1,
            component_id: 1,
            sequence,
        },
        &message,
        MavlinkVersion::V2,
    )
    .into_bytes()
}

/// Sends heartbeats at 5 Hz and collects what the GCS sends back.
async fn fake_vehicle(mut socket: TcpStream, received: watch::Sender<Vec<MavMessage>>) {
    let mut splitter = FrameSplitter::new();
    let mut buf = [0u8; 4096];
    let mut beat = tokio::time::interval(Duration::from_millis(200));
    let mut sequence = 0u8;
    loop {
        tokio::select! {
            _ = beat.tick() => {
                if socket.write_all(&heartbeat(sequence)).await.is_err() { return; }
                sequence = sequence.wrapping_add(1);
            }
            n = socket.read(&mut buf) => {
                let Ok(n @ 1..) = n else { return };
                splitter.push(&buf[..n]);
                while let Some(frame) = splitter.next_frame() {
                    if let Ok(message) = decode(&frame) {
                        received.send_modify(|all| all.push(message));
                    }
                }
            }
        }
    }
}

async fn wait_for(rx: &mut watch::Receiver<GcsSnapshot>, what: impl Fn(&GcsSnapshot) -> bool) -> GcsSnapshot {
    timeout(WAIT, rx.wait_for(|s| what(s)))
        .await
        .expect("timed out")
        .expect("core stopped")
        .clone()
}

#[tokio::test]
async fn connects_to_a_tcp_vehicle_and_records_a_tlog() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (received_tx, mut received) = watch::channel(Vec::new());
    let vehicle = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        fake_vehicle(socket, received_tx).await;
    });

    let tlog_dir = std::env::temp_dir().join(format!("gcs-core-test-{}-{port}", std::process::id()));
    let gcs = GcsHandle::spawn(DriverConfig {
        core: CoreConfig::default(),
        tlog_dir: Some(tlog_dir.clone()),
    });
    let mut snapshots = gcs.subscribe();
    let link = gcs
        .open_link(LinkRequest {
            config: LinkConfig::Tcp {
                host: "127.0.0.1".into(),
                port,
            },
            stream_profile: StreamProfile::Normal,
            name: None,
        })
        .unwrap();

    let snapshot = wait_for(&mut snapshots, |s| {
        s.links.first().is_some_and(|l| l.state == LinkState::Connected) && !s.vehicles.is_empty()
    })
    .await;
    let vehicle_info = &snapshot.vehicles[0];
    assert_eq!(vehicle_info.class, VehicleClass::Copter);
    assert_eq!(vehicle_info.mode_name.as_deref(), Some("GUIDED"));
    assert!(vehicle_info.armed);

    // The vehicle hears our heartbeat and the telemetry requests.
    let messages = timeout(
        WAIT,
        received.wait_for(|m| {
            let gcs_heartbeat =
                m.iter().any(|m| matches!(m, MavMessage::HEARTBEAT(h) if h.mavtype == MavType::MAV_TYPE_GCS));
            let interval = m.iter().any(
                |m| matches!(m, MavMessage::COMMAND_LONG(c) if c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL),
            );
            gcs_heartbeat && interval
        }),
    )
    .await
    .expect("timed out")
    .unwrap()
    .clone();
    assert!(!messages.is_empty());

    let tlog_path = wait_for(&mut snapshots, |s| s.tlog.as_ref().is_some_and(|t| t.bytes > 0.0))
        .await
        .tlog
        .unwrap()
        .path;

    // Kill the vehicle: the link is lost, then retried.
    vehicle.abort();
    let _ = vehicle.await;
    wait_for(&mut snapshots, |s| {
        s.links
            .first()
            .is_some_and(|l| matches!(l.state, LinkState::LinkLost | LinkState::Reconnecting))
    })
    .await;

    // Closing the last link ends the session and closes the log.
    gcs.close(link).unwrap();
    wait_for(&mut snapshots, |s| s.links.is_empty() && s.tlog.is_none()).await;

    let file = std::fs::File::open(&tlog_path).unwrap();
    let records: Vec<_> = TlogReader::new(std::io::BufReader::new(file))
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        records.iter().any(|r| r.frame.system_id() == 1),
        "vehicle frames recorded"
    );
    assert!(
        records.iter().any(|r| r.frame.system_id() == 255),
        "our own frames recorded"
    );
    std::fs::remove_dir_all(&tlog_dir).unwrap();
}

#[tokio::test]
async fn replays_a_tlog_through_the_driver() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plane.tlog");
    let gcs = GcsHandle::spawn(DriverConfig {
        core: CoreConfig::default(),
        tlog_dir: None,
    });
    let mut snapshots = gcs.subscribe();
    gcs.open_link(LinkRequest {
        config: LinkConfig::Replay {
            path: path.to_string_lossy().into_owned(),
            speed: 50.0,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    })
    .unwrap();
    let snapshot = wait_for(&mut snapshots, |s| {
        s.vehicles.first().is_some_and(|v| v.class == VehicleClass::Plane)
    })
    .await;
    assert_eq!(snapshot.links[0].name, "Replay plane.tlog");
    // At the end of the log the link stops for good, without reconnecting.
    let ended = wait_for(&mut snapshots, |s| s.links[0].state == LinkState::Disconnected).await;
    assert_eq!(ended.links[0].error.as_deref(), Some("end of log"));
    assert_eq!(ended.links[0].retry_in_ms, None);
}

#[tokio::test]
async fn nobody_is_woken_while_nothing_changes() {
    let gcs = GcsHandle::spawn(DriverConfig {
        core: CoreConfig::default(),
        tlog_dir: None,
    });
    let snapshots = gcs.subscribe();
    // Several times the publish interval.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!snapshots.has_changed().unwrap());
}
