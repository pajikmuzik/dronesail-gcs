//! The MAVLink inspector: counts every message that passes the core, per
//! link and component, while the inspector page is open. It only looks; it
//! never sends or asks for anything.
//!
//! Every copy counts: a message heard on two links shows under both, before
//! the core drops the duplicate.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::codec::decode;
use gcs_proto::dialect::{MavComponent, MavMessage};
use gcs_proto::frame::RawFrame;
use gcs_types::{
    InspectedDetail, InspectedMessage, InspectedSource, InspectorSnapshot, LinkId, MessageDirection,
    MessageKey,
};
use mavlink::Message;
use num_traits::FromPrimitive;

use crate::message_fields::{enum_name, fields};

/// Rates are measured over this long.
pub const RATE_WINDOW: Duration = Duration::from_secs(5);
/// Arrivals closer together than this are a burst (two texts, a parameter
/// download), not a stream: no rate, and nothing that could stop.
const MIN_SPAN: Duration = Duration::from_secs(1);
/// A stream counts as stopped after missing this many of its periods (and
/// at least [`RATE_WINDOW`]).
const STOPPED_PERIODS: u32 = 3;
/// Most kinds of message kept, so noise on a link cannot grow it forever.
const MAX_KINDS: usize = 2000;
/// `HEARTBEAT`, which names the component.
const HEARTBEAT_ID: u32 = 0;

#[derive(Debug)]
struct Seen {
    count: u64,
    /// Arrivals in the window, and always the last two.
    times: VecDeque<Instant>,
    last: RawFrame,
}

impl Seen {
    fn add(&mut self, frame: &RawFrame, now: Instant) {
        self.count += 1;
        self.times.push_back(now);
        while self.times.len() > 2
            && self
                .times
                .front()
                .is_some_and(|&t| now.duration_since(t) > RATE_WINDOW)
        {
            self.times.pop_front();
        }
        self.last = frame.clone();
    }

    /// The mean time between the arrivals kept, if they are a stream.
    fn period(&self) -> Option<Duration> {
        let span = self.times.back()?.duration_since(*self.times.front()?);
        let gaps = u32::try_from(self.times.len() - 1).ok()?;
        (span >= MIN_SPAN).then(|| span / gaps.max(1))
    }

    fn info(&self, message_id: u32, now: Instant) -> InspectedMessage {
        let age = self
            .times
            .back()
            .map_or(Duration::ZERO, |&t| now.duration_since(t));
        let period = self.period();
        let stopped = period.is_some_and(|p| age > RATE_WINDOW.max(p * STOPPED_PERIODS));
        InspectedMessage {
            message_id,
            name: MavMessage::default_message_from_id(message_id).map(|m| m.message_name().to_owned()),
            count: self.count as f64,
            rate_hz: period.filter(|_| !stopped).map(|p| 1.0 / p.as_secs_f64()),
            age_ms: u32::try_from(age.as_millis()).unwrap_or(u32::MAX),
            stopped,
        }
    }
}

#[derive(Debug, Default)]
pub struct Inspector {
    seen: BTreeMap<MessageKey, Seen>,
    selected: Option<MessageKey>,
}

impl Inspector {
    pub fn add(&mut self, direction: MessageDirection, link_id: LinkId, frame: &RawFrame, now: Instant) {
        let key = MessageKey {
            direction,
            link_id,
            system_id: frame.system_id(),
            component_id: frame.component_id(),
            message_id: frame.message_id(),
        };
        if let Some(seen) = self.seen.get_mut(&key) {
            seen.add(frame, now);
        } else if self.seen.len() < MAX_KINDS {
            self.seen.insert(
                key,
                Seen {
                    count: 1,
                    times: VecDeque::from([now]),
                    last: frame.clone(),
                },
            );
        }
    }

    /// The message whose fields the snapshots carry.
    pub fn select(&mut self, key: Option<MessageKey>) {
        self.selected = key;
    }

    /// Starts counting from zero; the selection stays.
    pub fn clear(&mut self) {
        self.seen.clear();
    }

    pub fn snapshot(&self, now: Instant, link_name: impl Fn(LinkId) -> Option<String>) -> InspectorSnapshot {
        let mut sources: Vec<InspectedSource> = Vec::new();
        // Keys are ordered, so one source's messages follow each other.
        for (key, seen) in &self.seen {
            let same = |s: &InspectedSource| {
                (s.direction, s.link_id, s.system_id, s.component_id)
                    == (key.direction, key.link_id, key.system_id, key.component_id)
            };
            if !sources.last().is_some_and(same) {
                sources.push(InspectedSource {
                    direction: key.direction,
                    link_id: key.link_id,
                    link_name: link_name(key.link_id),
                    system_id: key.system_id,
                    component_id: key.component_id,
                    component: MavComponent::from_u8(key.component_id).map(|c| format!("{c:?}")),
                    mav_type: None,
                    autopilot: None,
                    messages: Vec::new(),
                });
            }
            let Some(source) = sources.last_mut() else {
                continue;
            };
            if key.message_id == HEARTBEAT_ID
                && let Some(heartbeat) = decode(&seen.last).ok().as_ref().and_then(fields)
            {
                source.mav_type = enum_name(&heartbeat, "mavtype");
                source.autopilot = enum_name(&heartbeat, "autopilot");
            }
            source.messages.push(seen.info(key.message_id, now));
        }
        for source in &mut sources {
            source
                .messages
                .sort_by(|a, b| (a.name.is_none(), &a.name).cmp(&(b.name.is_none(), &b.name)));
        }
        let detail = self.selected.and_then(|key| {
            let last = &self.seen.get(&key)?.last;
            Some(InspectedDetail {
                key,
                fields: decode(last).ok().as_ref().and_then(fields),
                payload_bytes: u32::try_from(last.payload().len()).unwrap_or(u32::MAX),
            })
        });
        InspectorSnapshot { sources, detail }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gcs_proto::codec::{FrameHeader, encode};
    use gcs_proto::dialect::{ATTITUDE_DATA, HEARTBEAT_DATA, MavAutopilot, MavType};
    use gcs_types::FieldValue;
    use mavlink::MavlinkVersion;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    const RX: MessageDirection = MessageDirection::Received;

    fn frame(system_id: u8, component_id: u8, message: &MavMessage) -> RawFrame {
        let header = FrameHeader {
            system_id,
            component_id,
            sequence: 0,
        };
        encode(header, message, MavlinkVersion::V2)
    }
    fn heartbeat(custom_mode: u32) -> RawFrame {
        let heartbeat = HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            ..Default::default()
        };
        frame(1, 1, &MavMessage::HEARTBEAT(heartbeat))
    }
    fn attitude() -> RawFrame {
        frame(1, 1, &MavMessage::ATTITUDE(ATTITUDE_DATA::default()))
    }
    fn names(_: LinkId) -> Option<String> {
        Some("TCP".into())
    }
    fn only(i: &Inspector, now: Instant) -> InspectedMessage {
        i.snapshot(now, names).sources[0].messages[0].clone()
    }

    #[test]
    fn counts_and_measures_the_rate() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        i.add(RX, 1, &heartbeat(0), t0);
        let first = only(&i, t0);
        assert_eq!((first.count, first.rate_hz, first.stopped), (1.0, None, false));
        for n in 1..=20 {
            i.add(RX, 1, &heartbeat(0), t0 + ms(1000 * n));
        }
        let m = only(&i, t0 + ms(20_300));
        assert_eq!((m.count, m.age_ms), (21.0, 300));
        assert!((m.rate_hz.unwrap() - 1.0).abs() < 1e-9);
        // It speeds up: only the last 5 s count.
        for n in 1..=600 {
            i.add(RX, 1, &heartbeat(0), t0 + ms(20_000 + 10 * n));
        }
        let fast = only(&i, t0 + ms(26_000)).rate_hz.unwrap();
        assert!((fast - 100.0).abs() < 0.5, "{fast}");
    }

    #[test]
    fn a_slow_message_keeps_its_rate_and_a_silent_one_stops() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        for n in 0..3 {
            i.add(RX, 1, &heartbeat(0), t0 + ms(10_000 * n));
        }
        let slow = only(&i, t0 + ms(29_000));
        assert!((slow.rate_hz.unwrap() - 0.1).abs() < 1e-9);
        assert!(!slow.stopped);
        let silent = only(&i, t0 + ms(51_000));
        assert_eq!((silent.rate_hz, silent.stopped), (None, true));

        let mut quick = Inspector::default();
        for n in 0..=10 {
            quick.add(RX, 1, &heartbeat(0), t0 + ms(100 * n));
        }
        assert!(!only(&quick, t0 + ms(5_900)).stopped);
        assert!(only(&quick, t0 + ms(6_100)).stopped);
    }

    #[test]
    fn a_burst_has_no_rate_and_does_not_stop() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        for n in [0, 0, 1, 2, 500] {
            i.add(RX, 1, &heartbeat(0), t0 + ms(n));
        }
        for later in [600, 60_000] {
            let m = only(&i, t0 + ms(later));
            assert_eq!((m.count, m.rate_hz, m.stopped), (5.0, None, false));
        }
    }

    #[test]
    fn keeps_links_components_and_directions_apart() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        i.add(RX, 1, &heartbeat(0), t0);
        i.add(RX, 1, &attitude(), t0);
        i.add(RX, 2, &heartbeat(0), t0);
        i.add(MessageDirection::Sent, 1, &heartbeat(0), t0);
        let camera = frame(1, 100, &MavMessage::HEARTBEAT(HEARTBEAT_DATA::default()));
        i.add(RX, 1, &camera, t0);
        let s = i.snapshot(t0, |id| (id == 1).then(|| "TCP".into()));
        let found: Vec<_> = s
            .sources
            .iter()
            .map(|s| (s.direction, s.link_id, s.component_id, s.messages.len()))
            .collect();
        let sent = MessageDirection::Sent;
        assert_eq!(
            found,
            [(RX, 1, 1, 2), (RX, 1, 100, 1), (RX, 2, 1, 1), (sent, 1, 1, 1)]
        );
        let vehicle = &s.sources[0];
        assert_eq!(vehicle.mav_type.as_deref(), Some("MAV_TYPE_QUADROTOR"));
        assert_eq!(vehicle.autopilot.as_deref(), Some("MAV_AUTOPILOT_ARDUPILOTMEGA"));
        assert_eq!(vehicle.component.as_deref(), Some("MAV_COMP_ID_AUTOPILOT1"));
        let listed: Vec<_> = vehicle.messages.iter().map(|m| m.name.as_deref()).collect();
        assert_eq!(listed, [Some("ATTITUDE"), Some("HEARTBEAT")]);
        assert_eq!(
            (vehicle.link_name.as_deref(), &s.sources[2].link_name),
            (Some("TCP"), &None)
        );
    }

    #[test]
    fn shows_the_latest_fields_of_the_selected_message() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        i.add(RX, 1, &heartbeat(5), t0);
        assert_eq!(i.snapshot(t0, names).detail, None);
        let key = MessageKey {
            direction: RX,
            link_id: 1,
            system_id: 1,
            component_id: 1,
            message_id: HEARTBEAT_ID,
        };
        i.select(Some(key));
        i.add(RX, 1, &heartbeat(6), t0);
        let detail = i.snapshot(t0, names).detail.unwrap();
        assert_eq!(detail.key, key);
        let mode = detail
            .fields
            .unwrap()
            .into_iter()
            .find(|f| f.name == "custom_mode")
            .unwrap();
        assert_eq!(mode.value, FieldValue::Number { text: "6".into() });

        i.clear();
        assert_eq!(i.snapshot(t0, names), InspectorSnapshot::default());
        i.add(RX, 1, &heartbeat(7), t0);
        assert!(i.snapshot(t0, names).detail.is_some(), "the selection stays");
        i.select(None);
        assert_eq!(i.snapshot(t0, names).detail, None);
    }

    #[test]
    fn noise_cannot_grow_it_forever() {
        let t0 = Instant::now();
        let mut i = Inspector::default();
        for system in 0..=255 {
            for component in 0..20 {
                i.add(
                    RX,
                    1,
                    &frame(
                        system,
                        component,
                        &MavMessage::HEARTBEAT(HEARTBEAT_DATA::default()),
                    ),
                    t0,
                );
            }
        }
        assert_eq!(i.seen.len(), MAX_KINDS);
    }
}
