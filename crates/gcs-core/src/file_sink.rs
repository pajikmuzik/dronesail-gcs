//! The file a log or another file of the vehicle is downloaded to. Bytes go to
//! `<name>.part`; the real name appears only when the download is complete,
//! so a file with its real name is always whole.

use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct FileSink {
    path: PathBuf,
    /// Chosen when it is opened: a file of that name may be the user's own.
    part: PathBuf,
    /// Opened with the first bytes, so a refused request leaves no file.
    file: Option<BufWriter<File>>,
    position: u64,
    /// The first failed write. Bytes are missing, so the file never gets its name.
    failed: Option<String>,
}

impl FileSink {
    pub fn new(path: PathBuf) -> Self {
        let mut part = path.clone().into_os_string();
        part.push(".part");
        Self {
            path,
            part: part.into(),
            file: None,
            position: 0,
            failed: None,
        }
    }

    pub fn write(&mut self, offset: u32, bytes: &[u8]) -> io::Result<()> {
        let result = self.try_write(offset, bytes);
        if let Err(error) = &result {
            self.failed.get_or_insert_with(|| error.to_string());
        }
        result
    }

    fn try_write(&mut self, offset: u32, bytes: &[u8]) -> io::Result<()> {
        let position = self.position;
        let file = self.open()?;
        let offset = u64::from(offset);
        if offset != position {
            file.seek(SeekFrom::Start(offset))?;
        }
        file.write_all(bytes)?;
        self.position = offset + bytes.len() as u64;
        Ok(())
    }

    fn open(&mut self) -> io::Result<&mut BufWriter<File>> {
        if self.file.is_none() {
            if let Some(dir) = self.path.parent() {
                fs::create_dir_all(dir)?;
            }
            self.part = free_name(&self.part);
            self.file = Some(BufWriter::new(File::create_new(&self.part)?));
        }
        self.file.as_mut().ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    /// Gives the file its name and returns it. A file without a byte is
    /// made here. A name taken meanwhile is not
    /// overwritten: the download gets a counter. Waits for the disk.
    pub fn finish(mut self) -> io::Result<String> {
        if let Some(message) = self.failed.take() {
            return Err(io::Error::other(message));
        }
        let file = self.open()?;
        file.flush()?;
        file.get_ref().sync_all()?;
        let target = free_name(&self.path);
        fs::rename(&self.part, &target)?;
        // Now it is the user's file, not something `drop` cleans up.
        self.file = None;
        Ok(target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default())
    }
}

impl Drop for FileSink {
    /// A download that did not finish leaves nothing behind.
    fn drop(&mut self) {
        if self.file.take().is_some()
            && let Err(error) = fs::remove_file(&self.part)
        {
            tracing::warn!(file = %self.part.display(), %error, "cannot remove the unfinished download");
        }
    }
}

/// `path`, or `path` with ` (2)`, ` (3)`, … before the extension.
pub fn free_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut candidate = path.to_path_buf();
    let mut n = 1;
    while candidate.exists() {
        n += 1;
        candidate = path.with_file_name(format!("{stem} ({n}){extension}"));
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_bytes_out_of_order_and_names_the_file_at_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("a.bin");
        for expected in ["a.bin", "a (2).bin"] {
            let mut sink = FileSink::new(path.clone());
            sink.write(0, b"ab").unwrap();
            sink.write(4, b"ef").unwrap();
            sink.write(2, b"cd").unwrap();
            assert!(!dir.path().join("logs").join(expected).exists());
            assert_eq!(sink.finish().unwrap(), expected);
            assert_eq!(
                fs::read(dir.path().join("logs").join(expected)).unwrap(),
                b"abcdef"
            );
        }
        assert_eq!(fs::read_dir(dir.path().join("logs")).unwrap().count(), 2);
    }

    #[test]
    fn a_name_without_an_ending_gets_a_counter_too() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("LASTLOG"), b"1").unwrap();
        assert_eq!(
            free_name(&dir.path().join("LASTLOG")),
            dir.path().join("LASTLOG (2)")
        );
    }

    #[test]
    fn an_empty_file_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let sink = FileSink::new(dir.path().join("new").join("a.txt"));
        assert_eq!(sink.finish().unwrap(), "a.txt");
        assert_eq!(fs::read(dir.path().join("new/a.txt")).unwrap(), b"");
    }

    #[test]
    fn someone_elses_part_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.lua.part"), b"mine").unwrap();
        for finish in [false, true] {
            let mut sink = FileSink::new(dir.path().join("a.lua"));
            sink.write(0, b"ab").unwrap();
            if finish {
                assert_eq!(sink.finish().unwrap(), "a.lua");
            }
        }
        assert_eq!(fs::read(dir.path().join("a.lua.part")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn an_unfinished_download_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        let mut sink = FileSink::new(path.clone());
        sink.write(0, b"ab").unwrap();
        drop(sink);
        drop(FileSink::new(path.clone()));
        // Neither does one that can't be finished.
        let mut sink = FileSink::new(path);
        sink.write(0, b"ab").unwrap();
        sink.failed = Some("disk full".into());
        assert_eq!(sink.finish().unwrap_err().to_string(), "disk full");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
