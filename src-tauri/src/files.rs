//! Commands for the files on a vehicle (ADR 0016).
//!
//! As with mission files and logs, the web view never names a path on this
//! computer. It asks for a dialog and gets a number for what the pilot
//! picked. Names from the vehicle are made safe before they become names here.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use gcs_core::file_sink::free_name;
use gcs_core::file_transfer::MAX_UPLOAD;
use gcs_types::{FileChange, FileChangeResult, FileDownloadResult, FileError, FileListResult};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::AppError;
use crate::gcs::Gcs;
use crate::logs::blocking;
use crate::plan_io::{file_name, into_path};

/// A folder or file picked on this computer.
#[derive(Debug, Clone, Serialize, Type)]
pub struct LocalPick {
    /// Names it in later requests.
    pub id: u32,
    pub name: String,
}

/// What was picked since the UI was loaded.
#[derive(Debug, Default)]
pub struct LocalPicks(Mutex<Picks>);

#[derive(Debug, Default)]
struct Picks {
    last_id: u32,
    paths: BTreeMap<u32, PathBuf>,
}

impl LocalPicks {
    fn put(&self, path: PathBuf) -> LocalPick {
        let mut picks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        picks.last_id = picks.last_id.wrapping_add(1);
        let (id, name) = (picks.last_id, file_name(&path));
        picks.paths.insert(id, path);
        LocalPick { id, name }
    }

    fn get(&self, id: u32) -> Result<PathBuf, FileError> {
        let picks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        picks
            .paths
            .get(&id)
            .cloned()
            .ok_or_else(|| disk(&io::ErrorKind::NotFound.into()))
    }

    /// The UI was (re)loaded: nobody knows the numbers any more.
    pub fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .paths
            .clear();
    }
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LocalFolder {
    /// The name it got: with a counter if there was one already.
    Made {
        name: String,
    },
    Failed {
        error: FileError,
    },
}

fn disk(error: &io::Error) -> FileError {
    FileError::Disk {
        message: error.to_string(),
    }
}

/// Names Windows keeps for devices, with any ending.
const DEVICE_NAMES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

/// One name from the vehicle as a name on this computer: never a path, never
/// "..", and usable on every system.
fn safe_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let port = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| c.is_ascii_digit());
    if clean.is_empty() || port || DEVICE_NAMES.contains(&stem.as_str()) {
        format!("_{clean}")
    } else {
        clean.to_owned()
    }
}

/// Where a file goes below the picked folder.
fn local_path(root: &Path, names: &[String]) -> PathBuf {
    names
        .iter()
        .fold(root.to_owned(), |path, n| path.join(safe_name(n)))
}

/// Makes a new folder with the folders inside it.
fn make_folder(root: &Path, name: &str, inside: &[Vec<String>]) -> io::Result<String> {
    let folder = free_name(&root.join(safe_name(name)));
    fs::create_dir(&folder)?;
    for names in inside {
        fs::create_dir_all(local_path(&folder, names))?;
    }
    Ok(file_name(&folder))
}

fn read_upload(path: &Path) -> Result<Vec<u8>, FileError> {
    let size = fs::metadata(path).map_err(|e| disk(&e))?.len();
    if size > MAX_UPLOAD as u64 {
        return Err(FileError::TooLarge);
    }
    fs::read(path).map_err(|e| disk(&e))
}

/// Reads one folder of a vehicle.
#[tauri::command]
pub async fn vehicle_files(
    gcs: State<'_, Gcs>,
    system_id: u8,
    path: String,
) -> Result<FileListResult, AppError> {
    Ok(gcs.0.list_files(system_id, path).await?)
}

/// Reads everything inside some folders of a vehicle.
#[tauri::command]
pub async fn vehicle_files_search(
    gcs: State<'_, Gcs>,
    system_id: u8,
    folders: Vec<String>,
) -> Result<FileListResult, AppError> {
    Ok(gcs.0.search_files(system_id, folders).await?)
}

/// Deletes, renames or makes folders on a vehicle.
#[tauri::command]
pub async fn vehicle_files_change(
    gcs: State<'_, Gcs>,
    system_id: u8,
    change: FileChange,
) -> Result<FileChangeResult, AppError> {
    Ok(gcs.0.change_files(system_id, change).await?)
}

/// Stops the file request running with a vehicle.
#[tauri::command]
pub async fn vehicle_files_cancel(gcs: State<'_, Gcs>, system_id: u8) -> Result<(), AppError> {
    Ok(gcs.0.cancel_files(system_id)?)
}

/// Asks for the folder a download goes to; `None` if the pilot cancels.
#[tauri::command]
pub async fn local_folder_pick(
    app: AppHandle,
    picks: State<'_, LocalPicks>,
    title: String,
) -> Result<Option<LocalPick>, AppError> {
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .set_can_create_directories(true);
    let Some(picked) = blocking(move || dialog.blocking_pick_folder()).await? else {
        return Ok(None);
    };
    Ok(Some(picks.put(into_path(picked)?)))
}

/// Makes a folder for a downloaded one, with the folders inside it. An
/// existing folder is left alone: the new one gets a counter.
#[tauri::command]
pub async fn local_folder_make(
    picks: State<'_, LocalPicks>,
    folder_id: u32,
    name: String,
    inside: Vec<Vec<String>>,
) -> Result<LocalFolder, AppError> {
    let root = match picks.get(folder_id) {
        Ok(root) => root,
        Err(error) => return Ok(LocalFolder::Failed { error }),
    };
    Ok(
        match blocking(move || make_folder(&root, &name, &inside)).await? {
            Ok(name) => LocalFolder::Made { name },
            Err(error) => LocalFolder::Failed { error: disk(&error) },
        },
    )
}

/// Downloads one file into the picked folder, or a folder below it. Answers
/// when it is complete; an existing file is left alone.
#[tauri::command]
pub async fn vehicle_file_download(
    gcs: State<'_, Gcs>,
    picks: State<'_, LocalPicks>,
    system_id: u8,
    path: String,
    folder_id: u32,
    names: Vec<String>,
) -> Result<FileDownloadResult, AppError> {
    let root = match picks.get(folder_id) {
        Ok(root) if !names.is_empty() => root,
        Ok(_) => {
            return Ok(FileDownloadResult::Failed {
                error: FileError::BadName,
            });
        }
        Err(error) => return Ok(FileDownloadResult::Failed { error }),
    };
    Ok(gcs
        .0
        .download_file(system_id, path, local_path(&root, &names))
        .await?)
}

/// Asks for the files to upload; none if the pilot cancels.
#[tauri::command]
pub async fn local_files_pick(
    app: AppHandle,
    picks: State<'_, LocalPicks>,
    title: String,
) -> Result<Vec<LocalPick>, AppError> {
    let dialog = app.dialog().file().set_title(title);
    let picked = blocking(move || dialog.blocking_pick_files()).await?;
    picked
        .unwrap_or_default()
        .into_iter()
        .map(|file| Ok(picks.put(into_path(file)?)))
        .collect()
}

/// Stores a picked file on a vehicle and checks it there.
#[tauri::command]
pub async fn vehicle_file_upload(
    gcs: State<'_, Gcs>,
    picks: State<'_, LocalPicks>,
    system_id: u8,
    file_id: u32,
    path: String,
    replace: bool,
) -> Result<FileChangeResult, AppError> {
    let failed = |error| FileChangeResult::Failed { error, done: 0 };
    let source = match picks.get(file_id) {
        Ok(source) => source,
        Err(error) => return Ok(failed(error)),
    };
    let data = match blocking(move || read_upload(&source)).await? {
        Ok(data) => data,
        Err(error) => return Ok(failed(error)),
    };
    Ok(gcs.0.upload_file(system_id, path, data, replace).await?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn a_name_from_the_vehicle_stays_in_the_picked_folder() {
        let root = Path::new("root");
        for (name, safe) in [
            ("00000005.BIN", "00000005.BIN"),
            ("My script (2).lua", "My script (2).lua"),
            (".hidden", ".hidden"),
            ("..", "_"),
            (".", "_"),
            ("", "_"),
            ("/etc/passwd", "_etc_passwd"),
            ("..\\..\\x", ".._.._x"),
            ("C:x", "C_x"),
            ("a\nb", "a_b"),
            ("a. ", "a"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("COMB", "COMB"),
        ] {
            assert_eq!(safe_name(name), safe, "{name:?}");
            // The name a folder got is used again for the files inside it.
            assert_eq!(safe_name(safe), safe);
            assert_eq!(local_path(root, &names(&[name])), root.join(safe));
        }
    }

    #[test]
    fn a_folder_never_mixes_with_one_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let inside = [names(&["b"]), names(&["b", ".."]), names(&["c", "d"])];
        assert_eq!(make_folder(dir.path(), "a", &inside).unwrap(), "a");
        assert_eq!(make_folder(dir.path(), "a", &[]).unwrap(), "a (2)");
        for made in ["a/b/_", "a/c/d", "a (2)"] {
            assert!(dir.path().join(made).is_dir(), "{made}");
        }
    }

    #[test]
    fn reads_only_what_may_be_uploaded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.lua");
        assert!(matches!(read_upload(&path), Err(FileError::Disk { .. })));
        fs::write(&path, b"abc").unwrap();
        assert_eq!(read_upload(&path).unwrap(), b"abc");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_UPLOAD as u64 + 1).unwrap();
        assert_eq!(read_upload(&path), Err(FileError::TooLarge));
    }

    #[test]
    fn numbers_are_worth_nothing_after_a_reload() {
        let picks = LocalPicks::default();
        let first = picks.put("/x/a.lua".into());
        assert_eq!(first.name, "a.lua");
        assert_eq!(picks.get(first.id).unwrap(), Path::new("/x/a.lua"));
        picks.clear();
        assert!(picks.get(first.id).is_err());
        assert_ne!(picks.put("/x/b.lua".into()).id, first.id);
    }
}
