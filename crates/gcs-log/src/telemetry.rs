//! Telemetry logs (`.tlog`): MAVLink frames with the time they were received.
//!
//! Each record is a big-endian Unix time in microseconds and one raw frame
//! (see `gcs_proto::tlog`). Frames are checked and decoded with the same code
//! as live telemetry. Where the file is damaged, reading goes on at the next
//! frame whose checksum is right.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use gcs_core::message_fields;
use gcs_proto::codec::{decode, message_name};
use gcs_proto::dialect::{MavAutopilot, MavMessage};
use gcs_proto::frame::{RawFrame, STX_V1, STX_V2};
use gcs_types::{FieldValue, LogField, MessageField};

use crate::dataflash::number_text;
use crate::mavlink_units::{self, Unit};
use crate::{Source, Topic};

const TIME_LEN: usize = 8;
/// The longest record: its time and a signed MAVLink 2 frame.
const MAX_RECORD_LEN: usize = TIME_LEN + 10 + 255 + 2 + 13;
/// A time further from the last one than this (a day) counts only when the
/// next record agrees with it: a computer that slept, not a damaged time.
const MAX_STEP_US: u64 = 24 * 3600 * 1_000_000;
/// 2001-09-09: anything before is not a Unix time in microseconds.
const EARLIEST_US: u64 = 1_000_000_000_000_000;

/// Length of the frame that starts here, from its header.
fn frame_len(data: &[u8]) -> Option<usize> {
    let head: [u8; 3] = data.get(..3)?.try_into().ok()?;
    let (header, signature) = match head[0] {
        STX_V1 => (6, 0),
        STX_V2 => (10, if head[2] & 0x01 != 0 { 13 } else { 0 }),
        _ => return None,
    };
    Some(header + usize::from(head[1]) + 2 + signature)
}

/// The record at `at`: its time, its frame, and where the next one starts.
fn record(data: &[u8], at: usize) -> Option<(u64, RawFrame, usize)> {
    let time = u64::from_be_bytes(data.get(at..at + TIME_LEN)?.try_into().ok()?);
    if time < EARLIEST_US {
        return None;
    }
    let start = at + TIME_LEN;
    let end = start + frame_len(data.get(start..)?)?;
    let frame = RawFrame::parse(data.get(start..end)?).ok()?;
    Some((time, frame, end))
}

/// The same, if its time can be right.
fn plausible(data: &[u8], at: usize, last_us: Option<u64>) -> Option<(u64, RawFrame, usize)> {
    let near = |a: u64, b: u64| a.abs_diff(b) < MAX_STEP_US;
    let found = record(data, at)?;
    let (time, _, next) = &found;
    let follows = last_us.is_some_and(|last| near(*time, last));
    let agreed = || match record(data, *next) {
        Some((after, ..)) => near(after, *time),
        // A single record is all there is to go by.
        None => last_us.is_none(),
    };
    (follows || agreed()).then_some(found)
}

/// A field to plot: which field of the message, and which item of a list.
#[derive(Debug)]
struct Column {
    field: usize,
    item: Option<usize>,
    unit: Option<Unit>,
}

#[derive(Debug)]
struct Decoded {
    columns: Vec<Column>,
    /// Values by column, decoded when the message is first plotted.
    values: OnceLock<Vec<Vec<f64>>>,
}

/// A telemetry log. `data` is empty until [`Telemetry::with_data`].
#[derive(Debug)]
pub(crate) struct Telemetry {
    data: Vec<u8>,
    topics: Vec<Topic>,
    decoded: Vec<Decoded>,
    pub start_us: u64,
    pub damaged_bytes: u32,
}

type Key = (u8, u8, &'static str, Option<String>);

struct Found {
    first: Vec<MessageField>,
    rows: Vec<u32>,
    times_us: Vec<u64>,
}

impl Telemetry {
    /// `None` if this is not a telemetry log.
    pub fn read(data: &[u8]) -> Option<Self> {
        record(data, 0)?;
        let mut order: Vec<Key> = Vec::new();
        let mut found: HashMap<Key, Found> = HashMap::new();
        let mut vehicle = None;
        let mut damaged = 0usize;
        let mut last_us = None;
        let mut pos = 0;
        while pos < data.len() {
            let Some((time, frame, next)) = plausible(data, pos, last_us) else {
                let Some(at) = (pos + 1..data.len()).find(|at| plausible(data, *at, last_us).is_some())
                else {
                    // One cut-off record is the end: the app that recorded it
                    // was closed while writing. More than that was lost.
                    let rest = data.len() - pos;
                    if rest > MAX_RECORD_LEN {
                        damaged += rest;
                    }
                    break;
                };
                damaged += at - pos;
                pos = at;
                continue;
            };
            last_us = Some(time);
            if let Ok(message) = decode(&frame) {
                let (system, component) = (frame.system_id(), frame.component_id());
                if let MavMessage::HEARTBEAT(h) = &message
                    && vehicle.is_none()
                    // Nobody's own id: damaged data (see `gcs_core::core`).
                    && system != 0
                    && h.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID
                {
                    vehicle = Some((system, component));
                }
                let name = message_name(&message);
                let instance = mavlink_units::instance_field(name)
                    .and_then(|field| instance_of(&message_fields::fields(&message)?, field));
                let key = (system, component, name, instance);
                let entry = found.entry(key).or_insert_with_key(|key| {
                    order.push(key.clone());
                    Found {
                        first: message_fields::fields(&message).unwrap_or_default(),
                        rows: Vec::new(),
                        times_us: Vec::new(),
                    }
                });
                // The file is below 4 GB (`MAX_FILE_BYTES`).
                entry.rows.push((pos + TIME_LEN) as u32);
                entry.times_us.push(time);
            }
            pos = next;
        }
        let start_us = found.values().flat_map(|f| f.times_us.iter().copied()).min()?;

        let mut topics = Vec::new();
        let mut decoded = Vec::new();
        for key in order {
            let Some(found) = found.remove(&key) else { continue };
            let (system, component, message, instance) = key;
            let mut name = message.to_owned();
            if let Some(i) = instance {
                name = format!("{name}[{i}]");
            }
            if vehicle != Some((system, component)) {
                name = format!("{name} ({system}.{component})");
            }
            let (fields, columns) = columns(message, &found.first);
            let times: Vec<f64> = found
                .times_us
                .iter()
                .map(|t| (t - start_us) as f64 / 1e6)
                .collect();
            topics.push(Topic::new(name, fields, times, found.rows));
            decoded.push(Decoded {
                columns,
                values: OnceLock::new(),
            });
        }
        Some(Self {
            data: Vec::new(),
            topics,
            decoded,
            start_us,
            damaged_bytes: u32::try_from(damaged).unwrap_or(u32::MAX),
        })
    }

    pub fn with_data(mut self, data: Vec<u8>) -> Self {
        self.data = data;
        self
    }

    pub fn topics(&self) -> &[Topic] {
        &self.topics
    }

    /// The vehicle's messages of one kind.
    pub fn messages<'a>(
        &'a self,
        data: &'a [u8],
        name: &'a str,
    ) -> impl Iterator<Item = (f64, MavMessage)> + 'a {
        self.topics
            .iter()
            .filter(move |t| t.name == name)
            .flat_map(|t| t.times.iter().zip(&t.rows))
            .filter_map(move |(time, row)| Some((*time, message_at(data, *row)?)))
    }

    fn values(&self, topic: usize) -> &[Vec<f64>] {
        let decoded = &self.decoded[topic];
        decoded.values.get_or_init(|| {
            let mut values = vec![Vec::with_capacity(self.topics[topic].rows.len()); decoded.columns.len()];
            for row in &self.topics[topic].rows {
                let fields = message_at(&self.data, *row).and_then(|m| message_fields::fields(&m));
                for (column, values) in decoded.columns.iter().zip(&mut values) {
                    let value = fields.as_ref().and_then(|f| column.read(f));
                    values.push(value.unwrap_or(f64::NAN));
                }
            }
            values
        })
    }
}

fn message_at(data: &[u8], row: u32) -> Option<MavMessage> {
    let rest = data.get(row as usize..)?;
    let frame = RawFrame::parse(rest.get(..frame_len(rest)?)?).ok()?;
    decode(&frame).ok()
}

fn instance_of(fields: &[MessageField], name: &str) -> Option<String> {
    match &fields.iter().find(|f| f.name == name)?.value {
        FieldValue::Number { text } | FieldValue::Text { text } => Some(text.clone()),
        _ => None,
    }
}

/// The fields of a message that are numbers, lists item by item.
fn columns(message: &str, fields: &[MessageField]) -> (Vec<LogField>, Vec<Column>) {
    let instance = mavlink_units::instance_field(message);
    let mut out = (Vec::new(), Vec::new());
    let mut add = |name: String, field: usize, item: Option<usize>, unit: Option<Unit>| {
        out.0.push(LogField {
            name,
            unit: unit.filter(|u| !u.name.is_empty()).map(|u| u.name.to_owned()),
        });
        out.1.push(Column { field, item, unit });
    };
    for (index, field) in fields.iter().enumerate() {
        let is_time = field.name.starts_with("time_boot") || field.name.starts_with("time_usec");
        if is_time || Some(field.name.as_str()) == instance {
            continue;
        }
        let unit = mavlink_units::lookup(message, &field.name);
        match &field.value {
            FieldValue::Number { .. } => add(field.name.clone(), index, None, unit),
            FieldValue::List { items } if items.iter().all(|i| i.parse::<f64>().is_ok()) => {
                for item in 0..items.len() {
                    add(format!("{}[{item}]", field.name), index, Some(item), unit);
                }
            }
            _ => {}
        }
    }
    out
}

impl Column {
    fn read(&self, fields: &[MessageField]) -> Option<f64> {
        let text = match (&fields.get(self.field)?.value, self.item) {
            (FieldValue::Number { text }, None) => text,
            (FieldValue::List { items }, Some(i)) => items.get(i)?,
            _ => return None,
        };
        let sent: f64 = text.parse().ok()?;
        match self.unit {
            Some(unit) if unit.unknown == Some(sent) => None,
            Some(unit) => Some(sent * unit.scale),
            None => Some(sent),
        }
    }
}

impl Source for Telemetry {
    fn topics(&self) -> &[Topic] {
        &self.topics
    }

    fn numbers(&self, topic: usize, field: usize, rows: Range<usize>) -> Vec<f64> {
        self.values(topic)[field][rows].to_vec()
    }

    fn text_columns(&self, topic: usize) -> Vec<String> {
        let first = self.topics[topic].rows.first();
        first
            .and_then(|row| message_fields::fields(&message_at(&self.data, *row)?))
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.name)
            .collect()
    }

    /// As sent, except that numbers with a known unit are scaled to it.
    fn text_row(&self, topic: usize, row: usize) -> Vec<String> {
        let message = message_at(&self.data, self.topics[topic].rows[row]);
        let Some(fields) = message.as_ref().and_then(message_fields::fields) else {
            return Vec::new();
        };
        let name = message.as_ref().map_or("", message_name);
        fields
            .into_iter()
            .map(|field| {
                let unit = mavlink_units::lookup(name, &field.name);
                let number = |text: String| match (unit, text.parse::<f64>()) {
                    (Some(unit), Ok(sent)) if unit.unknown == Some(sent) => String::new(),
                    (Some(unit), Ok(sent)) if unit.scale != 1.0 => number_text(sent * unit.scale, false),
                    _ => text,
                };
                match field.value {
                    FieldValue::Number { text } => number(text),
                    FieldValue::Text { text } => text,
                    FieldValue::Enum { name } => name,
                    FieldValue::Flags { hex, .. } => hex,
                    FieldValue::List { items } => items.into_iter().map(number).collect::<Vec<_>>().join(" "),
                    FieldValue::Unreadable => String::new(),
                }
            })
            .collect()
    }
}
