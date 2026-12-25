//! The MAVLink mission protocol (<https://mavlink.io/en/services/mission.html>)
//! for the mission, fence and rally lists: one [`Transfer`] per vehicle, a
//! pure state machine fed with messages and clock ticks.
//!
//! **Upload.** The GCS sends `MISSION_COUNT`; the vehicle asks for each item
//! with `MISSION_REQUEST_INT` (or the older `MISSION_REQUEST`) and ends with a
//! `MISSION_ACK`. The vehicle drives the pace and asks again by itself when an
//! item is lost (ArduPilot every second, giving up after 8 s,
//! `MissionItemProtocol::update`), so the GCS only resends the count while no
//! request has come. An empty list is cleared with `MISSION_CLEAR_ALL`.
//!
//! A mission of only the home item is cleared too. Item 0 is home, which
//! ArduPilot keeps itself. Sent as a one-item list to a vehicle without a
//! mission, `AP_Mission::add_cmd` first stores the vehicle's own home and
//! then our item behind it: a stray waypoint at home.
//!
//! **Unset params** ([`MissionItem`]'s `None`, `null` in a `.plan` file).
//! ArduPilot takes MAVLink's NaN only in a few params of a few commands and
//! otherwise refuses the whole list (`AP_Mission::sanity_check_params`), also
//! for a param it ignores. So an ignored param is sent as 0. A param the
//! vehicle acts on must have a value: there 0 is a command of its own, and
//! [`check_items`] refuses the list before anything is sent.
//!
//! **Download.** The GCS sends `MISSION_REQUEST_LIST`, gets `MISSION_COUNT`,
//! asks for each item with `MISSION_REQUEST_INT` and ends with `MISSION_ACK`.
//! Here the GCS drives the pace and repeats a request that went unanswered.
//!
//! **Verify.** After an accepted upload the list is downloaded again and
//! compared. ArduPilot packs items (`AP_Mission::mavlink_int_to_mission_cmd`):
//! it rounds some params, drops params the vehicle type ignores and returns
//! unused params as 0, so params only produce [`StoredDifference`]s. The
//! count, the commands, the positions of items that have one and their
//! altitude frame must match exactly.
//!
//! After a fence upload the count may lag: `AC_PolyFence_loader::write_fence`
//! sets it to 0, the vehicle accepts the upload, and only its next fence update
//! counts the stored points (`index_eeprom`). So a fence count that doesn't
//! match is asked for again, up to [`MAX_RECOUNTS`] times, before it is an error.
//!
//! A transfer that has to give up tells the vehicle with
//! `MISSION_ACK(MAV_MISSION_OPERATION_CANCELLED)`.

use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    MISSION_ACK_DATA, MISSION_CLEAR_ALL_DATA, MISSION_COUNT_DATA, MISSION_ITEM_INT_DATA,
    MISSION_REQUEST_INT_DATA, MISSION_REQUEST_LIST_DATA, MavCmd, MavFrame, MavMessage, MavMissionResult,
    MavMissionType,
};
use gcs_types::{
    MissionError, MissionFrame, MissionItem, MissionRejection, MissionResult, MissionTransfer, MissionType,
    StoredDifference, TransferStage,
};
use num_traits::FromPrimitive;

/// Silence after which the GCS repeats its last message.
pub const RETRY_TIMEOUT: Duration = Duration::from_millis(1500);
/// Repeats before a transfer gives up. Five silent periods (7.5 s) stay
/// inside ArduPilot's own 8 s upload timeout.
pub const MAX_RETRIES: u8 = 5;
/// Wait before a fence count that doesn't match is asked for again. ArduPilot
/// counts in its fence update, meant to run at 10 Hz (`AC_Fence::update`).
pub const RECOUNT_DELAY: Duration = Duration::from_millis(400);
/// Times a fence count is asked for again (2 s in all) before the mismatch is
/// reported.
pub const MAX_RECOUNTS: u8 = 5;
/// Degrees ⇄ the `1e7`-scaled integers of `MISSION_ITEM_INT`.
const E7: f64 = 1e7;
/// Params closer than this (relative to their size, at least 1) are equal.
const PARAM_TOLERANCE: f64 = 1e-4;
/// Altitudes closer than this are equal. ArduPilot stores centimetres.
const ALT_TOLERANCE_M: f64 = 0.01;

/// `MAV_CMD`s whose item carries a position: ArduPilot keeps their x, y
/// and z as a location (`AP_Mission::stored_in_location`), everything else
/// as plain numbers, and returns those with frame 0.
pub fn has_location(command: u16) -> bool {
    matches!(
        command,
        16      // NAV_WAYPOINT
        | 17    // NAV_LOITER_UNLIM
        | 18    // NAV_LOITER_TURNS
        | 19    // NAV_LOITER_TIME
        | 21    // NAV_LAND
        | 22    // NAV_TAKEOFF
        | 30    // NAV_CONTINUE_AND_CHANGE_ALT
        | 31    // NAV_LOITER_TO_ALT
        | 36    // NAV_ARC_WAYPOINT
        | 82    // NAV_SPLINE_WAYPOINT
        | 84    // NAV_VTOL_TAKEOFF
        | 85    // NAV_VTOL_LAND
        | 92    // NAV_GUIDED_ENABLE
        | 94    // NAV_PAYLOAD_PLACE
        | 179   // DO_SET_HOME
        | 188   // DO_RETURN_PATH_START
        | 189   // DO_LAND_START
        | 191   // DO_GO_AROUND
        | 195   // DO_SET_ROI_LOCATION
        | 201   // DO_SET_ROI
        | 5000  // NAV_FENCE_RETURN_POINT
        | 5001  // NAV_FENCE_POLYGON_VERTEX_INCLUSION
        | 5002  // NAV_FENCE_POLYGON_VERTEX_EXCLUSION
        | 5003  // NAV_FENCE_CIRCLE_INCLUSION
        | 5004  // NAV_FENCE_CIRCLE_EXCLUSION
        | 5100 // NAV_RALLY_POINT
    )
}

pub fn wire_type(t: MissionType) -> MavMissionType {
    match t {
        MissionType::Mission => MavMissionType::MAV_MISSION_TYPE_MISSION,
        MissionType::Fence => MavMissionType::MAV_MISSION_TYPE_FENCE,
        MissionType::Rally => MavMissionType::MAV_MISSION_TYPE_RALLY,
    }
}

fn wire_frame(frame: MissionFrame) -> MavFrame {
    match frame {
        MissionFrame::Amsl => MavFrame::MAV_FRAME_GLOBAL,
        MissionFrame::Relative => MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
        MissionFrame::Terrain => MavFrame::MAV_FRAME_GLOBAL_TERRAIN_ALT,
        MissionFrame::Mission => MavFrame::MAV_FRAME_MISSION,
    }
}

/// The frame of a received item. The deprecated `*_INT` frames mean the
/// same; anything else carries no usable position.
#[allow(deprecated)]
fn item_frame(frame: MavFrame) -> MissionFrame {
    match frame {
        MavFrame::MAV_FRAME_GLOBAL | MavFrame::MAV_FRAME_GLOBAL_INT => MissionFrame::Amsl,
        MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT | MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT_INT => {
            MissionFrame::Relative
        }
        MavFrame::MAV_FRAME_GLOBAL_TERRAIN_ALT | MavFrame::MAV_FRAME_GLOBAL_TERRAIN_ALT_INT => {
            MissionFrame::Terrain
        }
        _ => MissionFrame::Mission,
    }
}

fn nan_to_none(v: f32) -> Option<f32> {
    (!v.is_nan()).then_some(v)
}

/// x and y as sent: scaled degrees for a position, plain numbers otherwise.
fn wire_xy(item: &MissionItem) -> (i32, i32) {
    if item.frame == MissionFrame::Mission {
        (item.lat_deg.round() as i32, item.lon_deg.round() as i32)
    } else {
        (
            (item.lat_deg * E7).round() as i32,
            (item.lon_deg * E7).round() as i32,
        )
    }
}

/// A list item as `MISSION_ITEM_INT`; unset params are sent as 0 (see the
/// module documentation and [`check_items`]). `None` for a command number our
/// dialect does not know.
pub fn to_wire(
    item: &MissionItem,
    seq: u16,
    target: (u8, u8),
    mission_type: MissionType,
) -> Option<MISSION_ITEM_INT_DATA> {
    let command = MavCmd::from_u16(item.command)?;
    let (x, y) = wire_xy(item);
    Some(MISSION_ITEM_INT_DATA {
        param1: item.param1.unwrap_or(0.0),
        param2: item.param2.unwrap_or(0.0),
        param3: item.param3.unwrap_or(0.0),
        param4: item.param4.unwrap_or(0.0),
        x,
        y,
        z: item.alt_m,
        seq,
        command,
        target_system: target.0,
        target_component: target.1,
        frame: wire_frame(item.frame),
        current: 0,
        autocontinue: u8::from(item.autocontinue),
        mission_type: wire_type(mission_type),
    })
}

/// A received `MISSION_ITEM_INT` as a list item. Items without a position
/// are given [`MissionFrame::Mission`], whatever frame the vehicle reported.
pub fn from_wire(m: &MISSION_ITEM_INT_DATA) -> MissionItem {
    let command = m.command as u16;
    let frame = if has_location(command) {
        item_frame(m.frame)
    } else {
        MissionFrame::Mission
    };
    let (lat_deg, lon_deg) = if frame == MissionFrame::Mission {
        (f64::from(m.x), f64::from(m.y))
    } else {
        (f64::from(m.x) / E7, f64::from(m.y) / E7)
    };
    MissionItem {
        command,
        frame,
        param1: nan_to_none(m.param1),
        param2: nan_to_none(m.param2),
        param3: nan_to_none(m.param3),
        param4: nan_to_none(m.param4),
        lat_deg,
        lon_deg,
        alt_m: m.z,
        autocontinue: m.autocontinue != 0,
    }
}

fn rejection(result: MavMissionResult) -> MissionRejection {
    use MavMissionResult as R;
    match result {
        R::MAV_MISSION_UNSUPPORTED_FRAME => MissionRejection::UnsupportedFrame,
        R::MAV_MISSION_UNSUPPORTED => MissionRejection::Unsupported,
        R::MAV_MISSION_NO_SPACE => MissionRejection::NoSpace,
        R::MAV_MISSION_INVALID => MissionRejection::Invalid,
        R::MAV_MISSION_INVALID_PARAM1 => MissionRejection::InvalidParam { param: 1 },
        R::MAV_MISSION_INVALID_PARAM2 => MissionRejection::InvalidParam { param: 2 },
        R::MAV_MISSION_INVALID_PARAM3 => MissionRejection::InvalidParam { param: 3 },
        R::MAV_MISSION_INVALID_PARAM4 => MissionRejection::InvalidParam { param: 4 },
        R::MAV_MISSION_INVALID_PARAM5_X => MissionRejection::InvalidParam { param: 5 },
        R::MAV_MISSION_INVALID_PARAM6_Y => MissionRejection::InvalidParam { param: 6 },
        R::MAV_MISSION_INVALID_PARAM7 => MissionRejection::InvalidParam { param: 7 },
        R::MAV_MISSION_INVALID_SEQUENCE => MissionRejection::InvalidSequence,
        R::MAV_MISSION_DENIED => MissionRejection::Denied,
        R::MAV_MISSION_OPERATION_CANCELLED => MissionRejection::OperationCancelled,
        // ACCEPTED is not a rejection; callers check it first.
        R::MAV_MISSION_ERROR | R::MAV_MISSION_ACCEPTED => MissionRejection::Error,
    }
}

/// Unset and zero mean the same to ArduPilot, which returns unused params as 0.
fn param_value(v: Option<f32>) -> f64 {
    v.map_or(0.0, f64::from)
}

fn params_equal(a: f64, b: f64) -> bool {
    (a - b).abs() <= PARAM_TOLERANCE * a.abs().max(1.0)
}

/// Whether a list holds nothing for the vehicle to do: no items, or a mission
/// of only the home item, which belongs to the vehicle.
fn is_blank(items: &[MissionItem], mission_type: MissionType) -> bool {
    items.is_empty() || (mission_type == MissionType::Mission && items.len() == 1)
}

/// Compares what was uploaded with what was read back.
pub fn verify(sent: &[MissionItem], read: &[MissionItem], mission_type: MissionType) -> MissionResult {
    // A cleared mission reads back empty, or as the vehicle's own home.
    if is_blank(sent, mission_type) && is_blank(read, mission_type) {
        return MissionResult::Done {
            items: read.to_vec(),
            differences: Vec::new(),
        };
    }
    if sent.len() != read.len() {
        return MissionResult::Failed {
            error: MissionError::VerifyCount {
                uploaded: sent.len() as u16,
                read: read.len() as u16,
            },
        };
    }
    let mut differences = Vec::new();
    for (seq, (s, r)) in sent.iter().zip(read).enumerate() {
        let seq = seq as u16;
        // ArduPilot replaces the home item with the real home position.
        if mission_type == MissionType::Mission && seq == 0 {
            continue;
        }
        let positioned = has_location(s.command) && s.frame != MissionFrame::Mission;
        let fence = mission_type == MissionType::Fence;
        let same_position = !positioned || wire_xy(s) == wire_xy(r);
        // Fence items have no altitude, so their frame means nothing.
        let same_frame = !positioned || fence || s.frame == r.frame;
        if s.command != r.command || !same_position || !same_frame {
            return MissionResult::Failed {
                error: MissionError::VerifyItem { seq },
            };
        }
        let mut note = |param: u8, a: f64, b: f64, tolerance_equal: bool| {
            if !tolerance_equal {
                differences.push(StoredDifference {
                    seq,
                    param,
                    sent: Some(a),
                    stored: Some(b),
                });
            }
        };
        for (param, (a, b)) in [
            (s.param1, r.param1),
            (s.param2, r.param2),
            (s.param3, r.param3),
            (s.param4, r.param4),
        ]
        .into_iter()
        .enumerate()
        {
            let (a, b) = (param_value(a), param_value(b));
            note(param as u8 + 1, a, b, params_equal(a, b));
        }
        if positioned {
            if !fence {
                let (a, b) = (f64::from(s.alt_m), f64::from(r.alt_m));
                note(7, a, b, (a - b).abs() <= ALT_TOLERANCE_M);
            }
        } else {
            for (param, a, b) in [
                (5, s.lat_deg, r.lat_deg),
                (6, s.lon_deg, r.lon_deg),
                (7, f64::from(s.alt_m), f64::from(r.alt_m)),
            ] {
                note(param, a, b, params_equal(a, b));
            }
        }
    }
    MissionResult::Done {
        items: read.to_vec(),
        differences,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    /// Upload: `MISSION_COUNT` sent, items requested so far.
    Uploading {
        items: Vec<MissionItem>,
        requested: Option<u16>,
    },
    /// Upload of a list without content (see [`is_blank`]): `MISSION_CLEAR_ALL` sent.
    Clearing,
    /// Download: `MISSION_REQUEST_LIST` sent, waiting for the count.
    Listing,
    /// Verify of a fence: the count didn't match, waiting to ask again.
    Recounting,
    /// Download: items received so far, the next one requested.
    Receiving { count: u16, items: Vec<MissionItem> },
}

/// Why a download runs.
#[derive(Debug, Clone, PartialEq)]
enum Purpose {
    Download,
    /// Reading back what was uploaded.
    Verify(Vec<MissionItem>),
}

/// What the pilot asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum MissionOp {
    Download(MissionType),
    Upload(MissionType, Vec<MissionItem>),
}

/// The params 1–4 ArduPilot acts on, by command: those that
/// `AP_Mission::mavlink_int_to_mission_cmd` stores. Left out are params it
/// ignores and those where it takes unset as 0 itself (camera and gimbal ids). An unlisted command counts as using all four.
fn used_params(command: u16) -> &'static [u8] {
    match command {
        20          // NAV_RETURN_TO_LAUNCH
        | 84        // NAV_VTOL_TAKEOFF
        | 188       // DO_RETURN_PATH_START
        | 189       // DO_LAND_START
        | 191       // DO_GO_AROUND
        | 195       // DO_SET_ROI_LOCATION
        | 197       // DO_SET_ROI_NONE
        | 5000      // NAV_FENCE_RETURN_POINT
        | 5100      // NAV_RALLY_POINT
        => &[],
        21          // NAV_LAND
        | 22        // NAV_TAKEOFF
        | 30        // NAV_CONTINUE_AND_CHANGE_ALT
        | 36        // NAV_ARC_WAYPOINT
        | 82        // NAV_SPLINE_WAYPOINT
        | 85        // NAV_VTOL_LAND
        | 92        // NAV_GUIDED_ENABLE
        | 94        // NAV_PAYLOAD_PLACE
        | 112       // CONDITION_DELAY
        | 114       // CONDITION_DISTANCE
        | 179       // DO_SET_HOME
        | 193       // DO_PAUSE_CONTINUE
        | 194       // DO_SET_REVERSE
        | 201       // DO_SET_ROI
        | 207       // DO_FENCE_ENABLE
        | 208       // DO_PARACHUTE
        | 210       // DO_INVERTED_FLIGHT
        | 212       // DO_AUTOTUNE_ENABLE
        | 215       // DO_SET_RESUME_REPEAT_DIST
        | 216       // DO_SPRAYER
        | 600       // JUMP_TAG
        | 2001      // IMAGE_STOP_CAPTURE
        | 2501      // VIDEO_STOP_CAPTURE
        | 3000      // DO_VTOL_TRANSITION
        | 5001..=5004 // NAV_FENCE_*: vertex count or radius
        => &[1],
        31 => &[2, 4], // NAV_LOITER_TO_ALT
        17 => &[3], // NAV_LOITER_UNLIM
        177         // DO_JUMP
        | 181       // DO_SET_RELAY
        | 183       // DO_SET_SERVO
        | 211       // DO_GRIPPER
        | 218       // DO_AUX_FUNCTION
        | 531       // SET_CAMERA_ZOOM
        | 532       // SET_CAMERA_FOCUS
        | 601       // DO_JUMP_TAG
        | 2500      // VIDEO_START_CAPTURE
        => &[1, 2],
        206 => &[1, 3], // DO_SET_CAM_TRIGG_DIST
        18 // NAV_LOITER_TURNS
        | 19 // NAV_LOITER_TIME
        => &[1, 3, 4],
        16          // NAV_WAYPOINT
        | 83        // NAV_ALTITUDE_WAIT
        | 178       // DO_CHANGE_SPEED
        | 182       // DO_REPEAT_RELAY
        | 205       // DO_MOUNT_CONTROL
        | 213       // NAV_SET_YAW_SPEED
        | 534       // SET_CAMERA_SOURCE
        | 2000 // IMAGE_START_CAPTURE
        => &[1, 2, 3],
        _ => &[1, 2, 3, 4],
    }
}

/// Checks a list before its upload: every command can be encoded, and every
/// param the vehicle acts on has a value. A mission's home item is not checked
/// for values, because the vehicle uses its own home.
pub fn check_items(items: &[MissionItem], mission_type: MissionType) -> Result<(), MissionError> {
    for (seq, item) in items.iter().enumerate() {
        let home = mission_type == MissionType::Mission && seq == 0;
        let seq = seq as u16;
        if MavCmd::from_u16(item.command).is_none() {
            return Err(MissionError::UnknownCommand {
                seq,
                command: item.command,
            });
        }
        let params = [item.param1, item.param2, item.param3, item.param4];
        let missing = used_params(item.command)
            .iter()
            .find(|&&param| params[usize::from(param) - 1].is_none());
        if let Some(&param) = missing
            && !home
        {
            return Err(MissionError::MissingParam { seq, param });
        }
    }
    Ok(())
}

/// What a message or a tick produced: messages to send to the vehicle and,
/// once, how the transfer ended.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub send: Vec<MavMessage>,
    pub done: Option<MissionResult>,
}

impl Outcome {
    fn send(message: MavMessage) -> Self {
        Self {
            send: vec![message],
            done: None,
        }
    }
}

/// One upload or download with one vehicle.
#[derive(Debug, Clone)]
pub struct Transfer {
    target: (u8, u8),
    mission_type: MissionType,
    state: State,
    purpose: Purpose,
    deadline: Instant,
    retries: u8,
    /// Times the count was asked for again (see [`MAX_RECOUNTS`]).
    recounts: u8,
    finished: bool,
}

impl Transfer {
    /// Starts an upload; returns the transfer and the first message.
    /// The items must have passed [`check_items`].
    pub fn upload(
        target: (u8, u8),
        mission_type: MissionType,
        items: Vec<MissionItem>,
        now: Instant,
    ) -> (Self, MavMessage) {
        let state = if is_blank(&items, mission_type) {
            State::Clearing
        } else {
            State::Uploading {
                items: items.clone(),
                requested: None,
            }
        };
        let t = Self {
            target,
            mission_type,
            state,
            purpose: Purpose::Verify(items),
            deadline: now + RETRY_TIMEOUT,
            retries: 0,
            recounts: 0,
            finished: false,
        };
        let first = t.opening_message();
        (t, first)
    }

    /// Starts a download; returns the transfer and the first message.
    pub fn download(target: (u8, u8), mission_type: MissionType, now: Instant) -> (Self, MavMessage) {
        let t = Self {
            target,
            mission_type,
            state: State::Listing,
            purpose: Purpose::Download,
            deadline: now + RETRY_TIMEOUT,
            retries: 0,
            recounts: 0,
            finished: false,
        };
        let first = t.opening_message();
        (t, first)
    }

    pub fn mission_type(&self) -> MissionType {
        self.mission_type
    }

    pub fn progress(&self) -> MissionTransfer {
        let download_stage = match self.purpose {
            Purpose::Download => TransferStage::Download,
            Purpose::Verify(_) => TransferStage::Verify,
        };
        let (stage, done, total) = match &self.state {
            State::Uploading { items, requested } => (
                TransferStage::Upload,
                requested.unwrap_or(0),
                Some(items.len() as u16),
            ),
            State::Clearing => (TransferStage::Upload, 0, Some(0)),
            State::Listing | State::Recounting => (download_stage, 0, None),
            State::Receiving { count, items } => (download_stage, items.len() as u16, Some(*count)),
        };
        MissionTransfer {
            mission_type: self.mission_type,
            stage,
            done,
            total,
        }
    }

    fn uploading(&self) -> bool {
        matches!(self.state, State::Uploading { .. } | State::Clearing)
    }

    fn wire_type(&self) -> MavMissionType {
        wire_type(self.mission_type)
    }

    fn opening_message(&self) -> MavMessage {
        let (target_system, target_component) = self.target;
        match &self.state {
            State::Uploading { items, .. } => MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                count: items.len() as u16,
                target_system,
                target_component,
                mission_type: self.wire_type(),
                opaque_id: 0,
            }),
            State::Clearing => MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
                target_system,
                target_component,
                mission_type: self.wire_type(),
            }),
            State::Listing | State::Recounting | State::Receiving { .. } => {
                MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
                    target_system,
                    target_component,
                    mission_type: self.wire_type(),
                })
            }
        }
    }

    fn request(&self, seq: u16) -> MavMessage {
        MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
            seq,
            target_system: self.target.0,
            target_component: self.target.1,
            mission_type: self.wire_type(),
        })
    }

    fn ack(&self, result: MavMissionResult) -> MavMessage {
        MavMessage::MISSION_ACK(MISSION_ACK_DATA {
            target_system: self.target.0,
            target_component: self.target.1,
            mavtype: result,
            mission_type: self.wire_type(),
            opaque_id: 0,
        })
    }

    fn heard(&mut self, now: Instant) {
        self.deadline = now + RETRY_TIMEOUT;
        self.retries = 0;
    }

    fn finish(&mut self, result: MissionResult) -> Option<MissionResult> {
        self.finished = true;
        Some(result)
    }

    fn fail(&mut self, error: MissionError) -> Option<MissionResult> {
        self.finish(MissionResult::Failed { error })
    }

    /// Handles a message from the target vehicle (the caller filters by
    /// sender and by our system id as the target).
    pub fn on_message(&mut self, message: &MavMessage, now: Instant) -> Outcome {
        if self.finished {
            return Outcome::default();
        }
        match message {
            MavMessage::MISSION_REQUEST_INT(m) if m.mission_type == self.wire_type() => {
                self.on_request(m.seq, now)
            }
            #[allow(deprecated)]
            MavMessage::MISSION_REQUEST(m) if m.mission_type == self.wire_type() => {
                self.on_request(m.seq, now)
            }
            MavMessage::MISSION_ACK(m) if m.mission_type == self.wire_type() => self.on_ack(m.mavtype, now),
            MavMessage::MISSION_COUNT(m) if m.mission_type == self.wire_type() => self.on_count(m.count, now),
            MavMessage::MISSION_ITEM_INT(m) if m.mission_type == self.wire_type() => self.on_item(m, now),
            _ => Outcome::default(),
        }
    }

    fn on_request(&mut self, seq: u16, now: Instant) -> Outcome {
        let target = self.target;
        let mission_type = self.mission_type;
        let State::Uploading { items, requested } = &mut self.state else {
            return Outcome::default();
        };
        let Some(item) = items.get(usize::from(seq)) else {
            return Outcome::default(); // out of range: the vehicle will give up or ask again
        };
        let Some(wire) = to_wire(item, seq, target, mission_type) else {
            return Outcome::default(); // checked before the upload started
        };
        *requested = Some(requested.map_or(seq, |r| r.max(seq)));
        self.heard(now);
        Outcome::send(MavMessage::MISSION_ITEM_INT(wire))
    }

    fn on_ack(&mut self, result: MavMissionResult, now: Instant) -> Outcome {
        if !self.uploading() {
            // During a download only an error matters: the vehicle gave up.
            if result == MavMissionResult::MAV_MISSION_ACCEPTED {
                return Outcome::default();
            }
            return Outcome {
                send: vec![],
                done: self.fail(MissionError::Rejected {
                    result: rejection(result),
                }),
            };
        }
        if result != MavMissionResult::MAV_MISSION_ACCEPTED {
            // `AP_Mission::clear` refuses while armed with the mission running.
            let clear_refused = self.state == State::Clearing
                && self.mission_type == MissionType::Mission
                && result == MavMissionResult::MAV_MISSION_ERROR;
            let error = if clear_refused {
                MissionError::ClearRefused
            } else {
                MissionError::Rejected {
                    result: rejection(result),
                }
            };
            return Outcome {
                send: vec![],
                done: self.fail(error),
            };
        }
        // Accepted: read the list back.
        self.state = State::Listing;
        self.heard(now);
        Outcome::send(self.opening_message())
    }

    /// Whether a count read back may only be early: the vehicle accepted this
    /// fence but may not have counted its points yet.
    fn count_may_lag(&self, count: u16) -> bool {
        match &self.purpose {
            Purpose::Verify(sent) => {
                self.mission_type == MissionType::Fence
                    && usize::from(count) != sent.len()
                    && self.recounts < MAX_RECOUNTS
            }
            Purpose::Download => false,
        }
    }

    fn on_count(&mut self, count: u16, now: Instant) -> Outcome {
        match &self.state {
            State::Listing => {}
            // A repeated count (our list request was repeated): ask again.
            State::Receiving { count: c, items } if *c == count && items.is_empty() => {
                self.heard(now);
                return Outcome::send(self.request(0));
            }
            _ => return Outcome::default(),
        }
        self.heard(now);
        if self.count_may_lag(count) {
            self.recounts += 1;
            self.state = State::Recounting;
            self.deadline = now + RECOUNT_DELAY;
            return Outcome::default();
        }
        if count == 0 {
            let ack = self.ack(MavMissionResult::MAV_MISSION_ACCEPTED);
            return Outcome {
                send: vec![ack],
                done: self.complete_download(Vec::new()),
            };
        }
        self.state = State::Receiving {
            count,
            items: Vec::with_capacity(usize::from(count)),
        };
        Outcome::send(self.request(0))
    }

    fn on_item(&mut self, m: &MISSION_ITEM_INT_DATA, now: Instant) -> Outcome {
        let State::Receiving { count, items } = &mut self.state else {
            return Outcome::default();
        };
        if usize::from(m.seq) != items.len() {
            return Outcome::default(); // a duplicate or out of order: wait for the right one
        }
        items.push(from_wire(m));
        let (received, count) = (items.len() as u16, *count);
        self.heard(now);
        if received < count {
            return Outcome::send(self.request(received));
        }
        let State::Receiving { items, .. } = std::mem::replace(&mut self.state, State::Listing) else {
            return Outcome::default();
        };
        let ack = self.ack(MavMissionResult::MAV_MISSION_ACCEPTED);
        Outcome {
            send: vec![ack],
            done: self.complete_download(items),
        }
    }

    fn complete_download(&mut self, items: Vec<MissionItem>) -> Option<MissionResult> {
        let result = match &self.purpose {
            Purpose::Download => MissionResult::Done {
                items,
                differences: Vec::new(),
            },
            Purpose::Verify(sent) => verify(sent, &items, self.mission_type),
        };
        self.finish(result)
    }

    /// Repeats the last message after silence, or gives up.
    pub fn tick(&mut self, now: Instant) -> Outcome {
        if self.finished || now < self.deadline {
            return Outcome::default();
        }
        if self.state == State::Recounting {
            self.state = State::Listing;
            self.heard(now);
            return Outcome::send(self.opening_message());
        }
        if self.retries >= MAX_RETRIES {
            let seq = match &self.state {
                State::Uploading { requested, .. } => *requested,
                State::Receiving { items, .. } => Some(items.len() as u16),
                State::Clearing | State::Listing | State::Recounting => None,
            };
            let cancel = self.ack(MavMissionResult::MAV_MISSION_OPERATION_CANCELLED);
            return Outcome {
                send: vec![cancel],
                done: self.fail(MissionError::TimedOut { seq }),
            };
        }
        self.retries += 1;
        self.deadline = now + RETRY_TIMEOUT;
        let repeat = match &self.state {
            // The vehicle asks again by itself once it has started.
            State::Uploading {
                requested: Some(_), ..
            } => return Outcome::default(),
            State::Uploading { requested: None, .. }
            | State::Clearing
            | State::Listing
            | State::Recounting => self.opening_message(),
            State::Receiving { items, .. } => self.request(items.len() as u16),
        };
        Outcome::send(repeat)
    }

    /// Stops the transfer at the pilot's request.
    pub fn cancel(&mut self) -> Outcome {
        if self.finished {
            return Outcome::default();
        }
        let cancel = self.ack(MavMissionResult::MAV_MISSION_OPERATION_CANCELLED);
        Outcome {
            send: vec![cancel],
            done: self.fail(MissionError::Cancelled),
        }
    }
}

#[cfg(test)]
mod tests;
