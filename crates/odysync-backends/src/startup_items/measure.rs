//! What startup entries cost, measured on this machine.
//!
//! Once per sign-in, three minutes after it: processor time, bytes read and
//! private memory of everything that runs from an entry's program folder. The
//! folder and not the program, because many entries start an updater that
//! starts the program. No score is made of it; a program the user opened by
//! hand in those minutes counts as well.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use odysync_core::error::Result;
use serde::{Deserialize, Serialize};

use super::StartupItem;

/// By then the rush after the sign-in is over.
const AFTER_SIGN_IN: Duration = Duration::from_secs(3 * 60);

/// Later than this it would be another measurement, not a late one.
const TOO_LATE: Duration = Duration::from_secs(4 * 60);

/// The median of this many sign-ins is shown.
const KEPT: usize = 5;

/// What one entry took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cost {
    pub cpu_ms: u64,
    pub read_bytes: u64,
    pub private_bytes: u64,
}

/// The median over the last sign-ins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasuredCost {
    #[serde(flatten)]
    pub cost: Cost,
    /// How many sign-ins it comes from.
    pub samples: usize,
}

/// One running program.
#[derive(Debug, Clone)]
struct Process {
    program: PathBuf,
    cost: Cost,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    /// The sign-in the latest samples are from, so that none counts twice.
    sign_in: u64,
    /// The latest last.
    entries: HashMap<String, Vec<Cost>>,
}

fn key(item: &StartupItem) -> String {
    format!("{}|{}", item.location, item.name)
}

/// Programs that only run something else. Theirs is not the entry's cost.
const HOSTS: &[&str] = &[
    "cmd.exe",
    "conhost.exe",
    "cscript.exe",
    "explorer.exe",
    "mshta.exe",
    "powershell.exe",
    "pwsh.exe",
    "rundll32.exe",
    "wscript.exe",
];

fn lower(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// What everything belonging to `program` took together, `None` when nothing
/// of it runs. `shared` are folders in which many programs lie side by side;
/// there only the program itself counts.
fn cost_of(program: &Path, processes: &[Process], shared: &[PathBuf]) -> Option<Cost> {
    let name = lower(Path::new(program.file_name()?));
    if HOSTS.contains(&name.as_str()) {
        return None;
    }
    let folder = lower(program.parent()?);
    let program = lower(program);
    let is_shared = shared.iter().any(|s| lower(s) == folder);
    let inside = format!("{folder}\\");
    let mut total: Option<Cost> = None;
    for process in processes {
        let path = lower(&process.program);
        if path == program || (!is_shared && path.starts_with(&inside)) {
            let total = total.get_or_insert_default();
            total.cpu_ms += process.cost.cpu_ms;
            total.read_bytes += process.cost.read_bytes;
            total.private_bytes += process.cost.private_bytes;
        }
    }
    total
}

/// How long to wait before measuring, `None` when it is too late for it.
fn wait_for(since_sign_in: Duration) -> Option<Duration> {
    (since_sign_in <= TOO_LATE).then(|| AFTER_SIGN_IN.saturating_sub(since_sign_in))
}

fn median(samples: &[Cost]) -> Option<MeasuredCost> {
    let middle = |of: fn(&Cost) -> u64| {
        let mut values: Vec<u64> = samples.iter().map(of).collect();
        values.sort_unstable();
        values[values.len() / 2]
    };
    (!samples.is_empty()).then(|| MeasuredCost {
        cost: Cost {
            cpu_ms: middle(|c| c.cpu_ms),
            read_bytes: middle(|c| c.read_bytes),
            private_bytes: middle(|c| c.private_bytes),
        },
        samples: samples.len(),
    })
}

impl Record {
    /// Unreadable is empty: it is measured again at the next sign-in.
    fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> Result<()> {
        odysync_core::files::replace(path, &serde_json::to_vec(self)?)
    }

    /// Add one sign-in. Entries that are gone take their samples with them.
    fn add(&mut self, sign_in: u64, costs: Vec<(String, Option<Cost>)>) {
        let mut before = std::mem::take(&mut self.entries);
        for (key, cost) in costs {
            let mut samples = before.remove(&key).unwrap_or_default();
            samples.extend(cost);
            let excess = samples.len().saturating_sub(KEPT);
            samples.drain(..excess);
            if !samples.is_empty() {
                self.entries.insert(key, samples);
            }
        }
        self.sign_in = sign_in;
    }
}

/// What this user runs, in lower case.
#[cfg(windows)]
pub(crate) fn running_programs() -> Vec<PathBuf> {
    memory_by_program().into_keys().collect()
}

/// The private memory of what this user runs, by the program in lower case.
#[cfg(windows)]
pub(super) fn memory_by_program() -> HashMap<PathBuf, u64> {
    let mut memory = HashMap::new();
    for process in imp::processes().unwrap_or_default() {
        *memory.entry(lower(&process.program).into()).or_default() += process.cost.private_bytes;
    }
    memory
}

fn record_path() -> PathBuf {
    odysync_core::history::history_path().with_file_name("startup-cost.json")
}

/// Fill in what is known about each entry.
pub(super) fn fill_in(items: &mut [StartupItem]) {
    let record = Record::load(&record_path());
    for item in items {
        item.measured = record.entries.get(&key(item)).and_then(|s| median(s));
    }
}

/// Measure this sign-in, once, when its time has come. Returns right away when
/// it is too late or already done. For the app that runs from the sign-in on.
pub async fn measure_this_sign_in() -> Result<()> {
    let Some((sign_in, since)) = imp::sign_in() else {
        return Ok(());
    };
    let Some(wait) = wait_for(since) else {
        return Ok(());
    };
    let path = record_path();
    if Record::load(&path).sign_in == sign_in {
        return Ok(());
    }
    tokio::time::sleep(wait).await;
    // The computer may have slept in between.
    if imp::sign_in().is_none_or(|(now, since)| now != sign_in || since > TOO_LATE) {
        return Ok(());
    }
    let items = super::list().await?;
    super::blocking(move || {
        let processes = imp::processes()?;
        let shared = imp::shared_folders();
        let costs = items
            .iter()
            .map(|item| {
                let program = item.enabled.then(|| imp::program_of(item)).flatten();
                let cost = program.and_then(|p| cost_of(&p, &processes, &shared));
                (key(item), cost)
            })
            .collect();
        let mut record = Record::load(&path);
        record.add(sign_in, costs);
        record.save(&path)
    })
    .await
}

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW, WTSQuerySessionInformationW, WTSSessionInfo,
    };
    use windows::Win32::System::Threading::{
        GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::core::{Owned, PWSTR};

    use odysync_core::error::Result;

    use super::super::{StartupItem, StartupSource, imp as windows_entries};
    use super::{Cost, Process};

    /// When this user signed in, in 100 ns since 1601, and how long ago.
    pub(super) fn sign_in() -> Option<(u64, Duration)> {
        let mut data = PWSTR::null();
        let mut length = 0u32;
        // SAFETY: Windows allocates the buffer, it is only read when it is as
        // large as the structure it holds, and it is freed once.
        let at = unsafe {
            WTSQuerySessionInformationW(
                None,
                WTS_CURRENT_SESSION,
                WTSSessionInfo,
                &mut data,
                &mut length,
            )
            .ok()?;
            let info = data.as_ptr().cast::<WTSINFOW>();
            let at =
                (length as usize >= size_of::<WTSINFOW>()).then(|| info.read_unaligned().LogonTime);
            WTSFreeMemory(data.as_ptr().cast());
            u64::try_from(at?).ok().filter(|at| *at > 0)?
        };
        let since_1970 = Duration::from_nanos(at.checked_sub(116_444_736_000_000_000)? * 100);
        let since = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH + since_1970)
            .ok()?;
        Some((at, since))
    }

    /// Every process this user may ask about.
    pub(super) fn processes() -> Result<Vec<Process>> {
        let mut found = Vec::new();
        let mut path = vec![0u16; 32_768];
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: `Owned` closes the snapshot, and `entry` has its size set.
        unsafe {
            let list = Owned::new(
                CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(std::io::Error::from)?,
            );
            let mut step = Process32FirstW(*list, &mut entry);
            while step.is_ok() {
                found.extend(look_at(entry.th32ProcessID, &mut path));
                step = Process32NextW(*list, &mut entry);
            }
            if let Err(e) = step
                && e.code() != ERROR_NO_MORE_FILES.to_hresult()
            {
                return Err(std::io::Error::from(e).into());
            }
        }
        Ok(found)
    }

    fn look_at(pid: u32, path: &mut [u16]) -> Option<Process> {
        // SAFETY: `Owned` closes the handle; every buffer is passed with its
        // own size and lives longer than the call.
        unsafe {
            let process =
                Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let mut length = path.len() as u32;
            QueryFullProcessImageNameW(
                *process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            )
            .ok()?;
            let program = PathBuf::from(String::from_utf16_lossy(path.get(..length as usize)?));
            Some(Process {
                program,
                cost: cost(*process)?,
            })
        }
    }

    unsafe fn cost(process: HANDLE) -> Option<Cost> {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        let mut io = IO_COUNTERS::default();
        let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: the caller's handle is open. The longer structure starts
        // with the shorter one, and its size says which of them it is.
        unsafe {
            GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
            GetProcessIoCounters(process, &mut io).ok()?;
            K32GetProcessMemoryInfo(
                process,
                (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(),
                size,
            )
            .ok()
            .ok()?;
        }
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some(Cost {
            cpu_ms: (ticks(kernel) + ticks(user)) / 10_000,
            read_bytes: io.ReadTransferCount,
            private_bytes: memory.PrivateUsage as u64,
        })
    }

    /// Folders that belong to no single program.
    pub(super) fn shared_folders() -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "TEMP",
        ]
        .iter()
        .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
        .collect();
        if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            folders.extend(["Desktop", "Downloads", "Documents"].map(|name| home.join(name)));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            folders.push(local.join("Programs"));
        }
        if let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) {
            folders.extend(["System32", "SysWOW64"].map(|name| windows.join(name)));
        }
        // `D:\tool.exe`.
        folders.extend((b'a'..=b'z').map(|d| PathBuf::from(format!(r"{}:\", char::from(d)))));
        folders
    }

    pub(super) fn program_of(item: &StartupItem) -> Option<PathBuf> {
        if item.source == StartupSource::Folder {
            return Some(PathBuf::from(&item.command));
        }
        windows_entries::program_of_command(&item.command, &|p: &Path| p.is_file())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn this_very_process_can_be_measured() {
            // On a drive made with `subst` the list has the path behind it.
            let real = |path: &Path| std::fs::canonicalize(path).ok();
            let here = real(&std::env::current_exe().unwrap());
            let all = processes().unwrap();
            let own = all.iter().find(|p| real(&p.program) == here).unwrap();
            assert!(own.cost.private_bytes > 0 && own.cost.read_bytes > 0);
        }

        /// A service has no session of its own to ask about; everywhere else
        /// the answer lies in the past.
        #[test]
        fn a_sign_in_is_in_the_past() {
            if let Some((at, since)) = sign_in() {
                assert!(at > 133_000_000_000_000_000);
                assert!(since < Duration::from_secs(10 * 365 * 24 * 3600));
            }
        }
    }
}

/// Not measured there yet.
#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    use std::time::Duration;

    use odysync_core::error::Result;

    use super::super::StartupItem;
    use super::Process;

    pub(super) fn sign_in() -> Option<(u64, Duration)> {
        None
    }

    pub(super) fn processes() -> Result<Vec<Process>> {
        Ok(Vec::new())
    }

    pub(super) fn shared_folders() -> Vec<PathBuf> {
        Vec::new()
    }

    pub(super) fn program_of(_item: &StartupItem) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(cpu_ms: u64) -> Cost {
        Cost {
            cpu_ms,
            read_bytes: cpu_ms * 10,
            private_bytes: cpu_ms * 100,
        }
    }

    // Windows paths, which only Windows takes apart.
    #[cfg(windows)]
    #[test]
    fn a_program_is_measured_with_everything_from_its_folder() {
        let process = |program: &str, cpu_ms| Process {
            program: program.into(),
            cost: cost(cpu_ms),
        };
        let running = [
            process(r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe", 100),
            process(r"c:\users\x\appdata\local\discord\app-1.0\discord.exe", 20),
            process(r"C:\Users\x\AppData\Local\DiscordCanary\Discord.exe", 7),
            process(r"C:\Windows\System32\SecurityHealthSystray.exe", 3),
            process(r"C:\Windows\System32\cmd.exe", 5),
            process(r"C:\Windows\explorer.exe", 9),
            process(r"D:\tool.exe", 11),
            process(r"D:\Games\game.exe", 1000),
        ];
        let shared = [r"C:\Windows\System32", r"D:\"].map(PathBuf::from);
        let cpu = |program: &str| cost_of(Path::new(program), &running, &shared).map(|c| c.cpu_ms);
        assert_eq!(
            cpu(r"C:\Users\x\AppData\Local\Discord\Update.exe"),
            Some(120)
        );
        assert_eq!(
            cpu(r"C:\Windows\system32\SecurityHealthSystray.exe"),
            Some(3)
        );
        assert_eq!(cpu(r"D:\tool.exe"), Some(11));
        assert_eq!(
            cpu(r"C:\Windows\System32\cmd.exe"),
            None,
            "runs other things"
        );
        assert_eq!(cpu(r"C:\Program Files\Gone\gone.exe"), None);
    }

    #[test]
    fn the_median_of_the_last_five_counts() {
        let mut record = Record::default();
        for (sign_in, cpu) in [9000, 10, 30, 20, 50, 40].into_iter().enumerate() {
            record.add(
                sign_in as u64 + 1,
                vec![("a".into(), Some(cost(cpu))), ("b".into(), None)],
            );
        }
        assert_eq!(record.sign_in, 6);
        assert_eq!(record.entries["a"].len(), KEPT);
        let shown = median(&record.entries["a"]).unwrap();
        assert_eq!((shown.cost, shown.samples), (cost(30), 5));
        assert!(!record.entries.contains_key("b"));

        // Off this time: what is known stays. Gone: it goes too.
        record.add(7, vec![("a".into(), None)]);
        assert_eq!(record.entries["a"].len(), KEPT);
        record.add(8, Vec::new());
        assert!(record.entries.is_empty());
    }

    #[test]
    fn it_waits_for_its_time_and_not_for_the_next() {
        let secs = Duration::from_secs;
        assert_eq!(wait_for(secs(20)), Some(secs(160)));
        assert_eq!(wait_for(secs(200)), Some(secs(0)));
        assert_eq!(wait_for(secs(3600)), None);
    }

    #[test]
    fn a_record_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("cost.json");
        let mut record = Record::default();
        record.add(4, vec![("a".into(), Some(cost(1)))]);
        record.save(&path).unwrap();
        let read = Record::load(&path);
        assert_eq!((read.sign_in, read.entries), (4, record.entries));
        std::fs::write(&path, "{").unwrap();
        assert!(Record::load(&path).entries.is_empty());
    }
}
