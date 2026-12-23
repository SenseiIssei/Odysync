//! The Recycle Bin of Windows, asked beforehand whether it takes a file.
//!
//! The shell deletes for good, without a word, what is too large for the bin,
//! what lies on a drive without one, and what a setting keeps out of it. And
//! when the bin is full it drops what is oldest in there. So all of that is
//! looked up first, and the shell is stopped if it would delete all the same.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use odysync_core::said::Said;
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_UI, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
    IShellItem, SHCreateItemFromParsingName, SHQUERYRBINFO, SHQueryRecycleBinW,
    TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result as WinResult};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::{Trash, failed, no_trash};

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

/// Windows puts a bin on fixed drives only.
const DRIVE_FIXED: u32 = 3;

pub(super) struct RecycleBin;

impl Trash for RecycleBin {
    fn takes(&self, path: &Path, bytes: u64) -> Result<(), Said> {
        let bin = Bin::of(path).ok_or_else(no_trash)?;
        bin.takes(bytes, used(path).unwrap_or(0))
    }

    fn put(&self, path: &Path) -> Result<(), Said> {
        recycle(path).map_err(|e| failed(&e))
    }
}

/// How the bin of one drive is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bin {
    /// "Don't move files to the Recycle Bin" is set.
    off: bool,
    capacity: u64,
}

impl Bin {
    /// The bin for `path`, or `None` where there is none.
    fn of(path: &Path) -> Option<Self> {
        let root = volume_root(path)?;
        // SAFETY: a terminated string.
        if unsafe { GetDriveTypeW(&root) } != DRIVE_FIXED {
            return None;
        }
        let mut name = [0u16; 64];
        // SAFETY: a terminated string and a buffer of ours.
        unsafe { GetVolumeNameForVolumeMountPointW(&root, &mut name) }.ok()?;
        let name = from_wide(&name);
        let guid = &name[name.find('{')?..=name.find('}')?];

        const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
        const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
        let number = |hive, key: &str, value: &str| -> Option<u32> {
            RegKey::predef(hive)
                .open_subkey(key)
                .ok()?
                .get_value(value)
                .ok()
        };
        let volume = format!(r"{EXPLORER}\Volume\{guid}");
        let set = |hive| number(hive, POLICY, "NoRecycleFiles").is_some_and(|v| v != 0);
        let off = number(HKEY_CURRENT_USER, &volume, "NukeOnDelete").is_some_and(|v| v != 0)
            || set(HKEY_CURRENT_USER)
            || set(HKEY_LOCAL_MACHINE);
        let capacity = match number(HKEY_CURRENT_USER, &volume, "MaxCapacity") {
            Some(mb) => u64::from(mb) * MB,
            // Windows writes it down when the bin is first used.
            None => default_capacity(size_of_volume(&root)?),
        };
        Some(Self { off, capacity })
    }

    fn takes(self, bytes: u64, used: u64) -> Result<(), Said> {
        if self.off {
            return Err(no_trash());
        }
        if used.saturating_add(bytes) > self.capacity {
            return Err(Said::new(
                "trash.refused.full",
                "The file does not fit into the Recycle Bin of its drive, so it stays.",
            ));
        }
        Ok(())
    }
}

/// What Windows allows a bin: a tenth of the first 40 GB and a twentieth of
/// the rest.
fn default_capacity(volume: u64) -> u64 {
    let first = volume.min(40 * GB);
    first / 10 + (volume - first) / 20
}

/// The root of the volume a file lies on, such as `C:\`.
fn volume_root(path: &Path) -> Option<HSTRING> {
    let mut root = [0u16; 512];
    // SAFETY: a terminated string and a buffer of ours.
    unsafe { GetVolumePathNameW(&HSTRING::from(path), &mut root) }.ok()?;
    Some(HSTRING::from(from_wide(&root)))
}

fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn size_of_volume(root: &HSTRING) -> Option<u64> {
    let mut total = 0;
    // SAFETY: a terminated string and a number of ours.
    unsafe { GetDiskFreeSpaceExW(root, None, Some(&mut total), None) }.ok()?;
    Some(total)
}

/// What is in the bin of the drive `path` lies on.
pub(super) fn used(path: &Path) -> Option<u64> {
    let root = volume_root(path)?;
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a terminated string and a correctly sized structure.
    unsafe { SHQueryRecycleBinW(&root, &mut info) }.ok()?;
    u64::try_from(info.i64Size).ok()
}

/// Leaves COM again once everything made in it is gone.
struct Entered;

impl Entered {
    fn new() -> WinResult<Self> {
        // SAFETY: left again when this is dropped.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        // SAFETY: as often as it was entered.
        unsafe { CoUninitialize() };
    }
}

fn recycle(path: &Path) -> WinResult<()> {
    let _entered = Entered::new()?;
    let recycled = Arc::new(AtomicBool::new(false));
    let watch: IFileOperationProgressSink = Watch(Arc::clone(&recycled)).into();
    // SAFETY: COM is entered on this thread, and everything lives until the
    // operation has ended.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_ALLOWUNDO
                | FOF_NO_UI
                | FOFX_ADDUNDORECORD
                | FOFX_EARLYFAILURE
                | FOFX_RECYCLEONDELETE,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        operation.DeleteItem(&item, &watch)?;
        operation.PerformOperations()?;
    }
    // Aborted counts as performed, so only what the shell reported does.
    if recycled.load(Ordering::Relaxed) {
        Ok(())
    } else {
        Err(E_ABORT.into())
    }
}

/// Stops the shell when it is about to delete instead of recycle.
#[windows::core::implement(IFileOperationProgressSink)]
struct Watch(Arc<AtomicBool>);

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> WinResult<()> {
        if goes_to_the_bin(flags) {
            Ok(())
        } else {
            Err(E_ABORT.into())
        }
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        in_the_bin: Ref<IShellItem>,
    ) -> WinResult<()> {
        if result.is_ok() && !in_the_bin.is_null() {
            self.0.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
}

/// The shell leaves this flag out for what it is going to delete for good.
fn goes_to_the_bin(flags: u32) -> bool {
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bin_has_the_size_windows_gives_it() {
        // What Windows had written down for a real drive, in megabytes.
        assert_eq!(default_capacity(1_999_828_414_464) / MB, 97_407);
        assert_eq!(default_capacity(10 * GB), GB);
    }

    #[test]
    fn what_does_not_fit_or_would_push_something_out_is_refused() {
        let bin = Bin {
            off: false,
            capacity: 1000,
        };
        let id = |r: Result<(), Said>| r.err().map(|s| s.id);
        assert_eq!(id(bin.takes(1000, 0)), None);
        assert_eq!(
            id(bin.takes(1001, 0)).as_deref(),
            Some("trash.refused.full")
        );
        assert_eq!(
            id(bin.takes(600, 401)).as_deref(),
            Some("trash.refused.full")
        );
        let off = Bin { off: true, ..bin };
        assert_eq!(id(off.takes(1, 0)).as_deref(), Some("trash.refused.noBin"));
    }

    #[test]
    fn a_share_has_no_bin() {
        assert_eq!(Bin::of(Path::new(r"\\server.invalid\share\file")), None);
    }

    #[test]
    fn deleting_for_good_is_stopped() {
        assert!(goes_to_the_bin(0x80 | 0x2));
        assert!(!goes_to_the_bin(0x2));
        assert!(!goes_to_the_bin(0));
    }

    /// Reads only.
    #[test]
    fn the_bin_of_this_computer_can_be_asked() {
        let dir = tempfile::tempdir().unwrap();
        if let Some(bin) = Bin::of(dir.path()) {
            assert!(bin.capacity > 0);
        }
    }
}
