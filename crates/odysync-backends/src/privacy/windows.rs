use odysync_core::changes::{ChangeLog, PrivacyPolicy, Step};
use odysync_core::error::{Error, Result};
use odysync_core::said::Said;
use windows::Win32::NetworkManagement::NetManagement::{
    NERR_Success, NETSETUP_JOIN_STATUS, NetApiBufferFree, NetGetJoinInformation, NetSetupDomainName,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{BOOL, HRESULT, PWSTR, s, w};
use winreg::RegKey;
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_DWORD,
};

use super::{PrivacyReport, PrivacySwitch};
use crate::startup_items::{Place, carry_out, missing_is_none, other_system, put_back};

/// What Odysync writes. For the diagnostic data that is "required only": 0
/// counts as 1 outside of Enterprise and Education.
const ON: u32 = 1;

struct Rule {
    /// Below `Software\Policies\Microsoft\Windows`.
    key: &'static str,
    value: &'static str,
    /// The largest number Microsoft gives a meaning.
    most: u32,
}

fn rule(policy: PrivacyPolicy) -> Rule {
    match policy {
        PrivacyPolicy::AdvertisingId => Rule {
            key: "AdvertisingInfo",
            value: "DisabledByGroupPolicy",
            most: 1,
        },
        PrivacyPolicy::TailoredExperiences => Rule {
            key: "CloudContent",
            value: "DisableTailoredExperiencesWithDiagnosticData",
            most: 1,
        },
        PrivacyPolicy::DiagnosticData => Rule {
            key: "DataCollection",
            value: "AllowTelemetry",
            most: 3,
        },
    }
}

fn protects(policy: PrivacyPolicy, value: Option<u32>) -> bool {
    match policy {
        PrivacyPolicy::DiagnosticData => value.is_some_and(|v| v <= ON),
        _ => value == Some(ON),
    }
}

fn switched_on(policy: PrivacyPolicy) -> Said {
    match policy {
        PrivacyPolicy::AdvertisingId => Said::new(
            "change.privacyAdvertising",
            "Privacy: advertising ID switched off",
        ),
        PrivacyPolicy::TailoredExperiences => Said::new(
            "change.privacyExperiences",
            "Privacy: tailored experiences switched off",
        ),
        PrivacyPolicy::DiagnosticData => Said::new(
            "change.privacyDiagnostics",
            "Privacy: only required diagnostic data",
        ),
    }
}

fn unreadable() -> Said {
    Said::new(
        "privacy.unreadable",
        "Windows has something unexpected here, so nothing is changed.",
    )
}

/// The three values, or in a test a stand-in for them.
pub(crate) trait Values {
    /// `None` when there is none, an error when it is not a number with a
    /// meaning.
    fn get(&self, policy: PrivacyPolicy) -> Result<Option<u32>>;
    /// `None` removes the value, never the key it is in.
    fn put(&self, policy: PrivacyPolicy, value: Option<u32>) -> Result<()>;
}

pub(crate) struct Registry {
    machine: RegKey,
    user: RegKey,
}

impl Registry {
    fn place(&self, policy: PrivacyPolicy) -> (&RegKey, String) {
        let hive = match policy {
            PrivacyPolicy::TailoredExperiences => &self.user,
            PrivacyPolicy::AdvertisingId | PrivacyPolicy::DiagnosticData => &self.machine,
        };
        let key = rule(policy).key;
        (hive, format!(r"Software\Policies\Microsoft\Windows\{key}"))
    }
}

impl Values for Registry {
    fn get(&self, policy: PrivacyPolicy) -> Result<Option<u32>> {
        let (hive, path) = self.place(policy);
        let value = hive
            .open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY)
            .and_then(|key| key.get_raw_value(rule(policy).value));
        let Some(value) = missing_is_none(value)? else {
            return Ok(None);
        };
        <[u8; 4]>::try_from(&value.bytes[..])
            .ok()
            .filter(|_| value.vtype == REG_DWORD)
            .map(u32::from_le_bytes)
            .filter(|number| *number <= rule(policy).most)
            .map(Some)
            .ok_or_else(|| Error::Said(unreadable()))
    }

    fn put(&self, policy: PrivacyPolicy, value: Option<u32>) -> Result<()> {
        let (hive, path) = self.place(policy);
        let access = KEY_SET_VALUE | KEY_WOW64_64KEY;
        let name = rule(policy).value;
        match value {
            Some(value) => {
                let (key, _) = hive.create_subkey_with_flags(path, access)?;
                key.set_value(name, &value)?;
            }
            None => {
                let removed = hive
                    .open_subkey_with_flags(path, access)
                    .and_then(|key| key.delete_value(name));
                missing_is_none(removed)?;
            }
        }
        Ok(())
    }
}

pub(crate) struct Switches<V> {
    values: V,
    elevated: bool,
    /// Microsoft lists these policies for the other editions only.
    home: bool,
    /// By an organization.
    managed: bool,
    /// "The current user" is the one who is signed in.
    own_session: bool,
}

pub(crate) fn place() -> Switches<Registry> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let edition: Option<String> = machine
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .and_then(|key| key.get_value("EditionID"))
        .ok();
    Switches {
        elevated: odysync_core::platform::is_elevated(),
        home: edition.is_none_or(|edition| is_home(&edition)),
        managed: is_managed(&machine),
        own_session: crate::session::is_of_signed_in_user(),
        values: Registry {
            machine,
            user: RegKey::predef(HKEY_CURRENT_USER),
        },
    }
}

/// `Core`, `CoreN`, `CoreSingleLanguage` and `CoreCountrySpecific`.
fn is_home(edition: &str) -> bool {
    edition.starts_with("Core")
}

/// In a domain, joined to Entra ID, or enrolled in device management.
fn is_managed(machine: &RegKey) -> bool {
    let open = |path: &str| machine.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY);
    let joined = open(r"SYSTEM\CurrentControlSet\Control\CloudDomainJoin\JoinInfo")
        .is_ok_and(|key| key.enum_keys().next().is_some());
    joined || is_enrolled() || is_in_domain()
}

/// Windows is asked and not the list under `Microsoft\Enrollments`: there it
/// keeps entries of its own ("Cloud Authority") on computers nobody manages.
/// The library is loaded here, so that no start depends on it.
fn is_enrolled() -> bool {
    type Ask = unsafe extern "system" fn(*mut BOOL, u32, PWSTR) -> HRESULT;
    let mut enrolled = BOOL::default();
    // SAFETY: the function has this signature, and may be given no room for
    // the name of the user. The library stays loaded.
    unsafe {
        let library = LoadLibraryExW(
            w!("mdmregistration.dll"),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        let Some(found) = library
            .ok()
            .and_then(|l| GetProcAddress(l, s!("IsDeviceRegisteredWithManagement")))
        else {
            return false;
        };
        let ask: Ask = std::mem::transmute(found);
        ask(&mut enrolled, 0, PWSTR::null()).is_ok() && enrolled.as_bool()
    }
}

fn is_in_domain() -> bool {
    let mut name = PWSTR::null();
    let mut status = NETSETUP_JOIN_STATUS::default();
    // SAFETY: Windows allocates the name, which is not read, and it is freed.
    unsafe {
        let asked = NetGetJoinInformation(None, &mut name, &mut status);
        if !name.is_null() {
            _ = NetApiBufferFree(Some(name.0.cast_const().cast()));
        }
        asked == NERR_Success && status == NetSetupDomainName
    }
}

impl<V: Values> Switches<V> {
    pub(super) fn report(&self, log: &ChangeLog) -> Result<PrivacyReport> {
        Ok(PrivacyReport {
            supported: true,
            switches: PrivacyPolicy::ALL
                .into_iter()
                .map(|id| self.look(log, id).map(|(switch, _)| switch))
                .collect::<Result<_>>()?,
        })
    }

    /// How one stands, and the change that puts it back.
    fn look(&self, log: &ChangeLog, id: PrivacyPolicy) -> Result<(PrivacySwitch, Option<String>)> {
        let mut switch = PrivacySwitch {
            id,
            on: false,
            can_switch: false,
            needs_admin: false,
            why: Some(unreadable()),
        };
        let value = match self.values.get(id) {
            Ok(value) => value,
            Err(Error::Said(_)) => return Ok((switch, None)),
            Err(e) => return Err(e),
        };
        switch.on = protects(id, value);
        let is_this = |step: &Step| matches!(step, Step::Privacy { policy, .. } if *policy == id);
        let ours = if value == Some(ON) {
            let mut changes = log.entries()?.into_iter().rev();
            changes.find(|c| !c.undone && c.steps.iter().any(is_this))
        } else {
            None
        };
        switch.why = self.why_not(id, switch.on && ours.is_none());
        switch.needs_admin = switch.why.is_none() && !self.elevated;
        if switch.needs_admin {
            switch.why = Some(Said::new(
                "privacy.needsAdmin",
                "This needs administrator rights.",
            ));
        }
        switch.can_switch = switch.why.is_none();
        Ok((switch, ours.map(|change| change.id)))
    }

    fn why_not(&self, id: PrivacyPolicy, set_elsewhere: bool) -> Option<Said> {
        if self.managed {
            Some(Said::new(
                "privacy.managed",
                "This computer is managed by an organization, which decides about this.",
            ))
        } else if self.home {
            Some(Said::new(
                "privacy.home",
                "Microsoft does not list this for Windows Home. Use the settings of Windows.",
            ))
        } else if set_elsewhere {
            Some(Said::new(
                "privacy.setElsewhere",
                "This was already set, but not by Odysync, so it stays.",
            ))
        } else if id == PrivacyPolicy::TailoredExperiences && !self.own_session {
            Some(Said::new(
                "session.otherUser",
                "Odysync runs as a different user than the one who is signed in, so this is not \
                 changed.",
            ))
        } else {
            None
        }
    }

    pub(super) fn set(&self, log: &ChangeLog, id: PrivacyPolicy, on: bool) -> Result<()> {
        let (switch, ours) = self.look(log, id)?;
        if let Some(why) = switch.why {
            return Err(Error::Said(why));
        }
        match (on, ours) {
            (true, _) if switch.on => Ok(()),
            (true, _) => {
                let before = self.values.get(id)?;
                let step = Step::Privacy { policy: id, before };
                carry_out(log, self, switched_on(id), vec![step])
            }
            (false, Some(change)) => put_back(log, self, &change, false),
            (false, None) => Ok(()),
        }
    }
}

impl<V: Values> Place for Switches<V> {
    fn is_as_left(&self, step: &Step) -> Result<bool> {
        let Step::Privacy { policy, .. } = step else {
            return Err(other_system());
        };
        Ok(self.values.get(*policy)? == Some(ON))
    }

    fn make(&self, step: &Step) -> Result<()> {
        let Step::Privacy { policy, before } = step else {
            return Err(other_system());
        };
        // Only what is written down is replaced.
        if self.values.get(*policy)? != *before {
            return Err(Error::Said(unreadable()));
        }
        self.write(*policy, Some(ON))
    }

    fn unmake(&self, step: &Step) -> Result<()> {
        let Step::Privacy { policy, before } = step else {
            return Err(other_system());
        };
        // The list of changes is a file any program of the user can write.
        if before.is_some_and(|value| value > rule(*policy).most) {
            return Err(Error::Said(unreadable()));
        }
        self.write(*policy, *before)
    }

    fn allows(&self, step: &Step) -> bool {
        self.elevated && !self.managed && matches!(step, Step::Privacy { .. })
    }
}

impl<V: Values> Switches<V> {
    fn write(&self, policy: PrivacyPolicy, value: Option<u32>) -> Result<()> {
        self.values.put(policy, value)?;
        if self.values.get(policy)? == value {
            Ok(())
        } else {
            Err(Error::Said(unreadable()))
        }
    }
}

#[cfg(test)]
mod tests;
