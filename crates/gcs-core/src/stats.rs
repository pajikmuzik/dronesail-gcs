//! Per-link traffic statistics: rates over a sliding window, packet loss from
//! MAVLink sequence gaps, and the radio's own `RADIO_STATUS`.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::dialect::RADIO_STATUS_DATA;
use gcs_proto::frame::RawFrame;
use gcs_types::{LinkStats, RadioStatus};

/// Rates and quality are averaged over this window.
const WINDOW: Duration = Duration::from_secs(5);
const BUCKET: Duration = Duration::from_secs(1);
/// Below this many expected frames in the window, quality is not shown.
const MIN_FRAMES_FOR_QUALITY: u64 = 10;
/// A backwards sequence jump larger than this is a sender restart or
/// reordering, not loss.
const MAX_GAP: u8 = 128;
/// "Unknown" value of RADIO_STATUS byte fields.
const RADIO_UNKNOWN: u8 = 255;

#[derive(Debug, Clone, Copy)]
struct Bucket {
    start: Instant,
    rx_bytes: u64,
    tx_bytes: u64,
    frames: u64,
    lost: u64,
}

#[derive(Debug, Default)]
pub struct LinkStatsTracker {
    rx_frames: u64,
    tx_frames: u64,
    lost_frames: u64,
    crc_errors: u64,
    last_rx: Option<Instant>,
    last_sequence: HashMap<(u8, u8), u8>,
    buckets: VecDeque<Bucket>,
    radio: Option<(RADIO_STATUS_DATA, Instant)>,
}

impl LinkStatsTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn bucket(&mut self, now: Instant) -> &mut Bucket {
        let fresh = self
            .buckets
            .back()
            .is_none_or(|b| now.duration_since(b.start) >= BUCKET);
        if fresh {
            self.buckets.push_back(Bucket {
                start: now,
                rx_bytes: 0,
                tx_bytes: 0,
                frames: 0,
                lost: 0,
            });
        }
        while self
            .buckets
            .front()
            .is_some_and(|b| now.duration_since(b.start) > WINDOW)
        {
            self.buckets.pop_front();
        }
        self.buckets.back_mut().expect("a bucket was just ensured")
    }

    pub fn on_rx_bytes(&mut self, n: usize, now: Instant) {
        self.bucket(now).rx_bytes += n as u64;
    }

    pub fn on_crc_errors(&mut self, n: u64) {
        self.crc_errors += n;
    }

    /// Counts a received frame and any frames its sequence number says were
    /// lost since the previous one from the same component.
    pub fn on_frame(&mut self, frame: &RawFrame, now: Instant) {
        self.rx_frames += 1;
        self.last_rx = Some(now);
        let key = (frame.system_id(), frame.component_id());
        let seq = frame.sequence();
        let lost = match self.last_sequence.insert(key, seq) {
            Some(prev) => {
                let gap = seq.wrapping_sub(prev).wrapping_sub(1);
                if gap < MAX_GAP { u64::from(gap) } else { 0 }
            }
            None => 0,
        };
        self.lost_frames += lost;
        let bucket = self.bucket(now);
        bucket.frames += 1;
        bucket.lost += lost;
    }

    pub fn on_tx(&mut self, bytes: usize, now: Instant) {
        self.tx_frames += 1;
        self.bucket(now).tx_bytes += bytes as u64;
    }

    pub fn on_radio_status(&mut self, status: RADIO_STATUS_DATA, now: Instant) {
        self.radio = Some((status, now));
    }

    pub fn snapshot(&self, now: Instant) -> LinkStats {
        let live: Vec<&Bucket> = self
            .buckets
            .iter()
            .filter(|b| now.saturating_duration_since(b.start) <= WINDOW)
            .collect();
        let span = live
            .first()
            .map(|b| now.saturating_duration_since(b.start).max(BUCKET).min(WINDOW))
            .unwrap_or(WINDOW)
            .as_secs_f64();
        let sum = |f: fn(&Bucket) -> u64| live.iter().map(|b| f(b)).sum::<u64>();
        let (frames, lost) = (sum(|b| b.frames), sum(|b| b.lost));
        let quality_pct = (frames + lost >= MIN_FRAMES_FOR_QUALITY)
            .then(|| (frames as f64 * 100.0 / (frames + lost) as f64) as f32);
        let known = |v: u8| (v != RADIO_UNKNOWN).then_some(v);
        LinkStats {
            rx_bytes_per_s: sum(|b| b.rx_bytes) as f64 / span,
            tx_bytes_per_s: sum(|b| b.tx_bytes) as f64 / span,
            rx_frames: self.rx_frames as f64,
            tx_frames: self.tx_frames as f64,
            lost_frames: self.lost_frames as f64,
            crc_errors: self.crc_errors as f64,
            quality_pct,
            last_rx_age_ms: self.last_rx.map(|t| millis(now.saturating_duration_since(t))),
            radio: self.radio.as_ref().map(|(r, at)| RadioStatus {
                rssi_raw: known(r.rssi),
                remote_rssi_raw: known(r.remrssi),
                noise_raw: known(r.noise),
                remote_noise_raw: known(r.remnoise),
                rx_errors: u32::from(r.rxerrors),
                corrected: u32::from(r.fixed),
                tx_buffer_pct: (r.txbuf <= 100).then_some(r.txbuf),
                age_ms: millis(now.saturating_duration_since(*at)),
            }),
        }
    }
}

/// Saturating conversion for UI ages.
pub fn millis(d: Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX)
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
    fn counts_sequence_gaps_as_loss_including_wraparound() {
        let t = Instant::now();
        let mut s = LinkStatsTracker::new();
        for seq in [250u8, 251, 254, 255, 0, 2] {
            s.on_frame(&frame(seq), t);
        }
        // Missing: 252, 253, 1.
        let snap = s.snapshot(t);
        assert_eq!(snap.lost_frames, 3.0);
        assert_eq!(snap.rx_frames, 6.0);
        assert!(snap.quality_pct.is_none(), "too few frames to judge");
    }

    #[test]
    fn a_big_backwards_jump_is_not_loss() {
        let t = Instant::now();
        let mut s = LinkStatsTracker::new();
        s.on_frame(&frame(100), t);
        s.on_frame(&frame(10), t); // vehicle rebooted
        assert_eq!(s.snapshot(t).lost_frames, 0.0);
    }

    #[test]
    fn computes_rates_and_quality_over_the_window() {
        let t0 = Instant::now();
        let mut s = LinkStatsTracker::new();
        for i in 0..20u8 {
            let now = t0 + Duration::from_millis(u64::from(i) * 100);
            // Every fifth frame is missing (3, 8, 13, 18: each gap is
            // followed by a frame that reveals it).
            if i % 5 != 3 {
                s.on_frame(&frame(i), now);
            }
            s.on_rx_bytes(100, now);
        }
        let snap = s.snapshot(t0 + Duration::from_secs(2));
        assert_eq!(snap.quality_pct, Some(80.0));
        assert!(
            (snap.rx_bytes_per_s - 1000.0).abs() < 1.0,
            "{}",
            snap.rx_bytes_per_s
        );
        assert_eq!(snap.last_rx_age_ms, Some(100));
    }

    #[test]
    fn maps_unknown_radio_values_to_none() {
        let t = Instant::now();
        let mut s = LinkStatsTracker::new();
        s.on_radio_status(
            RADIO_STATUS_DATA {
                rssi: 180,
                remrssi: 255,
                noise: 40,
                remnoise: 255,
                txbuf: 255,
                ..Default::default()
            },
            t,
        );
        let radio = s.snapshot(t + Duration::from_millis(250)).radio.unwrap();
        assert_eq!(radio.rssi_raw, Some(180));
        assert_eq!(radio.remote_rssi_raw, None);
        assert_eq!(radio.tx_buffer_pct, None);
        assert_eq!(radio.age_ms, 250);
    }
}
