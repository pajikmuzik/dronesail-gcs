//! Reads logs for the log view (ADR 0015): DataFlash logs from the vehicle
//! (`.bin`) and telemetry logs recorded by a ground station (`.tlog`).
//!
//! The file stays in memory as it is. Opening it builds an index of where the
//! messages of each kind start and when they were written; a field is decoded
//! only when it is plotted or exported.

mod csv;
mod dataflash;
mod mavlink_units;
mod story;
mod telemetry;
mod thin;

use std::io::{self, Write};
use std::ops::Range;

use gcs_types::{LogCsvContent, LogField, LogFieldRef, LogFormat, LogMessage, LogSeries, LogSummary};

use dataflash::Dataflash;
use telemetry::Telemetry;

/// Larger files are refused: the index counts bytes in 32 bits, and the file
/// is held in memory.
pub const MAX_FILE_BYTES: u64 = 2_000_000_000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    #[error("the file is larger than 2 GB")]
    TooLarge,
    #[error("not a DataFlash (.bin) or telemetry (.tlog) log")]
    NotALog,
}

/// All messages of one kind, from one sensor when there are several.
#[derive(Debug)]
struct Topic {
    /// "ATT" or "IMU[1]".
    name: String,
    fields: Vec<LogField>,
    /// Seconds from the start of the log, ascending.
    times: Vec<f64>,
    /// Where each message starts in the file.
    rows: Vec<u32>,
    /// The longest pause that still counts as continuous. Kept, because a
    /// replay asks for samples many times a second.
    gap_s: f64,
}

impl Topic {
    /// Puts the messages in order of time. They nearly always are: a sensor
    /// thread may write a little later than the main loop.
    fn new(name: String, fields: Vec<LogField>, mut times: Vec<f64>, mut rows: Vec<u32>) -> Self {
        if !times.is_sorted() {
            let mut both: Vec<(f64, u32)> = times.into_iter().zip(rows).collect();
            both.sort_by(|a, b| a.0.total_cmp(&b.0));
            (times, rows) = both.into_iter().unzip();
        }
        Self {
            gap_s: thin::gap(&times),
            name,
            fields,
            times,
            rows,
        }
    }

    /// Messages between two times, both included.
    fn within(&self, window: Option<(f64, f64)>) -> Range<usize> {
        match window {
            None => 0..self.rows.len(),
            Some((from, to)) => {
                let start = self.times.partition_point(|t| *t < from);
                start..self.times.partition_point(|t| *t <= to).max(start)
            }
        }
    }
}

/// Reads the messages a [`Topic`] points at.
trait Source: std::fmt::Debug + Send + Sync {
    fn topics(&self) -> &[Topic];
    /// Values of one plottable field; not a number where there is none.
    fn numbers(&self, topic: usize, field: usize, rows: Range<usize>) -> Vec<f64>;
    /// Every field of a message as text, for export; texts included.
    fn text_columns(&self, topic: usize) -> Vec<String>;
    fn text_row(&self, topic: usize, row: usize) -> Vec<String>;
}

/// An opened log.
#[derive(Debug)]
pub struct Log {
    summary: LogSummary,
    source: Box<dyn Source>,
}

impl Log {
    /// Reads a log from the bytes of its file. The contents decide the
    /// format, not the name.
    pub fn open(name: &str, data: Vec<u8>) -> Result<Self, OpenError> {
        let size = u64::try_from(data.len()).unwrap_or(u64::MAX);
        if size > MAX_FILE_BYTES {
            return Err(OpenError::TooLarge);
        }
        let size_bytes = u32::try_from(size).map_err(|_| OpenError::TooLarge)?;
        let (format, source, story, damaged): (_, Box<dyn Source>, _, _) =
            if let Some(log) = Dataflash::read(&data) {
                let story = story::of_dataflash(&log, &data);
                let damaged = log.damaged_bytes;
                (
                    LogFormat::Dataflash,
                    Box::new(log.with_data(data)),
                    story,
                    damaged,
                )
            } else if let Some(log) = Telemetry::read(&data) {
                let story = story::of_telemetry(&log, &data);
                let damaged = log.damaged_bytes;
                (
                    LogFormat::Telemetry,
                    Box::new(log.with_data(data)),
                    story,
                    damaged,
                )
            } else {
                return Err(OpenError::NotALog);
            };
        let mut messages: Vec<LogMessage> = source
            .topics()
            .iter()
            .filter(|t| !t.fields.is_empty())
            .map(|t| LogMessage {
                name: t.name.clone(),
                count: u32::try_from(t.rows.len()).unwrap_or(u32::MAX),
                fields: t.fields.clone(),
            })
            .collect();
        messages.sort_by(|a, b| a.name.cmp(&b.name));
        let duration_s = story::duration(source.topics());
        let summary = LogSummary {
            name: name.to_owned(),
            format,
            size_bytes,
            duration_s,
            start_unix_ms: story.start_unix_ms,
            vehicle_class: story.vehicle_class,
            firmware: story.firmware,
            damaged_bytes: damaged,
            messages,
            modes: story.modes,
            armed: story.armed,
            events: story.events,
            track: story.track,
        };
        Ok(Self { summary, source })
    }

    pub fn summary(&self) -> &LogSummary {
        &self.summary
    }

    fn find(&self, field: &LogFieldRef) -> Option<(usize, usize)> {
        let topic = self.topic(&field.message)?;
        let index = self.source.topics()[topic]
            .fields
            .iter()
            .position(|f| f.name == field.field)?;
        Some((topic, index))
    }

    fn topic(&self, message: &str) -> Option<usize> {
        self.source.topics().iter().position(|t| t.name == message)
    }

    /// Samples of a field for a plot of `window` (the whole log without one),
    /// with about `max_points` points at most. One sample on each side of the
    /// window is included, so a line runs to the edge of the plot.
    pub fn series(
        &self,
        field: &LogFieldRef,
        window: Option<(f64, f64)>,
        max_points: usize,
    ) -> Option<LogSeries> {
        let (topic, index) = self.find(field)?;
        let info = &self.source.topics()[topic];
        let inside = info.within(window);
        let rows = inside.start.saturating_sub(1)..(inside.end + 1).min(info.rows.len());
        let values = self.source.numbers(topic, index, rows.clone());
        let thin = thin::thin(&info.times[rows], &values, info.gap_s, max_points);
        Some(LogSeries {
            field: field.clone(),
            times_s: thin.times,
            values: thin.values,
            thinned: thin.thinned,
            gap_s: info.gap_s,
        })
    }

    /// Writes CSV at the full rate of the log and returns the number of rows.
    /// `None` if the log does not have what is asked for.
    pub fn write_csv(
        &self,
        content: &LogCsvContent,
        window: Option<(f64, f64)>,
        out: &mut dyn Write,
    ) -> io::Result<Option<u64>> {
        let start = self.summary.start_unix_ms;
        match content {
            LogCsvContent::Message { message } => match self.topic(message) {
                None => Ok(None),
                Some(topic) => csv::message(self.source.as_ref(), topic, window, start, out).map(Some),
            },
            LogCsvContent::Fields { fields } => {
                let found: Option<Vec<_>> = fields.iter().map(|f| self.find(f)).collect();
                match found {
                    None => Ok(None),
                    Some(found) => csv::fields(self.source.as_ref(), &found, window, start, out).map(Some),
                }
            }
        }
    }
}
