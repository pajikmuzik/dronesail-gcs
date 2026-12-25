//! Drops a frame that already arrived on another link.
//!
//! With redundant links (radio + LTE, or SITL's TCP and UDP ports fed by the
//! same MAVLink channel) the same frame arrives more than once. Its identity is
//! the sender, sequence number, message id and checksum. Only copies from a
//! *different* link within a short window count as duplicates, so a single
//! busy link whose sequence number wraps quickly never loses frames.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::frame::RawFrame;
use gcs_types::LinkId;

/// Longer than the latency difference between realistic redundant links.
pub const DEDUP_WINDOW: Duration = Duration::from_secs(1);

type Key = (u8, u8, u8, u32, u16);

#[derive(Debug, Default)]
pub struct Deduplicator {
    seen: HashMap<Key, (LinkId, Instant)>,
    order: VecDeque<(Instant, Key)>,
}

impl Deduplicator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if this frame was already seen on another link.
    pub fn is_duplicate(&mut self, link: LinkId, frame: &RawFrame, now: Instant) -> bool {
        while let Some(&(at, key)) = self.order.front() {
            if now.saturating_duration_since(at) <= DEDUP_WINDOW {
                break;
            }
            self.order.pop_front();
            if self.seen.get(&key).is_some_and(|(_, t)| *t == at) {
                self.seen.remove(&key);
            }
        }
        let key = (
            frame.system_id(),
            frame.component_id(),
            frame.sequence(),
            frame.message_id(),
            frame.checksum(),
        );
        match self.seen.get(&key) {
            Some((first_link, _)) if *first_link != link => true,
            _ => {
                self.seen.insert(key, (link, now));
                self.order.push_back((now, key));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gcs_proto::MavlinkVersion;
    use gcs_proto::codec::{FrameHeader, encode};
    use gcs_proto::dialect::{MavMessage, SYSTEM_TIME_DATA};

    fn frame(seq: u8) -> RawFrame {
        let msg = MavMessage::SYSTEM_TIME(SYSTEM_TIME_DATA::default());
        encode(
            FrameHeader {
                system_id: 1,
                component_id: 1,
                sequence: seq,
            },
            &msg,
            MavlinkVersion::V2,
        )
    }

    #[test]
    fn drops_the_copy_from_the_second_link() {
        let t = Instant::now();
        let mut d = Deduplicator::new();
        assert!(!d.is_duplicate(1, &frame(7), t));
        assert!(d.is_duplicate(2, &frame(7), t + Duration::from_millis(300)));
        assert!(!d.is_duplicate(2, &frame(8), t));
    }

    #[test]
    fn never_drops_repeats_on_the_same_link() {
        let t = Instant::now();
        let mut d = Deduplicator::new();
        assert!(!d.is_duplicate(1, &frame(7), t));
        assert!(!d.is_duplicate(1, &frame(7), t + Duration::from_millis(10)));
    }

    #[test]
    fn forgets_after_the_window() {
        let t = Instant::now();
        let mut d = Deduplicator::new();
        assert!(!d.is_duplicate(1, &frame(7), t));
        assert!(!d.is_duplicate(2, &frame(7), t + DEDUP_WINDOW + Duration::from_millis(1)));
    }
}
