//! Command delivery: `COMMAND_LONG` and `COMMAND_INT`, resent until a
//! `COMMAND_ACK` arrives or the attempts run out
//! (<https://mavlink.io/en/services/command.html>). A resent `COMMAND_LONG`
//! has its `confirmation` field incremented; `COMMAND_INT` has no such field
//! and is resent unchanged.
//!
//! A `COMMAND_ACK` names only the command id, not which request it answers.
//! ArduPilot handles commands on a channel in order, so an ACK is matched to
//! the oldest pending request with the same target system and command, on the
//! link it arrived on (or, failing that, on any link).

use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    COMMAND_ACK_DATA, COMMAND_INT_DATA, COMMAND_LONG_DATA, MavCmd, MavMessage, MavResult,
};
use gcs_types::LinkId;

/// Time to wait for an ACK before resending.
pub const ACK_TIMEOUT: Duration = Duration::from_millis(1500);
/// Total sends of one command (first try plus retries).
pub const MAX_ATTEMPTS: u8 = 3;

/// Why a command was sent, so its outcome can be routed back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandPurpose {
    /// `MAV_CMD_SET_MESSAGE_INTERVAL` for one message on one link.
    StreamInterval {
        link: LinkId,
        system_id: u8,
        message_id: u32,
    },
    /// `MAV_CMD_REQUEST_MESSAGE(AUTOPILOT_VERSION)`.
    AutopilotVersion { system_id: u8 },
    /// `MAV_CMD_REQUEST_AUTOPILOT_CAPABILITIES`, the fallback for old firmware.
    AutopilotCapabilities { system_id: u8 },
    /// A step of a pilot action (see [`crate::actions`]).
    Action { run: u64 },
}

/// A command as sent: `COMMAND_LONG` or `COMMAND_INT`.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandMessage {
    Long(COMMAND_LONG_DATA),
    Int(COMMAND_INT_DATA),
}

impl CommandMessage {
    pub fn command(&self) -> MavCmd {
        match self {
            Self::Long(m) => m.command,
            Self::Int(m) => m.command,
        }
    }

    pub fn target_system(&self) -> u8 {
        match self {
            Self::Long(m) => m.target_system,
            Self::Int(m) => m.target_system,
        }
    }

    pub fn into_message(self) -> MavMessage {
        match self {
            Self::Long(m) => MavMessage::COMMAND_LONG(m),
            Self::Int(m) => MavMessage::COMMAND_INT(m),
        }
    }

    /// A `COMMAND_LONG` with `confirmation = 0`.
    pub fn long(target_system: u8, target_component: u8, command: MavCmd, params: [f32; 7]) -> Self {
        let [param1, param2, param3, param4, param5, param6, param7] = params;
        Self::Long(COMMAND_LONG_DATA {
            param1,
            param2,
            param3,
            param4,
            param5,
            param6,
            param7,
            command,
            target_system,
            target_component,
            confirmation: 0,
        })
    }
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommandOutcome {
    Acked(CommandPurpose, MavResult),
    TimedOut(CommandPurpose),
}

#[derive(Debug, Clone)]
struct Pending {
    link: LinkId,
    message: CommandMessage,
    attempts: u8,
    deadline: Instant,
    purpose: CommandPurpose,
}

#[derive(Debug, Default)]
pub struct CommandTracker {
    pending: Vec<Pending>,
}

impl CommandTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a command; returns the message to send now on `link`.
    pub fn submit(
        &mut self,
        link: LinkId,
        message: CommandMessage,
        purpose: CommandPurpose,
        now: Instant,
    ) -> CommandMessage {
        self.pending.push(Pending {
            link,
            message: message.clone(),
            attempts: 1,
            deadline: now + ACK_TIMEOUT,
            purpose,
        });
        message
    }

    /// Like [`Self::submit`], but never resent: for a command that must not
    /// arrive late or twice (a motor test start after the pilot let go), or
    /// that the vehicle answers only once it is done (`timeout`).
    pub fn submit_once(
        &mut self,
        link: LinkId,
        message: CommandMessage,
        purpose: CommandPurpose,
        timeout: Duration,
        now: Instant,
    ) -> CommandMessage {
        self.pending.push(Pending {
            link,
            message: message.clone(),
            attempts: MAX_ATTEMPTS,
            deadline: now + timeout,
            purpose,
        });
        message
    }

    /// Matches an incoming ACK. `MAV_RESULT_IN_PROGRESS` extends the wait.
    pub fn on_ack(
        &mut self,
        link: LinkId,
        from_system: u8,
        ack: &COMMAND_ACK_DATA,
        now: Instant,
    ) -> Option<CommandOutcome> {
        let matches =
            |p: &Pending| p.message.target_system() == from_system && p.message.command() == ack.command;
        let index = self
            .pending
            .iter()
            .position(|p| p.link == link && matches(p))
            .or_else(|| self.pending.iter().position(matches))?;
        if ack.result == MavResult::MAV_RESULT_IN_PROGRESS {
            let deadline = &mut self.pending[index].deadline;
            *deadline = (*deadline).max(now + ACK_TIMEOUT);
            return None;
        }
        let p = self.pending.remove(index);
        Some(CommandOutcome::Acked(p.purpose, ack.result))
    }

    /// Resends overdue commands and gives up on exhausted ones.
    /// Returns `(resends, outcomes)`.
    pub fn tick(&mut self, now: Instant) -> (Vec<(LinkId, CommandMessage)>, Vec<CommandOutcome>) {
        let mut resend = Vec::new();
        let mut outcomes = Vec::new();
        self.pending.retain_mut(|p| {
            if now < p.deadline {
                return true;
            }
            if p.attempts >= MAX_ATTEMPTS {
                outcomes.push(CommandOutcome::TimedOut(p.purpose));
                return false;
            }
            p.attempts += 1;
            if let CommandMessage::Long(m) = &mut p.message {
                m.confirmation = m.confirmation.saturating_add(1);
            }
            p.deadline = now + ACK_TIMEOUT;
            resend.push((p.link, p.message.clone()));
            true
        });
        (resend, outcomes)
    }

    /// Drops the pending interval requests of a sequence that starts anew, so
    /// that their late timeouts don't count for the new one.
    pub fn forget_intervals(&mut self, link: LinkId, system_id: u8) {
        self.pending.retain(|p| {
            !matches!(p.purpose, CommandPurpose::StreamInterval { link: l, system_id: s, .. }
                if l == link && s == system_id)
        });
    }

    /// Drops everything pending on a closed link; returns their purposes.
    pub fn forget_link(&mut self, link: LinkId) -> Vec<CommandPurpose> {
        let mut dropped = Vec::new();
        self.pending.retain(|p| {
            let keep = p.link != link;
            if !keep {
                dropped.push(p.purpose);
            }
            keep
        });
        dropped
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: MavCmd = MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL;

    fn purpose(message_id: u32) -> CommandPurpose {
        CommandPurpose::StreamInterval {
            link: 1,
            system_id: 1,
            message_id,
        }
    }

    fn cmd(params: [f32; 7]) -> CommandMessage {
        CommandMessage::long(1, 1, CMD, params)
    }

    fn confirmation(m: &CommandMessage) -> u8 {
        match m {
            CommandMessage::Long(m) => m.confirmation,
            CommandMessage::Int(_) => panic!("long expected"),
        }
    }

    fn ack(result: MavResult) -> COMMAND_ACK_DATA {
        COMMAND_ACK_DATA {
            command: CMD,
            result,
            ..Default::default()
        }
    }

    #[test]
    fn matches_acks_in_order() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([30.0, 1e5, 0., 0., 0., 0., 0.]), purpose(30), t);
        c.submit(1, cmd([33.0, 2e5, 0., 0., 0., 0., 0.]), purpose(33), t);
        assert_eq!(
            c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_ACCEPTED), t),
            Some(CommandOutcome::Acked(purpose(30), MavResult::MAV_RESULT_ACCEPTED))
        );
        assert_eq!(
            c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_DENIED), t),
            Some(CommandOutcome::Acked(purpose(33), MavResult::MAV_RESULT_DENIED))
        );
        assert_eq!(
            c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_ACCEPTED), t),
            None,
            "nothing left"
        );
    }

    #[test]
    fn submit_once_times_out_without_a_resend() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit_once(1, cmd([0.; 7]), purpose(30), ACK_TIMEOUT, t);
        let (resends, outcomes) = c.tick(t + ACK_TIMEOUT);
        assert!(resends.is_empty());
        assert_eq!(outcomes, [CommandOutcome::TimedOut(purpose(30))]);
    }

    #[test]
    fn in_progress_never_shortens_a_long_wait() {
        let t = Instant::now();
        let long = ACK_TIMEOUT * 10;
        let mut c = CommandTracker::new();
        c.submit_once(1, cmd([0.; 7]), purpose(30), long, t);
        c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_IN_PROGRESS), t);
        assert!(c.tick(t + ACK_TIMEOUT * 2).1.is_empty());
        assert_eq!(c.tick(t + long).1.len(), 1);
    }

    #[test]
    fn ignores_acks_from_other_systems() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([0.; 7]), purpose(30), t);
        assert_eq!(c.on_ack(1, 2, &ack(MavResult::MAV_RESULT_ACCEPTED), t), None);
        assert_eq!(c.pending_count(), 1);
    }

    #[test]
    fn retries_with_confirmation_then_times_out() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([0.; 7]), purpose(30), t);
        let (resend, done) = c.tick(t + ACK_TIMEOUT);
        assert_eq!(resend.len(), 1);
        assert_eq!(confirmation(&resend[0].1), 1);
        assert!(done.is_empty());
        let (resend, _) = c.tick(t + ACK_TIMEOUT * 2);
        assert_eq!(confirmation(&resend[0].1), 2);
        let (resend, done) = c.tick(t + ACK_TIMEOUT * 3);
        assert!(resend.is_empty());
        assert_eq!(done, vec![CommandOutcome::TimedOut(purpose(30))]);
    }

    #[test]
    fn in_progress_extends_the_deadline() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([0.; 7]), purpose(30), t);
        let later = t + Duration::from_millis(1000);
        assert_eq!(
            c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_IN_PROGRESS), later),
            None
        );
        let (resend, _) = c.tick(t + ACK_TIMEOUT);
        assert!(resend.is_empty(), "deadline moved by IN_PROGRESS");
    }

    #[test]
    fn command_int_is_resent_unchanged_and_matched_by_command() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        let reposition = CommandMessage::Int(COMMAND_INT_DATA {
            command: MavCmd::MAV_CMD_DO_REPOSITION,
            target_system: 1,
            x: 472_000_000,
            ..Default::default()
        });
        c.submit(1, reposition.clone(), CommandPurpose::Action { run: 7 }, t);
        let (resend, _) = c.tick(t + ACK_TIMEOUT);
        assert_eq!(resend[0].1, reposition);
        let accepted = COMMAND_ACK_DATA {
            command: MavCmd::MAV_CMD_DO_REPOSITION,
            result: MavResult::MAV_RESULT_ACCEPTED,
            ..Default::default()
        };
        assert_eq!(
            c.on_ack(1, 1, &accepted, t),
            Some(CommandOutcome::Acked(
                CommandPurpose::Action { run: 7 },
                MavResult::MAV_RESULT_ACCEPTED
            ))
        );
    }

    #[test]
    fn in_progress_then_accepted() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([0.; 7]), purpose(30), t);
        assert_eq!(c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_IN_PROGRESS), t), None);
        assert_eq!(
            c.on_ack(1, 1, &ack(MavResult::MAV_RESULT_ACCEPTED), t + ACK_TIMEOUT),
            Some(CommandOutcome::Acked(purpose(30), MavResult::MAV_RESULT_ACCEPTED))
        );
    }

    #[test]
    fn forgetting_a_link_reports_what_was_dropped() {
        let t = Instant::now();
        let mut c = CommandTracker::new();
        c.submit(1, cmd([0.; 7]), CommandPurpose::Action { run: 1 }, t);
        c.submit(2, cmd([0.; 7]), CommandPurpose::Action { run: 2 }, t);
        assert_eq!(c.forget_link(1), vec![CommandPurpose::Action { run: 1 }]);
        assert_eq!(c.pending_count(), 1);
    }
}
