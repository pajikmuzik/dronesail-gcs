//! Reading and setting the lines of ArduPilot's OSD parameter menus
//! (`OSD_PARAM_SHOW_CONFIG`, `OSD_PARAM_CONFIG`), as a pure state machine.
//! Rules in ADR 0014.
//!
//! **What ArduPilot does** (`AP_OSD::handle_msg`,
//! `AP_OSD_ParamScreen::handle_read_msg` / `handle_write_msg`,
//! `AP_OSD_ParamSetting::set_by_name`, d0846bf):
//! - a line stores its parameter as internal keys (`OSD5_PARAM1_KEY`, `_IDX`,
//!   `_GRP`) that only the vehicle can turn into a name, so names are read and
//!   set with these messages and not with `PARAM_SET`;
//! - setting a line also turns it on and saves everything at once. With kind
//!   `NONE` and an increment above 0 it keeps the range it was sent;
//!   otherwise it takes the range of the name list, or guesses one;
//! - **a guessed range is used but not saved** (`guess_ranges` only calls
//!   `set`), and a range equal to the one in use is not saved either
//!   (`set_and_save_ifchanged`). After a restart such a line would have the
//!   range saved for the parameter it held before: a gain could get steps
//!   of 2.5. So a guess is sent back as our own range, and before any range
//!   of ours goes a narrower one (`narrower`), which makes it a change;
//! - an empty line answers a read with `INVALID_PARAMETER_INDEX`, the same
//!   result as a line number out of range (never sent here);
//! - replies carry the `request_id` of the request and no address;
//! - `OSDn_PARAMm_TYPE` can be set to a number that is no kind. Such a reply
//!   cannot be decoded, and the read ends with `NoReply`.
//!
//! Requests go one at a time, each repeated until answered. A write succeeds
//! only when the line then reads back as sent.

use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    MavMessage, OSD_PARAM_CONFIG_DATA, OSD_PARAM_CONFIG_REPLY_DATA, OSD_PARAM_SHOW_CONFIG_DATA,
    OSD_PARAM_SHOW_CONFIG_REPLY_DATA, OsdParamConfigError, OsdParamConfigType,
};
use gcs_types::{OsdMenuError, OsdMenuKind, OsdMenuLine, OsdMenuOp};
use mavlink::types::CharArray;

use crate::params::clean_f32;

/// Lines on a menu screen (`AP_OSD_ParamScreen::NUM_PARAMS`).
pub const MENU_LINES: u8 = 9;
/// Wait for a reply before sending again.
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(1000);
/// Sends of each request in all.
pub const REQUEST_TRIES: u8 = 3;
/// Longest parameter name (`AP_MAX_NAME_SIZE`).
const NAME_LEN: usize = 16;

/// What makes up a menu line, besides its place on the screen.
const LINE_PARAMS: [&str; 8] = ["EN", "KEY", "IDX", "GRP", "MIN", "MAX", "INCR", "TYPE"];

/// The finished request: its lines, or why it failed.
pub type MenuOutcome = Result<Vec<Option<OsdMenuLine>>, OsdMenuError>;

/// What the caller must do after feeding the request.
#[derive(Debug, Default, PartialEq)]
pub struct MenuStep {
    pub send: Option<MavMessage>,
    pub done: Option<MenuOutcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waiting {
    /// For `OSD_PARAM_SHOW_CONFIG_REPLY` for this line.
    Shown(u8),
    /// For `OSD_PARAM_CONFIG_REPLY` for this line with the narrower range.
    Narrowed(u8),
    /// For `OSD_PARAM_CONFIG_REPLY` for this line.
    Written(u8),
}

/// One menu request in progress.
#[derive(Debug)]
pub struct MenuRequest {
    target: (u8, u8),
    screen: u8,
    /// The line being written, `None` for a read of the whole screen.
    wanted: Option<OsdMenuLine>,
    lines: Vec<Option<OsdMenuLine>>,
    waiting: Waiting,
    /// Changes with every step, so a late answer to an earlier one is ignored.
    request_id: u32,
    tries: u8,
    deadline: Instant,
}

impl MenuRequest {
    /// Checks the request and returns it with its first message.
    pub fn start(
        target: (u8, u8),
        screen: u8,
        op: OsdMenuOp,
        request_id: u32,
        now: Instant,
    ) -> Result<(Self, MavMessage), OsdMenuError> {
        let (waiting, wanted) = match op {
            OsdMenuOp::Read => (Waiting::Shown(1), None),
            OsdMenuOp::Set { line, to, .. } => {
                if !(1..=MENU_LINES).contains(&line) || !sendable(&to) {
                    return Err(OsdMenuError::Invalid);
                }
                (first_write(line, &to), Some(to))
            }
        };
        let request = Self {
            target,
            screen,
            wanted,
            lines: Vec::new(),
            waiting,
            request_id,
            tries: 1,
            deadline: now + REPLY_TIMEOUT,
        };
        let first = request.message();
        Ok((request, first))
    }

    /// The id for a request started after this one.
    pub fn next_id(&self) -> u32 {
        self.request_id.wrapping_add(1)
    }

    pub fn is_write(&self) -> bool {
        self.wanted.is_some()
    }

    /// The last message was held back until now: its reply is due from now on.
    pub fn sent_late(&mut self, now: Instant) {
        self.deadline = now + REPLY_TIMEOUT;
    }

    /// The parameters a write may have changed; none for a read.
    /// The vehicle sends a `PARAM_VALUE` for those it saves, but not for a
    /// range from a name list, so the caller asks for all of them once the
    /// write has ended.
    pub fn changed_params(&self) -> Vec<String> {
        if !self.is_write() {
            return Vec::new();
        }
        let (Waiting::Shown(line) | Waiting::Narrowed(line) | Waiting::Written(line)) = self.waiting;
        LINE_PARAMS
            .iter()
            .map(|suffix| format!("OSD{}_PARAM{line}_{suffix}", self.screen))
            .collect()
    }

    pub fn on_shown(&mut self, reply: &OSD_PARAM_SHOW_CONFIG_REPLY_DATA, now: Instant) -> MenuStep {
        let Waiting::Shown(line) = self.waiting else {
            return MenuStep::default();
        };
        if reply.request_id != self.request_id {
            return MenuStep::default();
        }
        let shown = match reply.result {
            OsdParamConfigError::OSD_PARAM_SUCCESS => Some(OsdMenuLine {
                param: reply.param_id.to_str().unwrap_or_default().to_owned(),
                kind: from_mav(reply.config_type),
                min: clean_f32(reply.min_value),
                max: clean_f32(reply.max_value),
                increment: clean_f32(reply.increment),
            }),
            OsdParamConfigError::OSD_PARAM_INVALID_SCREEN => return finish(Err(OsdMenuError::NoSuchScreen)),
            _ => None,
        };
        if let Some(wanted) = &self.wanted {
            return match shown {
                Some(read) if kept(wanted, &read) => {
                    if wanted.kind != OsdMenuKind::Number || has_own_range(wanted) {
                        return finish(Ok(vec![Some(read)]));
                    }
                    if !has_own_range(&read) || !sendable(&read) {
                        return finish(Err(OsdMenuError::NoRange { line: read }));
                    }
                    // Guessed, not saved: send it back as our own.
                    let next = first_write(line, &read);
                    self.wanted = Some(read);
                    self.advance(next, now)
                }
                line => finish(Err(OsdMenuError::NotKept { line })),
            };
        }
        self.lines.push(shown);
        if line == MENU_LINES {
            return finish(Ok(std::mem::take(&mut self.lines)));
        }
        self.advance(Waiting::Shown(line + 1), now)
    }

    pub fn on_written(&mut self, reply: &OSD_PARAM_CONFIG_REPLY_DATA, now: Instant) -> MenuStep {
        let next = match self.waiting {
            Waiting::Narrowed(line) => Waiting::Written(line),
            Waiting::Written(line) => Waiting::Shown(line),
            Waiting::Shown(_) => return MenuStep::default(),
        };
        if reply.request_id != self.request_id {
            return MenuStep::default();
        }
        match reply.result {
            OsdParamConfigError::OSD_PARAM_SUCCESS => self.advance(next, now),
            OsdParamConfigError::OSD_PARAM_INVALID_SCREEN => finish(Err(OsdMenuError::NoSuchScreen)),
            _ => finish(Err(OsdMenuError::UnknownParam)),
        }
    }

    pub fn tick(&mut self, now: Instant) -> MenuStep {
        if now < self.deadline {
            return MenuStep::default();
        }
        if self.tries >= REQUEST_TRIES {
            return finish(Err(OsdMenuError::NoReply));
        }
        self.tries += 1;
        self.deadline = now + REPLY_TIMEOUT;
        MenuStep {
            send: Some(self.message()),
            done: None,
        }
    }

    fn advance(&mut self, waiting: Waiting, now: Instant) -> MenuStep {
        self.waiting = waiting;
        self.request_id = self.next_id();
        self.tries = 1;
        self.deadline = now + REPLY_TIMEOUT;
        MenuStep {
            send: Some(self.message()),
            done: None,
        }
    }

    fn message(&self) -> MavMessage {
        let (target_system, target_component) = self.target;
        match (self.waiting, &self.wanted) {
            (Waiting::Narrowed(line) | Waiting::Written(line), Some(to)) => {
                let [min_value, max_value, increment] = if matches!(self.waiting, Waiting::Narrowed(_)) {
                    narrower(to)
                } else {
                    range(to)
                };
                MavMessage::OSD_PARAM_CONFIG(OSD_PARAM_CONFIG_DATA {
                    request_id: self.request_id,
                    min_value,
                    max_value,
                    increment,
                    target_system,
                    target_component,
                    osd_screen: self.screen,
                    osd_index: line,
                    param_id: CharArray::from(to.param.as_str()),
                    config_type: to_mav(to.kind),
                })
            }
            (Waiting::Shown(line) | Waiting::Narrowed(line) | Waiting::Written(line), _) => {
                MavMessage::OSD_PARAM_SHOW_CONFIG(OSD_PARAM_SHOW_CONFIG_DATA {
                    request_id: self.request_id,
                    target_system,
                    target_component,
                    osd_screen: self.screen,
                    osd_index: line,
                })
            }
        }
    }
}

fn finish(outcome: MenuOutcome) -> MenuStep {
    MenuStep {
        send: None,
        done: Some(outcome),
    }
}

/// The vehicle does not check the range: a menu with its limits swapped or a
/// value that is not a number would reach the parameter through the sticks.
fn sendable(line: &OsdMenuLine) -> bool {
    let finite = [line.min, line.max, line.increment]
        .iter()
        .all(|v| (*v as f32).is_finite());
    let name = !line.param.is_empty() && line.param.len() <= NAME_LEN && line.param.is_ascii();
    let own_range = || {
        let (sent, before) = (range(line), narrower(line));
        line.min < line.max && sent.iter().zip(before).all(|(a, b)| *a != b)
    };
    name && finite && line.increment >= 0.0 && (!has_own_range(line) || own_range())
}

/// Minimum, maximum and increment as they are sent.
fn range(line: &OsdMenuLine) -> [f32; 3] {
    [line.min as f32, line.max as f32, line.increment as f32]
}

/// A range inside the line's own that differs from it in all three values.
/// Should the write end here, the sticks can do less, not more.
fn narrower(line: &OsdMenuLine) -> [f32; 3] {
    let quarter = (line.max - line.min) / 4.0;
    [
        (line.min + quarter) as f32,
        (line.max - quarter) as f32,
        (line.increment / 2.0) as f32,
    ]
}

/// What a write of the line starts with.
fn first_write(line: u8, to: &OsdMenuLine) -> Waiting {
    if has_own_range(to) {
        Waiting::Narrowed(line)
    } else {
        Waiting::Written(line)
    }
}

/// The vehicle keeps and saves the range it is sent only for such a line.
fn has_own_range(line: &OsdMenuLine) -> bool {
    line.kind == OsdMenuKind::Number && line.increment as f32 != 0.0
}

/// The line reads back as sent; the range only where the vehicle keeps ours.
fn kept(sent: &OsdMenuLine, read: &OsdMenuLine) -> bool {
    let same = |a: f64, b: f64| a as f32 == b as f32;
    sent.param == read.param
        && sent.kind == read.kind
        && (!has_own_range(sent)
            || (same(sent.min, read.min) && same(sent.max, read.max) && same(sent.increment, read.increment)))
}

fn to_mav(kind: OsdMenuKind) -> OsdParamConfigType {
    match kind {
        OsdMenuKind::Number => OsdParamConfigType::OSD_PARAM_NONE,
        OsdMenuKind::SerialProtocol => OsdParamConfigType::OSD_PARAM_SERIAL_PROTOCOL,
        OsdMenuKind::ServoFunction => OsdParamConfigType::OSD_PARAM_SERVO_FUNCTION,
        OsdMenuKind::AuxFunction => OsdParamConfigType::OSD_PARAM_AUX_FUNCTION,
        OsdMenuKind::FlightMode => OsdParamConfigType::OSD_PARAM_FLIGHT_MODE,
        OsdMenuKind::FailsafeAction => OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION,
        OsdMenuKind::FailsafeAction1 => OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION_1,
        OsdMenuKind::FailsafeAction2 => OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION_2,
    }
}

fn from_mav(kind: OsdParamConfigType) -> OsdMenuKind {
    match kind {
        OsdParamConfigType::OSD_PARAM_SERIAL_PROTOCOL => OsdMenuKind::SerialProtocol,
        OsdParamConfigType::OSD_PARAM_SERVO_FUNCTION => OsdMenuKind::ServoFunction,
        OsdParamConfigType::OSD_PARAM_AUX_FUNCTION => OsdMenuKind::AuxFunction,
        OsdParamConfigType::OSD_PARAM_FLIGHT_MODE => OsdMenuKind::FlightMode,
        OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION => OsdMenuKind::FailsafeAction,
        OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION_1 => OsdMenuKind::FailsafeAction1,
        OsdParamConfigType::OSD_PARAM_FAILSAFE_ACTION_2 => OsdMenuKind::FailsafeAction2,
        OsdParamConfigType::OSD_PARAM_NONE | OsdParamConfigType::OSD_PARAM_NUM_TYPES => OsdMenuKind::Number,
    }
}

#[cfg(test)]
mod tests;
