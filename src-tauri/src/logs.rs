//! Commands for logs (ADR 0015): listing and downloading DataFlash logs from
//! a vehicle, the logs saved on this computer, and the one that is open.
//!
//! As with mission files, the web view never names a path: it names a file of
//! the two log folders, or asks for a dialog.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use gcs_core::driver::utc_file_stamp;
use gcs_core::file_sink::free_name;
use gcs_log::{Log, MAX_FILE_BYTES, OpenError};
use gcs_types::{
    LogCsvContent, LogDownloadResult, LogError, LogFieldRef, LogFormat, LogListResult, LogSeries, LogSpan,
    LogSummary, VehicleLog,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::AppError;
use crate::gcs::{self, Gcs};
use crate::identity;
use crate::plan_io::{file_name, into_path};
use crate::settings::SettingsStore;

/// Downloaded logs, inside the app's folder in Documents, beside the `.tlog`s.
const LOG_SUBDIR: &str = "logs";

/// A log on the vehicle and the name its file gets here.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ListedLog {
    pub log: VehicleLog,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum VehicleLogs {
    /// Newest first.
    Done {
        logs: Vec<ListedLog>,
    },
    Failed {
        error: LogError,
    },
}

/// A log file in one of the two log folders.
#[derive(Debug, Clone, Serialize, Type)]
pub struct SavedLog {
    pub file_name: String,
    pub format: LogFormat,
    /// A float: files may be larger than 4 GB.
    pub size_bytes: f64,
    pub modified_unix_ms: Option<f64>,
}

/// Why a log could not be opened.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogOpenError {
    TooLarge,
    NotALog,
    /// The file could not be read.
    Unreadable {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LogOpened {
    Opened {
        /// Names this opened log in later requests.
        log_id: u32,
        summary: Box<LogSummary>,
    },
    Cancelled,
    Failed {
        file_name: String,
        error: LogOpenError,
    },
}

/// What to export, and the dialog's title (translated by the UI).
#[derive(Debug, Clone, Deserialize, Type)]
pub struct LogExportRequest {
    pub log_id: u32,
    pub content: LogCsvContent,
    /// Part of the log; all of it without.
    pub window: Option<LogSpan>,
    pub title: String,
    /// Suggested file name without an extension.
    pub file_stem: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LogExport {
    Saved {
        file_name: String,
        rows: f64,
    },
    Cancelled,
    /// The log was closed or does not have these fields.
    Gone,
}

/// The one open log. Its data can be as large as the file, so opening another
/// one lets go of it.
#[derive(Debug, Default)]
pub struct OpenLog(Mutex<Slot>);

#[derive(Debug, Default)]
struct Slot {
    last_id: u32,
    log: Option<Arc<Log>>,
}

impl OpenLog {
    fn put(&self, log: Log) -> u32 {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.last_id = slot.last_id.wrapping_add(1);
        slot.log = Some(Arc::new(log));
        slot.last_id
    }

    fn get(&self, id: u32) -> Option<Arc<Log>> {
        let slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.log.clone().filter(|_| slot.last_id == id)
    }

    pub fn close(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).log = None;
    }
}

const PART_SUFFIX: &str = ".part";
/// A download writes every few seconds, however slow the link.
const LEFTOVER_AGE: Duration = Duration::from_secs(3600);

fn log_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, AppError> {
    let base = identity::documents_dir(app).map_err(|e| AppError::Io(e.to_string()))?;
    Ok(base.join(LOG_SUBDIR))
}

/// "2026-12-22_15-13-00-sys1-log5.bin"; without a date if the vehicle had none.
fn download_name(system_id: u8, log: VehicleLog) -> String {
    let date = log
        .time_utc_s
        .map(|s| format!("{}-", utc_file_stamp(UNIX_EPOCH + Duration::from_secs(s.into()))))
        .unwrap_or_default();
    format!("{date}sys{system_id}-log{}.bin", log.id)
}

fn format_of(path: &Path) -> Option<LogFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "bin" => Some(LogFormat::Dataflash),
        "tlog" => Some(LogFormat::Telemetry),
        _ => None,
    }
}

/// The logs in some folders, newest first. A folder that does not exist yet
/// has none.
fn saved_in(dirs: &[PathBuf]) -> Vec<(PathBuf, SavedLog)> {
    let mut logs = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let (Some(format), Ok(meta)) = (format_of(&path), entry.metadata()) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().ok();
            logs.push((
                path.clone(),
                SavedLog {
                    file_name: file_name(&path),
                    format,
                    size_bytes: meta.len() as f64,
                    modified_unix_ms: modified
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as f64),
                },
            ));
        }
    }
    logs.sort_by(|(_, a), (_, b)| {
        b.modified_unix_ms
            .partial_cmp(&a.modified_unix_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    logs
}

fn dirs(app: &AppHandle, settings: &SettingsStore) -> Result<Vec<PathBuf>, AppError> {
    let mut dirs = vec![log_dir(app)?];
    // Old recordings stay readable when recording is switched off.
    let mut settings = settings.get();
    settings.tlog_enabled = true;
    dirs.extend(gcs::tlog_dir(app, &settings).filter(|d| *d != dirs[0]));
    Ok(dirs)
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Io(e.to_string()))
}

/// Asks the vehicle for its logs.
#[tauri::command]
pub async fn vehicle_logs(gcs: State<'_, Gcs>, system_id: u8) -> Result<VehicleLogs, AppError> {
    Ok(match gcs.0.list_logs(system_id).await? {
        LogListResult::Done { logs } => VehicleLogs::Done {
            logs: logs
                .into_iter()
                .rev()
                .map(|log| ListedLog {
                    log,
                    file_name: download_name(system_id, log),
                })
                .collect(),
        },
        LogListResult::Failed { error } => VehicleLogs::Failed { error },
    })
}

/// Downloads one log into the log folder. Answers when it is complete.
#[tauri::command]
pub async fn vehicle_log_download(
    app: AppHandle,
    gcs: State<'_, Gcs>,
    system_id: u8,
    log: VehicleLog,
) -> Result<LogDownloadResult, AppError> {
    let dir = log_dir(&app)?;
    let path = dir.join(download_name(system_id, log));
    blocking(move || remove_leftovers(&dir)).await?;
    Ok(gcs.0.download_log(system_id, log, path).await?)
}

/// Stops listing or downloading logs of a vehicle.
#[tauri::command]
pub async fn vehicle_logs_cancel(gcs: State<'_, Gcs>, system_id: u8) -> Result<(), AppError> {
    Ok(gcs.0.cancel_logs(system_id)?)
}

/// The logs on this computer: downloaded ones and telemetry recordings.
#[tauri::command]
pub async fn saved_logs(
    app: AppHandle,
    settings: State<'_, SettingsStore>,
) -> Result<Vec<SavedLog>, AppError> {
    let dirs = dirs(&app, &settings)?;
    blocking(move || saved_in(&dirs).into_iter().map(|(_, log)| log).collect()).await
}

fn read_log(path: &Path) -> Result<Log, LogOpenError> {
    let unreadable = |e: std::io::Error| LogOpenError::Unreadable {
        message: e.to_string(),
    };
    if fs::metadata(path).map_err(unreadable)?.len() > MAX_FILE_BYTES {
        return Err(LogOpenError::TooLarge);
    }
    let data = fs::read(path).map_err(unreadable)?;
    Log::open(&file_name(path), data).map_err(|e| match e {
        OpenError::TooLarge => LogOpenError::TooLarge,
        OpenError::NotALog => LogOpenError::NotALog,
    })
}

async fn open(state: &OpenLog, path: PathBuf) -> Result<LogOpened, AppError> {
    let name = file_name(&path);
    // Two large logs need not be in memory at the same time.
    state.close();
    Ok(match blocking(move || read_log(&path)).await? {
        Ok(log) => {
            let summary = Box::new(log.summary().clone());
            tracing::info!(file = %name, size = summary.size_bytes, damaged = summary.damaged_bytes, "log opened");
            LogOpened::Opened {
                log_id: state.put(log),
                summary,
            }
        }
        Err(error) => {
            tracing::warn!(file = %name, ?error, "log not readable");
            LogOpened::Failed {
                file_name: name,
                error,
            }
        }
    })
}

/// Opens a log from [`saved_logs`].
#[tauri::command]
pub async fn log_open_saved(
    app: AppHandle,
    settings: State<'_, SettingsStore>,
    state: State<'_, OpenLog>,
    file_name: String,
    format: LogFormat,
) -> Result<LogOpened, AppError> {
    let dirs = dirs(&app, &settings)?;
    let wanted = file_name.clone();
    let found = blocking(move || {
        saved_in(&dirs)
            .into_iter()
            .find(|(_, log)| log.file_name == wanted && log.format == format)
    })
    .await?;
    match found {
        Some((path, _)) => open(&state, path).await,
        None => Ok(LogOpened::Failed {
            file_name,
            error: LogOpenError::Unreadable {
                message: std::io::Error::from(std::io::ErrorKind::NotFound).to_string(),
            },
        }),
    }
}

/// Shows an open dialog and opens the log the pilot picks.
#[tauri::command]
pub async fn log_open_file(
    app: AppHandle,
    state: State<'_, OpenLog>,
    title: String,
    filter_name: String,
) -> Result<LogOpened, AppError> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(filter_name, &["bin", "BIN", "tlog"]);
    match blocking(move || dialog.blocking_pick_file()).await? {
        Some(picked) => open(&state, into_path(picked)?).await,
        None => Ok(LogOpened::Cancelled),
    }
}

/// Lets go of the open log and its memory.
#[tauri::command]
pub async fn log_close(state: State<'_, OpenLog>) -> Result<(), AppError> {
    state.close();
    Ok(())
}

/// Samples of some fields for a plot. Fields the log does not have are left
/// out; `None` if the log was closed meanwhile.
#[tauri::command]
pub async fn log_series(
    state: State<'_, OpenLog>,
    log_id: u32,
    fields: Vec<LogFieldRef>,
    window: Option<LogSpan>,
    max_points: u32,
) -> Result<Option<Vec<LogSeries>>, AppError> {
    let Some(log) = state.get(log_id) else {
        return Ok(None);
    };
    let window = window.map(|w| (w.start_s, w.end_s));
    blocking(move || {
        let series = fields
            .iter()
            .filter_map(|f| log.series(f, window, max_points as usize));
        Some(series.collect())
    })
    .await
}

/// Writes a file beside `path` and gives it the name only when it is
/// complete, so an export that fails neither leaves half a file nor takes the
/// one that was there. A `.part` file already there may be the user's own.
fn write_whole(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> std::io::Result<Option<u64>>,
) -> std::io::Result<Option<u64>> {
    let mut part = path.as_os_str().to_owned();
    part.push(PART_SUFFIX);
    let part = free_name(Path::new(&part));
    let mut out = BufWriter::new(fs::File::create_new(&part)?);
    let result = write(&mut out)
        .and_then(|rows| out.flush().map(|()| rows))
        .and_then(|rows| match rows {
            Some(_) => fs::rename(&part, path).map(|()| rows),
            None => Ok(None),
        });
    if !matches!(result, Ok(Some(_)))
        && let Err(error) = fs::remove_file(&part)
    {
        tracing::warn!(%error, "cannot remove the unfinished export");
    }
    result
}

/// Removes what a download left when the app was closed in the middle of it.
/// Another window of the app may be downloading, so only old files go.
fn remove_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > LEFTOVER_AGE));
        let name = entry.file_name();
        if old
            && is_unfinished_download(&name.to_string_lossy())
            && let Err(error) = fs::remove_file(entry.path())
        {
            tracing::warn!(%error, "cannot remove an unfinished download");
        }
    }
}

/// Exactly a name of [`download_name`], with the ending of an unfinished file.
fn is_unfinished_download(name: &str) -> bool {
    let parts = name
        .strip_suffix(".bin.part")
        .and_then(|stem| stem.rsplit_once("-log"))
        .and_then(|(before, id)| Some((before.rsplit_once("sys")?, id)));
    let Some(((date, system_id), id)) = parts else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (date.is_empty() || is_file_stamp(date))
        && digits(system_id)
        && system_id.parse::<u8>().is_ok()
        && digits(id)
        && id.parse::<u16>().is_ok()
}

/// "2026-12-22_15-13-00-"
fn is_file_stamp(date: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00_00-00-00-";
    date.len() == SHAPE.len()
        && date.bytes().zip(SHAPE).all(|(b, &shape)| match shape {
            b'0' => b.is_ascii_digit(),
            other => b == other,
        })
}

/// Shows a save dialog and writes CSV at the full rate of the log.
#[tauri::command]
pub async fn log_export(
    app: AppHandle,
    state: State<'_, OpenLog>,
    request: LogExportRequest,
) -> Result<LogExport, AppError> {
    let Some(log) = state.get(request.log_id) else {
        return Ok(LogExport::Gone);
    };
    let dialog = app
        .dialog()
        .file()
        .set_title(request.title)
        .set_file_name(format!("{}.csv", request.file_stem))
        .add_filter("csv", &["csv"]);
    let Some(picked) = blocking(move || dialog.blocking_save_file()).await? else {
        return Ok(LogExport::Cancelled);
    };
    let path = into_path(picked)?;
    let name = file_name(&path);
    let window = request.window.map(|w| (w.start_s, w.end_s));
    let rows =
        blocking(move || write_whole(&path, |out| log.write_csv(&request.content, window, out))).await??;
    Ok(match rows {
        Some(rows) => {
            tracing::info!(file = %name, rows, "log exported");
            LogExport::Saved {
                file_name: name,
                rows: rows as f64,
            }
        }
        None => LogExport::Gone,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_a_download_by_its_date() {
        let log = |time_utc_s| VehicleLog {
            id: 5,
            time_utc_s,
            size_bytes: 1,
        };
        assert_eq!(
            download_name(1, log(Some(1_700_000_000))),
            "2023-11-14_22-13-20-sys1-log5.bin"
        );
        assert_eq!(download_name(2, log(None)), "sys2-log5.bin");
    }

    #[test]
    fn lists_logs_of_both_folders_only() {
        let root = tempfile::tempdir().unwrap();
        let (a, b) = (root.path().join("a"), root.path().join("b"));
        fs::create_dir_all(a.join("folder.bin")).unwrap();
        fs::create_dir_all(&b).unwrap();
        for file in [
            a.join("x.BIN"),
            a.join("x.bin.part"),
            a.join("notes.txt"),
            b.join("y.tlog"),
        ] {
            fs::write(file, b"abc").unwrap();
        }
        let mut names: Vec<_> = saved_in(&[a, b, root.path().join("missing")])
            .into_iter()
            .map(|(_, l)| (l.file_name, l.format, l.size_bytes))
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            names,
            [
                ("x.BIN".to_owned(), LogFormat::Dataflash, 3.0),
                ("y.tlog".to_owned(), LogFormat::Telemetry, 3.0)
            ]
        );
    }

    #[test]
    fn a_closed_or_replaced_log_is_gone() {
        let open = OpenLog::default();
        let data = include_bytes!("../../crates/gcs-log/tests/fixtures/copter-flight.bin");
        let first = open.put(Log::open("a", data.to_vec()).unwrap());
        assert!(open.get(first).is_some());
        let second = open.put(Log::open("b", data.to_vec()).unwrap());
        assert!(open.get(first).is_none());
        open.close();
        assert!(open.get(second).is_none());
    }

    #[test]
    fn a_failed_export_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.csv");
        fs::write(&path, b"old").unwrap();
        let failed = write_whole(&path, |out| {
            out.write_all(b"half")?;
            Err(std::io::Error::other("disk full"))
        });
        assert!(failed.is_err());
        assert_eq!(write_whole(&path, |_| Ok(None)).unwrap(), None);
        assert_eq!(fs::read(&path).unwrap(), b"old");
        let done = write_whole(&path, |out| out.write_all(b"new").map(|()| Some(1)));
        assert_eq!(done.unwrap(), Some(1));
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_export_leaves_another_part_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.csv");
        let mine = dir.path().join("a.csv.part");
        fs::write(&mine, b"mine").unwrap();
        assert_eq!(write_whole(&path, |_| Ok(None)).unwrap(), None);
        assert_eq!(fs::read(&mine).unwrap(), b"mine");
        let done = write_whole(&path, |out| out.write_all(b"new").map(|()| Some(1)));
        assert_eq!(done.unwrap(), Some(1));
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read(&mine).unwrap(), b"mine");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn knows_its_own_unfinished_downloads() {
        for time_utc_s in [None, Some(1_700_000_000)] {
            let log = VehicleLog {
                id: 5,
                time_utc_s,
                size_bytes: 1,
            };
            let name = format!("{}{PART_SUFFIX}", download_name(255, log));
            assert!(is_unfinished_download(&name), "{name}");
        }
        for name in [
            "notes-sys1-log5.bin.part",
            "2023-11-14-sys1-log5.bin.part",
            "sys1-extra-log5.bin.part",
            "sys256-log5.bin.part",
            "sys1-log+5.bin.part",
            "sys-log5.bin.part",
            "sys1-log5.bin",
        ] {
            assert!(!is_unfinished_download(name), "{name}");
        }
    }

    #[test]
    fn removes_only_old_unfinished_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let old = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for (name, modified) in [
            ("sys1-log5.bin.part", Some(old)),
            ("sys1-log6.bin.part", None),
            ("sys1-log7.bin", Some(old)),
            ("mine.bin.part", Some(old)),
        ] {
            let file = fs::File::create(dir.path().join(name)).unwrap();
            if let Some(time) = modified {
                file.set_modified(time).unwrap();
            }
        }
        remove_leftovers(dir.path());
        let mut left: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["mine.bin.part", "sys1-log6.bin.part", "sys1-log7.bin"]);
    }

    #[test]
    fn tells_why_a_file_does_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        assert!(matches!(read_log(&path), Err(LogOpenError::Unreadable { .. })));
        fs::write(&path, b"hello").unwrap();
        assert!(matches!(read_log(&path), Err(LogOpenError::NotALog)));
    }
}
