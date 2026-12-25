//! `STATUSTEXT` handling: chunk reassembly and repeat counting.
//!
//! A `STATUSTEXT` carries at most 50 characters. Longer texts are split into
//! chunks that share a non-zero `id` and count up in `chunk_seq`; the last
//! chunk is the one shorter than 50 characters (it holds the NUL terminator)
//! (<https://mavlink.io/en/messages/common.html#STATUSTEXT>). A text with
//! `id == 0` is complete on its own. If a chunk goes missing, whatever
//! arrived is shown after [`CHUNK_TIMEOUT`], marked with "…".
//!
//! ArduPilot repeats some texts (e.g. `PreArm:` every 30 s). A text identical
//! to a recent one from the same component bumps that entry's `count` instead
//! of adding a line, so the console stays readable and nothing is lost.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use gcs_proto::dialect::{MavSeverity, STATUSTEXT_DATA};
use gcs_types::{Severity, StatusMessage};

/// Text length of one `STATUSTEXT`.
const CHUNK_LEN: usize = 50;
/// A chunked text with a missing piece is shown after this long.
pub const CHUNK_TIMEOUT: Duration = Duration::from_secs(1);
/// Identical texts within this window are merged.
pub const REPEAT_WINDOW: Duration = Duration::from_secs(60);
/// How many recent entries are searched for a repeat.
const REPEAT_LOOKBACK: usize = 16;
/// Messages kept for consoles that open later.
pub const LOG_CAPACITY: usize = 500;

#[derive(Debug)]
struct Partial {
    severity: Severity,
    chunks: Vec<(u8, String)>,
    /// `chunk_seq` of the final (short) chunk, once it arrived.
    last: Option<u8>,
    started: Instant,
}

#[derive(Debug)]
struct Entry {
    message: StatusMessage,
    last_at: Instant,
}

/// How far message times may lag behind the system clock.
const CLOCK_SLACK_MS: f64 = 1000.0;

/// Converts the monotonic clock into wall-clock milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct WallClock {
    origin: Instant,
    origin_unix_ms: f64,
}

impl WallClock {
    pub fn new(origin: Instant, origin_unix_ms: f64) -> Self {
        Self {
            origin,
            origin_unix_ms,
        }
    }

    pub fn now_system() -> Self {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        Self::new(Instant::now(), unix_ms)
    }

    /// Catches up with the system clock. `Instant` stands still while a Mac
    /// sleeps, so message times would lag behind by the length of the sleep.
    /// Never goes back, which would break the order of the messages.
    fn catch_up(&mut self, system: WallClock) {
        if system.unix_ms(system.origin) - self.unix_ms(system.origin) > CLOCK_SLACK_MS {
            *self = system;
        }
    }

    pub fn unix_ms(&self, at: Instant) -> f64 {
        if at >= self.origin {
            self.origin_unix_ms + at.duration_since(self.origin).as_secs_f64() * 1000.0
        } else {
            self.origin_unix_ms - self.origin.duration_since(at).as_secs_f64() * 1000.0
        }
    }
}

#[derive(Debug)]
pub struct MessageLog {
    clock: WallClock,
    partial: HashMap<(u8, u8, u16), Partial>,
    entries: VecDeque<Entry>,
    next_seq: u32,
}

impl MessageLog {
    pub fn new(clock: WallClock) -> Self {
        Self {
            clock,
            partial: HashMap::new(),
            entries: VecDeque::new(),
            next_seq: 1,
        }
    }

    /// Call with the present system clock before feeding messages.
    pub fn catch_up(&mut self, system: WallClock) {
        self.clock.catch_up(system);
    }

    /// Feeds one `STATUSTEXT`; returns the new or updated message, if a text
    /// was completed.
    pub fn on_statustext(
        &mut self,
        system_id: u8,
        component_id: u8,
        m: &STATUSTEXT_DATA,
        boot_ms: Option<u32>,
        now: Instant,
    ) -> Option<StatusMessage> {
        let (text, terminated) = chunk_text(m);
        let severity = severity(m.severity);
        if m.id == 0 {
            return Some(self.add(system_id, component_id, severity, text, boot_ms, now));
        }
        let key = (system_id, component_id, m.id);
        let partial = self.partial.entry(key).or_insert_with(|| Partial {
            severity,
            chunks: Vec::new(),
            last: None,
            started: now,
        });
        if !partial.chunks.iter().any(|(seq, _)| *seq == m.chunk_seq) {
            partial.chunks.push((m.chunk_seq, text));
        }
        if terminated {
            partial.last = Some(m.chunk_seq);
        }
        let complete = partial
            .last
            .is_some_and(|last| partial.chunks.len() == usize::from(last) + 1);
        if !complete {
            return None;
        }
        let partial = self.partial.remove(&key)?;
        let text = join(partial.chunks, false);
        Some(self.add(system_id, component_id, partial.severity, text, boot_ms, now))
    }

    /// Shows chunked texts whose remaining chunks never came.
    pub fn tick(&mut self, now: Instant) -> Vec<StatusMessage> {
        let expired: Vec<_> = self
            .partial
            .iter()
            .filter(|(_, p)| now.duration_since(p.started) >= CHUNK_TIMEOUT)
            .map(|(k, _)| *k)
            .collect();
        let mut out = Vec::new();
        for key in expired {
            if let Some(p) = self.partial.remove(&key) {
                let text = join(p.chunks, true);
                out.push(self.add(key.0, key.1, p.severity, text, None, now));
            }
        }
        out
    }

    fn add(
        &mut self,
        system_id: u8,
        component_id: u8,
        severity: Severity,
        text: String,
        boot_ms: Option<u32>,
        now: Instant,
    ) -> StatusMessage {
        let unix_ms = self.clock.unix_ms(now);
        let repeat = self
            .entries
            .iter_mut()
            .rev()
            .take(REPEAT_LOOKBACK)
            .filter(|e| now.duration_since(e.last_at) <= REPEAT_WINDOW)
            .find(|e| {
                e.message.system_id == system_id
                    && e.message.component_id == component_id
                    && e.message.severity == severity
                    && e.message.text == text
            });
        if let Some(entry) = repeat {
            entry.message.count += 1;
            entry.message.last_unix_ms = unix_ms;
            entry.message.vehicle_boot_ms = boot_ms.or(entry.message.vehicle_boot_ms);
            entry.last_at = now;
            return entry.message.clone();
        }
        let message = StatusMessage {
            seq: self.next_seq,
            system_id,
            component_id,
            severity,
            text,
            count: 1,
            first_unix_ms: unix_ms,
            last_unix_ms: unix_ms,
            vehicle_boot_ms: boot_ms,
        };
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        if self.entries.len() == LOG_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            message: message.clone(),
            last_at: now,
        });
        message
    }

    /// Everything kept, oldest first.
    pub fn all(&self) -> Vec<StatusMessage> {
        self.entries.iter().map(|e| e.message.clone()).collect()
    }
}

/// The text of one chunk, and whether it is the last one (shorter than 50).
pub fn chunk_text(m: &STATUSTEXT_DATA) -> (String, bool) {
    let bytes: &[u8] = m.text.as_ref();
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    (
        String::from_utf8_lossy(&bytes[..end]).into_owned(),
        end < CHUNK_LEN,
    )
}

fn join(mut chunks: Vec<(u8, String)>, incomplete: bool) -> String {
    chunks.sort_by_key(|(seq, _)| *seq);
    let mut text: String = chunks.into_iter().map(|(_, t)| t).collect();
    if incomplete {
        text.push('…');
    }
    text
}

pub fn severity(s: MavSeverity) -> Severity {
    match s {
        MavSeverity::MAV_SEVERITY_EMERGENCY => Severity::Emergency,
        MavSeverity::MAV_SEVERITY_ALERT => Severity::Alert,
        MavSeverity::MAV_SEVERITY_CRITICAL => Severity::Critical,
        MavSeverity::MAV_SEVERITY_ERROR => Severity::Error,
        MavSeverity::MAV_SEVERITY_WARNING => Severity::Warning,
        MavSeverity::MAV_SEVERITY_NOTICE => Severity::Notice,
        MavSeverity::MAV_SEVERITY_INFO => Severity::Info,
        MavSeverity::MAV_SEVERITY_DEBUG => Severity::Debug,
    }
}

#[cfg(test)]
mod tests {
    use mavlink::types::CharArray;

    use super::*;

    fn text(s: &str, severity: MavSeverity, id: u16, chunk_seq: u8) -> STATUSTEXT_DATA {
        STATUSTEXT_DATA {
            severity,
            text: CharArray::from(s),
            id,
            chunk_seq,
        }
    }

    fn log(t: Instant) -> MessageLog {
        MessageLog::new(WallClock::new(t, 1_000_000.0))
    }

    #[test]
    fn single_texts_keep_severity_and_times() {
        let t = Instant::now();
        let mut log = log(t);
        let m = log
            .on_statustext(
                1,
                1,
                &text("PreArm: GPS 1: Bad fix", MavSeverity::MAV_SEVERITY_CRITICAL, 0, 0),
                Some(5000),
                t + Duration::from_millis(250),
            )
            .unwrap();
        assert_eq!(m.text, "PreArm: GPS 1: Bad fix");
        assert_eq!(m.severity, Severity::Critical);
        assert_eq!(m.first_unix_ms, 1_000_250.0);
        assert_eq!(m.vehicle_boot_ms, Some(5000));
        assert_eq!((m.seq, m.count), (1, 1));
    }

    #[test]
    fn message_times_catch_up_after_the_computer_slept() {
        let t = Instant::now();
        let mut log = log(t);
        let mut say = |clock: f64, s: &str| {
            log.catch_up(WallClock::new(t, clock));
            log.on_statustext(1, 1, &text(s, MavSeverity::MAV_SEVERITY_INFO, 0, 0), None, t)
                .unwrap()
                .last_unix_ms
        };
        assert_eq!(say(1_000_400.0, "small steps are ignored"), 1_000_000.0);
        assert_eq!(say(8_200_000.0, "slept"), 8_200_000.0);
        assert_eq!(say(1_000_000.0, "never back"), 8_200_000.0);
    }

    #[test]
    fn reassembles_chunks_in_any_order() {
        let t = Instant::now();
        let mut log = log(t);
        let first = "A".repeat(50);
        let second = "B".repeat(50);
        let info = MavSeverity::MAV_SEVERITY_INFO;
        assert!(
            log.on_statustext(1, 1, &text(&second, info, 7, 1), None, t)
                .is_none()
        );
        assert!(
            log.on_statustext(1, 1, &text("end", info, 7, 2), None, t)
                .is_none(),
            "chunk 0 missing"
        );
        let m = log
            .on_statustext(1, 1, &text(&first, info, 7, 0), None, t)
            .unwrap();
        assert_eq!(m.text, format!("{first}{second}end"));
        assert!(log.tick(t + CHUNK_TIMEOUT).is_empty(), "nothing left over");
    }

    #[test]
    fn shows_incomplete_chunks_after_a_timeout() {
        let t = Instant::now();
        let mut log = log(t);
        let first = "x".repeat(50);
        let info = MavSeverity::MAV_SEVERITY_INFO;
        assert!(
            log.on_statustext(1, 1, &text(&first, info, 3, 0), None, t)
                .is_none()
        );
        assert!(log.tick(t + Duration::from_millis(500)).is_empty());
        let out = log.tick(t + CHUNK_TIMEOUT);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, format!("{first}…"));
    }

    #[test]
    fn repeats_are_counted_not_dropped() {
        let t = Instant::now();
        let mut log = log(t);
        let crit = MavSeverity::MAV_SEVERITY_CRITICAL;
        let a = log
            .on_statustext(1, 1, &text("PreArm: A", crit, 0, 0), None, t)
            .unwrap();
        log.on_statustext(1, 1, &text("PreArm: B", crit, 0, 0), None, t)
            .unwrap();
        let again = log
            .on_statustext(
                1,
                1,
                &text("PreArm: A", crit, 0, 0),
                None,
                t + Duration::from_secs(30),
            )
            .unwrap();
        assert_eq!(again.seq, a.seq, "same entry");
        assert_eq!(again.count, 2);
        assert_eq!(again.last_unix_ms, 1_030_000.0);
        assert_eq!(log.all().len(), 2);
    }

    #[test]
    fn repeats_from_other_components_or_too_late_are_new() {
        let t = Instant::now();
        let mut log = log(t);
        let info = MavSeverity::MAV_SEVERITY_INFO;
        let a = log
            .on_statustext(1, 1, &text("Hello", info, 0, 0), None, t)
            .unwrap();
        let b = log
            .on_statustext(1, 191, &text("Hello", info, 0, 0), None, t)
            .unwrap();
        assert_ne!(a.seq, b.seq);
        let late = log
            .on_statustext(
                1,
                1,
                &text("Hello", info, 0, 0),
                None,
                t + REPEAT_WINDOW + Duration::from_secs(1),
            )
            .unwrap();
        assert_ne!(late.seq, a.seq);
        assert_eq!(late.count, 1);
    }

    #[test]
    fn keeps_a_bounded_log() {
        let t = Instant::now();
        let mut log = log(t);
        for i in 0..LOG_CAPACITY + 5 {
            log.on_statustext(
                1,
                1,
                &text(&format!("m{i}"), MavSeverity::MAV_SEVERITY_INFO, 0, 0),
                None,
                t,
            );
        }
        let all = log.all();
        assert_eq!(all.len(), LOG_CAPACITY);
        assert_eq!(all[0].text, "m5");
    }
}
