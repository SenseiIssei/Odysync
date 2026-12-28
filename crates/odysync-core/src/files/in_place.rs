//! What makes sure on Windows that a file lies where its path says.

use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf, Prefix};

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
    FILE_DISPOSITION_INFO_EX_FLAGS, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_DELETE_ON_CLOSE,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_INFO_BY_HANDLE_CLASS, FILE_NAME_NORMALIZED,
    FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo,
    FileDispositionInfoEx, FileRenameInfo, FileRenameInfoEx, GetFinalPathNameByHandleW,
    GetLongPathNameW, SetFileInformationByHandle,
};
use windows::Win32::UI::Shell::{FOLDERID_Profile, FOLDERID_ProgramData};
use windows::core::HSTRING;

use crate::error::{Error, Result};
use crate::said::Said;

/// Longer than any path Windows has.
const LONGEST: usize = 32 * 1024;

fn leads_elsewhere(path: &Path) -> Error {
    let said = Said::new(
        "files.leadsElsewhere",
        "{path} leads to another place, so Odysync does not change it with \
         administrator rights. Start it normally for that.",
    );
    Error::Said(said.with("path", path.display().to_string()))
}

/// So that it can be moved while it is open, and nobody else moves it.
pub(super) fn movable(options: &mut OpenOptions) {
    options
        .access_mode(GENERIC_WRITE.0 | DELETE.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
}

pub(super) fn open(path: &Path, options: &mut OpenOptions) -> Result<File> {
    let file = options
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    // A link is opened as such, and then it is no file.
    if !file.metadata()?.is_file() {
        return Err(leads_elsewhere(path));
    }
    check(&file, path)?;
    Ok(file)
}

/// Open what is at `path` itself, a link included, to rename it.
pub(super) fn open_to_move(path: &Path) -> Result<File> {
    let file = open_any(path, DELETE.0 | FILE_READ_ATTRIBUTES.0)?;
    check(&file, path)?;
    Ok(file)
}

/// Open the file at `path` to read it and then remove just that one with
/// [`remove_open`].
pub fn hold(path: &Path) -> Result<File> {
    hold_as(path, super::careful())
}

pub(super) fn hold_as(path: &Path, careful: bool) -> Result<File> {
    let file = open_any(path, GENERIC_READ.0 | DELETE.0)?;
    if !file.metadata()?.is_file() {
        return Err(leads_elsewhere(path));
    }
    if careful {
        check(&file, path)?;
    }
    Ok(file)
}

fn open_any(path: &Path, access: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
}

/// Make `folder`, unless what is there of it already leads elsewhere.
pub(super) fn make_folder(folder: &Path) -> Result<()> {
    let there = folder
        .ancestors()
        .find(|p| std::fs::symlink_metadata(p).is_ok());
    if let Some(there) = there {
        // Followed on purpose: the question is where it leads.
        check(&open_folder(there)?, there)?;
    }
    Ok(std::fs::create_dir_all(folder)?)
}

/// A folder that stays where it is for as long as this lives.
///
/// A file of ours is kept open in it. Until that is closed Windows moves
/// neither the folder nor one above it, and an empty folder is the only one
/// that can be turned into a link.
#[derive(Debug)]
pub struct Pinned {
    /// Removed by Windows when it is closed.
    _file: File,
    name: OsString,
}

impl Pinned {
    /// Refuses a folder that is not where `folder` says.
    pub fn new(folder: &Path) -> Result<Self> {
        let name = super::name_for(Path::new("odysync"));
        let path = folder.join(&name);
        let file = OpenOptions::new()
            .access_mode(GENERIC_WRITE.0 | DELETE.0)
            .share_mode(FILE_SHARE_READ.0)
            .create_new(true)
            .write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(&path)?;
        check(&file, &path)?;
        Ok(Self { _file: file, name })
    }

    /// The file that holds it, which is not to be removed.
    pub fn name(&self) -> &OsStr {
        &self.name
    }
}

fn open_folder(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
}

/// Refuse an open file that is not where `path` says.
pub(super) fn check(file: &File, path: &Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    // A share decides itself who may do what, and what leads where.
    let on_a_disk = matches!(
        path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    if !on_a_disk || same(&lies_at(file)?, &expected(&long(&path))?) {
        Ok(())
    } else {
        Err(leads_elsewhere(&path))
    }
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Where `path` lies if nothing on the way leads elsewhere.
///
/// The folder of the user and ProgramData can be on another drive. Only
/// administrators can arrange that, so what is above them does not count.
fn expected(path: &Path) -> io::Result<PathBuf> {
    for id in [&FOLDERID_Profile, &FOLDERID_ProgramData] {
        if let Some(base) = crate::clean_env::known_folder(id)
            && let Some(rest) = below(path, &base)
        {
            return Ok(lies_at(&open_folder(&base)?)?.join(rest));
        }
    }
    Ok(path.to_path_buf())
}

/// The part of `path` below `base`, whatever the case of either.
fn below<'a>(path: &'a Path, base: &Path) -> Option<&'a Path> {
    let mut parts = path.components();
    for wanted in base.components() {
        let part = parts.next()?;
        if !same(part.as_os_str().as_ref(), wanted.as_os_str().as_ref()) {
            return None;
        }
    }
    let rest = parts.as_path();
    (!rest.as_os_str().is_empty()).then_some(rest)
}

/// `path` without short names such as `PROGRA~1`. Follows no links.
fn long(path: &Path) -> PathBuf {
    let mut buffer = vec![0u16; LONGEST];
    // SAFETY: a terminated string and a buffer of ours.
    let length = unsafe { GetLongPathNameW(&HSTRING::from(path), Some(&mut buffer)) } as usize;
    if length == 0 || length > buffer.len() {
        return path.to_path_buf();
    }
    OsString::from_wide(&buffer[..length]).into()
}

/// Where an open file lies, with every link on the way to it resolved.
pub fn lies_at(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; LONGEST];
    // SAFETY: the handle is open for as long as `file` lives, and the buffer
    // is passed with its length.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut buffer,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    if length == 0 || length > buffer.len() {
        return Err(io::Error::last_os_error());
    }
    let full = OsString::from_wide(&buffer[..length]);
    let text = full.to_string_lossy();
    // `\\?\UNC\...` keeps its prefix and is inside no folder on a disk.
    Ok(match text.strip_prefix(r"\\?\") {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => plain.into(),
        _ => full.into(),
    })
}

/// Move an open file to `to` on the same drive. It has to be open for deleting.
pub fn move_open(file: &File, to: &Path, replace: bool) -> io::Result<()> {
    const REPLACE_IF_EXISTS: u32 = 1;
    /// Also when somebody has the old one open.
    const POSIX_SEMANTICS: u32 = 2;
    let flags = if replace {
        REPLACE_IF_EXISTS | POSIX_SEMANTICS
    } else {
        0
    };
    let set = |kind: FILE_INFO_BY_HANDLE_CLASS, first: u32| {
        let name: Vec<u16> = to.as_os_str().encode_wide().collect();
        let bytes = size_of::<FILE_RENAME_INFO>() + size_of_val(name.as_slice());
        // Of `u64`, so that the structure is aligned.
        let mut buffer = vec![0u64; bytes.div_ceil(8)];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // SAFETY: the buffer is zeroed, aligned, and large enough for the
        // structure with the name and a zero behind it.
        unsafe {
            (*info).Anonymous.Flags = first;
            (*info).FileNameLength = size_of_val(name.as_slice()) as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                (&raw mut (*info).FileName).cast::<u16>(),
                name.len(),
            );
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                kind,
                info.cast_const().cast(),
                bytes as u32,
            )
        }
    };
    set(FileRenameInfoEx, flags)
        // Not every file system knows that one.
        .or_else(|_| set(FileRenameInfo, u32::from(replace)))
        .map_err(io::Error::from)
}

/// Remove an open file, whatever its path leads to by now.
pub fn remove_open(file: &File) -> io::Result<()> {
    let handle = HANDLE(file.as_raw_handle());
    // As the standard library does it: at once, and also when it is read-only.
    let at_once = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_INFO_EX_FLAGS(
            FILE_DISPOSITION_FLAG_DELETE.0
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0,
        ),
    };
    let when_closed = FILE_DISPOSITION_INFO {
        DeleteFile: true.into(),
    };
    // SAFETY: each is what its kind of information consists of.
    unsafe {
        SetFileInformationByHandle(
            handle,
            FileDispositionInfoEx,
            (&raw const at_once).cast(),
            size_of_val(&at_once) as u32,
        )
        // Not every file system knows that one.
        .or_else(|_| {
            SetFileInformationByHandle(
                handle,
                FileDispositionInfo,
                (&raw const when_closed).cast(),
                size_of_val(&when_closed) as u32,
            )
        })
    }
    .map_err(io::Error::from)
}
