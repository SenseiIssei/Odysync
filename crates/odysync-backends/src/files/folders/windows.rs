use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FileIdBothDirectoryInfo, GetDiskFreeSpaceExW,
    GetDriveTypeW, GetFileInformationByHandleEx, GetLogicalDrives, GetVolumeInformationByHandleW,
};
use windows::core::HSTRING;

use super::Entry;

const DRIVE_FIXED: u32 = 3;

/// All of a drive, and what is free on it.
pub(super) fn space(root: &Path) -> Option<(u64, u64)> {
    let (mut total, mut free) = (0, 0);
    // SAFETY: a terminated string and two numbers of ours.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(root),
            None,
            Some(&mut total),
            Some(&mut free),
        )
    }
    .ok()?;
    Some((total, free))
}

/// The drives that are built in.
pub(super) fn drives() -> Vec<PathBuf> {
    // SAFETY: takes nothing and returns a number.
    let there = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|letter| there & (1 << (letter - b'A')) != 0)
        .map(|letter| PathBuf::from(format!(r"{}:\", char::from(letter))))
        .filter(|root| is_local(root))
        .collect()
}

/// On a drive that is built in, and not on another computer.
pub(super) fn is_local(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    let root = HSTRING::from(format!(r"{}:\", char::from(letter)));
    // SAFETY: a terminated string.
    unsafe { GetDriveTypeW(&root) == DRIVE_FIXED }
}

/// Open a folder to list it, and never what a link leads to.
fn open(folder: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(folder)
}

/// The drive the root is on. Others are only reached through links.
pub(super) struct Volume {
    /// Only NTFS numbers its files so that they can be told apart in little
    /// memory. Elsewhere, a file with several names counts for each.
    seen: Option<Seen>,
}

impl Volume {
    pub(super) fn of(root: &Path) -> Option<Self> {
        let folder = open(root).ok()?;
        let mut name = [0u16; 16];
        // SAFETY: the handle is open and the buffer is ours.
        let known = unsafe {
            GetVolumeInformationByHandleW(
                HANDLE(folder.as_raw_handle()),
                None,
                None,
                None,
                None,
                Some(&mut name),
            )
        };
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        let is_ntfs = known.is_ok() && String::from_utf16_lossy(&name[..end]) == "NTFS";
        Some(Self {
            seen: is_ntfs.then(Seen::new),
        })
    }
}

/// The files that were counted, one bit for each.
///
/// NTFS numbers files by their place in one table without large gaps, so that
/// a million of them take 128 KB. Asking each file how many names it has would
/// mean to open it.
struct Seen(Box<[OnceLock<Box<[AtomicU64]>>]>);

const BITS_IN_PART: u64 = 1 << 20;
const PARTS: u64 = 1 << 12;

impl Seen {
    fn new() -> Self {
        Self((0..PARTS).map(|_| OnceLock::new()).collect())
    }

    /// Whether this is the first time.
    fn add(&self, id: u64) -> bool {
        // The rest says how often the place was used before.
        let place = id & 0xffff_ffff_ffff;
        let Some(part) = self.0.get((place / BITS_IN_PART) as usize) else {
            return true;
        };
        let part = part.get_or_init(|| (0..BITS_IN_PART / 64).map(|_| AtomicU64::new(0)).collect());
        let bit = place % BITS_IN_PART;
        let mask = 1 << (bit % 64);
        part[(bit / 64) as usize].fetch_or(mask, Ordering::Relaxed) & mask == 0
    }
}

/// Reads folders the way that needs no look at the single file.
pub(super) struct Reader {
    /// Numbers of eight bytes, because Windows wants it aligned like that.
    buffer: Box<[u64]>,
}

const BUFFER: usize = 64 * 1024;

impl Reader {
    pub(super) fn new() -> Self {
        Self {
            buffer: vec![0; BUFFER / 8].into(),
        }
    }

    pub(super) fn each(
        &mut self,
        folder: &Path,
        volume: &Volume,
        mut found: impl FnMut(&OsStr, Entry),
    ) -> std::io::Result<()> {
        let folder = open(folder)?;
        loop {
            // SAFETY: the handle is open, and the buffer has the given size.
            let read = unsafe {
                GetFileInformationByHandleEx(
                    HANDLE(folder.as_raw_handle()),
                    FileIdBothDirectoryInfo,
                    self.buffer.as_mut_ptr().cast(),
                    BUFFER as u32,
                )
            };
            if let Err(e) = read {
                let at_the_end = [ERROR_NO_MORE_FILES, ERROR_FILE_NOT_FOUND]
                    .iter()
                    .any(|end| e.code() == end.to_hresult());
                return if at_the_end { Ok(()) } else { Err(e.into()) };
            }
            let mut at = 0usize;
            loop {
                // SAFETY: Windows has filled the buffer with entries, each
                // aligned and followed by its name. The next one is as far
                // away as the entry says.
                let (info, name) = unsafe {
                    let info = self
                        .buffer
                        .as_ptr()
                        .cast::<u8>()
                        .add(at)
                        .cast::<FILE_ID_BOTH_DIR_INFO>();
                    let name = (&raw const (*info).FileName).cast::<u16>();
                    let length = (*info).FileNameLength as usize / 2;
                    (&*info, std::slice::from_raw_parts(name, length))
                };
                if let Some(entry) = look(info, name, volume) {
                    found(&OsString::from_wide(name), entry);
                }
                if info.NextEntryOffset == 0 {
                    break;
                }
                at += info.NextEntryOffset as usize;
            }
        }
    }
}

/// What an entry counts as, `None` when it does not.
fn look(info: &FILE_ID_BOTH_DIR_INFO, name: &[u16], volume: &Volume) -> Option<Entry> {
    const DOT: u16 = b'.' as u16;
    /// Set in the tag of everything that stands for something elsewhere.
    const LEADS_ELSEWHERE: u32 = 0x2000_0000;

    let is = |flag: u32| info.FileAttributes & flag != 0;
    // The field for extended attributes holds the tag instead.
    if name == [DOT]
        || name == [DOT, DOT]
        || (is(FILE_ATTRIBUTE_REPARSE_POINT.0) && info.EaSize & LEADS_ELSEWHERE != 0)
    {
        return None;
    }
    if is(FILE_ATTRIBUTE_DIRECTORY.0) {
        // Looking into it would fetch it from the cloud.
        let fetched = FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;
        return (!is(fetched)).then_some(Entry::Folder);
    }
    let first = volume
        .seen
        .as_ref()
        .is_none_or(|seen| seen.add(info.FileId as u64));
    first.then(|| Entry::File(u64::try_from(info.AllocationSize).unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_new_once() {
        let seen = Seen::new();
        // The second one differs only in how often its place was used.
        for id in [0, 63, 64, BITS_IN_PART - 1, BITS_IN_PART, 5 << 20] {
            assert!(seen.add(id), "{id}");
            assert!(!seen.add(id), "{id}");
            assert!(!seen.add(id | 7 << 48), "{id}");
        }
        // Beyond what any table reaches it counts every time.
        assert!(seen.add(BITS_IN_PART * PARTS));
        assert!(seen.add(BITS_IN_PART * PARTS));
    }

    #[test]
    fn only_built_in_drives_are_looked_through() {
        for elsewhere in [r"\\server\share", r"\\?\C:\", "C:", "x", ""] {
            let report = super::super::sizes(
                Path::new(elsewhere),
                super::super::Until::stopped(&false.into()),
                &|_, _| {},
            );
            assert_eq!(report.problem.unwrap().id, "folders.notThere");
        }
        assert!(!drives().is_empty());
    }
}
