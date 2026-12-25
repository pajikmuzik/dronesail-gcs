//! Writing one parameter (`PARAM_SET`) and checking that the vehicle stored
//! it, as a pure state machine. Rules in ADR 0007.
//!
//! **What ArduPilot does** (`GCS_MAVLINK::handle_param_set`,
//! `libraries/GCS_MAVLink/GCS_Param.cpp`, d0846bf):
//! - an unknown name gets `PARAM_ERROR` `DOES_NOT_EXIST` and nothing else;
//! - a parameter that may not be set over MAVLink gets `PARAM_ERROR`
//!   `PERMISSION_DENIED` and then a `PARAM_VALUE` with the old value;
//! - otherwise it casts the float to the parameter's type, saves it, and the
//!   save sends a `PARAM_VALUE` with the stored value (`AP_Param::save` →
//!   `send_parameter`).
//!
//! **Read-back.** The write succeeds when a `PARAM_VALUE` for the name
//! carries exactly the float that was sent. Without an answer the GCS sends
//! the `PARAM_SET` again, then asks once with `PARAM_REQUEST_READ` by name
//! (a save of an unchanged value may send nothing) before giving up.

use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    MavMessage, MavParamError, MavParamType, PARAM_ERROR_DATA, PARAM_REQUEST_READ_DATA, PARAM_SET_DATA,
    PARAM_VALUE_DATA,
};
use gcs_types::{ParamError, ParamType};
use mavlink::types::CharArray;

use crate::params::param_name;

/// Wait for the echo before sending again.
pub const WRITE_TIMEOUT: Duration = Duration::from_millis(1000);
/// `PARAM_SET` sends in all, before the final read request.
pub const WRITE_TRIES: u8 = 3;
/// `PARAM_REQUEST_READ.param_index` meaning "use the name".
const BY_NAME: i16 = -1;

/// One parameter write in progress.
#[derive(Debug)]
pub struct Write {
    target: (u8, u8),
    name: String,
    param_type: ParamType,
    sent: f32,
    tries: u8,
    asked: bool,
    /// Why no `PARAM_SET` is sent any more ([`Self::stop_sending`]).
    stopped: Option<ParamError>,
    deadline: Instant,
}

/// What the caller must do after feeding the write.
#[derive(Debug, Default, PartialEq)]
pub struct WriteStep {
    pub send: Vec<MavMessage>,
    /// The value the vehicle stored, or why the write failed.
    pub done: Option<Result<f64, ParamError>>,
}

impl Write {
    /// Checks the value against the type and returns the first `PARAM_SET`.
    pub fn start(
        target: (u8, u8),
        name: &str,
        param_type: ParamType,
        value: f64,
        now: Instant,
    ) -> Result<(Self, MavMessage), ParamError> {
        param_type
            .check(value)
            .map_err(|reason| ParamError::InvalidValue { reason })?;
        let write = Self {
            target,
            name: name.to_owned(),
            param_type,
            sent: value as f32,
            tries: 1,
            asked: false,
            stopped: None,
            deadline: now + WRITE_TIMEOUT,
        };
        let first = write.set_message();
        Ok((write, first))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether no `PARAM_SET` but the first has been handed out.
    pub fn is_first_try(&self) -> bool {
        self.tries == 1
    }

    /// The last `PARAM_SET` was held back until now: its echo is due from now on.
    pub fn sent_late(&mut self, now: Instant) {
        self.deadline = now + WRITE_TIMEOUT;
    }

    /// No more `PARAM_SET`: asks which value the vehicle has, as an earlier
    /// one may have arrived. If it has another one, the write ends with `why`.
    pub fn stop_sending(&mut self, why: ParamError, now: Instant) -> WriteStep {
        self.stopped = Some(why);
        self.tries = WRITE_TRIES;
        self.asked = true;
        self.deadline = now + WRITE_TIMEOUT;
        WriteStep {
            send: vec![self.read_message()],
            done: None,
        }
    }

    /// A `PARAM_VALUE` from the autopilot.
    pub fn on_param_value(&mut self, v: &PARAM_VALUE_DATA) -> WriteStep {
        if param_name(v) != self.name {
            return WriteStep::default();
        }
        let result = if v.param_value.to_bits() == self.sent.to_bits() {
            Ok(stored(self.param_type, v.param_value))
        } else {
            Err(self.stopped.take().unwrap_or(ParamError::Rejected {
                value: stored(self.param_type, v.param_value),
            }))
        };
        finish(result)
    }

    /// A `PARAM_ERROR` from the autopilot. A value out of range is followed
    /// by a `PARAM_VALUE` with the kept value, which reports it.
    pub fn on_param_error(&mut self, e: &PARAM_ERROR_DATA) -> WriteStep {
        if e.param_id.to_str().unwrap_or_default() != self.name {
            return WriteStep::default();
        }
        match e.error {
            MavParamError::MAV_PARAM_ERROR_DOES_NOT_EXIST => finish(Err(ParamError::UnknownParam)),
            MavParamError::MAV_PARAM_ERROR_VALUE_OUT_OF_RANGE => WriteStep::default(),
            _ => finish(Err(ParamError::Denied)),
        }
    }

    pub fn tick(&mut self, now: Instant) -> WriteStep {
        if now < self.deadline {
            return WriteStep::default();
        }
        self.deadline = now + WRITE_TIMEOUT;
        if self.tries < WRITE_TRIES {
            self.tries += 1;
            tracing::debug!(name = %self.name, tries = self.tries, "PARAM_SET not echoed; sending again");
            return WriteStep {
                send: vec![self.set_message()],
                done: None,
            };
        }
        if !self.asked {
            self.asked = true;
            return WriteStep {
                send: vec![self.read_message()],
                done: None,
            };
        }
        finish(Err(ParamError::NoReply))
    }

    fn set_message(&self) -> MavMessage {
        MavMessage::PARAM_SET(PARAM_SET_DATA {
            param_value: self.sent,
            target_system: self.target.0,
            target_component: self.target.1,
            param_id: CharArray::from(self.name.as_str()),
            param_type: mav_type(self.param_type),
        })
    }

    fn read_message(&self) -> MavMessage {
        MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
            param_index: BY_NAME,
            target_system: self.target.0,
            target_component: self.target.1,
            param_id: CharArray::from(self.name.as_str()),
        })
    }
}

fn finish(result: Result<f64, ParamError>) -> WriteStep {
    WriteStep {
        send: Vec::new(),
        done: Some(result),
    }
}

/// The value as the list shows it (see [`crate::params::from_param_value`]).
fn stored(param_type: ParamType, v: f32) -> f64 {
    if param_type.is_integer() {
        f64::from(v).round()
    } else {
        crate::params::clean_f32(v)
    }
}

fn mav_type(t: ParamType) -> MavParamType {
    match t {
        ParamType::Int8 => MavParamType::MAV_PARAM_TYPE_INT8,
        ParamType::Int16 => MavParamType::MAV_PARAM_TYPE_INT16,
        ParamType::Int32 => MavParamType::MAV_PARAM_TYPE_INT32,
        ParamType::Float => MavParamType::MAV_PARAM_TYPE_REAL32,
    }
}

#[cfg(test)]
mod tests;
