//! What happened in a log: modes, arming, events, and the way it flew.

use std::collections::BTreeMap;

use gcs_core::modes::mode_name;
use gcs_core::statustext::{chunk_text, severity};
use gcs_core::vehicles::classify;
use gcs_proto::dialect::{MavMessage, MavModeFlag};
use gcs_types::{LogEvent, LogEventKind, LogModeSpan, LogSpan, LogTrackPoint, VehicleClass};

use crate::Topic;
use crate::dataflash::Dataflash;
use crate::telemetry::Telemetry;

/// More points than this do not make the line on the map better.
const MAX_TRACK_POINTS: usize = 10_000;
/// GPS time started on 1980-01-06.
const GPS_EPOCH_UNIX_S: f64 = 315_964_800.0;
const WEEK_S: f64 = 604_800.0;
/// GPS does not follow leap seconds: 18 s ahead of UTC since 2017.
const LEAP_SECONDS: f64 = 18.0;
const GPS_FIX_3D: f64 = 3.0;
/// ArduPilot's `LogEvent::ARMED` and `DISARMED`.
const EVENT_ARMED: u8 = 10;
const EVENT_DISARMED: u8 = 11;
/// Texts longer than this are cut into numbered pieces (`log_MSG`).
const MSG_LEN: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct Story {
    pub start_unix_ms: Option<f64>,
    pub vehicle_class: Option<VehicleClass>,
    pub firmware: Option<String>,
    pub modes: Vec<LogModeSpan>,
    pub armed: Option<Vec<LogSpan>>,
    pub events: Vec<LogEvent>,
    pub track: Vec<LogTrackPoint>,
}

pub(crate) fn duration(topics: &[Topic]) -> f64 {
    topics
        .iter()
        .filter_map(|t| t.times.last().copied())
        .fold(0.0, f64::max)
}

/// Turns "armed at, disarmed at" into spans.
fn armed_spans(changes: &[(f64, bool)], end: f64) -> Option<Vec<LogSpan>> {
    let (_, first) = changes.first()?;
    let mut spans = Vec::new();
    // The first thing the log says is "disarmed": it was armed before.
    let mut since = (!first).then_some(0.0);
    for &(time, armed) in changes {
        match (since, armed) {
            (None, true) => since = Some(time),
            (Some(start), false) => {
                if time > start {
                    spans.push(LogSpan {
                        start_s: start,
                        end_s: time,
                    });
                }
                since = None;
            }
            _ => {}
        }
    }
    if let Some(start) = since {
        spans.push(LogSpan {
            start_s: start,
            end_s: end,
        });
    }
    Some(spans)
}

fn mode_spans(changes: &[(f64, u32)], class: Option<VehicleClass>, end: f64) -> Vec<LogModeSpan> {
    let mut spans: Vec<LogModeSpan> = Vec::new();
    for &(time, number) in changes {
        if let Some(last) = spans.last_mut() {
            if last.number == number {
                continue;
            }
            last.span.end_s = time;
        }
        spans.push(LogModeSpan {
            span: LogSpan {
                start_s: time,
                end_s: end,
            },
            number,
            name: class.and_then(|c| mode_name(c, number)).map(str::to_owned),
        });
    }
    spans
}

fn thin_track(mut track: Vec<LogTrackPoint>) -> Vec<LogTrackPoint> {
    if track.len() > MAX_TRACK_POINTS {
        let last = track.last().copied();
        let step = track.len().div_ceil(MAX_TRACK_POINTS);
        track = track.into_iter().step_by(step).collect();
        if track.last() != last.as_ref() {
            track.extend(last);
        }
    }
    track
}

// ---- DataFlash --------------------------------------------------------------

/// "ArduCopter V4.6.0 (…)" → Copter.
fn class_of_firmware(text: &str) -> Option<VehicleClass> {
    let start = text.split(' ').next()?;
    Some(match start {
        "ArduCopter" | "APM:Copter" => VehicleClass::Copter,
        "ArduPlane" | "APM:Plane" => VehicleClass::Plane,
        "ArduRover" | "Rover" | "APM:Rover" => VehicleClass::Rover,
        "ArduSub" => VehicleClass::Sub,
        _ => return None,
    })
}

pub(crate) fn of_dataflash(log: &Dataflash, data: &[u8]) -> Story {
    let end = duration(log.topics());
    let texts = dataflash_texts(log, data);
    let firmware = texts
        .iter()
        .map(|(_, t)| t)
        .find(|t| class_of_firmware(t).is_some())
        .cloned();
    let vehicle_class = firmware.as_deref().and_then(class_of_firmware);

    let mut changes: Vec<(f64, u32)> = log
        .messages(data, "MODE")
        .filter_map(|m| Some((m.time_s, m.raw("ModeNum").or_else(|| m.raw("Mode"))? as u32)))
        .collect();
    changes.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut armed: Vec<(f64, bool)> = log
        .messages(data, "ARM")
        .filter_map(|m| Some((m.time_s, m.raw("ArmState")? != 0.0)))
        .collect();
    let mut events: Vec<LogEvent> = texts
        .into_iter()
        .map(|(time_s, text)| LogEvent {
            time_s,
            what: LogEventKind::Text { text, severity: None },
        })
        .collect();
    let mut armed_events = Vec::new();
    for m in log.messages(data, "EV") {
        let Some(id) = m.raw("Id").map(|id| id as u8) else {
            continue;
        };
        if id == EVENT_ARMED || id == EVENT_DISARMED {
            armed_events.push((m.time_s, id == EVENT_ARMED));
        }
        events.push(LogEvent {
            time_s: m.time_s,
            what: LogEventKind::Event { id },
        });
    }
    // Firmware before 4.0 has no ARM message.
    if armed.is_empty() {
        armed = armed_events;
    }
    for m in log.messages(data, "ERR") {
        if let (Some(subsystem), Some(code)) = (m.raw("Subsys"), m.raw("ECode")) {
            events.push(LogEvent {
                time_s: m.time_s,
                what: LogEventKind::Error {
                    subsystem: subsystem as u8,
                    code: code as u8,
                },
            });
        }
    }
    events.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));

    Story {
        start_unix_ms: dataflash_start(log, data),
        vehicle_class,
        firmware,
        modes: mode_spans(&changes, vehicle_class, end),
        armed: armed_spans(&armed, end),
        events,
        track: thin_track(dataflash_track(log, data)),
    }
}

/// `MSG` texts, put together again from their pieces.
fn dataflash_texts(log: &Dataflash, data: &[u8]) -> Vec<(f64, String)> {
    let mut texts: Vec<(f64, String)> = Vec::new();
    let mut last_id = None;
    for m in log.messages(data, "MSG") {
        let Some(text) = m.text("Message") else { continue };
        let id = m.raw("ID");
        let continues = m.raw("Seq").is_some_and(|seq| seq > 0.0) && id == last_id;
        last_id = id;
        match texts.last_mut() {
            Some((_, whole)) if continues && whole.len() % MSG_LEN == 0 => whole.push_str(&text),
            _ => texts.push((m.time_s, text)),
        }
    }
    texts
}

/// The date of the start of the log, from the first GPS message with a fix.
fn dataflash_start(log: &Dataflash, data: &[u8]) -> Option<f64> {
    log.messages(data, "GPS").find_map(|m| {
        let week = m.raw("GWk").filter(|w| *w > 0.0)?;
        let ms = m.raw("GMS")?;
        if m.raw("Status")? < GPS_FIX_3D {
            return None;
        }
        let unix_s = GPS_EPOCH_UNIX_S + week * WEEK_S + ms / 1000.0 - LEAP_SECONDS;
        Some((unix_s - m.time_s) * 1000.0)
    })
}

/// The EKF's position (`POS`), or the first GPS if the log has none.
fn dataflash_track(log: &Dataflash, data: &[u8]) -> Vec<LogTrackPoint> {
    let yaw: Vec<(f64, f64)> = log
        .messages(data, "ATT")
        .filter_map(|m| Some((m.time_s, m.number("Yaw")?)))
        .collect();
    let yaw_at = |time: f64| -> Option<f32> {
        let next = yaw.partition_point(|(t, _)| *t < time);
        let near = [next.checked_sub(1), Some(next)]
            .into_iter()
            .flatten()
            .filter_map(|i| yaw.get(i))
            .min_by(|a, b| (a.0 - time).abs().total_cmp(&(b.0 - time).abs()))?;
        ((near.0 - time).abs() < 1.0).then_some(near.1 as f32)
    };
    let point = |time_s: f64, lat: Option<f64>, lon: Option<f64>, alt: Option<f64>| {
        let (lat_deg, lon_deg) = (lat?, lon?);
        (lat_deg != 0.0 || lon_deg != 0.0).then(|| LogTrackPoint {
            time_s,
            lat_deg,
            lon_deg,
            alt_rel_m: alt.map(|a| a as f32),
            yaw_deg: yaw_at(time_s),
        })
    };
    let track: Vec<_> = log
        .messages(data, "POS")
        .filter_map(|m| point(m.time_s, m.number("Lat"), m.number("Lng"), m.number("RelHomeAlt")))
        .collect();
    if !track.is_empty() {
        return track;
    }
    log.messages(data, "GPS")
        .filter(|m| m.raw("I").is_none_or(|i| i == 0.0))
        .filter(|m| m.raw("Status").is_some_and(|s| s >= GPS_FIX_3D))
        .filter_map(|m| point(m.time_s, m.number("Lat"), m.number("Lng"), None))
        .collect()
}

// ---- telemetry --------------------------------------------------------------

pub(crate) fn of_telemetry(log: &Telemetry, data: &[u8]) -> Story {
    let end = duration(log.topics());
    let mut vehicle_class = None;
    let mut modes = Vec::new();
    let mut armed: Vec<(f64, bool)> = Vec::new();
    for (time, message) in log.messages(data, "HEARTBEAT") {
        let MavMessage::HEARTBEAT(h) = message else {
            continue;
        };
        vehicle_class.get_or_insert_with(|| classify(h.mavtype as u32, None));
        if h.base_mode
            .contains(MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED)
        {
            modes.push((time, h.custom_mode));
        }
        let now = h.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
        if armed.last().is_none_or(|(_, before)| *before != now) {
            armed.push((time, now));
        }
    }
    // The first heartbeat says how it is, not that it just changed.
    if let Some(first) = armed.first_mut() {
        first.0 = 0.0;
    }
    let events = telemetry_texts(log, data);
    let firmware = events.iter().find_map(|e| match &e.what {
        LogEventKind::Text { text, .. } if class_of_firmware(text).is_some() => Some(text.clone()),
        _ => None,
    });
    let track = log
        .messages(data, "GLOBAL_POSITION_INT")
        .filter_map(|(time_s, message)| {
            let MavMessage::GLOBAL_POSITION_INT(p) = message else {
                return None;
            };
            (p.lat != 0 || p.lon != 0).then(|| LogTrackPoint {
                time_s,
                lat_deg: f64::from(p.lat) * 1e-7,
                lon_deg: f64::from(p.lon) * 1e-7,
                alt_rel_m: Some(p.relative_alt as f32 / 1000.0),
                yaw_deg: (p.hdg != u16::MAX).then(|| f32::from(p.hdg) / 100.0),
            })
        })
        .collect();
    Story {
        start_unix_ms: Some(log.start_us as f64 / 1000.0),
        vehicle_class,
        firmware,
        modes: mode_spans(&modes, vehicle_class, end),
        armed: armed_spans(&armed, end),
        events,
        track: thin_track(track),
    }
}

/// `STATUSTEXT`s, long ones put together again from their chunks. A text with
/// a lost chunk keeps what arrived, with "…" where something is missing.
fn telemetry_texts(log: &Telemetry, data: &[u8]) -> Vec<LogEvent> {
    /// Chunks of one text arrive within this time.
    const CHUNK_WINDOW_S: f64 = 2.0;
    struct Long {
        id: u16,
        event: usize,
        started: f64,
        chunks: BTreeMap<u8, String>,
    }
    let mut events: Vec<LogEvent> = Vec::new();
    let mut open: Vec<Long> = Vec::new();
    for (time_s, message) in log.messages(data, "STATUSTEXT") {
        let MavMessage::STATUSTEXT(m) = message else {
            continue;
        };
        let (text, _) = chunk_text(&m);
        open.retain(|l| time_s - l.started < CHUNK_WINDOW_S);
        if m.id != 0
            && let Some(long) = open.iter_mut().find(|l| l.id == m.id)
        {
            long.chunks.insert(m.chunk_seq, text);
            if let LogEventKind::Text { text, .. } = &mut events[long.event].what {
                *text = join(&long.chunks);
            }
            continue;
        }
        let chunks = BTreeMap::from([(m.chunk_seq, text.clone())]);
        events.push(LogEvent {
            time_s,
            what: LogEventKind::Text {
                text: if m.id == 0 { text } else { join(&chunks) },
                severity: Some(severity(m.severity)),
            },
        });
        if m.id != 0 {
            open.push(Long {
                id: m.id,
                event: events.len() - 1,
                started: time_s,
                chunks,
            });
        }
    }
    events
}

fn join(chunks: &BTreeMap<u8, String>) -> String {
    let mut text = String::new();
    let mut expected = 0;
    for (seq, chunk) in chunks {
        if *seq != expected {
            text.push('…');
        }
        text.push_str(chunk);
        expected = seq.saturating_add(1);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start_s: f64, end_s: f64) -> LogSpan {
        LogSpan { start_s, end_s }
    }

    #[test]
    fn armed_spans_cover_cut_logs() {
        let t = |changes: &[(f64, bool)]| armed_spans(changes, 100.0);
        assert_eq!(t(&[]), None, "the log does not say");
        assert_eq!(t(&[(5.0, true), (20.0, false)]), Some(vec![span(5.0, 20.0)]));
        // Armed before the log starts, and still armed when it ends.
        assert_eq!(
            t(&[(5.0, false), (30.0, true)]),
            Some(vec![span(0.0, 5.0), span(30.0, 100.0)])
        );
        assert_eq!(t(&[(0.0, false)]), Some(vec![]));
        assert_eq!(t(&[(5.0, true), (6.0, true)]), Some(vec![span(5.0, 100.0)]));
    }

    #[test]
    fn repeated_modes_are_one_span() {
        let spans = mode_spans(
            &[(0.0, 0), (1.0, 0), (4.0, 5), (9.0, 99)],
            Some(VehicleClass::Copter),
            12.0,
        );
        let got: Vec<_> = spans
            .iter()
            .map(|s| (s.span.start_s, s.span.end_s, s.name.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (0.0, 4.0, Some("STABILIZE")),
                (4.0, 9.0, Some("LOITER")),
                (9.0, 12.0, None)
            ]
        );
    }

    #[test]
    fn missing_chunks_are_marked() {
        let chunks = |list: &[(u8, &str)]| list.iter().map(|(s, t)| (*s, (*t).to_owned())).collect();
        assert_eq!(join(&chunks(&[(0, "ab"), (1, "cd")])), "abcd");
        assert_eq!(join(&chunks(&[(0, "ab"), (2, "ef")])), "ab…ef");
        assert_eq!(join(&chunks(&[(1, "cd")])), "…cd");
    }
}
