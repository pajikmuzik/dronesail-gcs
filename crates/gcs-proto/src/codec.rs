//! Decoding raw frames into typed ardupilotmega messages, and encoding the
//! other way.

use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::error::ParserError;
use mavlink::{MAVLinkV1MessageRaw, MAVLinkV2MessageRaw, MavHeader, MavlinkVersion, Message};

use crate::frame::RawFrame;

/// Sender identity and sequence number of a frame we build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub system_id: u8,
    pub component_id: u8,
    pub sequence: u8,
}

/// Decodes the message inside a frame.
///
/// MAVLink 2 trims trailing zero bytes from payloads; the parser zero-extends
/// them again, so short payloads decode correctly.
pub fn decode(frame: &RawFrame) -> Result<MavMessage, ParserError> {
    MavMessage::parse(frame.version(), frame.message_id(), frame.payload())
}

/// Serialises a message into a frame.
pub fn encode(header: FrameHeader, message: &MavMessage, version: MavlinkVersion) -> RawFrame {
    let header = MavHeader {
        system_id: u32::from(header.system_id),
        component_id: header.component_id,
        sequence: header.sequence,
    };
    let bytes = match version {
        MavlinkVersion::V2 => {
            let mut raw = MAVLinkV2MessageRaw::new();
            raw.serialize_message(header, message);
            raw.raw_bytes().to_vec()
        }
        MavlinkVersion::V1 => {
            let mut raw = MAVLinkV1MessageRaw::new();
            raw.serialize_message(header, message);
            raw.raw_bytes().to_vec()
        }
    };
    RawFrame::from_verified(bytes)
}

/// Message name for logs ("HEARTBEAT").
pub fn message_name(message: &MavMessage) -> &'static str {
    message.message_name()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{MavSeverity, STATUSTEXT_DATA};
    use mavlink::types::CharArray;

    #[test]
    fn round_trips_a_message_through_bytes() {
        let msg = MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            severity: MavSeverity::MAV_SEVERITY_WARNING,
            text: CharArray::from("PreArm: Need 3D Fix"),
            ..Default::default()
        });
        let frame = encode(
            FrameHeader {
                system_id: 1,
                component_id: 1,
                sequence: 3,
            },
            &msg,
            MavlinkVersion::V2,
        );
        // The encoded bytes must also pass our own checksum verification.
        let parsed = RawFrame::parse(frame.bytes()).unwrap();
        assert_eq!(decode(&parsed).unwrap(), msg);
        assert_eq!(message_name(&msg), "STATUSTEXT");
    }
}
