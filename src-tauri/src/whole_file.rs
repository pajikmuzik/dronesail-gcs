//! Cache files that are always whole.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes beside `path`, then renames, so there is never half a file. The new
/// one is on the disk before it takes the place of the old one, so a power
/// loss leaves one of the two whole.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = temporary(path);
    let result = write_through(&part, bytes).and_then(|()| std::fs::rename(&part, path));
    if result.is_err()
        && let Err(error) = std::fs::remove_file(&part)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "cannot remove an unfinished cache file");
    }
    result
}

fn write_through(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A name of its own for each write: two may save the same file at once, also
/// from two running copies of the app.
fn temporary(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("{}-{n}.part", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_names_differ_between_writes_and_app_instances() {
        let path = Path::new("/cache/list.json");
        let (a, b) = (temporary(path), temporary(path));
        assert_ne!(a, b);
        assert_eq!(a.parent(), path.parent());
        let name = a.file_name().unwrap().to_str().unwrap();
        let own = format!("list.{}-", std::process::id());
        assert!(name.starts_with(&own) && name.ends_with(".part"), "{name}");
    }
}
