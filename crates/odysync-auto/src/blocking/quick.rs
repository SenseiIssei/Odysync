//! Which files nobody uses, found out without asking Windows who does.
//!
//! That question makes Windows go through everything that is open anywhere,
//! some milliseconds for every file. Two cheaper ones answer it for most.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED,
    FILE_READ_ATTRIBUTES, GetFinalPathNameByHandleW, VOLUME_NAME_NT,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Ioctl::FSCTL_REQUEST_FILTER_OPLOCK;
use windows::Win32::System::Memory::{
    MEM_IMAGE, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQueryEx,
};
use windows::Win32::System::ProcessStatus::GetMappedFileNameW;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};

use crate::open_programs::windows::each;

/// Whether no other handle to this file exists.
///
/// Windows grants a filter oplock only then. It is made for programs that want
/// to be in nobody's way: whoever opens the file in this instant waits until it
/// is given back, a few microseconds later, and is never turned away. File
/// systems without oplocks say no.
pub fn no_handle(path: &Path) -> bool {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OVERLAPPED;
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(flags.0)
        .open(path);
    let Ok(file) = file else {
        return false;
    };
    let handle = HANDLE(file.as_raw_handle());
    let mut waiting = OVERLAPPED::default();
    let mut length = 0;
    // SAFETY: the handle is open, and Windows is done with `waiting` before
    // this returns.
    unsafe {
        let code = FSCTL_REQUEST_FILTER_OPLOCK;
        let asked = DeviceIoControl(handle, code, None, 0, None, 0, None, Some(&mut waiting));
        // Granted is what goes on until somebody else opens the file.
        if !asked.is_err_and(|e| e.code() == ERROR_IO_PENDING.to_hresult()) {
            return false;
        }
        let _ = CancelIoEx(handle, Some(&waiting));
        let _ = GetOverlappedResult(handle, &waiting, &mut length, true);
    }
    true
}

/// Programs and their parts stay in use without a handle, and not every
/// process lets others see which ones it loaded.
pub fn may_be_loaded(path: &Path) -> bool {
    const LOADED: [&str; 16] = [
        "exe", "dll", "sys", "mui", "ocx", "cpl", "drv", "scr", "ax", "node", "pyd", "efi", "com",
        "winmd", "nls", "pri",
    ];
    path.extension()
        .is_some_and(|e| LOADED.iter().any(|l| e.eq_ignore_ascii_case(l)))
}

/// The files below a folder that some process has in its memory, by their
/// paths from there on.
pub struct Mapped {
    root: PathBuf,
    files: HashSet<String>,
}

impl Mapped {
    /// `None`: Windows does not say what the folder is called.
    pub fn below(root: &Path, folder: &File) -> Option<Self> {
        let mut name = vec![0u16; 32_768];
        let mut start = full_name(folder, &mut name)?.to_lowercase();
        if !start.ends_with('\\') {
            start.push('\\');
        }
        let mut files = HashSet::new();
        each(|entry| {
            in_memory(entry.th32ProcessID, &mut name, |file| {
                // It is called what the program called it, and that may be a
                // short name like `PROGRA~1`.
                let full = file.contains('~').then(|| long_name(file)).flatten();
                let file = full.as_deref().unwrap_or(file);
                if let Some(rest) = file.to_lowercase().strip_prefix(&start) {
                    files.insert(rest.to_owned());
                }
            });
        })
        .ok()?;
        Some(Self {
            root: root.to_path_buf(),
            files,
        })
    }

    pub fn has(&self, path: &Path) -> bool {
        path.strip_prefix(&self.root).map_or(true, |rest| {
            !self.files.is_empty() && self.files.contains(&rest.to_string_lossy().to_lowercase())
        })
    }
}

/// What Windows calls an open file, short names written out.
fn full_name(file: &File, room: &mut [u16]) -> Option<String> {
    // SAFETY: the handle is open.
    let len =
        unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), room, VOLUME_NAME_NT) };
    let name = room.get(..len as usize).filter(|n| !n.is_empty())?;
    Some(String::from_utf16_lossy(name))
}

fn long_name(file: &str) -> Option<String> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(flags.0)
        .open(format!(r"\\?\GLOBALROOT{file}"))
        .ok()?;
    full_name(&file, &mut vec![0; 32_768])
}

/// Every file this process has mapped, as far as it may be looked at.
fn in_memory(pid: u32, name: &mut [u16], mut see: impl FnMut(&str)) {
    // SAFETY: a new handle, which is owned from here on.
    let process = unsafe {
        OpenProcess(PROCESS_QUERY_INFORMATION, false, pid)
            .map(|h| OwnedHandle::from_raw_handle(h.0))
    };
    let Ok(process) = process else {
        return;
    };
    let process = HANDLE(process.as_raw_handle());
    let mut part = MEMORY_BASIC_INFORMATION::default();
    let mut at = 0usize;
    let mut last = std::ptr::null_mut();
    loop {
        // SAFETY: only asks about addresses of the other process.
        let known = unsafe {
            let at: *const c_void = std::ptr::without_provenance(at);
            VirtualQueryEx(process, Some(at), &mut part, size_of_val(&part))
        };
        if known == 0 {
            return;
        }
        // A file is mapped as a whole, in parts with different rights.
        if (part.Type == MEM_MAPPED || part.Type == MEM_IMAGE) && part.AllocationBase != last {
            last = part.AllocationBase;
            // SAFETY: the address is one of that process.
            let len = unsafe { GetMappedFileNameW(process, part.BaseAddress, name) };
            if let Some(file) = name.get(..len as usize).filter(|n| !n.is_empty()) {
                see(&String::from_utf16_lossy(file));
            }
        }
        let Some(next) = part.BaseAddress.addr().checked_add(part.RegionSize) else {
            return;
        };
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY, UnmapViewOfFile,
    };

    /// A virus scanner may look at a new file first.
    fn soon(says: impl Fn() -> bool) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(25));
            says()
        })
    }

    #[test]
    fn a_handle_of_any_kind_counts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("used.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(soon(|| no_handle(&file)));
        // FILE_READ_DATA, FILE_WRITE_DATA, FILE_APPEND_DATA, FILE_READ_ATTRIBUTES
        // and DELETE, shared with everybody.
        for access in [0x1, 0x2, 0x4, 0x80, 0x1_0000] {
            let mut how = std::fs::OpenOptions::new();
            let open = how.access_mode(access).share_mode(7).open(&file).unwrap();
            assert!(!no_handle(&file), "{access:#x}");
            drop(open);
            assert!(soon(|| no_handle(&file)), "{access:#x}");
        }
        assert!(!no_handle(&dir.path().join("missing.txt")));
    }

    fn short(path: &Path) -> PathBuf {
        use std::os::windows::ffi::OsStringExt;
        let mut name = [0u16; 1024];
        let path = windows::core::HSTRING::from(path);
        // SAFETY: both texts outlive the call.
        let len = unsafe {
            windows::Win32::Storage::FileSystem::GetShortPathNameW(&path, Some(&mut name))
        };
        std::ffi::OsString::from_wide(&name[..len as usize]).into()
    }

    #[test]
    fn a_file_without_a_handle_is_found_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let below = dir.path().join("Straße");
        std::fs::create_dir(&below).unwrap();
        let (used, unused) = (below.join("Used.data"), below.join("unused.data"));
        std::fs::write(&used, "x").unwrap();
        std::fs::write(&unused, "x").unwrap();
        let folder = std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(dir.path())
            .unwrap();
        let mapped = || Mapped::below(dir.path(), &folder).unwrap();
        assert!(!mapped().has(&used));

        // The way old programs may name it, where the disk has such names.
        let file = File::open(short(&used)).unwrap();
        // SAFETY: the view is never looked at, and given back below.
        let view = unsafe {
            let whole = HANDLE(file.as_raw_handle());
            let section = CreateFileMappingW(whole, None, PAGE_READONLY, 0, 0, None).unwrap();
            let view = MapViewOfFile(section, FILE_MAP_READ, 0, 0, 0);
            CloseHandle(section).unwrap();
            view
        };
        drop(file);
        assert!(!view.Value.is_null());
        assert!(soon(|| no_handle(&used)), "which is why it is looked for");
        let now = mapped();
        assert!(now.has(&used) && !now.has(&unused));
        // SAFETY: the view from above.
        unsafe { UnmapViewOfFile(view).unwrap() };
        assert!(!mapped().has(&used));
    }
}
