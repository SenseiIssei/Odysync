//! Finding files with the same content.
//!
//! Most files are told apart by their size alone, most of the rest by their
//! beginning and end. Only what is still alike then is read as a whole, one
//! file after the other and through one buffer.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{
    BUFFER, Found, Group, HAS_TRASH, Hash, Hold, Identity, Listed, Until, hash,
    is_only_in_the_cloud, is_program_file, is_program_folder, open,
};

/// Below this, a duplicate is not worth anybody's time.
pub const fn smallest_duplicate() -> u64 {
    1024 * 1024
}

/// Read from the beginning and from the end before a whole file is.
const SAMPLE: usize = 64 * 1024;

/// Files kept in mind at once, which bounds the memory of a search.
const MAX_SEEN: usize = 200_000;

/// More than this nobody goes through.
const MAX_GROUPS: usize = 500;
const MAX_COPIES: usize = 100;

const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateFile {
    /// What to pick it by.
    pub id: u32,
    pub path: PathBuf,
    pub modified: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateGroup {
    /// The size of each copy.
    pub bytes: u64,
    /// Oldest first.
    pub files: Vec<DuplicateFile>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DuplicateReport {
    /// What would free most first.
    pub groups: Vec<DuplicateGroup>,
    /// Freed when one copy of each stays.
    pub spare_bytes: u64,
    /// Files that were large enough to look at.
    pub scanned: u64,
    /// It ended early or found more than it lists.
    pub truncated: bool,
    pub can_trash: bool,
}

/// A file of the first pass. The folder is kept once for all files in it.
struct Seen {
    bytes: u64,
    folder: u32,
    name: OsString,
}

#[derive(Default)]
struct Walked {
    folders: Vec<PathBuf>,
    files: Vec<Seen>,
    truncated: bool,
}

impl Walked {
    fn path(&self, file: &Seen) -> PathBuf {
        self.folders[file.folder as usize].join(&file.name)
    }
}

fn walk(root: &Path, min_bytes: u64, until: Until<'_>) -> Walked {
    let mut walked = Walked::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(folder) = stack.pop() {
        if until.is_over() || walked.files.len() >= MAX_SEEN {
            walked.truncated = true;
            break;
        }
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let (files, folders) = (walked.files.len(), stack.len());
        let index = walked.folders.len() as u32;
        for entry in entries.flatten() {
            let name = entry.file_name();
            // A project under version control needs every file it has. The
            // starting folder is looked through all the same.
            if name == ".git" && folder != root {
                walked.files.truncate(files);
                stack.truncate(folders);
                break;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_symlink() || is_only_in_the_cloud(&meta) {
                continue;
            }
            let shown = name.to_string_lossy();
            if meta.is_dir() {
                if !is_program_folder(&shown) {
                    stack.push(entry.path());
                }
            } else if meta.is_file() && meta.len() >= min_bytes && !is_program_file(&shown, &meta) {
                drop(shown);
                walked.files.push(Seen {
                    bytes: meta.len(),
                    folder: index,
                    name,
                });
            }
        }
        if walked.files.len() > files {
            walked.folders.push(folder);
        }
    }
    walked
}

/// Hash the beginning and the end.
fn sample(file: &mut File, bytes: u64, buffer: &mut [u8]) -> io::Result<Hash> {
    let mut hasher = Sha256::new();
    let part = SAMPLE as u64;
    for start in [0, bytes.saturating_sub(part)] {
        file.seek(SeekFrom::Start(start))?;
        let mut left = &mut *file;
        let mut part = Read::take(&mut left, part);
        loop {
            match part.read(buffer)? {
                0 => break,
                n => hasher.update(&buffer[..n]),
            }
        }
    }
    Ok(hasher.finalize().into())
}

/// One that may have a twin.
struct Candidate {
    path: PathBuf,
    was: Identity,
    alike: Hash,
}

/// Leave only those that are alike, next to each other.
fn split(mut candidates: Vec<Candidate>, mut take: impl FnMut(Vec<Candidate>)) {
    candidates.sort_by_key(|c| c.alike);
    while let Some(last) = candidates.last() {
        let start = candidates.partition_point(|c| c.alike < last.alike);
        let alike = candidates.split_off(start);
        if alike.len() > 1 {
            take(alike);
        }
    }
}

/// Files under `root` of at least `min_bytes` that have the same content, and
/// the numbers to pick them by. `progress` is told how many bytes were read,
/// and of how many.
///
/// Left out are programs and their data, projects under version control, files
/// that are only in the cloud (reading would fetch them) and files with more
/// than one name (taking one away frees nothing). Links are not followed.
pub fn find_duplicates(
    root: &Path,
    min_bytes: u64,
    until: Until<'_>,
    progress: &mut dyn FnMut(u64, u64),
) -> (DuplicateReport, Found) {
    let mut walked = walk(root, min_bytes.max(1), until);
    let mut report = DuplicateReport {
        scanned: walked.files.len() as u64,
        truncated: walked.truncated,
        can_trash: HAS_TRASH,
        ..DuplicateReport::default()
    };
    // The largest first: if the time runs out, it was spent on what counts.
    walked
        .files
        .sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then(a.folder.cmp(&b.folder)));

    let mut buffer = vec![0u8; BUFFER];
    let mut alike = Vec::new();
    let mut total = 0;
    'sizes: for same_size in walked.files.chunk_by(|a, b| a.bytes == b.bytes) {
        if same_size.len() < 2 {
            continue;
        }
        let mut candidates = Vec::with_capacity(same_size.len());
        for seen in same_size {
            if until.is_over() {
                report.truncated = true;
                break 'sizes;
            }
            let path = walked.path(seen);
            let read = open(&path, Hold::Loosely).and_then(|mut file| {
                let was = Identity::of(&file)?;
                Ok((sample(&mut file, was.bytes, &mut buffer)?, was))
            });
            // One that cannot be read is not known to be a duplicate.
            if let Ok((alike, was)) = read
                && was.links == 1
                && was.bytes == seen.bytes
            {
                candidates.push(Candidate { path, was, alike });
            }
        }
        split(candidates, |group| {
            total += group.iter().map(|c| c.was.bytes).sum::<u64>();
            alike.push(group);
        });
    }
    drop(walked);

    let mut done = 0;
    let mut told = Instant::now();
    progress(0, total);
    let mut found = Vec::new();
    'groups: for group in alike {
        let mut same = Vec::with_capacity(group.len());
        for mut candidate in group {
            let before = done;
            let read = open(&candidate.path, Hold::Loosely).and_then(|mut file| {
                hash(&mut file, &mut buffer, until, |n| {
                    done += n;
                    if told.elapsed() >= PROGRESS_EVERY {
                        told = Instant::now();
                        progress(done.min(total), total);
                    }
                })
            });
            match read {
                Ok(Some(content)) => {
                    candidate.alike = content;
                    same.push(candidate);
                }
                Ok(None) => {
                    report.truncated = true;
                    break 'groups;
                }
                Err(_) => done = before + candidate.was.bytes,
            }
        }
        split(same, |group| found.push(group));
    }
    progress(total, total);

    let spare = |group: &Vec<Candidate>| group[0].was.bytes * (group.len() as u64 - 1);
    found.sort_by_key(|group| std::cmp::Reverse(spare(group)));
    report.spare_bytes = found.iter().map(spare).sum();
    report.truncated |= found.len() > MAX_GROUPS || found.iter().any(|g| g.len() > MAX_COPIES);
    found.truncate(MAX_GROUPS);

    let mut groups = Vec::with_capacity(found.len());
    for mut group in found {
        group.sort_by(|a, b| (a.was.modified, &a.path).cmp(&(b.was.modified, &b.path)));
        group.truncate(MAX_COPIES);
        let content = Some(group[0].alike);
        let files: Vec<Listed> = group
            .into_iter()
            .map(|c| Listed::new(c.path, c.was))
            .collect();
        report.groups.push(DuplicateGroup {
            bytes: files[0].was.bytes,
            files: files
                .iter()
                .map(|f| DuplicateFile {
                    id: f.id,
                    path: f.path.clone(),
                    modified: f.modified(),
                })
                .collect(),
        });
        groups.push(Group { content, files });
    }
    (report, Found(groups))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    fn search(root: &Path) -> DuplicateReport {
        find_duplicates(root, 1000, Until::stopped(&GO), &mut |_, _| {}).0
    }

    fn names(report: &DuplicateReport) -> Vec<Vec<String>> {
        report
            .groups
            .iter()
            .map(|g| {
                let name =
                    |f: &DuplicateFile| f.path.file_name().unwrap().to_string_lossy().into_owned();
                let mut names: Vec<_> = g.files.iter().map(name).collect();
                names.sort();
                names
            })
            .collect()
    }

    fn write(path: impl AsRef<Path>, content: &[u8]) {
        std::fs::create_dir_all(path.as_ref().parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn only_the_same_content_is_a_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let large = vec![1u8; 400_000];
        write(d.join("a"), &large);
        write(d.join("deep/er/b"), &large);
        write(d.join("c"), &large);
        // The same size, beginning and end, but not the same middle.
        let mut other = large.clone();
        other[200_000] = 2;
        write(d.join("other"), &other);
        // Another end.
        other = large.clone();
        *other.last_mut().unwrap() = 2;
        write(d.join("end"), &other);
        write(d.join("small1"), &[3; 2000]);
        write(d.join("small2"), &[3; 2000]);
        // Too small to be looked at.
        write(d.join("tiny1"), &[4; 999]);
        write(d.join("tiny2"), &[4; 999]);

        let mut steps = Vec::new();
        let (report, _) = find_duplicates(d, 1000, Until::stopped(&GO), &mut |done, total| {
            steps.push((done, total));
        });
        assert_eq!(
            names(&report),
            [vec!["a", "b", "c"], vec!["small1", "small2"]]
        );
        assert_eq!(report.spare_bytes, 2 * 400_000 + 2000);
        assert_eq!(report.scanned, 7);
        assert!(!report.truncated);
        // The one with another end was told apart without reading it whole.
        let total = 4 * 400_000 + 2 * 2000;
        assert_eq!(steps.first(), Some(&(0, total)));
        assert_eq!(steps.last(), Some(&(total, total)));
    }

    #[test]
    fn a_second_name_of_the_same_file_is_no_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path().join("a"), &[1; 5000]);
        std::fs::hard_link(dir.path().join("a"), dir.path().join("b")).unwrap();
        assert!(search(dir.path()).groups.is_empty());
        // Nor is it together with a real copy.
        write(dir.path().join("c"), &[1; 5000]);
        assert!(search(dir.path()).groups.is_empty());
    }

    #[test]
    fn programs_and_projects_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d.join("a"), &[1; 5000]);
        for inside in [
            "AppData/Local/x",
            ".cargo/x",
            "web/node_modules/x",
            "project/.git/config",
            "project/x",
            "project/sub/x",
            "library.dll",
        ] {
            write(d.join(inside), &[1; 5000]);
        }
        assert!(search(d).groups.is_empty());
        // A repository at the very top does not hide everything.
        write(d.join(".git/x"), &[1; 5000]);
        write(d.join("Pictures/b"), &[1; 5000]);
        assert_eq!(names(&search(d)), [["a", "b"]]);
    }

    #[test]
    fn a_stopped_search_says_so() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path().join("a"), &[1; 5000]);
        write(dir.path().join("b"), &[1; 5000]);
        let stop = AtomicBool::new(true);
        let stopped = Until::stopped(&stop);
        let late = Until::stopped(&GO).or_after(Duration::ZERO);
        for until in [stopped, late] {
            let (report, _) = find_duplicates(dir.path(), 1000, until, &mut |_, _| {});
            assert!(report.truncated);
            assert!(report.groups.is_empty());
        }
    }
}
