//! Scenario tests for the core: synthetic frames, a hand-driven clock.

use super::*;
use crate::file_transfer::tests::FakeDisk;
use crate::ftp::Opcode;
use gcs_proto::dialect::{
    COMMAND_LONG_DATA, EKF_STATUS_REPORT_DATA, EkfStatusFlags, MAG_CAL_PROGRESS_DATA, MAG_CAL_REPORT_DATA,
    MagCalStatus, MavParamType, PARAM_VALUE_DATA, RADIO_STATUS_DATA, SYSTEM_TIME_DATA,
};
use gcs_types::{AccelPose, AccelStage, CompassStage, LinkState, StreamProfile};
use gcs_types::{FileChange, FileTask, UpdateBlocker, VehicleLog};
use mavlink::MessageData;

const TCP: LinkId = 1;
const UDP: LinkId = 2;
const OUT: LinkId = 9;

struct Vehicle {
    sequence: u8,
    mav_type: MavType,
    custom_mode: u32,
    armed: bool,
}

impl Vehicle {
    fn copter() -> Self {
        Self {
            sequence: 0,
            mav_type: MavType::MAV_TYPE_QUADROTOR,
            custom_mode: 0,
            armed: false,
        }
    }

    fn frame(&mut self, message: MavMessage) -> RawFrame {
        let header = FrameHeader {
            system_id: 1,
            component_id: 1,
            sequence: self.sequence,
        };
        self.sequence = self.sequence.wrapping_add(1);
        encode(header, &message, MavlinkVersion::V2)
    }

    fn heartbeat(&mut self) -> RawFrame {
        self.frame(MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: self.custom_mode,
            mavtype: self.mav_type,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: if self.armed {
                MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
            } else {
                MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
            },
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        }))
    }

    fn ack(&mut self, command: MavCmd, result: MavResult) -> RawFrame {
        self.frame(MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {
            command,
            result,
            ..Default::default()
        }))
    }
}

fn tcp_request() -> LinkRequest {
    LinkRequest {
        config: LinkConfig::Tcp {
            host: "127.0.0.1".into(),
            port: 5760,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    }
}

fn udp_request() -> LinkRequest {
    LinkRequest {
        config: LinkConfig::UdpListen {
            bind_host: "0.0.0.0".into(),
            port: 14550,
        },
        stream_profile: StreamProfile::Normal,
        name: None,
    }
}

fn rx(id: LinkId, frames: Vec<RawFrame>) -> Input {
    let bytes = frames.iter().map(|f| f.bytes().len()).sum();
    Input::Received {
        id,
        bytes,
        crc_errors: 0,
        frames,
    }
}

fn sent(actions: &[Action], id: LinkId) -> Vec<MavMessage> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Send { id: to, frame } if *to == id => decode(frame).ok(),
            _ => None,
        })
        .collect()
}

fn commands(actions: &[Action], id: LinkId) -> Vec<COMMAND_LONG_DATA> {
    sent(actions, id)
        .into_iter()
        .filter_map(|m| match m {
            MavMessage::COMMAND_LONG(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn link_state(core: &Core, id: LinkId, now: Instant) -> LinkState {
    core.snapshot(now)
        .links
        .iter()
        .find(|l| l.id == id)
        .map(|l| l.state)
        .unwrap()
}

fn connected_core(t0: Instant) -> (Core, Vehicle) {
    let mut core = Core::new(CoreConfig::default());
    core.handle(
        Input::OpenLink {
            id: TCP,
            request: tcp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: TCP }, t0);
    let mut v = Vehicle::copter();
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    (core, v)
}

#[test]
fn a_heartbeat_connects_the_link_and_starts_requests() {
    let t0 = Instant::now();
    let mut core = Core::new(CoreConfig::default());
    let actions = core.handle(
        Input::OpenLink {
            id: TCP,
            request: tcp_request(),
        },
        t0,
    );
    assert_eq!(
        actions,
        vec![Action::Open {
            id: TCP,
            config: tcp_request().config
        }]
    );
    core.handle(Input::Opened { id: TCP }, t0);
    assert_eq!(link_state(&core, TCP, t0), LinkState::AwaitingHeartbeat);

    let mut v = Vehicle::copter();
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(link_state(&core, TCP, t0), LinkState::Connected);
    let cmds = commands(&actions, TCP);
    // AUTOPILOT_VERSION, then the first telemetry interval on this link.
    assert_eq!(cmds[0].command, MavCmd::MAV_CMD_REQUEST_MESSAGE);
    assert_eq!(cmds[0].param1, 148.0);
    assert_eq!(cmds[1].command, MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL);
    assert_eq!(cmds[1].param1, gcs_proto::dialect::ATTITUDE_DATA::ID as f32);
    assert!(
        cmds.iter()
            .all(|c| c.target_system == 1 && c.target_component == 1)
    );
    // Everything sent is also recorded, and the vehicle's frame too.
    assert_eq!(
        actions
            .iter()
            .filter(|a| matches!(a, Action::Record { .. }))
            .count(),
        3
    );

    let snap = core.snapshot(t0);
    assert_eq!(snap.vehicles.len(), 1);
    assert_eq!(snap.vehicles[0].mode_name.as_deref(), Some("STABILIZE"));
    assert_eq!(snap.links[0].vehicle_sysids, vec![1]);
}

#[test]
fn sends_gcs_heartbeats_once_a_second_on_open_links() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let beats = |actions: &[Action]| {
        sent(actions, TCP)
            .into_iter()
            .filter(|m| matches!(m, MavMessage::HEARTBEAT(h) if h.mavtype == MavType::MAV_TYPE_GCS))
            .count()
    };
    assert_eq!(beats(&core.handle(Input::Tick, t0)), 1);
    assert_eq!(
        beats(&core.handle(Input::Tick, t0 + Duration::from_millis(500))),
        0
    );
    let actions = core.handle(Input::Tick, t0 + Duration::from_millis(1000));
    assert_eq!(beats(&actions), 1);
    let Some(Action::Send { frame, .. }) = actions.iter().find(|a| matches!(a, Action::Send { .. })) else {
        panic!()
    };
    assert_eq!((frame.system_id(), frame.component_id()), (255, GCS_COMPONENT_ID));
}

#[test]
fn walks_the_interval_requests_on_acks() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    // ACK for AUTOPILOT_VERSION request, then for the first interval.
    core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_REQUEST_MESSAGE, MavResult::MAV_RESULT_ACCEPTED)],
        ),
        t0,
    );
    let actions = core.handle(
        rx(
            TCP,
            vec![v.ack(
                MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
                MavResult::MAV_RESULT_ACCEPTED,
            )],
        ),
        t0,
    );
    let cmds = commands(&actions, TCP);
    assert_eq!(cmds.len(), 1);
    assert_eq!(
        cmds[0].param1,
        gcs_proto::dialect::GLOBAL_POSITION_INT_DATA::ID as f32
    );
}

/// Acks every interval request until the queue is empty; returns the
/// `(message id, interval µs)` pairs sent, in order.
fn drain_intervals(core: &mut Core, v: &mut Vehicle, first: Vec<Action>, now: Instant) -> Vec<(u32, f32)> {
    let mut sent = Vec::new();
    let mut actions = first;
    loop {
        let cmds: Vec<_> = commands(&actions, TCP)
            .into_iter()
            .filter(|c| c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL)
            .collect();
        let Some(c) = cmds.first() else { return sent };
        sent.push((c.param1 as u32, c.param2));
        actions = core.handle(
            rx(
                TCP,
                vec![v.ack(
                    MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
                    MavResult::MAV_RESULT_ACCEPTED,
                )],
            ),
            now,
        );
    }
}

#[test]
fn sensor_streams_follow_the_sensor_pages() {
    use gcs_proto::dialect::{ATTITUDE_DATA, GPS2_RAW_DATA, RAW_IMU_DATA};
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_REQUEST_MESSAGE, MavResult::MAV_RESULT_ACCEPTED)],
        ),
        t0,
    );
    // Opened while the profile is still going out: it waits its turn.
    let opened = core.handle(
        Input::PageStreams {
            system_id: 1,
            group: StreamGroup::Sensors,
            enabled: true,
        },
        t0,
    );
    assert!(
        commands(&opened, TCP).is_empty(),
        "one interval request at a time"
    );
    let first = core.handle(
        rx(
            TCP,
            vec![v.ack(
                MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
                MavResult::MAV_RESULT_ACCEPTED,
            )],
        ),
        t0,
    );
    let sent = drain_intervals(&mut core, &mut v, first, t0);
    assert_eq!(sent.last().copied(), Some((GPS2_RAW_DATA::ID, 500_000.0)));
    assert!(sent.contains(&(RAW_IMU_DATA::ID, 200_000.0)));

    // A reconnect requests them again with the profile.
    let t3 = t0 + Duration::from_secs(3);
    core.handle(Input::Tick, t3);
    let back = core.handle(rx(TCP, vec![v.heartbeat()]), t3);
    let again = drain_intervals(&mut core, &mut v, back, t3);
    assert_eq!(again.first().map(|r| r.0), Some(ATTITUDE_DATA::ID));
    assert!(again.contains(&(RAW_IMU_DATA::ID, 200_000.0)));

    // Closed: back to the vehicle's default rate (interval 0), once.
    let closed = core.handle(
        Input::PageStreams {
            system_id: 1,
            group: StreamGroup::Sensors,
            enabled: false,
        },
        t3,
    );
    let reset = drain_intervals(&mut core, &mut v, closed, t3);
    assert_eq!(reset.len(), 4);
    assert!(reset.iter().all(|(_, us)| *us == 0.0));
    let twice = core.handle(
        Input::PageStreams {
            system_id: 1,
            group: StreamGroup::Sensors,
            enabled: false,
        },
        t3,
    );
    assert!(commands(&twice, TCP).is_empty());
}

#[test]
fn falls_back_to_request_data_stream_when_unsupported() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let actions = core.handle(
        rx(
            TCP,
            vec![v.ack(
                MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
                MavResult::MAV_RESULT_UNSUPPORTED,
            )],
        ),
        t0,
    );
    let fallback = sent(&actions, TCP)
        .into_iter()
        .find(|m| m.message_name() == "REQUEST_DATA_STREAM");
    assert_eq!(fallback, Some(legacy_stream_request(1, 1, 4)));
    assert_eq!(
        core.snapshot(t0).warnings,
        vec![GcsWarning::StreamRatesFallback {
            link: TCP,
            system_id: 1
        }]
    );
}

#[test]
fn detects_link_loss_and_rerequests_on_recovery() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let t3 = t0 + Duration::from_secs(3);
    core.handle(Input::Tick, t3);
    assert_eq!(link_state(&core, TCP, t3), LinkState::LinkLost);
    assert!(core.snapshot(t3).vehicles[0].stale);

    let t5 = t0 + Duration::from_secs(5);
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t5);
    assert_eq!(link_state(&core, TCP, t5), LinkState::Connected);
    let cmds = commands(&actions, TCP);
    assert_eq!(
        cmds.len(),
        2,
        "which board it is and the rates, again after the gap"
    );
    assert_eq!(cmds[0].command, MavCmd::MAV_CMD_REQUEST_MESSAGE);
    assert_eq!(cmds[1].command, MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL);
}

#[test]
fn reconnects_a_failed_transport() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    core.handle(
        Input::Failed {
            id: TCP,
            error: "connection reset".into(),
        },
        t0,
    );
    let snap = core.snapshot(t0);
    assert_eq!(snap.links[0].state, LinkState::Reconnecting);
    assert_eq!(snap.links[0].error.as_deref(), Some("connection reset"));
    assert_eq!(snap.links[0].retry_in_ms, Some(500));
    let actions = core.handle(Input::Tick, t0 + Duration::from_millis(500));
    assert!(actions.contains(&Action::Open {
        id: TCP,
        config: tcp_request().config
    }));
}

#[test]
fn two_links_make_one_vehicle_and_no_duplicate_records() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    core.handle(
        Input::OpenLink {
            id: UDP,
            request: udp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: UDP }, t0);
    let heartbeat = v.heartbeat();
    let first = core.handle(rx(TCP, vec![heartbeat.clone()]), t0);
    let second = core.handle(rx(UDP, vec![heartbeat]), t0 + Duration::from_millis(50));
    let records = |a: &[Action]| {
        a.iter()
            .filter(|x| matches!(x, Action::Record { frame } if frame.system_id() == 1))
            .count()
    };
    assert_eq!(records(&first), 1);
    assert_eq!(records(&second), 0, "the copy from the second link is dropped");
    // …but it still keeps the second link alive, and requests rates there.
    assert_eq!(link_state(&core, UDP, t0), LinkState::Connected);
    assert_eq!(
        commands(&second, UDP)[0].command,
        MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL
    );
    let snap = core.snapshot(t0 + Duration::from_millis(50));
    assert_eq!(snap.vehicles.len(), 1);
    assert_eq!(snap.vehicles[0].links.len(), 2);
}

#[test]
fn forwards_to_outputs_and_routes_replies_back() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    core.handle(
        Input::AddOutput {
            id: OUT,
            config: OutputConfig::UdpSend {
                host: "127.0.0.1".into(),
                port: 14551,
            },
        },
        t0,
    );
    core.handle(Input::Opened { id: OUT }, t0);
    let frame = v.heartbeat();
    let actions = core.handle(rx(TCP, vec![frame.clone()]), t0);
    assert!(actions.contains(&Action::Send { id: OUT, frame }));

    // QGC (sysid 255) sends a command to vehicle 1 through the output.
    let command = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: 1,
        target_component: 1,
        command: MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
        ..Default::default()
    });
    let from_qgc = encode(
        FrameHeader {
            system_id: 255,
            component_id: 190,
            sequence: 0,
        },
        &command,
        MavlinkVersion::V2,
    );
    let actions = core.handle(rx(OUT, vec![from_qgc.clone()]), t0);
    assert_eq!(
        actions,
        vec![Action::Send {
            id: TCP,
            frame: from_qgc
        }]
    );
    assert_eq!(core.snapshot(t0).outputs[0].rx_frames, 1.0);
}

#[test]
fn warns_about_another_gcs_with_our_system_id() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let other_gcs = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        mavtype: MavType::MAV_TYPE_GCS,
        autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
        ..Default::default()
    });
    let frame = encode(
        FrameHeader {
            system_id: 255,
            component_id: 190,
            sequence: 0,
        },
        &other_gcs,
        MavlinkVersion::V2,
    );
    core.handle(rx(TCP, vec![frame]), t0);
    assert_eq!(
        core.snapshot(t0).warnings,
        vec![GcsWarning::DuplicateGcsSystemId {
            link: TCP,
            system_id: 255
        }]
    );
    assert_eq!(core.snapshot(t0).vehicles.len(), 1, "a GCS is never a vehicle");
}

#[test]
fn identifies_a_quadplane_through_q_enable() {
    let t0 = Instant::now();
    let mut core = Core::new(CoreConfig::default());
    core.handle(
        Input::OpenLink {
            id: TCP,
            request: tcp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: TCP }, t0);
    let mut v = Vehicle {
        sequence: 0,
        mav_type: MavType::MAV_TYPE_FIXED_WING,
        custom_mode: 19,
        armed: false,
    };
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(core.vehicle_class(1), Some(VehicleClass::Plane));

    let actions = core.handle(Input::Tick, t0);
    let asked = sent(&actions, TCP).into_iter().any(|m| {
        matches!(m, MavMessage::PARAM_REQUEST_READ(r) if r.param_id.to_str() == Ok("Q_ENABLE") && r.param_index == -1)
    });
    assert!(asked);

    let value = MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
        param_value: 1.0,
        param_count: 1000,
        param_index: 500,
        param_id: CharArray::from("Q_ENABLE"),
        param_type: MavParamType::MAV_PARAM_TYPE_INT8,
    });
    core.handle(rx(TCP, vec![v.frame(value)]), t0);
    assert_eq!(core.vehicle_class(1), Some(VehicleClass::QuadPlane));
    assert_eq!(
        core.snapshot(t0).vehicles[0].mode_name.as_deref(),
        Some("QLOITER")
    );
}

#[test]
fn rerequests_rates_after_a_reboot() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let time = |ms| {
        MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
            time_unix_usec: 0,
            time_boot_ms: ms,
        })
    };
    core.handle(rx(TCP, vec![v.frame(time(90_000))]), t0);
    let actions = core.handle(rx(TCP, vec![v.frame(time(1_200))]), t0);
    assert_eq!(
        commands(&actions, TCP)[0].command,
        MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL
    );
}

/// The board may have been swapped behind a radio: its ID counts only until
/// the restart, and is asked for again.
#[test]
fn a_reboot_asks_again_which_board_it_is() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let version = |uid| {
        MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
            uid,
            ..Default::default()
        })
    };
    core.handle(rx(TCP, vec![v.frame(version(1))]), t0);
    let first = core.snapshot(t0).vehicles[0].unique_id.clone();
    assert!(first.is_some());

    let (before, after) = (clock(&mut v, 90_000), clock(&mut v, 1_200));
    core.handle(rx(TCP, vec![before, after]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].unique_id, None);

    core.handle(rx(TCP, vec![v.frame(version(2))]), t0);
    let second = core.snapshot(t0).vehicles[0].unique_id.clone();
    assert!(second.is_some() && second != first);
}

/// A board that was on for longer than the first one shows no reboot.
#[test]
fn a_long_silence_asks_again_which_board_it_is() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let version = |uid| {
        MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
            uid,
            ..Default::default()
        })
    };
    core.handle(rx(TCP, vec![v.frame(version(1))]), t0);
    let first = core.snapshot(t0).vehicles[0].unique_id.clone();

    // A camera with the same system ID is not the board.
    let camera = FrameHeader {
        system_id: 1,
        component_id: 100,
        sequence: 0,
    };
    let answer = encode(camera, &version(9), MavlinkVersion::V2);
    core.handle(rx(TCP, vec![answer]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].unique_id, first);

    let t1 = t0 + Duration::from_secs(20);
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t1);
    assert!(
        commands(&actions, TCP)
            .iter()
            .any(|c| c.command == MavCmd::MAV_CMD_REQUEST_MESSAGE)
    );
    // The same board: nothing changes. Another one: as after a restart.
    core.handle(rx(TCP, vec![v.frame(version(1))]), t1);
    let before = core.snapshot(t1).vehicles[0].clone();
    assert_eq!(before.reboots, 0);
    core.handle(rx(TCP, vec![v.frame(version(2))]), t1);
    let now = core.snapshot(t1).vehicles[0].clone();
    assert_eq!(now.reboots, 1);
    assert!(now.unique_id.is_some() && now.unique_id != first);
    assert!(!crate::quicktune::same_board(&before, &now));
}

/// Behind a radio the link stays connected, and a restarted vehicle may send
/// nothing but heartbeats: no `SYSTEM_TIME` tells of the reboot.
#[test]
fn rerequests_rates_when_only_heartbeats_are_left() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let ack = v.ack(MavCmd::MAV_CMD_REQUEST_MESSAGE, MavResult::MAV_RESULT_ACCEPTED);
    core.handle(rx(TCP, vec![ack]), t0);
    let ack = v.ack(
        MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        MavResult::MAV_RESULT_ACCEPTED,
    );
    let first = core.handle(rx(TCP, vec![ack]), t0);
    let set = drain_intervals(&mut core, &mut v, first, t0);

    let mut asked = None;
    for second in 1..=15 {
        let now = t0 + Duration::from_secs(second);
        core.handle(rx(TCP, vec![v.heartbeat()]), now);
        let actions = core.handle(Input::Tick, now);
        if !commands(&actions, TCP).is_empty() {
            asked = Some((second, actions, now));
            break;
        }
    }
    let (second, actions, now) = asked.expect("requested again");
    assert_eq!(second, 10);
    let again = drain_intervals(&mut core, &mut v, actions, now);
    assert_eq!(again[0].0, gcs_proto::dialect::ATTITUDE_DATA::ID);
    assert_eq!(again[1..], set[..], "the whole profile");
}

/// The link is lost and comes back while a request is unanswered: the old
/// request's timeout must not send the new sequence to `REQUEST_DATA_STREAM`.
#[test]
fn an_old_request_does_not_time_out_a_new_sequence() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    for ms in [1500, 3000] {
        core.handle(Input::Tick, at(ms));
    }
    assert_eq!(link_state(&core, TCP, at(3000)), LinkState::LinkLost);
    core.handle(rx(TCP, vec![v.heartbeat()]), at(4200));
    core.handle(Input::Tick, at(4500));
    assert_eq!(core.snapshot(at(4500)).warnings, vec![]);
}

#[test]
fn a_fallback_warning_goes_when_intervals_work_after_all() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let answer = |v: &mut Vehicle, result| v.ack(MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL, result);
    let refused = answer(&mut v, MavResult::MAV_RESULT_UNSUPPORTED);
    core.handle(rx(TCP, vec![refused]), t0);
    assert_eq!(core.snapshot(t0).warnings.len(), 1);
    // Nothing comes, so the intervals are tried again.
    let mut now = t0;
    for second in 1..=10 {
        now = t0 + Duration::from_secs(second);
        core.handle(rx(TCP, vec![v.heartbeat()]), now);
        core.handle(Input::Tick, now);
    }
    let accepted = answer(&mut v, MavResult::MAV_RESULT_ACCEPTED);
    core.handle(rx(TCP, vec![accepted]), now);
    assert_eq!(core.snapshot(now).warnings, vec![]);
}

/// The first `SYSTEM_TIME` after an unseen reboot would drop the hold.
#[test]
fn rates_are_not_requested_again_during_a_motor_test() {
    let t0 = Instant::now();
    let (mut core, mut v) = holding(t0);
    let mut now = t0;
    let mut intervals = |core: &mut Core, v: &mut Vehicle, tenths: std::ops::Range<u64>, held: bool| {
        let mut sent = 0;
        for n in tenths {
            now = t0 + Duration::from_millis(n * 100);
            if held {
                act(core, renew(2, 10.0), now);
            }
            for command in [
                MavCmd::MAV_CMD_DO_MOTOR_TEST,
                MavCmd::MAV_CMD_REQUEST_MESSAGE,
                MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
            ] {
                let ack = v.ack(command, MavResult::MAV_RESULT_ACCEPTED);
                core.handle(rx(TCP, vec![ack]), now);
            }
            core.handle(rx(TCP, vec![v.heartbeat()]), now);
            let actions = core.handle(Input::Tick, now);
            sent += commands(&actions, TCP)
                .iter()
                .filter(|c| c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL)
                .count();
        }
        sent
    };
    assert_eq!(
        intervals(&mut core, &mut v, 1..200, true),
        0,
        "20 s of a motor test"
    );
    act(
        &mut core,
        VehicleAction::MotorTestStop,
        t0 + Duration::from_secs(20),
    );
    assert!(
        intervals(&mut core, &mut v, 200..220, false) > 0,
        "right after it"
    );
}

#[test]
fn a_vehicle_that_is_not_heard_is_not_asked_for_rates() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    for command in [
        MavCmd::MAV_CMD_REQUEST_MESSAGE,
        MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
    ] {
        let ack = v.ack(command, MavResult::MAV_RESULT_ACCEPTED);
        let actions = core.handle(rx(TCP, vec![ack]), t0);
        drain_intervals(&mut core, &mut v, actions, t0);
    }
    for second in 1..=90 {
        let actions = core.handle(Input::Tick, t0 + Duration::from_secs(second));
        assert_eq!(commands(&actions, TCP), vec![], "after {second} s");
    }
}

#[test]
fn reads_radio_status_and_closes_cleanly() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let radio = MavMessage::RADIO_STATUS(RADIO_STATUS_DATA {
        rssi: 200,
        remrssi: 190,
        ..Default::default()
    });
    // SiK radios report as system 51, component 68.
    let frame = encode(
        FrameHeader {
            system_id: 51,
            component_id: 68,
            sequence: 0,
        },
        &radio,
        MavlinkVersion::V1,
    );
    core.handle(rx(TCP, vec![frame]), t0);
    let snap = core.snapshot(t0);
    assert_eq!(snap.links[0].stats.radio.as_ref().unwrap().rssi_raw, Some(200));
    assert_eq!(snap.vehicles.len(), 1, "a radio is not a vehicle");

    let actions = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(actions, vec![Action::Close { id: TCP }]);
    let snap = core.snapshot(t0);
    assert!(snap.links.is_empty() && snap.vehicles.is_empty());
    assert!(core.is_idle());
}

#[test]
fn names_links_readably() {
    assert_eq!(default_link_name(&tcp_request().config), "TCP 127.0.0.1:5760");
    assert_eq!(
        default_link_name(&LinkConfig::Serial {
            port: "/dev/cu.usbmodem1101".into(),
            baud: 115_200
        }),
        "cu.usbmodem1101 · 115200"
    );
    assert_eq!(default_link_name(&udp_request().config), "UDP :14550");
}

// ---- pilot actions, telemetry and messages ---------------------------------

fn act(core: &mut Core, action: VehicleAction, t: Instant) -> Vec<Action> {
    core.handle(
        Input::VehicleAction {
            request_id: 42,
            system_id: 1,
            action,
        },
        t,
    )
}

fn done(actions: &[Action]) -> Option<ActionResult> {
    actions.iter().find_map(|a| match a {
        Action::ActionDone {
            request_id: 42,
            result,
        } => Some(result.clone()),
        _ => None,
    })
}

fn armed_copter(t0: Instant) -> (Core, Vehicle) {
    let (mut core, mut v) = connected_core(t0);
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    (core, v)
}

#[test]
fn copter_takeoff_sets_guided_then_takes_off() {
    let t0 = Instant::now();
    let (mut core, mut v) = armed_copter(t0);
    let out = act(&mut core, VehicleAction::Takeoff { alt_rel_m: 20.0 }, t0);
    let cmds = commands(&out, TCP);
    assert_eq!(cmds.len(), 1, "one step at a time");
    assert_eq!(
        (cmds[0].command, cmds[0].param2),
        (MavCmd::MAV_CMD_DO_SET_MODE, 4.0)
    );
    assert_eq!(done(&out), None);

    let out = core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_DO_SET_MODE, MavResult::MAV_RESULT_ACCEPTED)],
        ),
        t0,
    );
    let cmds = commands(&out, TCP);
    assert_eq!(
        (cmds[0].command, cmds[0].param7),
        (MavCmd::MAV_CMD_NAV_TAKEOFF, 20.0)
    );

    let out = core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_NAV_TAKEOFF, MavResult::MAV_RESULT_ACCEPTED)],
        ),
        t0,
    );
    assert_eq!(done(&out), Some(ActionResult::Accepted));
}

fn hold(motor: u8, throttle_pct: f32) -> VehicleAction {
    VehicleAction::MotorTestHold {
        motor,
        count: 1,
        throttle_pct,
    }
}

fn renew(motor: u8, throttle_pct: f32) -> VehicleAction {
    VehicleAction::MotorTestUpdate {
        motor,
        count: 1,
        throttle_pct,
    }
}

const fn unavailable(reason: ActionUnavailable) -> Option<ActionResult> {
    Some(ActionResult::Unavailable { reason })
}

/// `(motor, throttle, timeout)` of the motor tests sent.
fn motor_tests(actions: &[Action]) -> Vec<(f32, f32, f32)> {
    commands(actions, TCP)
        .iter()
        .filter(|c| c.command == MavCmd::MAV_CMD_DO_MOTOR_TEST)
        .map(|c| (c.param1, c.param3, c.param4))
        .collect()
}

const STOP: (f32, f32, f32) = (1.0, 0.0, 0.0);

fn text(v: &mut Vehicle, text: &str) -> RawFrame {
    use gcs_proto::dialect::{MavSeverity, STATUSTEXT_DATA};
    v.frame(MavMessage::STATUSTEXT(STATUSTEXT_DATA {
        severity: MavSeverity::MAV_SEVERITY_INFO,
        text: CharArray::from(text),
        id: 0,
        chunk_seq: 0,
    }))
}

/// A core holding motor 2 at 10 %, accepted by the vehicle, which reports
/// itself armed for it.
fn holding(t0: Instant) -> (Core, Vehicle) {
    let (mut core, mut v) = connected_core(t0);
    let out = act(&mut core, hold(2, 10.0), t0);
    assert_eq!(motor_tests(&out), [(2.0, 10.0, 1.5)]);
    let accepted = v.ack(MavCmd::MAV_CMD_DO_MOTOR_TEST, MavResult::MAV_RESULT_ACCEPTED);
    let out = core.handle(rx(TCP, vec![accepted]), t0);
    assert_eq!(done(&out), Some(ActionResult::Accepted));
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    (core, v)
}

/// Ticks for `n` × 100 ms without renewing; every motor test sent.
fn idle(core: &mut Core, from: Instant, n: u32) -> Vec<(f32, f32, f32)> {
    (1..=n)
        .flat_map(|i| motor_tests(&core.handle(Input::Tick, from + Duration::from_millis(100) * i)))
        .collect()
}

#[test]
fn a_motor_hold_is_kept_alive_until_it_is_stopped() {
    let t0 = Instant::now();
    let (mut core, _) = holding(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    assert_eq!(idle(&mut core, t0, 5), [(2.0, 10.0, 1.5); 2]);
    // Another motor goes out at once; a second start is refused.
    let out = act(&mut core, renew(3, 12.0), at(700));
    assert_eq!(done(&out), Some(ActionResult::Accepted));
    // The motor before first goes to 0 %: a test leaves the others as they are.
    assert_eq!(motor_tests(&out), [(2.0, 0.0, 1.5)]);
    assert_eq!(idle(&mut core, at(700), 2), [(2.0, 0.0, 1.5), (3.0, 12.0, 1.5)]);
    let out = act(&mut core, hold(1, 10.0), at(950));
    assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestRunning));
    let out = act(&mut core, renew(3, 101.0), at(950));
    assert_eq!(done(&out), unavailable(ActionUnavailable::OutOfRange));

    let out = act(&mut core, VehicleAction::MotorTestStop, at(1000));
    assert_eq!(motor_tests(&out), [STOP]);
    assert_eq!(done(&out), Some(ActionResult::Accepted));
    // Pressed again: the first stop may be lost (ADR 0024).
    let again = act(&mut core, VehicleAction::MotorTestStop, at(1010));
    assert_eq!(motor_tests(&again), [STOP]);
    assert_eq!(idle(&mut core, at(1000), 40), []);
    // No motor can run any more: a stop would only start a test with no time.
    let late = act(&mut core, VehicleAction::MotorTestStop, at(3500));
    assert!(motor_tests(&late).is_empty());
    assert_eq!(done(&late), Some(ActionResult::Accepted));
}

/// Received over ELRS: damaged data with a valid checksum that reads as a
/// heartbeat of system 0 with a generic autopilot (the signature is garbage).
fn heartbeat_from_nobody() -> RawFrame {
    const BYTES: [u8; 26] = [
        0xfd, 0x01, 0x01, 0xc1, 0, 0, 0, 0, 0, 0, 0xd3, 0x16, 0x81, 0x38, 0x3c, 0x2c, 0x90, 0x39, 0x53, 0x64,
        0x4d, 0x3a, 0, 0, 0, 0,
    ];
    let frame = RawFrame::parse(&BYTES).unwrap();
    assert!(matches!(decode(&frame), Ok(MavMessage::HEARTBEAT(_))));
    frame
}

#[test]
fn a_heartbeat_from_system_0_is_no_vehicle_and_leaves_a_motor_hold_alone() {
    let t0 = Instant::now();
    let (mut core, _) = holding(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    let out = core.handle(rx(TCP, vec![heartbeat_from_nobody()]), at(50));
    // Kept in the log, answered with nothing.
    assert!(matches!(out[..], [Action::Record { .. }]), "{out:?}");
    let vehicles: Vec<u8> = core
        .snapshot(at(50))
        .vehicles
        .iter()
        .map(|v| v.system_id)
        .collect();
    assert_eq!(vehicles, [1]);
    assert_eq!(
        done(&act(&mut core, renew(2, 10.0), at(60))),
        Some(ActionResult::Accepted)
    );
}

#[test]
fn a_heartbeat_from_system_0_does_not_connect_a_link() {
    let t0 = Instant::now();
    let mut core = Core::new(CoreConfig::default());
    core.handle(
        Input::OpenLink {
            id: TCP,
            request: tcp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: TCP }, t0);
    core.handle(rx(TCP, vec![heartbeat_from_nobody()]), t0);
    assert_eq!(link_state(&core, TCP, t0), LinkState::AwaitingHeartbeat);
    assert!(core.snapshot(t0).vehicles.is_empty());
}

/// The three ways the pilot stops a motor.
const STOPS: [VehicleAction; 3] = [
    VehicleAction::MotorTestStop,
    VehicleAction::Disarm,
    VehicleAction::EmergencyStop,
];

fn motor_tests_on(actions: &[Action], link: LinkId) -> Vec<(f32, f32, f32)> {
    commands(actions, link)
        .iter()
        .filter(|c| c.command == MavCmd::MAV_CMD_DO_MOTOR_TEST)
        .map(|c| (c.param1, c.param3, c.param4))
        .collect()
}

#[test]
fn a_motor_is_stopped_after_the_vehicle_went_unheard() {
    for stop in STOPS {
        let t0 = Instant::now();
        let (mut core, _) = holding(t0);
        let at = |ms| t0 + Duration::from_millis(ms);
        // The page renews all the time; nothing comes from the vehicle.
        let mut last_sent = 0;
        for ms in (100..=1900).step_by(100) {
            let mut sent = motor_tests(&act(&mut core, renew(2, 10.0), at(ms)));
            sent.extend(motor_tests(&core.handle(Input::Tick, at(ms))));
            if !sent.is_empty() {
                last_sent = ms;
            }
        }
        // The hold is gone, and the last keep-alive may have arrived.
        let ended = act(&mut core, renew(2, 10.0), at(1950));
        assert_eq!(done(&ended), unavailable(ActionUnavailable::MotorTestEnded));
        assert!(last_sent >= 1000, "{last_sent}");
        let out = act(&mut core, stop, at(1960));
        assert_eq!(motor_tests(&out), [STOP], "{stop:?}");
    }
}

#[test]
fn a_motor_is_stopped_after_its_start_went_unanswered() {
    for stop in STOPS {
        let t0 = Instant::now();
        let (mut core, mut v) = connected_core(t0);
        act(&mut core, hold(2, 10.0), t0);
        let mut out = Vec::new();
        for ms in (100..=1600).step_by(100) {
            let t = t0 + Duration::from_millis(ms);
            core.handle(rx(TCP, vec![v.heartbeat()]), t);
            act(&mut core, renew(2, 10.0), t);
            out.extend(core.handle(Input::Tick, t));
        }
        assert!(
            matches!(done(&out), Some(ActionResult::TimedOut { .. })),
            "{:?}",
            done(&out)
        );
        let out = act(&mut core, stop, t0 + Duration::from_millis(1650));
        assert_eq!(motor_tests(&out), [STOP], "{stop:?}");
    }
}

/// [`holding`] with a second link that also hears the vehicle, a moment
/// earlier: commands go out on the first.
fn holding_on_two_links(t0: Instant) -> (Core, Vehicle) {
    let (mut core, mut v) = holding(t0);
    let request = udp_request();
    core.handle(Input::OpenLink { id: UDP, request }, t0);
    core.handle(Input::Opened { id: UDP }, t0);
    core.handle(rx(UDP, vec![v.heartbeat()]), t0 + Duration::from_millis(10));
    core.handle(rx(TCP, vec![v.heartbeat()]), t0 + Duration::from_millis(20));
    (core, v)
}

#[test]
fn a_motor_is_stopped_over_the_link_that_still_works() {
    for stop in STOPS {
        let t0 = Instant::now();
        let (mut core, _) = holding_on_two_links(t0);
        let at = |ms| t0 + Duration::from_millis(ms);
        core.handle(
            Input::Failed {
                id: TCP,
                error: "unplugged".into(),
            },
            at(100),
        );
        let out = act(&mut core, stop, at(150));
        assert_eq!(motor_tests_on(&out, UDP), [STOP], "{stop:?}");
        let disarms = commands(&out, UDP)
            .iter()
            .filter(|c| c.command == MavCmd::MAV_CMD_COMPONENT_ARM_DISARM)
            .count();
        assert_eq!(disarms, usize::from(stop != VehicleAction::MotorTestStop));
    }
}

#[test]
fn a_stop_goes_out_on_every_link() {
    // A keep-alive may still wait on the slower one.
    let t0 = Instant::now();
    let (mut core, _) = holding_on_two_links(t0);
    let out = act(
        &mut core,
        VehicleAction::MotorTestStop,
        t0 + Duration::from_millis(100),
    );
    assert_eq!(motor_tests_on(&out, TCP), [STOP]);
    assert_eq!(motor_tests_on(&out, UDP), [STOP]);
}

#[test]
fn no_motor_test_starts_beside_a_replay_heard_last() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    // Really armed; the log of the same vehicle says disarmed.
    let (mut core, mut v) = armed_copter(t0);
    let request = LinkRequest {
        config: LinkConfig::Replay {
            path: "flight.tlog".into(),
            speed: 1.0,
        },
        ..tcp_request()
    };
    core.handle(Input::OpenLink { id: UDP, request }, t0);
    core.handle(Input::Opened { id: UDP }, t0);
    v.armed = false;
    core.handle(rx(UDP, vec![v.heartbeat()]), at(10));
    let out = act(&mut core, hold(2, 10.0), at(20));
    assert_eq!(done(&out), unavailable(ActionUnavailable::Replay));
    assert!(motor_tests(&out).is_empty());
    assert_eq!(idle(&mut core, at(20), 10), []);
}

#[test]
fn a_disarm_without_a_motor_test_sends_no_motor_command() {
    let t0 = Instant::now();
    let (mut core, _) = armed_copter(t0);
    for stop in STOPS {
        assert!(motor_tests(&act(&mut core, stop, t0)).is_empty(), "{stop:?}");
    }
}

#[test]
fn a_motor_hold_stops_when_the_page_stops_renewing_it() {
    let t0 = Instant::now();
    let (mut core, _) = holding(t0);
    // Its second send and three keep-alives, then the stop at 1 s.
    let alive = (2.0, 10.0, 1.5);
    assert_eq!(idle(&mut core, t0, 40), [alive, alive, alive, alive, STOP]);
}

#[test]
fn motors_stop_when_the_app_is_not_in_front() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let (mut core, _) = holding_on_two_links(t0);
    let out = core.handle(Input::StopMotorTests, at(100));
    assert_eq!(motor_tests_on(&out, TCP), [STOP]);
    assert_eq!(motor_tests_on(&out, UDP), [STOP]);
    // The page may go on renewing: that starts nothing.
    let out = act(&mut core, renew(2, 10.0), at(200));
    assert!(motor_tests(&out).is_empty());
    assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
    assert_eq!(idle(&mut core, at(200), 30), []);
    // No motor can run any more: a stop would only start a test with no time.
    assert!(motor_tests(&core.handle(Input::StopMotorTests, at(3500))).is_empty());
}

#[test]
fn a_start_not_yet_answered_stops_when_the_app_is_not_in_front() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let (mut core, mut v) = connected_core(t0);
    act(&mut core, hold(2, 10.0), t0);
    let out = core.handle(Input::StopMotorTests, at(20));
    assert_eq!(motor_tests(&out), [STOP]);
    // The answer to the start comes late, and wakes nothing.
    let accepted = v.ack(MavCmd::MAV_CMD_DO_MOTOR_TEST, MavResult::MAV_RESULT_ACCEPTED);
    let out = core.handle(rx(TCP, vec![accepted]), at(50));
    assert!(motor_tests(&out).is_empty());
    assert_eq!(idle(&mut core, at(50), 40), []);
}

#[test]
fn renewing_never_starts_a_motor_test() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let out = act(&mut core, renew(2, 10.0), t0);
    assert!(motor_tests(&out).is_empty());
    assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
}

#[test]
fn another_action_stops_a_motor_hold_first() {
    let actions = [
        VehicleAction::Disarm,
        VehicleAction::EmergencyStop,
        VehicleAction::Arm,
    ];
    for action in actions {
        let t0 = Instant::now();
        let (mut core, _) = holding(t0);
        let out = act(&mut core, action, t0 + Duration::from_millis(100));
        let sent: Vec<_> = commands(&out, TCP).iter().map(|c| c.command).collect();
        assert_eq!(
            sent,
            [
                MavCmd::MAV_CMD_DO_MOTOR_TEST,
                MavCmd::MAV_CMD_COMPONENT_ARM_DISARM
            ],
            "{action:?}"
        );
        assert_eq!(motor_tests(&out), [STOP]);
        let out = act(&mut core, renew(2, 10.0), t0 + Duration::from_millis(200));
        assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
        assert_eq!(idle(&mut core, t0, 20), [], "{action:?}");
    }
}

#[test]
fn a_motor_hold_ends_when_the_vehicle_ends_the_test() {
    // Cancelled, say by the RC emergency stop: by its text, or by the heartbeat if the text is lost.
    for by_text in [true, false] {
        let t0 = Instant::now();
        let (mut core, mut v) = holding(t0);
        v.armed = false;
        let end = if by_text {
            text(&mut v, "finished motor test")
        } else {
            v.heartbeat()
        };
        let t1 = t0 + Duration::from_millis(300);
        core.handle(rx(TCP, vec![end]), t1);
        let out = act(&mut core, renew(2, 10.0), t1);
        assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
        assert_eq!(idle(&mut core, t1, 10), []);

        // A keep-alive crossed the end and started it again: one stop.
        let t2 = t1 + Duration::from_millis(1100);
        let starting = text(&mut v, "starting motor test");
        assert_eq!(motor_tests(&core.handle(rx(TCP, vec![starting]), t2)), [STOP]);
        let starting = text(&mut v, "starting motor test");
        assert_eq!(motor_tests(&core.handle(rx(TCP, vec![starting]), t2)), []);
    }
}

#[test]
fn a_motor_hold_stops_when_the_vehicle_restarted_the_test_unheard() {
    // It ended between two heartbeats, "finished" was lost, and a
    // keep-alive started the motor again.
    let t0 = Instant::now();
    let (mut core, mut v) = holding(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    // Its own start text is not a restart.
    let own = text(&mut v, "starting motor test");
    assert_eq!(motor_tests(&core.handle(rx(TCP, vec![own]), at(50))), []);
    act(&mut core, renew(2, 10.0), at(900));
    let again = text(&mut v, "starting motor test");
    let out = core.handle(rx(TCP, vec![again]), at(1200));
    assert_eq!(motor_tests(&out), [STOP]);
    let out = act(&mut core, renew(2, 10.0), at(1300));
    assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
    assert_eq!(idle(&mut core, at(1300), 20), []);
}

/// A `SYSTEM_TIME` of a vehicle that has been up for `time_boot_ms`.
fn clock(v: &mut Vehicle, time_boot_ms: u32) -> RawFrame {
    v.frame(MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
        time_boot_ms,
        ..Default::default()
    }))
}

/// The reboot is noticed only while a test that began after it is held.
#[test]
fn a_reboot_noticed_during_a_motor_hold_stops_the_motor() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let (mut core, mut v) = connected_core(t0);
    let before = clock(&mut v, 90_000);
    core.handle(rx(TCP, vec![before]), t0);
    act(&mut core, hold(2, 10.0), at(100));
    let accepted = v.ack(MavCmd::MAV_CMD_DO_MOTOR_TEST, MavResult::MAV_RESULT_ACCEPTED);
    v.armed = true;
    core.handle(rx(TCP, vec![accepted, v.heartbeat()]), at(150));

    let after = clock(&mut v, 20_000);
    let out = core.handle(rx(TCP, vec![after]), at(300));
    assert_eq!(core.snapshot(at(300)).vehicles[0].reboots, 1);
    assert_eq!(motor_tests(&out), [STOP]);
    // The page puts its sliders to 0, and nothing more is sent.
    let out = act(&mut core, renew(2, 10.0), at(400));
    assert_eq!(done(&out), unavailable(ActionUnavailable::MotorTestEnded));
    assert_eq!(idle(&mut core, at(400), 20), []);
}

#[test]
fn a_reboot_without_a_motor_hold_sends_no_stop() {
    // Without a running test, a stop would start one with no time.
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let (before, after) = (clock(&mut v, 90_000), clock(&mut v, 2_000));
    let out = core.handle(rx(TCP, vec![before, after]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].reboots, 1);
    assert_eq!(motor_tests(&out), []);
}

/// The vehicle ended the test, the reboot is noticed, and only then comes
/// the text of a keep-alive that started the motor again.
#[test]
fn a_reboot_noticed_late_does_not_hide_a_motor_that_started_again() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let (mut core, mut v) = holding(t0);
    let (before, finished) = (clock(&mut v, 90_000), text(&mut v, "finished motor test"));
    core.handle(rx(TCP, vec![before, finished]), at(300));
    let after = clock(&mut v, 20_000);
    assert_eq!(motor_tests(&core.handle(rx(TCP, vec![after]), at(400))), []);
    let starting = text(&mut v, "starting motor test");
    assert_eq!(
        motor_tests(&core.handle(rx(TCP, vec![starting]), at(500))),
        [STOP]
    );
}

#[test]
fn an_unanswered_start_does_not_end_the_next_motor_hold() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    act(&mut core, hold(1, 10.0), t0);
    act(&mut core, VehicleAction::MotorTestStop, at(100));
    act(&mut core, hold(2, 10.0), at(1300));
    // The first start times out at 1.5 s.
    core.handle(Input::Tick, at(1600));
    let out = act(&mut core, renew(2, 10.0), at(1700));
    assert_eq!(done(&out), Some(ActionResult::Accepted));
}

#[test]
fn a_refused_keep_alive_ends_the_motor_hold() {
    let t0 = Instant::now();
    let (mut core, mut v) = holding(t0);
    let refused = v.ack(MavCmd::MAV_CMD_DO_MOTOR_TEST, MavResult::MAV_RESULT_FAILED);
    core.handle(rx(TCP, vec![refused]), t0);
    assert_eq!(idle(&mut core, t0, 20), []);
}

#[test]
fn a_refused_or_unanswered_motor_test_start_leaves_nothing_running() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    act(&mut core, hold(2, 10.0), t0);
    let refused = v.ack(MavCmd::MAV_CMD_DO_MOTOR_TEST, MavResult::MAV_RESULT_FAILED);
    let out = core.handle(rx(TCP, vec![refused]), t0);
    assert!(matches!(done(&out), Some(ActionResult::Rejected { .. })));
    assert_eq!(idle(&mut core, t0, 10), []);

    // Let go before the answer: the start is not sent again.
    let t1 = t0 + Duration::from_secs(2);
    act(&mut core, hold(2, 10.0), t1);
    let out = act(
        &mut core,
        VehicleAction::MotorTestStop,
        t1 + Duration::from_millis(50),
    );
    assert_eq!(motor_tests(&out), [STOP]);
    assert_eq!(idle(&mut core, t1, 50), []);
}

#[test]
fn motor_test_refused_from_the_arm_command_until_a_heartbeat_can_show_it() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let at = |ms| t0 + Duration::from_millis(ms);
    // Unanswered.
    act(&mut core, VehicleAction::Arm, t0);
    let out = act(&mut core, hold(1, 10.0), at(100));
    assert!(motor_tests(&out).is_empty());
    assert_eq!(done(&out), unavailable(ActionUnavailable::Armed));
    // Accepted, before the heartbeat.
    let arm = MavCmd::MAV_CMD_COMPONENT_ARM_DISARM;
    let accepted = v.ack(arm, MavResult::MAV_RESULT_ACCEPTED);
    core.handle(rx(TCP, vec![accepted]), at(150));
    let out = act(&mut core, hold(1, 10.0), at(200));
    assert!(motor_tests(&out).is_empty());
    assert_eq!(done(&out), unavailable(ActionUnavailable::Armed));
    // A refused arm lifts the block at once.
    act(&mut core, VehicleAction::Arm, at(300));
    let refused = v.ack(arm, MavResult::MAV_RESULT_FAILED);
    core.handle(rx(TCP, vec![refused]), at(350));
    let out = act(&mut core, hold(1, 10.0), at(400));
    assert_eq!(motor_tests(&out), [(1.0, 10.0, 1.5)]);
}

#[test]
fn a_refused_step_ends_the_action_with_its_result() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    act(&mut core, VehicleAction::Arm, t0);
    let out = core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM, MavResult::MAV_RESULT_FAILED)],
        ),
        t0,
    );
    assert_eq!(
        done(&out),
        Some(ActionResult::Rejected {
            command: "COMPONENT_ARM_DISARM".into(),
            result: CommandRejection::Failed
        })
    );
}

#[test]
fn an_unanswered_action_times_out_after_its_retries() {
    let t0 = Instant::now();
    let (mut core, _) = armed_copter(t0);
    act(&mut core, VehicleAction::EmergencyStop, t0);
    let step = crate::commands::ACK_TIMEOUT;
    let mut result = None;
    let mut disarms = 0;
    for n in 1..=3 {
        let out = core.handle(Input::Tick, t0 + step * n);
        disarms += commands(&out, TCP)
            .iter()
            .filter(|c| c.command == MavCmd::MAV_CMD_COMPONENT_ARM_DISARM)
            .inspect(|c| assert_eq!(c.param2, 21196.0))
            .count();
        result = result.or(done(&out));
    }
    assert_eq!(disarms, 2, "two retries");
    assert_eq!(
        result,
        Some(ActionResult::TimedOut {
            command: "COMPONENT_ARM_DISARM".into()
        })
    );
}

#[test]
fn fly_to_is_sent_as_command_int_and_leaves_a_guided_target() {
    let t0 = Instant::now();
    let (mut core, mut v) = armed_copter(t0);
    let out = act(
        &mut core,
        VehicleAction::FlyTo {
            lat_deg: 47.2,
            lon_deg: 8.6,
            alt_rel_m: 30.0,
        },
        t0,
    );
    let int = sent(&out, TCP)
        .into_iter()
        .find_map(|m| match m {
            MavMessage::COMMAND_INT(c) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(int.command, MavCmd::MAV_CMD_DO_REPOSITION);
    assert_eq!((int.x, int.y, int.z), (472_000_000, 86_000_000, 30.0));
    let out = core.handle(
        rx(
            TCP,
            vec![v.ack(MavCmd::MAV_CMD_DO_REPOSITION, MavResult::MAV_RESULT_ACCEPTED)],
        ),
        t0,
    );
    assert_eq!(done(&out), Some(ActionResult::Accepted));
    let target = |core: &Core| core.snapshot(t0).vehicles[0].telemetry.guided_target;
    assert!(target(&core).is_some());

    v.custom_mode = 4; // GUIDED
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert!(target(&core).is_some(), "still guided");
    v.custom_mode = 6; // RTL
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(target(&core), None, "left GUIDED");
}

#[test]
fn actions_need_a_known_vehicle_and_a_live_link() {
    let t0 = Instant::now();
    let mut core = Core::new(CoreConfig::default());
    let out = act(&mut core, VehicleAction::Arm, t0);
    assert_eq!(
        done(&out),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::NoVehicle
        })
    );
    let (mut core, _) = connected_core(t0);
    let out = act(&mut core, VehicleAction::Takeoff { alt_rel_m: 5.0 }, t0);
    assert_eq!(
        done(&out),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::NotArmed
        })
    );
}

#[test]
fn the_bootloader_restart_goes_out_on_the_named_link_only() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    // Another vehicle with the same system ID, on a radio and heard later.
    core.handle(
        Input::OpenLink {
            id: UDP,
            request: tcp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: UDP }, t0);
    let t = t0 + Duration::from_millis(100);
    core.handle(rx(UDP, vec![v.heartbeat()]), t);
    let out = act(&mut core, VehicleAction::RebootToBootloader { link: TCP }, t);
    let sent_on = [TCP, UDP].map(|link| commands(&out, link).len());
    assert_eq!(sent_on, [1, 0]);
    // Not heard there any more: not sent to whoever answers elsewhere.
    let (mut core, _) = connected_core(t0);
    let out = act(&mut core, VehicleAction::RebootToBootloader { link: UDP }, t0);
    assert_eq!(
        done(&out),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::NoLink
        })
    );
}

#[test]
fn closing_the_link_fails_a_pending_action() {
    let t0 = Instant::now();
    let (mut core, _) = armed_copter(t0);
    act(&mut core, VehicleAction::Disarm, t0);
    let out = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(
        done(&out),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::NoLink
        })
    );
}

#[test]
fn telemetry_comes_only_from_the_autopilot() {
    use gcs_proto::dialect::ATTITUDE_DATA;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let gimbal = encode(
        FrameHeader {
            system_id: 1,
            component_id: 154,
            sequence: 0,
        },
        &MavMessage::ATTITUDE(ATTITUDE_DATA {
            roll: 1.0,
            ..Default::default()
        }),
        MavlinkVersion::V2,
    );
    core.handle(rx(TCP, vec![gimbal]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].telemetry.attitude, None);
    let own = v.frame(MavMessage::ATTITUDE(ATTITUDE_DATA {
        roll: 0.25,
        ..Default::default()
    }));
    core.handle(rx(TCP, vec![own]), t0 + Duration::from_millis(100));
    let attitude = core.snapshot(t0 + Duration::from_millis(400)).vehicles[0]
        .telemetry
        .attitude
        .unwrap();
    assert_eq!((attitude.roll_rad, attitude.age_ms), (0.25, 300));
    assert_eq!(core.take_attitude().len(), 1);
}

#[test]
fn statustext_reaches_the_console() {
    use gcs_proto::dialect::{MavSeverity, STATUSTEXT_DATA};
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let text = v.frame(MavMessage::STATUSTEXT(STATUSTEXT_DATA {
        severity: MavSeverity::MAV_SEVERITY_CRITICAL,
        text: CharArray::from("PreArm: Throttle below failsafe"),
        id: 0,
        chunk_seq: 0,
    }));
    let out = core.handle(rx(TCP, vec![text]), t0);
    let message = out
        .iter()
        .find_map(|a| match a {
            Action::Message(m) => Some(m.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(message.text, "PreArm: Throttle below failsafe");
    assert_eq!(message.severity, gcs_types::Severity::Critical);
    assert_eq!(core.messages().len(), 1);
}

// ---- mission transfers -------------------------------------------------

fn transfer(core: &mut Core, op: crate::missions::MissionOp, t: Instant) -> Vec<Action> {
    core.handle(
        Input::Mission {
            request_id: 7,
            system_id: 1,
            op,
        },
        t,
    )
}

fn mission_done(actions: &[Action]) -> Option<MissionResult> {
    actions.iter().find_map(|a| match a {
        Action::MissionDone {
            request_id: 7,
            result,
        } => Some(result.clone()),
        _ => None,
    })
}

fn mission_count(count: u16, target_system: u8) -> MavMessage {
    MavMessage::MISSION_COUNT(gcs_proto::dialect::MISSION_COUNT_DATA {
        count,
        target_system,
        target_component: GCS_COMPONENT_ID,
        ..Default::default()
    })
}

fn home_item() -> MavMessage {
    MavMessage::MISSION_ITEM_INT(gcs_proto::dialect::MISSION_ITEM_INT_DATA {
        seq: 0,
        command: MavCmd::MAV_CMD_NAV_WAYPOINT,
        frame: gcs_proto::dialect::MavFrame::MAV_FRAME_GLOBAL,
        x: 490_000_000,
        y: 160_000_000,
        target_system: gcs_types::settings::DEFAULT_GCS_SYSTEM_ID,
        target_component: GCS_COMPONENT_ID,
        autocontinue: 1,
        ..Default::default()
    })
}

#[test]
fn downloads_a_mission_and_reports_progress() {
    use crate::missions::MissionOp;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let gcs = gcs_types::settings::DEFAULT_GCS_SYSTEM_ID;
    let actions = transfer(
        &mut core,
        MissionOp::Download(gcs_types::MissionType::Mission),
        t0,
    );
    assert!(
        sent(&actions, TCP)
            .iter()
            .any(|m| matches!(m, MavMessage::MISSION_REQUEST_LIST(r) if r.target_system == 1))
    );
    let progress = core.snapshot(t0).vehicles[0].mission_transfer;
    assert_eq!(
        progress.map(|p| p.stage),
        Some(gcs_types::TransferStage::Download)
    );

    // A count meant for another ground station is not ours.
    let actions = core.handle(rx(TCP, vec![v.frame(mission_count(1, gcs - 1))]), t0);
    assert!(sent(&actions, TCP).is_empty());

    let actions = core.handle(rx(TCP, vec![v.frame(mission_count(1, gcs))]), t0);
    assert!(
        sent(&actions, TCP)
            .iter()
            .any(|m| matches!(m, MavMessage::MISSION_REQUEST_INT(r) if r.seq == 0))
    );
    let actions = core.handle(rx(TCP, vec![v.frame(home_item())]), t0);
    assert!(
        sent(&actions, TCP)
            .iter()
            .any(|m| matches!(m, MavMessage::MISSION_ACK(_)))
    );
    match mission_done(&actions) {
        Some(MissionResult::Done { items, .. }) => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].lat_deg, 49.0);
        }
        other => panic!("done expected, got {other:?}"),
    }
    assert_eq!(core.snapshot(t0).vehicles[0].mission_transfer, None);
}

#[test]
fn one_transfer_per_vehicle_and_link_loss_ends_it() {
    use crate::missions::MissionOp;
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    transfer(&mut core, MissionOp::Download(gcs_types::MissionType::Fence), t0);
    let actions = transfer(&mut core, MissionOp::Download(gcs_types::MissionType::Rally), t0);
    assert_eq!(
        mission_done(&actions),
        Some(MissionResult::Failed {
            error: MissionError::Busy
        })
    );
    let actions = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(
        mission_done(&actions),
        Some(MissionResult::Failed {
            error: MissionError::LinkLost
        })
    );
}

#[test]
fn uploads_refuse_unknown_commands_and_unknown_vehicles() {
    use crate::missions::MissionOp;
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let odd = gcs_types::MissionItem {
        command: 65_000,
        frame: gcs_types::MissionFrame::Mission,
        param1: None,
        param2: None,
        param3: None,
        param4: None,
        lat_deg: 0.0,
        lon_deg: 0.0,
        alt_m: 0.0,
        autocontinue: true,
    };
    let actions = transfer(
        &mut core,
        MissionOp::Upload(gcs_types::MissionType::Mission, vec![odd]),
        t0,
    );
    assert_eq!(
        mission_done(&actions),
        Some(MissionResult::Failed {
            error: MissionError::UnknownCommand {
                seq: 0,
                command: 65_000
            }
        })
    );
    let actions = core.handle(
        Input::Mission {
            request_id: 7,
            system_id: 9,
            op: MissionOp::Download(gcs_types::MissionType::Mission),
        },
        t0,
    );
    assert_eq!(
        mission_done(&actions),
        Some(MissionResult::Failed {
            error: MissionError::NoVehicle
        })
    );
}

// ---- parameters ------------------------------------------------------------

fn params_request(core: &mut Core, op: crate::params::ParamOp, now: Instant) -> Vec<Action> {
    core.handle(
        Input::Params {
            request_id: 11,
            system_id: 1,
            op,
        },
        now,
    )
}

fn params_done(actions: &[Action]) -> Option<ParamResult> {
    actions.iter().find_map(|a| match a {
        Action::ParamsDone {
            request_id: 11,
            result,
        } => Some(result.clone()),
        _ => None,
    })
}

fn param_value(name: &str, value: f32, index: u16, count: u16) -> MavMessage {
    MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
        param_value: value,
        param_count: count,
        param_index: index,
        param_id: CharArray::from(name),
        param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
    })
}

/// A vehicle that said it has no FTP, so the download uses the list.
fn without_ftp(core: &mut Core, v: &mut Vehicle, now: Instant) {
    let version = MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
        flight_sw_version: 0x0406_02FF,
        ..Default::default()
    });
    core.handle(rx(TCP, vec![v.frame(version)]), now);
}

#[test]
fn downloads_parameters_and_keeps_them_up_to_date() {
    use crate::params::ParamOp;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    without_ftp(&mut core, &mut v, t0);
    assert_eq!(
        params_done(&params_request(&mut core, ParamOp::Get, t0)),
        Some(ParamResult::Failed {
            error: ParamError::NotLoaded
        })
    );
    let actions = params_request(&mut core, ParamOp::Download, t0);
    assert!(
        sent(&actions, TCP)
            .iter()
            .any(|m| matches!(m, MavMessage::PARAM_REQUEST_LIST(r) if r.target_system == 1))
    );
    let progress = core.snapshot(t0).vehicles[0].param_transfer;
    assert_eq!(progress.map(|p| p.stage), Some(gcs_types::ParamStage::List));

    core.handle(rx(TCP, vec![v.frame(param_value("A", 1.0, 0, 2))]), t0);
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 2.5, 1, 2))]), t0);
    let Some(ParamResult::Done { list }) = params_done(&actions) else {
        panic!("download should finish");
    };
    assert_eq!(list.params.len(), 2);
    assert_eq!(list.source, gcs_types::ParamSource::List);
    let vehicle = &core.snapshot(t0).vehicles[0];
    assert_eq!(vehicle.param_transfer, None);
    assert_eq!(vehicle.param_revision, Some(0));

    // A value announced later (another GCS set it) updates the list.
    core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 65535, 2))]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].param_revision, Some(1));
    let Some(ParamResult::Done { list }) = params_done(&params_request(&mut core, ParamOp::Get, t0)) else {
        panic!("list expected");
    };
    assert_eq!(list.params[1].value, 3.0);
    assert_eq!(list.revision, 1);
}

#[test]
fn starts_parameter_downloads_over_ftp() {
    use crate::params::ParamOp;
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let actions = params_request(&mut core, ParamOp::Download, t0);
    let ftp = sent(&actions, TCP).into_iter().find_map(|m| match m {
        MavMessage::FILE_TRANSFER_PROTOCOL(d) => Some(d),
        _ => None,
    });
    let ftp = ftp.expect("FTP open sent");
    let packet = crate::ftp::Packet::decode(&ftp.payload);
    assert_eq!(packet.opcode, crate::ftp::Opcode::OpenFileRO as u8);
    assert_eq!(packet.data, crate::params::PARAM_FILE.as_bytes());
    assert_eq!(
        core.snapshot(t0).vehicles[0].param_transfer.map(|p| p.stage),
        Some(gcs_types::ParamStage::Ftp)
    );
}

#[test]
fn parameter_requests_join_and_fail_on_link_loss() {
    use crate::params::ParamOp;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    without_ftp(&mut core, &mut v, t0);
    params_request(&mut core, ParamOp::Download, t0);
    let actions = core.handle(
        Input::Params {
            request_id: 12,
            system_id: 1,
            op: ParamOp::Download,
        },
        t0,
    );
    assert!(sent(&actions, TCP).is_empty(), "joins the running download");
    let actions = core.handle(Input::Close { id: TCP }, t0);
    let failed: Vec<u64> = actions
        .iter()
        .filter_map(|a| match a {
            Action::ParamsDone {
                request_id,
                result:
                    ParamResult::Failed {
                        error: ParamError::LinkLost,
                    },
            } => Some(*request_id),
            _ => None,
        })
        .collect();
    assert_eq!(failed, vec![11, 12]);
}

fn param_set_with(core: &mut Core, name: &str, value: f64, held: bool, now: Instant) -> Vec<Action> {
    core.handle(
        Input::ParamSet {
            request_id: 21,
            system_id: 1,
            name: name.to_owned(),
            value,
            held,
        },
        now,
    )
}

/// A write with the hold, which goes out at once.
fn param_set(core: &mut Core, name: &str, value: f64, now: Instant) -> Vec<Action> {
    param_set_with(core, name, value, true, now)
}

fn param_set_done(actions: &[Action]) -> Option<ParamSetResult> {
    actions.iter().find_map(|a| match a {
        Action::ParamSetDone {
            request_id: 21,
            result,
        } => Some(result.clone()),
        _ => None,
    })
}

/// A connected vehicle with the list `A = 1.0, B = 2.5` downloaded.
fn core_with_params(t0: Instant) -> (Core, Vehicle) {
    use crate::params::ParamOp;
    let (mut core, mut v) = connected_core(t0);
    without_ftp(&mut core, &mut v, t0);
    params_request(&mut core, ParamOp::Download, t0);
    core.handle(rx(TCP, vec![v.frame(param_value("A", 1.0, 0, 2))]), t0);
    core.handle(rx(TCP, vec![v.frame(param_value("B", 2.5, 1, 2))]), t0);
    (core, v)
}

/// Another program, or a flash, may have changed the vehicle while no link
/// was open, so what was read before must not pass for its parameters.
#[test]
fn a_vehicle_that_disconnected_has_its_parameters_read_again() {
    use crate::params::ParamOp;
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 65535, 2))]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].param_revision, Some(1));

    core.handle(Input::Close { id: TCP }, t0);
    core.handle(
        Input::OpenLink {
            id: UDP,
            request: tcp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: UDP }, t0);
    core.handle(rx(UDP, vec![v.heartbeat()]), t0);
    assert_eq!(core.snapshot(t0).vehicles[0].param_revision, None);
    assert_eq!(
        params_done(&params_request(&mut core, ParamOp::Get, t0)),
        Some(ParamResult::Failed {
            error: ParamError::NotLoaded
        })
    );
    assert_eq!(
        param_set_done(&param_set(&mut core, "A", 2.0, t0)),
        Some(ParamSetResult::Failed {
            error: ParamError::NotLoaded
        }),
        "nothing is written from an old list"
    );

    let version = MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA::default());
    core.handle(rx(UDP, vec![v.frame(version)]), t0);
    params_request(&mut core, ParamOp::Download, t0);
    core.handle(rx(UDP, vec![v.frame(param_value("A", 1.0, 0, 1))]), t0);
    assert_eq!(
        core.snapshot(t0).vehicles[0].param_revision,
        Some(2),
        "a new list never looks older than the one before it"
    );
}

#[test]
fn the_parameters_stay_while_another_link_is_open() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    core.handle(
        Input::OpenLink {
            id: UDP,
            request: udp_request(),
        },
        t0,
    );
    core.handle(Input::Opened { id: UDP }, t0);
    core.handle(rx(UDP, vec![v.heartbeat()]), t0);
    core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(core.snapshot(t0).vehicles[0].param_revision, Some(0));
}

#[test]
fn writes_a_parameter_and_verifies_the_echo() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let actions = param_set(&mut core, "B", 3.25, t0);
    let set = sent(&actions, TCP).into_iter().find_map(|m| match m {
        MavMessage::PARAM_SET(s) => Some(s),
        _ => None,
    });
    let set = set.expect("PARAM_SET sent");
    assert_eq!((set.param_id.to_str().unwrap(), set.param_value), ("B", 3.25));
    assert_eq!(set.param_type, MavParamType::MAV_PARAM_TYPE_REAL32);

    // A second write while this one runs is refused.
    assert_eq!(
        param_set_done(&param_set(&mut core, "A", 2.0, t0)),
        Some(ParamSetResult::Failed {
            error: ParamError::Busy
        })
    );

    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 3.25, 1, 2))]), t0);
    let Some(ParamSetResult::Done { param }) = param_set_done(&actions) else {
        panic!("write should finish: {actions:?}");
    };
    assert_eq!((param.name.as_str(), param.value, param.index), ("B", 3.25, 1));
    assert_eq!(core.snapshot(t0).vehicles[0].param_revision, Some(1));
}

#[test]
fn parameter_writes_check_the_list_first() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    assert_eq!(
        param_set_done(&param_set(&mut core, "A", 2.0, t0)),
        Some(ParamSetResult::Failed {
            error: ParamError::NotLoaded
        })
    );
    let (mut core, _) = core_with_params(t0);
    assert_eq!(
        param_set_done(&param_set(&mut core, "NOPE", 2.0, t0)),
        Some(ParamSetResult::Failed {
            error: ParamError::UnknownParam
        })
    );
    // The current value: nothing to send.
    let actions = param_set(&mut core, "A", 1.0, t0);
    assert!(sent(&actions, TCP).is_empty());
    assert!(matches!(
        param_set_done(&actions),
        Some(ParamSetResult::Done { .. })
    ));
}

#[test]
fn a_denied_write_fails_and_link_loss_ends_a_write() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set(&mut core, "A", 5.0, t0);
    let denied = MavMessage::PARAM_ERROR(gcs_proto::dialect::PARAM_ERROR_DATA {
        param_index: -1,
        target_system: 255,
        target_component: 190,
        param_id: CharArray::from("A"),
        error: gcs_proto::dialect::MavParamError::MAV_PARAM_ERROR_PERMISSION_DENIED,
    });
    let actions = core.handle(rx(TCP, vec![v.frame(denied)]), t0);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::Denied
        })
    );

    param_set(&mut core, "A", 6.0, t0);
    let actions = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::LinkLost
        })
    );
}

#[test]
fn the_inspector_sees_every_copy_and_what_the_gcs_sends_only_while_open() {
    use gcs_types::MessageDirection;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    assert_eq!(core.inspector_snapshot(t0), None);
    core.set_inspecting(true);
    let heartbeat = v.heartbeat();
    core.handle(rx(TCP, vec![heartbeat]), t0);
    core.handle(Input::Tick, t0 + Duration::from_secs(1));
    let s = core.inspector_snapshot(t0).unwrap();
    let sources: Vec<_> = s
        .sources
        .iter()
        .map(|s| (s.direction, s.link_id, s.system_id))
        .collect();
    let gcs = CoreConfig::default().gcs_system_id;
    assert_eq!(
        sources,
        [
            (MessageDirection::Received, TCP, 1),
            (MessageDirection::Sent, TCP, gcs)
        ]
    );
    assert!(s.sources[0].link_name.is_some());
    // Opening again counts from zero; closed, it keeps nothing.
    core.set_inspecting(true);
    assert!(core.inspector_snapshot(t0).unwrap().sources.is_empty());
    core.set_inspecting(false);
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(core.inspector_snapshot(t0), None);
}

// ---- calibration (ADR 0012) ------------------------------------------------

/// The vehicle's `MAV_CMD_ACCELCAL_VEHICLE_POS`, sent to everyone.
fn accel_position(v: &mut Vehicle, param1: f32) -> RawFrame {
    v.frame(MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
        param1,
        ..Default::default()
    }))
}

fn mag_progress(v: &mut Vehicle) -> RawFrame {
    v.frame(MavMessage::MAG_CAL_PROGRESS(MAG_CAL_PROGRESS_DATA {
        cal_mask: 0b11,
        cal_status: MagCalStatus::MAG_CAL_RUNNING_STEP_ONE,
        completion_pct: 30,
        ..Default::default()
    }))
}

fn mag_report(v: &mut Vehicle, compass_id: u8, cal_status: MagCalStatus) -> RawFrame {
    v.frame(MavMessage::MAG_CAL_REPORT(MAG_CAL_REPORT_DATA {
        compass_id,
        cal_mask: 0b11,
        cal_status,
        ..Default::default()
    }))
}

fn calibration(core: &Core, t: Instant) -> gcs_types::VehicleCalibration {
    core.snapshot(t).vehicles[0].calibration.clone()
}

fn accel_stage(core: &Core, t: Instant) -> Option<AccelStage> {
    calibration(core, t).accel.map(|a| a.stage)
}

fn compass_stage(core: &Core, t: Instant) -> Option<CompassStage> {
    calibration(core, t).compass.map(|c| c.stage)
}

fn count(actions: &[Action], command: MavCmd) -> usize {
    commands(actions, TCP)
        .iter()
        .filter(|c| c.command == command)
        .count()
}

/// The intervals asked for the compass calibration messages.
fn mag_intervals(sent: &[(u32, f32)]) -> Vec<f32> {
    sent.iter()
        .filter(|(id, _)| *id == MAG_CAL_PROGRESS_DATA::ID)
        .map(|(_, us)| *us)
        .collect()
}

#[test]
fn accel_calibration_follows_the_vehicle_and_sends_nothing_twice() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    let start = MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION;
    let actions = act(&mut core, VehicleAction::StartAccelCalibration, t);
    assert_eq!(count(&actions, start), 1);
    assert_eq!(accel_stage(&core, t), Some(AccelStage::Starting));
    // The gyros take their time; the start is neither resent nor given up.
    let mut now = t;
    for _ in 0..20 {
        now += Duration::from_secs(1);
        core.handle(rx(TCP, vec![v.heartbeat()]), now);
        let actions = core.handle(Input::Tick, now);
        assert_eq!(count(&actions, start), 0);
        assert_eq!(done(&actions), None);
    }
    let actions = core.handle(rx(TCP, vec![v.ack(start, MavResult::MAV_RESULT_ACCEPTED)]), now);
    assert_eq!(done(&actions), Some(ActionResult::Accepted));

    let actions = core.handle(rx(TCP, vec![accel_position(&mut v, 1.0)]), now);
    assert!(
        !sent(&actions, TCP)
            .iter()
            .any(|m| matches!(m, MavMessage::COMMAND_ACK(_)))
    );
    assert_eq!(accel_stage(&core, now), Some(AccelStage::Waiting));
    let confirm = |pose| VehicleAction::ConfirmAccelPose { pose };
    assert_eq!(
        done(&act(&mut core, confirm(AccelPose::Back), now)),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::CalibrationMoved
        })
    );
    let position = MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS;
    let actions = act(&mut core, confirm(AccelPose::Level), now);
    assert_eq!(commands(&actions, TCP)[0].param1, 1.0);
    core.handle(
        rx(TCP, vec![v.ack(position, MavResult::MAV_RESULT_ACCEPTED)]),
        now,
    );
    assert_eq!(accel_stage(&core, now), Some(AccelStage::Sampling));
    core.handle(rx(TCP, vec![accel_position(&mut v, 16_777_215.0)]), now);
    assert_eq!(accel_stage(&core, now), Some(AccelStage::Succeeded));
}

#[test]
fn a_lost_pose_confirmation_is_not_resent_and_can_be_given_again() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    core.handle(rx(TCP, vec![accel_position(&mut v, 2.0)]), t);
    let confirm = VehicleAction::ConfirmAccelPose {
        pose: AccelPose::LeftSide,
    };
    act(&mut core, confirm, t);
    let later = t + ACK_TIMEOUT;
    let actions = core.handle(Input::Tick, later);
    assert_eq!(count(&actions, MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS), 0);
    assert!(matches!(done(&actions), Some(ActionResult::TimedOut { .. })));
    assert_eq!(accel_stage(&core, later), Some(AccelStage::Waiting));
    let actions = act(&mut core, confirm, later);
    assert_eq!(count(&actions, MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS), 1);
}

#[test]
fn a_refused_or_cut_off_accel_start_leaves_no_calibration() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    act(&mut core, VehicleAction::StartAccelCalibration, t);
    let refused = v.ack(
        MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
        MavResult::MAV_RESULT_FAILED,
    );
    core.handle(rx(TCP, vec![refused]), t);
    assert_eq!(accel_stage(&core, t), None);

    act(&mut core, VehicleAction::StartAccelCalibration, t);
    core.handle(
        Input::Failed {
            id: TCP,
            error: "gone".into(),
        },
        t,
    );
    assert_eq!(accel_stage(&core, t), None);
}

#[test]
fn a_reboot_forgets_the_calibrations() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    let time = |v: &mut Vehicle, time_boot_ms| {
        v.frame(MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
            time_boot_ms,
            ..Default::default()
        }))
    };
    let up = time(&mut v, 60_000);
    core.handle(rx(TCP, vec![up, accel_position(&mut v, 16_777_216.0)]), t);
    assert_eq!(accel_stage(&core, t), Some(AccelStage::Failed));
    assert_eq!(core.snapshot(t).vehicles[0].reboots, 0);
    assert!(!core.snapshot(t).vehicles[0].starting);
    let rebooted = time(&mut v, 500);
    core.handle(rx(TCP, vec![rebooted]), t);
    assert_eq!(calibration(&core, t), gcs_types::VehicleCalibration::default());
    let vehicle = |at| core.snapshot(at).vehicles[0].clone();
    assert_eq!(vehicle(t).reboots, 1);
    assert!(vehicle(t).starting);
    assert!(!vehicle(t + Duration::from_secs(12)).starting);
}

/// Seen on an F405: 28 s after boot its first clock came, and
/// the EKF, ready before the restart, was not ready yet.
#[test]
fn after_a_slow_restart_a_vehicle_is_starting_until_its_ekf_reports() {
    let t = Instant::now();
    let at = |s| t + Duration::from_secs(s);
    let (mut core, mut v) = connected_core(t);
    let time = |v: &mut Vehicle, time_boot_ms| {
        v.frame(MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA {
            time_boot_ms,
            ..Default::default()
        }))
    };
    let ekf = |v: &mut Vehicle, flags| {
        v.frame(MavMessage::EKF_STATUS_REPORT(EKF_STATUS_REPORT_DATA {
            flags,
            ..Default::default()
        }))
    };
    let starting = |core: &Core, now| core.snapshot(now).vehicles[0].starting;
    let ready = EkfStatusFlags::EKF_ATTITUDE;
    let before = vec![time(&mut v, 1_500_000), ekf(&mut v, ready)];
    core.handle(rx(TCP, before), t);
    assert!(!starting(&core, t));

    let clock = time(&mut v, 28_000);
    core.handle(rx(TCP, vec![clock]), at(1));
    let vehicle = core.snapshot(at(1)).vehicles[0].clone();
    assert_eq!((vehicle.reboots, vehicle.starting), (1, true));
    assert_eq!(vehicle.telemetry.ekf, None);
    // An EKF that never reports doesn't hold the vehicle back for ever.
    assert!(!starting(&core, at(13)));

    let waiting = ekf(&mut v, EkfStatusFlags::EKF_UNINITIALIZED);
    core.handle(rx(TCP, vec![waiting]), at(2));
    assert!(starting(&core, at(2)));
    let done = ekf(&mut v, ready);
    core.handle(rx(TCP, vec![done]), at(3));
    assert!(!starting(&core, at(3)));
}

#[test]
fn compass_calibration_is_stored_only_when_the_pilot_saves() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    let first = act(&mut core, VehicleAction::StartCompassCalibration, t);
    let start = MavCmd::MAV_CMD_DO_START_MAG_CAL;
    assert_eq!(count(&first, start), 1);
    core.handle(rx(TCP, vec![v.ack(start, MavResult::MAV_RESULT_ACCEPTED)]), t);
    assert_eq!(compass_stage(&core, t), Some(CompassStage::Running));
    let results = vec![
        mag_report(&mut v, 0, MagCalStatus::MAG_CAL_SUCCESS),
        mag_report(&mut v, 1, MagCalStatus::MAG_CAL_FAILED),
    ];
    let actions = core.handle(rx(TCP, results), t);
    assert_eq!(compass_stage(&core, t), Some(CompassStage::Review));
    let accept = MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL;
    assert_eq!(count(&actions, accept), 0, "nothing is stored by itself");

    let actions = act(&mut core, VehicleAction::SaveCompassCalibration, t);
    assert_eq!(commands(&actions, TCP)[0].param1, 1.0);
    let actions = core.handle(rx(TCP, vec![v.ack(accept, MavResult::MAV_RESULT_ACCEPTED)]), t);
    assert_eq!(compass_stage(&core, t), Some(CompassStage::Saved));
    let cancel = MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL;
    assert_eq!(count(&actions, cancel), 1, "the failed compass is dropped");
    let actions = core.handle(rx(TCP, vec![v.ack(cancel, MavResult::MAV_RESULT_ACCEPTED)]), t);
    assert_eq!(done(&actions), Some(ActionResult::Accepted));
}

#[test]
fn calibration_messages_keep_coming_when_the_pilot_leaves_the_page() {
    let t = Instant::now();
    let mut core = Core::new(CoreConfig::default());
    core.handle(
        Input::OpenLink {
            id: TCP,
            request: tcp_request(),
        },
        t,
    );
    core.handle(Input::Opened { id: TCP }, t);
    let mut v = Vehicle::copter();
    let first = core.handle(rx(TCP, vec![v.heartbeat()]), t);
    drain_intervals(&mut core, &mut v, first, t);
    let page = |core: &mut Core, enabled| {
        core.handle(
            Input::PageStreams {
                system_id: 1,
                group: StreamGroup::Calibration,
                enabled,
            },
            t,
        )
    };
    let opened = page(&mut core, true);
    let asked = mag_intervals(&drain_intervals(&mut core, &mut v, opened, t));
    assert_eq!(asked, [250_000.0]);
    let running = core.handle(rx(TCP, vec![mag_progress(&mut v)]), t);
    assert!(drain_intervals(&mut core, &mut v, running, t).is_empty());

    let left = page(&mut core, false);
    assert!(
        drain_intervals(&mut core, &mut v, left, t).is_empty(),
        "still running"
    );
    let cancel = MavCmd::MAV_CMD_DO_CANCEL_MAG_CAL;
    act(&mut core, VehicleAction::CancelCompassCalibration, t);
    let ended = core.handle(rx(TCP, vec![v.ack(cancel, MavResult::MAV_RESULT_ACCEPTED)]), t);
    assert_eq!(compass_stage(&core, t), Some(CompassStage::Cancelled));
    let reset = mag_intervals(&drain_intervals(&mut core, &mut v, ended, t));
    assert_eq!(reset.len(), 1, "back to the vehicle's own rate");
}

#[test]
fn an_unanswered_start_blocks_motors_and_a_second_calibration() {
    let test = VehicleAction::MotorTestHold {
        motor: 1,
        count: 1,
        throttle_pct: 5.0,
    };
    for start in [
        VehicleAction::CalibrateLevel,
        VehicleAction::StartCompassCalibration,
        VehicleAction::StartAccelCalibration,
    ] {
        let t = Instant::now();
        let (mut core, _) = connected_core(t);
        act(&mut core, start, t);
        for blocked in [test, VehicleAction::CalibrateLevel] {
            assert_eq!(
                done(&act(&mut core, blocked, t)),
                Some(ActionResult::Unavailable {
                    reason: ActionUnavailable::Calibrating
                }),
                "{blocked:?} during {start:?}"
            );
        }
    }
}

#[test]
fn a_save_does_not_cross_a_cancel() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    let results = vec![
        mag_report(&mut v, 0, MagCalStatus::MAG_CAL_SUCCESS),
        mag_report(&mut v, 1, MagCalStatus::MAG_CAL_SUCCESS),
    ];
    core.handle(rx(TCP, results), t);
    act(&mut core, VehicleAction::CancelCompassCalibration, t);
    let save = act(&mut core, VehicleAction::SaveCompassCalibration, t);
    assert_eq!(count(&save, MavCmd::MAV_CMD_DO_ACCEPT_MAG_CAL), 0);
    assert_eq!(
        done(&save),
        Some(ActionResult::Unavailable {
            reason: ActionUnavailable::CalibrationMoved
        })
    );
}

// ---- OSD parameter menus ---------------------------------------------

fn osd_menu(core: &mut Core, op: gcs_types::OsdMenuOp, now: Instant) -> Vec<Action> {
    core.handle(
        Input::OsdMenu {
            request_id: 31,
            system_id: 1,
            screen: 5,
            op,
        },
        now,
    )
}

fn osd_menu_done(actions: &[Action]) -> Option<gcs_types::OsdMenuResult> {
    actions.iter().find_map(|a| match a {
        Action::OsdMenuDone {
            request_id: 31,
            result,
        } => Some(result.clone()),
        _ => None,
    })
}

/// The id of the `OSD_PARAM_SHOW_CONFIG` just sent.
fn shown_request(actions: &[Action]) -> u32 {
    sent(actions, TCP)
        .into_iter()
        .find_map(|m| match m {
            MavMessage::OSD_PARAM_SHOW_CONFIG(m) => Some(m.request_id),
            _ => None,
        })
        .expect("OSD_PARAM_SHOW_CONFIG sent")
}

/// The vehicle's answer for a line that holds nothing.
fn empty_line(request_id: u32) -> MavMessage {
    use gcs_proto::dialect::{OSD_PARAM_SHOW_CONFIG_REPLY_DATA, OsdParamConfigError};
    MavMessage::OSD_PARAM_SHOW_CONFIG_REPLY(OSD_PARAM_SHOW_CONFIG_REPLY_DATA {
        request_id,
        result: OsdParamConfigError::OSD_PARAM_INVALID_PARAMETER_INDEX,
        ..Default::default()
    })
}

#[test]
fn a_menu_read_gives_way_and_late_replies_do_not_reach_the_next_one() {
    use gcs_types::{OsdMenuError, OsdMenuOp, OsdMenuResult};
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let first = shown_request(&osd_menu(&mut core, OsdMenuOp::Read, t0));

    // The other menu was opened: the first read ends, the second starts.
    let mut actions = osd_menu(&mut core, OsdMenuOp::Read, t0);
    assert_eq!(
        osd_menu_done(&actions),
        Some(OsdMenuResult::Failed {
            error: OsdMenuError::Busy
        })
    );
    let second = shown_request(&actions);
    assert!(second > first);
    let late = core.handle(rx(TCP, vec![v.frame(empty_line(first))]), t0);
    assert!(sent(&late, TCP).is_empty());

    // A read changes nothing, so a parameter can be written meanwhile.
    assert_eq!(param_set_done(&param_set(&mut core, "B", 3.0, t0)), None);

    for _ in 0..crate::osd_menu::MENU_LINES {
        let id = shown_request(&actions);
        actions = core.handle(rx(TCP, vec![v.frame(empty_line(id))]), t0);
    }
    assert_eq!(
        osd_menu_done(&actions),
        Some(OsdMenuResult::Done { lines: vec![None; 9] })
    );
    let next = shown_request(&osd_menu(&mut core, OsdMenuOp::Read, t0));
    assert!(next > second + 8, "{next} after {second}");
}

fn some_line() -> gcs_types::OsdMenuLine {
    gcs_types::OsdMenuLine {
        param: "NO_SUCH".into(),
        kind: gcs_types::OsdMenuKind::Number,
        min: 0.0,
        max: 0.0,
        increment: 0.0,
    }
}

#[test]
fn a_menu_write_runs_alone_and_ends_with_the_link() {
    use gcs_types::{OsdMenuError, OsdMenuOp, OsdMenuResult};
    let failed = |error| Some(OsdMenuResult::Failed { error });
    let set = || OsdMenuOp::Set {
        line: 4,
        to: some_line(),
        held: true,
    };
    let t0 = Instant::now();
    let (mut core, _) = core_with_params(t0);
    param_set(&mut core, "B", 3.0, t0);
    assert_eq!(
        osd_menu_done(&osd_menu(&mut core, set(), t0)),
        failed(OsdMenuError::Busy)
    );

    let (mut core, _) = core_with_params(t0);
    osd_menu(&mut core, set(), t0);
    assert_eq!(
        param_set_done(&param_set(&mut core, "B", 3.0, t0)),
        Some(ParamSetResult::Failed {
            error: ParamError::Busy
        })
    );
    assert_eq!(
        osd_menu_done(&osd_menu(&mut core, OsdMenuOp::Read, t0)),
        failed(OsdMenuError::Busy)
    );
    let actions = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(osd_menu_done(&actions), failed(OsdMenuError::LinkLost));
}

#[test]
fn the_values_a_menu_write_changed_are_asked_for() {
    use gcs_proto::dialect::{OSD_PARAM_CONFIG_REPLY_DATA, OsdParamConfigError};
    use gcs_types::{OsdMenuError, OsdMenuOp, OsdMenuResult};
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let to = some_line();
    let actions = osd_menu(
        &mut core,
        OsdMenuOp::Set {
            line: 4,
            to,
            held: true,
        },
        t0,
    );
    let request_id = sent(&actions, TCP)
        .into_iter()
        .find_map(|m| match m {
            MavMessage::OSD_PARAM_CONFIG(m) => Some(m.request_id),
            _ => None,
        })
        .expect("OSD_PARAM_CONFIG sent");
    // Refused or not, the list must match the vehicle afterwards.
    let reply = MavMessage::OSD_PARAM_CONFIG_REPLY(OSD_PARAM_CONFIG_REPLY_DATA {
        request_id,
        result: OsdParamConfigError::OSD_PARAM_INVALID_PARAMETER,
    });
    let actions = core.handle(rx(TCP, vec![v.frame(reply)]), t0);
    assert_eq!(
        osd_menu_done(&actions),
        Some(OsdMenuResult::Failed {
            error: OsdMenuError::UnknownParam
        })
    );
    let asked: Vec<String> = sent(&actions, TCP)
        .into_iter()
        .filter_map(|m| match m {
            MavMessage::PARAM_REQUEST_READ(r) => r.param_id.to_str().ok().map(String::from),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 8);
    assert!(asked.contains(&"OSD5_PARAM4_EN".to_string()), "{asked:?}");
}

/// The names asked for with `PARAM_REQUEST_READ`.
fn asked_again(actions: &[Action]) -> Vec<String> {
    sent(actions, TCP)
        .into_iter()
        .filter_map(|m| match m {
            MavMessage::PARAM_REQUEST_READ(r) if r.param_index == -1 => {
                r.param_id.to_str().ok().map(String::from)
            }
            _ => None,
        })
        .collect()
}

/// A list read beside a write may hold the old value.
#[test]
fn values_written_during_a_download_are_asked_for_after_it() {
    use crate::params::ParamOp;
    use gcs_types::OsdMenuOp;
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set(&mut core, "B", 3.0, t0);
    params_request(&mut core, ParamOp::Download, t0);
    core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 1, 2))]), t0);
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("A", 1.0, 0, 2))]), t0);
    assert_eq!(asked_again(&actions), ["B"]);

    osd_menu(
        &mut core,
        OsdMenuOp::Set {
            line: 4,
            to: some_line(),
            held: true,
        },
        t0,
    );
    params_request(&mut core, ParamOp::Download, t0);
    let mut now = t0;
    let mut early = Vec::new();
    for _ in 0..crate::osd_menu::REQUEST_TRIES {
        now += crate::osd_menu::REPLY_TIMEOUT;
        early.extend(core.handle(Input::Tick, now));
    }
    assert!(osd_menu_done(&early).is_some());
    assert_eq!(asked_again(&early), Vec::<String>::new());
    core.handle(rx(TCP, vec![v.frame(param_value("A", 1.0, 0, 2))]), now);
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 1, 2))]), now);
    assert_eq!(asked_again(&actions).len(), 8);
}

// ---- logs ----------------------------------------------------------------

fn log_entry(id: u16, count: u16) -> MavMessage {
    MavMessage::LOG_ENTRY(gcs_proto::dialect::LOG_ENTRY_DATA {
        time_utc: 1_700_000_000,
        size: 180,
        id,
        num_logs: count,
        last_log_num: count,
    })
}

fn log_data(id: u16, ofs: u32) -> MavMessage {
    MavMessage::LOG_DATA(gcs_proto::dialect::LOG_DATA_DATA {
        ofs,
        id,
        count: 90,
        data: [7; 90],
    })
}

fn logs_done(actions: &[Action]) -> Option<&LogOutcome> {
    actions.iter().find_map(|a| match a {
        Action::LogsDone { outcome, .. } => Some(outcome),
        _ => None,
    })
}

fn request_logs(core: &mut Core, op: LogOp, now: Instant) -> Vec<Action> {
    core.handle(
        Input::Logs {
            request_id: 5,
            system_id: 1,
            op,
        },
        now,
    )
}

#[test]
fn lists_and_downloads_a_log() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let actions = request_logs(&mut core, LogOp::List, t0);
    assert!(matches!(sent(&actions, TCP)[0], MavMessage::LOG_REQUEST_LIST(_)));
    assert_eq!(core.snapshot(t0).vehicles[0].log_transfer.unwrap().log_id, None);
    let actions = core.handle(rx(TCP, vec![v.frame(log_entry(1, 1))]), t0);
    let Some(LogOutcome::Listed(logs)) = logs_done(&actions) else {
        panic!("{actions:?}");
    };

    let log = logs[0];
    let actions = request_logs(&mut core, LogOp::Download(log), t0);
    assert!(matches!(sent(&actions, TCP)[0], MavMessage::LOG_REQUEST_DATA(_)));
    let actions = core.handle(rx(TCP, vec![v.frame(log_data(1, 0))]), t0);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::LogData { offset: 0, bytes, .. } if bytes.len() == 90))
    );
    assert!(
        !actions.iter().any(|a| matches!(a, Action::Record { .. })),
        "log data is not copied into the telemetry log"
    );
    let progress = core.snapshot(t0).vehicles[0].log_transfer.unwrap();
    assert_eq!(
        (progress.log_id, progress.done, progress.total),
        (Some(1), 90, Some(180))
    );
    let actions = core.handle(rx(TCP, vec![v.frame(log_data(1, 90))]), t0);
    assert_eq!(
        logs_done(&actions),
        Some(&LogOutcome::Downloaded {
            bytes: 180,
            shorter: false
        })
    );
    assert!(matches!(
        sent(&actions, TCP).last(),
        Some(MavMessage::LOG_REQUEST_END(_))
    ));
    assert_eq!(core.snapshot(t0).vehicles[0].log_transfer, None);
}

#[test]
fn logs_need_a_disarmed_vehicle_and_one_request_at_a_time() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    request_logs(&mut core, LogOp::List, t0);
    let actions = request_logs(&mut core, LogOp::List, t0);
    assert_eq!(logs_done(&actions), Some(&LogOutcome::Failed(LogError::Busy)));

    // Arming ends the running request.
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    let actions = core.handle(Input::Tick, t0);
    assert_eq!(logs_done(&actions), Some(&LogOutcome::Failed(LogError::Armed)));
    let actions = request_logs(&mut core, LogOp::List, t0);
    assert_eq!(logs_done(&actions), Some(&LogOutcome::Failed(LogError::Armed)));
}

#[test]
fn arming_ends_a_running_download() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    request_logs(&mut core, LogOp::List, t0);
    let actions = core.handle(rx(TCP, vec![v.frame(log_entry(1, 1))]), t0);
    let Some(LogOutcome::Listed(logs)) = logs_done(&actions) else {
        panic!("{actions:?}");
    };
    let log = logs[0];
    request_logs(&mut core, LogOp::Download(log), t0);
    core.handle(rx(TCP, vec![v.frame(log_data(1, 0))]), t0);
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    let actions = core.handle(Input::Tick, t0);
    assert_eq!(logs_done(&actions), Some(&LogOutcome::Failed(LogError::Armed)));
    assert_eq!(core.snapshot(t0).vehicles[0].log_transfer, None);
}

#[test]
fn log_requests_end_with_their_link_a_cancel_or_a_full_disk() {
    let t0 = Instant::now();
    let failed = |error| Some(LogOutcome::Failed(error));
    let (mut core, _) = connected_core(t0);
    request_logs(&mut core, LogOp::List, t0);
    let actions = core.handle(Input::CancelLogs { system_id: 1 }, t0);
    assert_eq!(logs_done(&actions).cloned(), failed(LogError::Cancelled));
    assert!(matches!(sent(&actions, TCP)[0], MavMessage::LOG_REQUEST_END(_)));

    request_logs(&mut core, LogOp::List, t0);
    let message = "no space".to_owned();
    let actions = core.handle(
        Input::LogStorageFailed {
            request_id: 5,
            message: message.clone(),
        },
        t0,
    );
    assert_eq!(logs_done(&actions).cloned(), failed(LogError::Disk { message }));

    request_logs(&mut core, LogOp::List, t0);
    let actions = core.handle(
        Input::Failed {
            id: TCP,
            error: "gone".into(),
        },
        t0,
    );
    assert_eq!(logs_done(&actions).cloned(), failed(LogError::LinkLost));
}

#[test]
fn a_cancelled_log_that_still_arrives_is_stopped_again() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let log = VehicleLog {
        id: 1,
        time_utc_s: None,
        size_bytes: 100_000,
    };
    let ends = |actions: &[Action]| {
        sent(actions, TCP)
            .iter()
            .filter(|m| matches!(m, MavMessage::LOG_REQUEST_END(_)))
            .count()
    };
    request_logs(&mut core, LogOp::Download(log), t0);
    let actions = core.handle(Input::CancelLogs { system_id: 1 }, t0);
    assert_eq!(ends(&actions), 1);
    // Packets on their way are no reason to ask again; later ones are.
    let mut after = |ms, id| {
        let frame = v.frame(log_data(id, 0));
        ends(&core.handle(rx(TCP, vec![frame]), t0 + Duration::from_millis(ms)))
    };
    assert_eq!(after(500, 1), 0);
    assert_eq!(after(1100, 2), 0);
    assert_eq!(after(1200, 1), 1);
    assert_eq!(after(1300, 1), 0);
}

// ---- files ---------------------------------------------------------------

fn files_done(actions: &[Action]) -> Option<&FileOutcome> {
    actions.iter().find_map(|a| match a {
        Action::FilesDone { outcome, .. } => Some(outcome),
        _ => None,
    })
}

fn request_files(core: &mut Core, op: FileOp, now: Instant) -> Vec<Action> {
    core.handle(
        Input::Files {
            request_id: 6,
            system_id: 1,
            op,
        },
        now,
    )
}

fn list_root() -> FileOp {
    FileOp::List { path: "/".into() }
}

fn download_x() -> FileOp {
    FileOp::Download { path: "/x".into() }
}

fn ftp_requests(actions: &[Action]) -> Vec<Packet> {
    sent(actions, TCP)
        .iter()
        .filter_map(|m| match m {
            MavMessage::FILE_TRANSFER_PROTOCOL(d) => Some(Packet::decode(&d.payload)),
            _ => None,
        })
        .collect()
}

/// Lets the disk answer until the job ends; returns every action.
fn serve_files(
    core: &mut Core,
    v: &mut Vehicle,
    disk: &mut FakeDisk,
    first: Vec<Action>,
    now: Instant,
) -> Vec<Action> {
    let mut all = first;
    let mut from = 0;
    while files_done(&all).is_none() {
        let requests = ftp_requests(&all[from..]);
        assert!(!requests.is_empty(), "nothing asked, nothing done");
        from = all.len();
        for request in requests {
            for answer in disk.handle(&request) {
                let frame = v.frame(answer.to_message((core.config.gcs_system_id, 190)));
                all.extend(core.handle(rx(TCP, vec![frame]), now));
            }
        }
    }
    all
}

#[test]
fn lists_and_downloads_a_file() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[("/x", Some(&[7; 500]))]);
    let first = request_files(&mut core, list_root(), t0);
    assert_eq!(
        core.snapshot(t0).vehicles[0].file_transfer.as_ref().unwrap().task,
        FileTask::List
    );
    let actions = serve_files(&mut core, &mut v, &mut disk, first, t0);
    let Some(FileOutcome::Listed(files)) = files_done(&actions) else {
        panic!("{actions:?}");
    };
    assert_eq!(files[0].path, "/x");

    let first = request_files(&mut core, download_x(), t0);
    let actions = serve_files(&mut core, &mut v, &mut disk, first, t0);
    assert_eq!(
        files_done(&actions),
        Some(&FileOutcome::Downloaded { bytes: 500 })
    );
    let stored: usize = actions
        .iter()
        .map(|a| match a {
            Action::FileData { bytes, .. } => bytes.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(stored, 500);
    let with_data = |frame: &RawFrame| match decode(frame) {
        Ok(MavMessage::FILE_TRANSFER_PROTOCOL(d)) => {
            let p = Packet::decode(&d.payload);
            let read = [Opcode::BurstReadFile as u8, Opcode::ReadFile as u8].contains(&p.req_opcode);
            p.opcode == Opcode::Ack as u8 && read
        }
        _ => false,
    };
    let copied = actions
        .iter()
        .any(|a| matches!(a, Action::Record { frame } if with_data(frame)));
    assert!(!copied, "file data is not copied into the telemetry log");
    assert_eq!(core.snapshot(t0).vehicles[0].file_transfer, None);
}

#[test]
fn what_no_download_keeps_is_recorded() {
    use crate::params::ParamOp;
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let recorded = |actions: &[Action]| {
        actions
            .iter()
            .any(|a| matches!(a, Action::Record { frame } if frame.system_id() == 1))
    };

    // Log data on its way when the download was cancelled.
    let actions = core.handle(rx(TCP, vec![v.frame(log_data(1, 0))]), t0);
    assert!(recorded(&actions));

    // Another ground station reads log 2 while this one downloads log 1.
    let log = VehicleLog {
        id: 1,
        time_utc_s: None,
        size_bytes: 900,
    };
    request_logs(&mut core, LogOp::Download(log), t0);
    for (id, expected) in [(2, true), (1, false)] {
        let actions = core.handle(rx(TCP, vec![v.frame(log_data(id, 0))]), t0);
        assert_eq!(recorded(&actions), expected, "log {id}");
    }

    // A parameter download runs beside a file download, both over FTP. Of the
    // file, only the packet with its data is left out.
    let opened = ftp_requests(&request_files(&mut core, download_x(), t0));
    let params = ftp_requests(&params_request(&mut core, ParamOp::Download, t0));
    assert_ne!(opened[0].session, params[0].session);
    let mut disk = FakeDisk::new(&[("/x", Some(b"x"))]);
    let mut hear = |core: &mut Core, request: &Packet, gcs: u8| {
        let answer = disk.handle(request).remove(0);
        core.handle(rx(TCP, vec![v.frame(answer.to_message((gcs, 190)))]), t0)
    };
    let us = core.config.gcs_system_id;
    assert!(recorded(&hear(&mut core, &params[0], us)));
    let actions = hear(&mut core, &opened[0], us);
    assert!(recorded(&actions));
    let read = ftp_requests(&actions).remove(0);
    assert!(recorded(&hear(&mut core, &read, us - 1)), "for another station");
    assert!(!recorded(&hear(&mut core, &read, us)));
}

#[test]
fn only_folders_may_be_read_while_armed() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[("/x", Some(b"x"))]);
    let failed = |error| Some(FileOutcome::failed(error));

    // Arming stops a download, and the vehicle's file is closed.
    request_files(&mut core, download_x(), t0);
    let actions = request_files(&mut core, list_root(), t0);
    assert_eq!(files_done(&actions).cloned(), failed(FileError::Busy));
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    let actions = core.handle(Input::Tick, t0);
    assert_eq!(files_done(&actions).cloned(), failed(FileError::Armed));
    assert_eq!(ftp_requests(&actions)[0].opcode, Opcode::TerminateSession as u8);

    let remove = FileOp::Change(FileChange::CreateFolder { path: "/n".into() });
    let upload = FileOp::Upload {
        path: "/y".into(),
        data: vec![1],
        replace: false,
    };
    let search = FileOp::Search {
        folders: vec!["/".into()],
    };
    for op in [download_x(), upload, remove, search] {
        let actions = request_files(&mut core, op, t0);
        assert_eq!(files_done(&actions).cloned(), failed(FileError::Armed));
        assert!(ftp_requests(&actions).is_empty());
    }

    // Looking still works, and goes on through ticks.
    let mut first = request_files(&mut core, list_root(), t0);
    first.extend(core.handle(Input::Tick, t0));
    let actions = serve_files(&mut core, &mut v, &mut disk, first, t0);
    assert!(matches!(files_done(&actions), Some(FileOutcome::Listed(_))));
}

#[test]
fn an_upload_closes_its_file_before_it_ends() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[]);
    let upload = FileOp::Upload {
        path: "/a.lua".into(),
        data: vec![1; 700],
        replace: true,
    };
    let create = ftp_requests(&request_files(&mut core, upload, t0));
    disk.handle(&create[0]);
    let actions = core.handle(Input::CancelFiles { system_id: 1 }, t0);
    assert_eq!(files_done(&actions), None);
    let actions = serve_files(&mut core, &mut v, &mut disk, actions, t0);
    assert_eq!(
        files_done(&actions),
        Some(&FileOutcome::failed(FileError::Cancelled))
    );
    assert!(disk.files.is_empty());
}

#[test]
fn file_requests_end_with_their_link_or_a_full_disk() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    request_files(&mut core, download_x(), t0);
    let full = Input::FileStorageFailed {
        request_id: 6,
        message: "disk full".into(),
    };
    let actions = core.handle(full, t0);
    let message = "disk full".into();
    assert_eq!(
        files_done(&actions),
        Some(&FileOutcome::failed(FileError::Disk { message }))
    );
    request_files(&mut core, download_x(), t0);
    let actions = core.handle(Input::Close { id: TCP }, t0);
    assert_eq!(
        files_done(&actions),
        Some(&FileOutcome::failed(FileError::LinkLost))
    );
}

#[test]
fn file_requests_never_reuse_a_number() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[("/x", Some(b"x"))]);
    let mut last = None;
    for op in [list_root(), download_x(), list_root(), list_root()] {
        let first = request_files(&mut core, op, t0);
        let seq = ftp_requests(&first)[0].seq;
        assert_ne!(Some(seq), last);
        let actions = serve_files(&mut core, &mut v, &mut disk, first, t0);
        last = ftp_requests(&actions).last().map(|p| p.seq);
    }
}

#[test]
fn deleting_stops_with_the_arm_command() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[("/x", Some(b"x")), ("/y", Some(b"y"))]);
    let items = ["/x", "/y"].map(|path| gcs_types::FileRemoval {
        path: path.into(),
        is_dir: false,
    });
    let remove = FileOp::Change(FileChange::Remove { items: items.into() });
    let first = ftp_requests(&request_files(&mut core, remove, t0));
    act(&mut core, VehicleAction::Arm, t0);
    // The vehicle's answer comes before its heartbeat says "armed".
    let answer = disk.handle(&first[0]).remove(0);
    let frame = v.frame(answer.to_message((core.config.gcs_system_id, 190)));
    let actions = core.handle(rx(TCP, vec![frame]), t0);
    assert!(ftp_requests(&actions).is_empty());
    assert!(matches!(
        files_done(&actions),
        Some(FileOutcome::Failed {
            error: FileError::Armed,
            ..
        })
    ));
}

#[test]
fn each_vehicle_has_its_own_file_request_numbers() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    let mut disk = FakeDisk::new(&[("/x", Some(b"x"))]);
    let first = request_files(&mut core, list_root(), t0);
    let actions = serve_files(&mut core, &mut v, &mut disk, first, t0);
    let last = ftp_requests(&actions).last().unwrap().seq;
    // What another vehicle was asked in between does not move this one's on.
    core.last_file_seq
        .insert(2, last.wrapping_sub(crate::ftp::SEQ_STEP));
    let first = request_files(&mut core, list_root(), t0);
    assert_eq!(
        ftp_requests(&first)[0].seq,
        last.wrapping_add(crate::ftp::SEQ_STEP)
    );
}

// ---- only to a disarmed vehicle (ADR 0028) ---------------------------------

fn heartbeat_requests(actions: &[Action]) -> usize {
    commands(actions, TCP)
        .iter()
        .filter(|c| c.command == MavCmd::MAV_CMD_REQUEST_MESSAGE && c.param1 == HEARTBEAT_DATA::ID as f32)
        .count()
}

fn param_sets(actions: &[Action]) -> usize {
    sent(actions, TCP)
        .iter()
        .filter(|m| matches!(m, MavMessage::PARAM_SET(_)))
        .count()
}

#[test]
fn a_write_without_the_hold_waits_for_a_disarmed_heartbeat() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let actions = param_set_with(&mut core, "B", 3.0, false, t0);
    assert_eq!((param_sets(&actions), heartbeat_requests(&actions)), (0, 1));

    // Another reader's answer is no echo of a write that was not sent yet.
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 2.5, 1, 2))]), t0);
    assert_eq!(param_set_done(&actions), None);

    let t1 = t0 + Duration::from_millis(900);
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t1);
    assert_eq!(param_sets(&actions), 1);
    // The time for the echo starts when the write goes out.
    let actions = core.handle(Input::Tick, t1 + Duration::from_millis(900));
    assert_eq!((param_sets(&actions), heartbeat_requests(&actions)), (0, 0));
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 1, 2))]), t1);
    assert!(matches!(param_set_done(&actions), Some(ParamSetResult::Done { param }) if param.value == 3.0));
}

/// The drone armed at 38.2, the write left at 38.88 and the armed heartbeat
/// came at 38.91.
#[test]
fn a_write_right_after_an_unnoticed_arming_is_not_sent() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    v.armed = true;
    assert!(!core.snapshot(t0).vehicles[0].armed, "not known yet");
    let actions = param_set_with(&mut core, "B", 3.0, false, t0);
    assert_eq!(param_sets(&actions), 0);
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(param_sets(&actions), 0);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::Armed
        })
    );
    // With the hold it goes out at once.
    let actions = param_set(&mut core, "B", 3.0, t0);
    assert_eq!((param_sets(&actions), heartbeat_requests(&actions)), (1, 0));
}

#[test]
fn a_repeated_write_checks_again_and_then_only_asks() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set_with(&mut core, "B", 3.0, false, t0);
    assert_eq!(param_sets(&core.handle(rx(TCP, vec![v.heartbeat()]), t0)), 1);
    let t1 = t0 + crate::param_write::WRITE_TIMEOUT;
    let actions = core.handle(Input::Tick, t1);
    assert_eq!((param_sets(&actions), heartbeat_requests(&actions)), (0, 1));
    v.armed = true;
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t1);
    assert_eq!(param_sets(&actions), 0);
    assert_eq!(asked_again(&actions), ["B"], "the first one may have arrived");
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 3.0, 1, 2))]), t1);
    assert!(matches!(
        param_set_done(&actions),
        Some(ParamSetResult::Done { .. })
    ));
}

/// The first `PARAM_SET` was lost: the vehicle didn't reject the value, so the
/// change can wait for the hold.
#[test]
fn a_lost_write_stopped_by_arming_says_so() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set_with(&mut core, "B", 3.0, false, t0);
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    let t1 = t0 + crate::param_write::WRITE_TIMEOUT;
    core.handle(Input::Tick, t1);
    v.armed = true;
    core.handle(rx(TCP, vec![v.heartbeat()]), t1);
    let actions = core.handle(rx(TCP, vec![v.frame(param_value("B", 2.5, 1, 2))]), t1);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::Armed
        })
    );
}

#[test]
fn a_repeated_write_without_a_heartbeat_asks_what_the_vehicle_has() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set_with(&mut core, "B", 3.0, false, t0);
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    let t1 = t0 + crate::param_write::WRITE_TIMEOUT;
    core.handle(Input::Tick, t1);
    let t2 = t1 + crate::disarmed_check::CHECK_TIMEOUT;
    let actions = core.handle(Input::Tick, t2);
    assert_eq!((param_sets(&actions), param_set_done(&actions)), (0, None));
    assert_eq!(asked_again(&actions), ["B"]);
    assert!(asked_again(&core.handle(Input::Tick, t2)).is_empty(), "once");
    let actions = core.handle(Input::Tick, t2 + crate::param_write::WRITE_TIMEOUT);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::NoReply
        })
    );
}

/// A gimbal has the vehicle's system ID and is never armed; a heartbeat on
/// another link may be older than the request.
#[test]
fn only_the_autopilot_on_the_same_link_decides() {
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    param_set_with(&mut core, "B", 3.0, false, t0);
    let gimbal = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: MavType::MAV_TYPE_GIMBAL,
        autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    });
    let header = FrameHeader {
        system_id: 1,
        component_id: 154,
        sequence: 0,
    };
    let actions = core.handle(rx(TCP, vec![encode(header, &gimbal, MavlinkVersion::V2)]), t0);
    assert_eq!(param_sets(&actions), 0, "a gimbal");
    core.check_disarmed(TCP + 1, 1, false, t0);
    assert!(core.param_writes[&1].check.is_some(), "another link");
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(param_sets(&actions), 1);
}

/// The reply to the first `OSD_PARAM_CONFIG` came while its repeat was held
/// back: the repeat is out of date and must not decide anything.
#[test]
fn a_late_menu_reply_drops_the_repeat_that_was_held_back() {
    use gcs_proto::dialect::{OSD_PARAM_CONFIG_REPLY_DATA, OsdParamConfigError};
    use gcs_types::{OsdMenuError, OsdMenuOp, OsdMenuResult};
    let config = |actions: &[Action]| {
        sent(actions, TCP).into_iter().find_map(|m| match m {
            MavMessage::OSD_PARAM_CONFIG(m) => Some(m.request_id),
            _ => None,
        })
    };
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let set = OsdMenuOp::Set {
        line: 4,
        to: some_line(),
        held: false,
    };
    osd_menu(&mut core, set, t0);
    let request_id = config(&core.handle(rx(TCP, vec![v.heartbeat()]), t0)).expect("sent");
    let t1 = t0 + crate::osd_menu::REPLY_TIMEOUT;
    let actions = core.handle(Input::Tick, t1);
    assert_eq!((config(&actions), heartbeat_requests(&actions)), (None, 1));

    let reply = MavMessage::OSD_PARAM_CONFIG_REPLY(OSD_PARAM_CONFIG_REPLY_DATA {
        request_id,
        result: OsdParamConfigError::OSD_PARAM_SUCCESS,
    });
    let show = shown_request(&core.handle(rx(TCP, vec![v.frame(reply)]), t1));
    v.armed = true;
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t1);
    assert_eq!((config(&actions), osd_menu_done(&actions)), (None, None));
    let actions = core.handle(rx(TCP, vec![v.frame(empty_line(show))]), t1);
    assert_eq!(
        osd_menu_done(&actions),
        Some(OsdMenuResult::Failed {
            error: OsdMenuError::NotKept { line: None }
        })
    );
}

#[test]
fn a_write_without_the_hold_ends_when_no_heartbeat_comes() {
    let t0 = Instant::now();
    let (mut core, _) = core_with_params(t0);
    param_set_with(&mut core, "B", 3.0, false, t0);
    let actions = core.handle(Input::Tick, t0 + crate::disarmed_check::CHECK_TIMEOUT);
    assert_eq!(param_sets(&actions), 0);
    assert_eq!(
        param_set_done(&actions),
        Some(ParamSetResult::Failed {
            error: ParamError::NoLink
        })
    );
}

#[test]
fn a_menu_line_without_the_hold_needs_a_disarmed_vehicle_too() {
    use gcs_types::{OsdMenuError, OsdMenuOp, OsdMenuResult};
    let configs = |actions: &[Action]| {
        sent(actions, TCP)
            .iter()
            .filter(|m| matches!(m, MavMessage::OSD_PARAM_CONFIG(_)))
            .count()
    };
    let set = || OsdMenuOp::Set {
        line: 4,
        to: some_line(),
        held: false,
    };
    let t0 = Instant::now();
    let (mut core, mut v) = core_with_params(t0);
    let actions = osd_menu(&mut core, set(), t0);
    assert_eq!((configs(&actions), heartbeat_requests(&actions)), (0, 1));
    assert_eq!(configs(&core.handle(rx(TCP, vec![v.heartbeat()]), t0)), 1);

    let (mut core, mut v) = core_with_params(t0);
    osd_menu(&mut core, set(), t0);
    v.armed = true;
    let actions = core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(configs(&actions), 0);
    assert_eq!(
        osd_menu_done(&actions),
        Some(OsdMenuResult::Failed {
            error: OsdMenuError::Armed
        })
    );
}

/// The app asked only when the link connected, so only the first vehicle
/// got any live values.
#[test]
fn a_second_vehicle_on_the_same_link_is_asked_for_rates_too() {
    let t0 = Instant::now();
    let (mut core, _) = connected_core(t0);
    let heartbeat = |sequence| {
        let header = FrameHeader {
            system_id: 2,
            component_id: 1,
            sequence,
        };
        let message = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        });
        encode(header, &message, MavlinkVersion::V2)
    };
    let rates = |actions: &[Action]| {
        commands(actions, TCP)
            .iter()
            .filter(|c| c.target_system == 2 && c.command == MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL)
            .count()
    };
    assert_eq!(rates(&core.handle(rx(TCP, vec![heartbeat(0)]), t0)), 1);
    assert_eq!(rates(&core.handle(rx(TCP, vec![heartbeat(1)]), t0)), 0, "once");
}

// ---- updates of the app (ADR 0035) -----------------------------------------

fn update_blocker(core: &Core, t: Instant) -> Option<UpdateBlocker> {
    core.snapshot(t).update_blocker
}

#[test]
fn an_armed_vehicle_blocks_an_update_also_when_it_is_not_heard_any_more() {
    let t0 = Instant::now();
    let (core, _) = connected_core(t0);
    assert_eq!(update_blocker(&core, t0), None);
    let (mut core, _) = armed_copter(t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::Armed));
    let later = t0 + Duration::from_secs(600);
    core.handle(Input::Tick, later);
    assert!(core.snapshot(later).vehicles[0].stale);
    assert_eq!(update_blocker(&core, later), Some(UpdateBlocker::Armed));
}

#[test]
fn arming_blocks_an_update_before_the_vehicle_says_it_is_armed() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    act(&mut core, VehicleAction::Arm, t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::Armed));
    let refused = v.ack(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM, MavResult::MAV_RESULT_FAILED);
    core.handle(rx(TCP, vec![refused]), t0);
    assert_eq!(update_blocker(&core, t0), None);
}

#[test]
fn a_motor_test_blocks_an_update_until_the_motor_must_have_stopped() {
    let t0 = Instant::now();
    let (mut core, mut v) = holding(t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::MotorTest));
    act(&mut core, VehicleAction::MotorTestStop, t0);
    v.armed = false;
    core.handle(rx(TCP, vec![v.heartbeat()]), t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::MotorTest));
    let stopped = t0 + crate::motor_hold::MAY_RUN;
    assert_ne!(update_blocker(&core, stopped), Some(UpdateBlocker::MotorTest));
}

#[test]
fn a_calibration_blocks_an_update_until_its_result_is_saved() {
    let t = Instant::now();
    let (mut core, mut v) = connected_core(t);
    act(&mut core, VehicleAction::StartCompassCalibration, t);
    let start = MavCmd::MAV_CMD_DO_START_MAG_CAL;
    core.handle(rx(TCP, vec![v.ack(start, MavResult::MAV_RESULT_ACCEPTED)]), t);
    assert_eq!(update_blocker(&core, t), Some(UpdateBlocker::Calibration));
    let results = vec![
        mag_report(&mut v, 0, MagCalStatus::MAG_CAL_SUCCESS),
        mag_report(&mut v, 1, MagCalStatus::MAG_CAL_SUCCESS),
    ];
    core.handle(rx(TCP, results), t);
    assert_eq!(compass_stage(&core, t), Some(CompassStage::Review));
    assert_eq!(update_blocker(&core, t), Some(UpdateBlocker::Calibration));
}

#[test]
fn a_transfer_and_an_unanswered_command_block_an_update() {
    let t0 = Instant::now();
    let (mut core, mut v) = connected_core(t0);
    without_ftp(&mut core, &mut v, t0);
    assert_eq!(update_blocker(&core, t0), None);
    params_request(&mut core, crate::params::ParamOp::Download, t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::Transfer));
    core.handle(rx(TCP, vec![v.frame(param_value("A", 1.0, 0, 1))]), t0);
    assert_eq!(update_blocker(&core, t0), None);
    act(&mut core, VehicleAction::Disarm, t0);
    assert_eq!(update_blocker(&core, t0), Some(UpdateBlocker::Command));
}
