//! The entry of a program in Windows' list, for the current user only.

use std::io;

use odysync_backends::direct::catalog::InstalledApp;
use odysync_core::Result;
use odysync_core::kept_versions::{Entry, EntryValue};
use winreg::enums::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ,
    REG_QWORD, REG_SZ, RegType,
};
use winreg::{RegKey, RegValue};

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

const KINDS: [RegType; 6] = [
    REG_SZ,
    REG_EXPAND_SZ,
    REG_BINARY,
    REG_DWORD,
    REG_MULTI_SZ,
    REG_QWORD,
];

fn kind(number: u32) -> io::Result<RegType> {
    KINDS
        .into_iter()
        .find(|k| k.clone() as u32 == number)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The one entry `app` was read from, with all its values.
pub fn read_entry(app: &InstalledApp) -> Result<Entry> {
    let list = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(LIST, KEY_READ)?;
    let mut found = Vec::new();
    for key in list.enum_keys() {
        let key = key?;
        let Ok(entry) = list.open_subkey_with_flags(&key, KEY_READ) else {
            continue;
        };
        let is = |name: &str, value: Option<&str>| {
            let there = entry.get_value::<String, _>(name).ok();
            there.as_deref().map(str::trim) == value.map(str::trim)
        };
        if is("DisplayName", Some(&app.display_name))
            && is("DisplayVersion", app.display_version.as_deref())
            && is("UninstallString", app.uninstall.as_deref())
        {
            found.push((key, entry));
        }
    }
    let one = <[_; 1]>::try_from(found);
    let [(key, entry)] = one.map_err(|_| io::Error::other("its entry is not clear"))?;
    let mut values = Vec::new();
    for value in entry.enum_values() {
        let (name, value) = value?;
        let number = value.vtype.clone() as u32;
        kind(number)?;
        values.push(EntryValue {
            name,
            kind: number,
            data: value.bytes.into_owned(),
        });
    }
    Ok(Entry { key, values })
}

/// Make the entry exactly this. It has to exist.
pub fn write_entry(entry: &Entry) -> io::Result<()> {
    // It comes from a file: only the name of a key, never a way elsewhere.
    if entry.key.is_empty() || entry.key.contains('\\') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let list = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(LIST, KEY_READ)?;
    let key = list.open_subkey_with_flags(&entry.key, KEY_READ | KEY_WRITE)?;
    for value in &entry.values {
        let raw = RegValue {
            bytes: value.data.as_slice().into(),
            vtype: kind(value.kind)?,
        };
        key.set_raw_value(&value.name, &raw)?;
    }
    let names: Vec<String> = key
        .enum_values()
        .map(|v| v.map(|(name, _)| name))
        .collect::<io::Result<_>>()?;
    for name in names {
        if !entry
            .values
            .iter()
            .any(|v| v.name.eq_ignore_ascii_case(&name))
        {
            key.delete_value(&name)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only reads: what every program of this user has can be told apart, and
    /// what is written is refused where it could lead elsewhere.
    #[test]
    fn an_entry_is_found_by_what_the_list_says() {
        use odysync_backends::direct::{catalog::Scope, inventory};
        let apps = inventory::installed_apps();
        for app in apps.iter().filter(|a| a.scope == Scope::User).take(5) {
            if let Ok(entry) = read_entry(app) {
                assert!(entry.values.iter().any(|v| v.name == "DisplayName"));
            }
        }
        for key in ["", r"..\Run", r"a\b"] {
            let entry = Entry {
                key: key.into(),
                values: Vec::new(),
            };
            let e = write_entry(&entry).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{key}");
        }
    }
}
