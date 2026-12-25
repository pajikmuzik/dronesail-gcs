//! CSV export (RFC 4180) at the full rate of the log.

use std::borrow::Cow;
use std::io::{self, Write};

use crate::Source;
use crate::dataflash::number_text;

/// Seconds from the start of the log.
const TIME: &str = "time_s";
/// Seconds since 1970, only if the log knows the date.
const UNIX_TIME: &str = "unix_time_s";

fn quoted(cell: &str) -> Cow<'_, str> {
    if cell.contains([',', '"', '\n', '\r']) {
        Cow::Owned(format!("\"{}\"", cell.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(cell)
    }
}

fn head(start_unix_ms: Option<f64>, out: &mut dyn Write) -> io::Result<()> {
    write!(out, "{TIME}")?;
    if start_unix_ms.is_some() {
        write!(out, ",{UNIX_TIME}")?;
    }
    Ok(())
}

fn times(t: f64, start_unix_ms: Option<f64>, out: &mut dyn Write) -> io::Result<()> {
    write!(out, "{t:.6}")?;
    if let Some(start) = start_unix_ms {
        write!(out, ",{:.3}", start / 1000.0 + t)?;
    }
    Ok(())
}

/// Every field of one message.
pub(crate) fn message(
    source: &dyn Source,
    topic: usize,
    window: Option<(f64, f64)>,
    start: Option<f64>,
    out: &mut dyn Write,
) -> io::Result<u64> {
    head(start, out)?;
    for name in source.text_columns(topic) {
        write!(out, ",{}", quoted(&name))?;
    }
    out.write_all(b"\r\n")?;
    let info = &source.topics()[topic];
    let rows = info.within(window);
    let count = rows.len() as u64;
    for row in rows {
        times(info.times[row], start, out)?;
        for cell in source.text_row(topic, row) {
            write!(out, ",{}", quoted(&cell))?;
        }
        out.write_all(b"\r\n")?;
    }
    Ok(count)
}

/// Fields side by side. Messages are written at different times, so there is
/// one row for each time at which any of them has a value, and the others
/// stay empty there: nothing is made up in between.
pub(crate) fn fields(
    source: &dyn Source,
    fields: &[(usize, usize)],
    window: Option<(f64, f64)>,
    start: Option<f64>,
    out: &mut dyn Write,
) -> io::Result<u64> {
    head(start, out)?;
    let mut columns = Vec::with_capacity(fields.len());
    for &(topic, field) in fields {
        let info = &source.topics()[topic];
        let name = &info.fields[field];
        let unit = name.unit.as_ref().map(|u| format!(" ({u})")).unwrap_or_default();
        write!(out, ",{}", quoted(&format!("{}.{}{unit}", info.name, name.name)))?;
        let rows = info.within(window);
        let values = source.numbers(topic, field, rows.clone());
        columns.push((&info.times[rows], values, 0usize));
    }
    out.write_all(b"\r\n")?;
    let mut count = 0;
    while let Some(t) = columns
        .iter()
        .filter_map(|(times, _, at)| times.get(*at).copied())
        .min_by(f64::total_cmp)
    {
        times(t, start, out)?;
        for (times, values, at) in &mut columns {
            out.write_all(b",")?;
            if times.get(*at) == Some(&t) {
                out.write_all(number_text(values[*at], false).as_bytes())?;
                *at += 1;
            }
        }
        out.write_all(b"\r\n")?;
        count += 1;
    }
    Ok(count)
}
