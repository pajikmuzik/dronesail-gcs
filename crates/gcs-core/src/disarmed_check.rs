//! Makes sure that a vehicle is still disarmed right before a setting is
//! written to it, as a pure state machine. Rules in ADR 0028.
//!
//! **Why.** A vehicle tells that it is armed in its `HEARTBEAT`, once a
//! second. For up to a second after arming the app takes it for disarmed and
//! would write without the hold that an armed vehicle needs.
//!
//! **How.** The message waits here while the app asks for a `HEARTBEAT` with
//! `MAV_CMD_REQUEST_MESSAGE`. ArduPilot queues it for its next send
//! (`GCS_MAVLINK::handle_command_request_message` → `send_message`,
//! `libraries/GCS_MAVLink/GCS_Common.cpp`). The first heartbeat heard after
//! that decides. If the request is lost, or the firmware doesn't know it, the
//! regular heartbeat does the same within a second.
//!
//! What stays open is the time messages need over the link: a vehicle that
//! arms after it sent the heartbeat and before the write arrives.

use std::time::{Duration, Instant};

use gcs_proto::dialect::MavMessage;

/// Without a heartbeat for this long nothing is written. Three regular
/// heartbeats fit in, so one lost on a radio doesn't fail the write.
pub const CHECK_TIMEOUT: Duration = Duration::from_millis(3500);

/// A write that waits for a heartbeat.
#[derive(Debug)]
pub struct DisarmedCheck {
    message: MavMessage,
    deadline: Instant,
}

impl DisarmedCheck {
    /// Holds `message` back. The caller asks for the heartbeat.
    pub fn new(message: MavMessage, now: Instant) -> Self {
        Self {
            message,
            deadline: now + CHECK_TIMEOUT,
        }
    }

    /// A heartbeat from the autopilot, on the link the message goes to: the
    /// message to send now, or `None` if the vehicle is armed.
    pub fn on_heartbeat(self, armed: bool) -> Option<MavMessage> {
        (!armed).then_some(self.message)
    }

    pub fn expired(&self, now: Instant) -> bool {
        now >= self.deadline
    }
}
