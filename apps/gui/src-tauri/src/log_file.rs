//! The log file, and how it stays small.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use odysync_core::files;

/// From this size on a new file is begun. The one before it is kept, so there
/// are never more than two.
const LIMIT: u64 = 1024 * 1024;

pub fn path() -> Option<PathBuf> {
    directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync")
        .map(|d| d.data_dir().join("logs").join("odysync.log"))
}

fn older(path: &Path) -> PathBuf {
    path.with_file_name("odysync.old.log")
}

pub struct LogFile {
    path: PathBuf,
    /// `None` when it could not be opened again.
    file: Option<File>,
    size: u64,
    limit: u64,
}

impl LogFile {
    pub fn open(path: PathBuf) -> odysync_core::Result<Self> {
        Self::open_with(path, LIMIT)
    }

    fn open_with(path: PathBuf, limit: u64) -> odysync_core::Result<Self> {
        let file = append_to(&path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            path,
            file: Some(file),
            size,
            limit,
        })
    }

    fn begin_new(&mut self) {
        // Closed first: an open file cannot be renamed everywhere.
        self.file = None;
        let older = older(&self.path);
        if files::rename(&self.path, &older, true).is_ok() && self.size > 2 * self.limit {
            // Written by a version that knew no limit.
            let _ = tail(&older, self.limit).and_then(|t| {
                files::replace(&older, t.as_bytes()).map_err(|e| io::Error::other(e.to_string()))
            });
        }
        self.file = append_to(&self.path).ok();
        // Also if it could not be renamed: the next try is after another
        // `limit`, not with every line.
        self.size = 0;
    }
}

impl Write for LogFile {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if self.size >= self.limit {
            self.begin_new();
        }
        let Some(file) = &mut self.file else {
            return Ok(line.len());
        };
        let written = file.write(line)?;
        self.size += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), File::flush)
    }
}

fn append_to(path: &Path) -> odysync_core::Result<File> {
    files::open(path, OpenOptions::new().append(true).create(true))
}

/// The last `lines` lines, oldest first.
pub fn last_lines(path: &Path, lines: usize) -> io::Result<Vec<String>> {
    let mut found = last_lines_of(path, lines)?;
    if found.len() < lines {
        let mut before = last_lines_of(&older(path), lines - found.len())?;
        before.append(&mut found);
        found = before;
    }
    Ok(found)
}

fn last_lines_of(path: &Path, lines: usize) -> io::Result<Vec<String>> {
    let text = match tail(path, LIMIT) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        text => text?,
    };
    let mut found: Vec<String> = text
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(lines)
        .map(str::to_string)
        .collect();
    found.reverse();
    Ok(found)
}

/// Whole lines from the end of a file, about `bytes` of them.
fn tail(path: &Path, bytes: u64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut read = Vec::new();
    file.take(2 * bytes).read_to_end(&mut read)?;
    let text = String::from_utf8_lossy(&read);
    Ok(match text.split_once('\n') {
        Some((_, rest)) if start > 0 => rest.to_string(),
        _ => text.into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(log: &mut LogFile, from: usize, to: usize) {
        for i in from..to {
            writeln!(log, "line {i:04}").unwrap();
        }
    }

    #[test]
    fn the_log_does_not_grow_without_end_and_loses_no_recent_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("odysync.log");
        let mut log = LogFile::open_with(path.clone(), 200).unwrap();
        write(&mut log, 0, 500);
        let names = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(names, 2);
        for file in [path.clone(), older(&path)] {
            assert!(std::fs::metadata(file).unwrap().len() <= 210);
        }
        // More than the newer file holds, so both are read.
        let expected: Vec<String> = (475..500).map(|i| format!("line {i:04}")).collect();
        assert_eq!(last_lines(&path, 25).unwrap(), expected);
        assert_eq!(last_lines(&path, 1).unwrap(), ["line 0499"]);
    }

    #[test]
    fn a_log_from_before_there_was_a_limit_is_cut_to_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odysync.log");
        let old: String = (0..1000).map(|i| format!("old {i:04}\n")).collect();
        std::fs::write(&path, old).unwrap();
        let mut log = LogFile::open_with(path.clone(), 200).unwrap();
        write(&mut log, 0, 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "line 0000\n");
        let kept = std::fs::read_to_string(older(&path)).unwrap();
        assert!(kept.len() <= 200 && kept.starts_with("old ") && kept.ends_with("old 0999\n"));
    }

    #[test]
    fn without_a_log_there_are_no_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odysync.log");
        assert!(last_lines(&path, 10).unwrap().is_empty());
    }
}
