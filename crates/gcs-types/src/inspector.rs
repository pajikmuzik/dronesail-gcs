//! What the MAVLink inspector shows: who sends which messages, how often,
//! and the fields of the one message the page picked. Read-only.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::link::LinkId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MessageDirection {
    /// Heard on a link, or from a tool connected to a forwarding output.
    Received,
    /// Sent by this GCS.
    Sent,
}

/// One kind of message from one component on one link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
pub struct MessageKey {
    pub direction: MessageDirection,
    pub link_id: LinkId,
    pub system_id: u8,
    pub component_id: u8,
    pub message_id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct InspectedMessage {
    pub message_id: u32,
    /// MAVLink name; `None` when this GCS does not know the message.
    pub name: Option<String>,
    pub count: f64,
    /// Measured over the last 5 s (or the last two, when they are further
    /// apart); `None` before the second one and once it stopped.
    pub rate_hz: Option<f64>,
    pub age_ms: u32,
    /// It used to come regularly and does not any more.
    pub stopped: bool,
}

/// One component on one link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct InspectedSource {
    pub direction: MessageDirection,
    pub link_id: LinkId,
    /// `None` once the link is gone.
    pub link_name: Option<String>,
    pub system_id: u8,
    pub component_id: u8,
    /// `MAV_COMP_ID_*` of the component id, if it has a name.
    pub component: Option<String>,
    /// `MAV_TYPE_*` and `MAV_AUTOPILOT_*` of its last heartbeat.
    pub mav_type: Option<String>,
    pub autopilot: Option<String>,
    /// By name.
    pub messages: Vec<InspectedMessage>,
}

/// A field as MAVLink defines it. Numbers are text, so 64-bit integers keep
/// every digit and NaN stays NaN; no unit or "unknown" value is interpreted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldValue {
    Number {
        text: String,
    },
    Text {
        text: String,
    },
    Enum {
        name: String,
    },
    /// A bitmask: its value in hex and the flags that are set.
    Flags {
        hex: String,
        names: Vec<String>,
    },
    List {
        items: Vec<String>,
    },
    /// Text that is not valid UTF-8.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MessageField {
    pub name: String,
    pub value: FieldValue,
}

/// The latest message of the kind the page picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct InspectedDetail {
    pub key: MessageKey,
    /// `None` when it could not be decoded.
    pub fields: Option<Vec<MessageField>>,
    pub payload_bytes: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct InspectorSnapshot {
    pub sources: Vec<InspectedSource>,
    pub detail: Option<InspectedDetail>,
}
