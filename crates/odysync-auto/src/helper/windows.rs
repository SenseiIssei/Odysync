//! The pipe, who is at its other end, and how the helper is started.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::ExitCode;
use std::time::Duration;

use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_PIPE_BUSY, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use odysync_backends::direct::catalog::Catalog;
use odysync_backends::direct::fresh::{FreshBackend, machine_installs};
use odysync_backends::direct::{DirectBackend, machine_candidates};
use odysync_core::protected::{ANY_CHANGE, REPLACE, only_administrators_have};

use super::call::NotStarted;
use super::serve::{Served, Sources, serve};

/// The word that makes `odysync-background` a helper.
pub const COMMAND: &str = "helper";

/// How long a helper has to connect after Windows has started it, and how
/// long it tries when somebody else holds the line.
const CONNECT_LIMIT: Duration = Duration::from_secs(30);
const BUSY_LIMIT: Duration = Duration::from_secs(10);

/// The name of one conversation: 32 hexadecimal digits nobody can guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    pub fn random() -> std::io::Result<Self> {
        let mut bytes = [0u8; 16];
        // SAFETY: Windows fills the buffer it is given.
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
        Ok(Self(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }

    fn parse(text: &OsStr) -> Option<Self> {
        let text = text.to_str()?;
        let digit = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        (text.len() == 32 && text.bytes().all(digit)).then(|| Self(text.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn pipe(&self) -> String {
        format!(r"\\.\pipe\odysync-{}", self.0)
    }
}

/// `helper <name>` and nothing else.
fn arguments(mut args: impl Iterator<Item = OsString>) -> Option<Name> {
    if args.next()? != COMMAND {
        return None;
    }
    let name = Name::parse(&args.next()?)?;
    args.next().is_none().then_some(name)
}

// ── The helper ───────────────────────────────────────────────────────────────

/// The exit code of a helper that was started without administrator rights.
pub const NO_RIGHTS: u8 = 6;

/// The helper from its start to its end. `args` are all of the program's.
///
/// To be called before the program has started a thread.
pub fn main(args: impl Iterator<Item = OsString>) -> ExitCode {
    // Libraries come from Windows' own directory: not from the current one,
    // and not from `PATH`, which every program of the user can change.
    // SAFETY: a setting of this process.
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
        return ExitCode::from(3);
    }
    let Some(name) = arguments(args) else {
        return ExitCode::from(2);
    };
    if !odysync_core::platform::is_elevated() {
        return ExitCode::from(NO_RIGHTS);
    }
    // The variables come from the user who started the app.
    // SAFETY: this is the only thread so far.
    if unsafe { odysync_core::clean_env::enter() }.is_err() {
        return ExitCode::from(3);
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return ExitCode::from(3);
    };
    runtime.block_on(async {
        let Ok(pipe) = connect(&name).await else {
            return ExitCode::from(3);
        };
        if !is_own_app(&pipe) {
            return ExitCode::from(4);
        }
        let catalog = Catalog::embedded();
        let served = serve(
            pipe,
            |id| catalog.find_install_id(id).is_some(),
            |fresh, asked| async move {
                if fresh {
                    machine_installs(&asked).await
                } else {
                    machine_candidates(&asked).await
                }
            },
            Sources {
                update: &DirectBackend::new(),
                fresh: &FreshBackend::new(),
            },
            odysync_core::platform::is_elevated(),
        )
        .await;
        match served {
            Served::Done => ExitCode::SUCCESS,
            Served::Refused => ExitCode::from(2),
            Served::Abandoned => ExitCode::from(5),
        }
    })
}

/// The other end learns who the helper is, and cannot act in its name.
async fn connect(name: &Name) -> std::io::Result<NamedPipeClient> {
    let started = tokio::time::Instant::now();
    loop {
        match ClientOptions::new()
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(name.pipe())
        {
            // Somebody else got in first and is about to be turned away.
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32)
                    && started.elapsed() < BUSY_LIMIT =>
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            other => return other,
        }
    }
}

/// Whether the pipe belongs to a program of this Odysync, in the session of
/// this helper. Those lie in a directory only administrators can write to, see
/// [`replaceable`], so a program somebody just dropped somewhere is refused.
fn is_own_app(pipe: &NamedPipeClient) -> bool {
    let mut id = 0;
    // SAFETY: the handle is open, and `id` outlives the call.
    if unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut id) }.is_err() {
        return false;
    }
    let own = std::process::id();
    let (Some(app), Some(helper)) = (program_of(id), program_of(own)) else {
        return false;
    };
    let same_session = session_of(id).is_some_and(|s| session_of(own) == Some(s));
    same_session && helper.parent().is_some_and(|dir| is_below(&app, dir))
}

fn is_below(program: &Path, dir: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(program).starts_with(lower(dir))
}

fn session_of(process: u32) -> Option<u32> {
    let mut session = 0;
    // SAFETY: `session` outlives the call.
    unsafe { ProcessIdToSessionId(process, &mut session) }.ok()?;
    Some(session)
}

/// The program a process runs, as Windows knows it.
fn program_of(process: u32) -> Option<PathBuf> {
    let mut path = vec![0u16; 32 * 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is closed below, and Windows is told how long the
    // buffer is.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let answer = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        _ = CloseHandle(handle);
        answer.ok()?;
    }
    Some(OsString::from_wide(&path[..length as usize]).into())
}

// ── The app ──────────────────────────────────────────────────────────────────

/// The app's end of the line, before anybody is at the other.
pub struct Listener {
    pipe: NamedPipeServer,
}

impl Listener {
    /// Only this user and administrators can open the pipe, only from this
    /// computer, and only one at a time. An administrator because the user may
    /// have to name one to Windows. Fails when somebody has the name already.
    pub fn new(name: &Name) -> odysync_core::Result<Self> {
        // The text of the identifier comes first; names follow it.
        let me = crate::task::me()?.into_iter().next().unwrap_or_default();
        let sddl = HSTRING::from(format!("D:P(A;;GRGW;;;{me})(A;;GRGW;;;BA)"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: every pointer is to a live local; the descriptor Windows
        // allocates is released after the pipe has been made.
        let pipe = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
            .map_err(std::io::Error::from)?;
            let mut attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            };
            let pipe = ServerOptions::new()
                .first_pipe_instance(true)
                .max_instances(1)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name.pipe(), (&raw mut attributes).cast());
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
            pipe?
        };
        Ok(Self { pipe })
    }

    /// Wait for the process that was started, and turn away everybody else.
    pub async fn accept(self, helper: u32) -> Result<NamedPipeServer, NotStarted> {
        let failed = |e: std::io::Error| NotStarted::Failed(e.to_string());
        let wait = async {
            loop {
                self.pipe.connect().await.map_err(failed)?;
                let mut id = 0;
                // SAFETY: the handle is open, and `id` outlives the call.
                let asked = unsafe {
                    GetNamedPipeClientProcessId(HANDLE(self.pipe.as_raw_handle()), &mut id)
                };
                if asked.is_ok() && id == helper {
                    return Ok(());
                }
                tracing::warn!(process = id, "another program tried to talk to the app");
                self.pipe.disconnect().map_err(failed)?;
            }
        };
        match tokio::time::timeout(CONNECT_LIMIT, wait).await {
            Ok(done) => done.map(|()| self.pipe),
            Err(_) => Err(NotStarted::Failed("it did not answer".into())),
        }
    }
}

/// Start `program` as a helper with administrator rights and connect to it.
/// Windows asks the user first.
pub async fn start(program: &Path) -> Result<NamedPipeServer, NotStarted> {
    if replaceable(program) {
        let en = "it lies in a folder other programs can write to";
        return Err(NotStarted::Failed(en.into()));
    }
    let failed = |e: String| NotStarted::Failed(e);
    let name = Name::random().map_err(|e| failed(e.to_string()))?;
    let listener = Listener::new(&name).map_err(|e| failed(e.to_string()))?;
    let program = program.to_path_buf();
    // Windows only answers once the user has.
    let (id, process) = tokio::task::spawn_blocking(move || run_elevated(&program, &name))
        .await
        .map_err(|e| failed(e.to_string()))??;
    let pipe = listener.accept(id).await;
    // While it is open, Windows gives the number to no other process.
    drop(process);
    pipe
}

/// The number of the new process, and the process itself.
fn run_elevated(program: &Path, name: &Name) -> Result<(u32, OwnedHandle), NotStarted> {
    let file = HSTRING::from(program.as_os_str());
    let parameters = HSTRING::from(format!("{COMMAND} {}", name.as_str()));
    let directory = HSTRING::from(program.parent().unwrap_or(program).as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: every string lives through the call, and the handle Windows
    // gives is owned by the return value.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                NotStarted::Declined
            } else {
                NotStarted::Failed(e.message())
            });
        }
        if info.hProcess.is_invalid() {
            return Err(NotStarted::Failed("Windows started no process".into()));
        }
        let id = GetProcessId(info.hProcess);
        Ok((id, OwnedHandle::from_raw_handle(info.hProcess.0)))
    }
}

/// Whether anybody but administrators could put something else in the place of
/// `program`, or next to it. Windows' question would then be asked for
/// whatever they put there.
///
/// Asked of the owner and the access list of the program, its folder and
/// every folder above. What cannot be told counts as replaceable, and so does
/// a way that leads through a link or to another computer.
pub fn replaceable(program: &Path) -> bool {
    let on_a_disk = matches!(
        program.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    let linked = |p: &Path| std::fs::symlink_metadata(p).map_or(true, |m| m.is_symlink());
    let Some(dir) = program.parent() else {
        return true;
    };
    !on_a_disk
        || !program.is_absolute()
        || !program.is_file()
        || program.ancestors().any(linked)
        || !only_administrators_have(program, ANY_CHANGE)
        || !only_administrators_have(dir, ANY_CHANGE)
        || !dir
            .ancestors()
            .skip(1)
            .all(|above| only_administrators_have(above, REPLACE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::{
        DACL_SECURITY_INFORMATION, GetTokenInformation, RevertToSelf, SECURITY_IMPERSONATION_LEVEL,
        SecurityIdentification, TOKEN_QUERY, TokenImpersonationLevel,
    };
    use windows::Win32::System::Pipes::ImpersonateNamedPipeClient;
    use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

    const GOOD: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_the_two_arguments_are_understood() {
        let parse = |args: &[&str]| arguments(args.iter().map(Into::into));
        assert_eq!(parse(&["helper", GOOD]).unwrap().as_str(), GOOD);
        let upper = GOOD.to_uppercase();
        let long = format!("{GOOD}0");
        let not_hex = GOOD.replace('f', "g");
        let path = format!(r"..\{}", &GOOD[3..]);
        for wrong in [
            &[][..],
            &["helper"],
            &[GOOD],
            &["helper", GOOD, "x"],
            &["helper", GOOD, "--config", "x"],
            &["helper", "--config", GOOD],
            &["helper", &GOOD[1..]],
            &["helper", &long],
            &["helper", &upper],
            &["helper", &not_hex],
            &["helper", &path],
            &["helper", ""],
            &["Helper", GOOD],
        ] {
            assert_eq!(parse(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn every_name_is_new_and_a_proper_one() {
        let (a, b) = (Name::random().unwrap(), Name::random().unwrap());
        assert_ne!(a, b);
        assert_eq!(Name::parse(OsStr::new(a.as_str())), Some(a));
    }

    /// The access list as Windows reports it.
    fn access_list(pipe: &NamedPipeServer) -> String {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        let mut text = PWSTR::null();
        // SAFETY: an open handle; both allocations are released after copying.
        unsafe {
            GetSecurityInfo(
                HANDLE(pipe.as_raw_handle()),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                Some(&mut descriptor),
            )
            .ok()
            .unwrap();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                None,
            )
            .unwrap();
            let copied = text.to_string().unwrap();
            let _ = LocalFree(Some(HLOCAL(text.0.cast())));
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
            copied
        }
    }

    #[tokio::test]
    async fn the_line_is_for_this_user_and_administrators_only() {
        let name = Name::random().unwrap();
        let listener = Listener::new(&name).unwrap();
        let list = access_list(&listener.pipe);
        let me = &crate::task::me().unwrap()[0];
        assert!(list.starts_with("D:P"), "nothing is inherited: {list}");
        assert_eq!(list.matches("(A;").count(), 2, "{list}");
        assert!(
            list.contains(&format!(";;;{me})")) || list.contains(";;;LA)"),
            "{list}"
        );
        assert!(list.contains(";;;BA)"), "{list}");
        assert!(Listener::new(&name).is_err(), "the name is taken");
    }

    #[tokio::test]
    async fn a_program_that_was_not_started_by_the_app_is_turned_away() {
        let name = Name::random().unwrap();
        let listener = Listener::new(&name).unwrap();
        // This test is the intruder: the app expects another process.
        let mut intruder = connect(&name).await.unwrap();
        let _ = intruder.write_all(b"hello\n").await;
        let read = async {
            let mut nothing = [0; 1];
            intruder.read(&mut nothing).await
        };
        tokio::select! {
            accepted = listener.accept(4) => panic!("accepted: {accepted:?}"),
            answer = read => assert!(!matches!(answer, Ok(1..)), "{answer:?}"),
        }
    }

    #[tokio::test]
    async fn the_app_cannot_act_in_the_name_of_the_helper() {
        let name = Name::random().unwrap();
        let listener = Listener::new(&name).unwrap();
        let mut helper = connect(&name).await.unwrap();
        let mut app = listener.accept(std::process::id()).await.unwrap();
        // Windows wants something read before it lets anybody try.
        helper.write_all(b"x").await.unwrap();
        app.read_exact(&mut [0; 1]).await.unwrap();
        let mut level = SECURITY_IMPERSONATION_LEVEL::default();
        // SAFETY: an open pipe; the thread gets its own identity back, and
        // nothing is awaited in between.
        unsafe {
            ImpersonateNamedPipeClient(HANDLE(app.as_raw_handle())).unwrap();
            let mut token = HANDLE::default();
            let opened = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &mut token);
            RevertToSelf().unwrap();
            opened.unwrap();
            let mut used = 0;
            let asked = GetTokenInformation(
                token,
                TokenImpersonationLevel,
                Some((&raw mut level).cast()),
                size_of_val(&level) as u32,
                &mut used,
            );
            _ = CloseHandle(token);
            asked.unwrap();
        }
        assert_eq!(level, SecurityIdentification);
    }

    #[test]
    fn a_program_others_could_replace_is_not_started_with_rights() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("odysync-background.exe");
        assert!(replaceable(&mine), "it is not even there");
        std::fs::write(&mine, "x").unwrap();
        assert!(replaceable(&mine));
        assert_eq!(
            std::fs::read(&mine).unwrap(),
            b"x",
            "asking changes nothing"
        );
        let system = odysync_core::proc::system_directory().unwrap();
        assert!(!replaceable(&system.join("msiexec.exe")));
        // The way Tauri may spell it.
        let long = format!(r"\\?\{}\msiexec.exe", system.display());
        assert!(!replaceable(Path::new(&long)), "{long}");
        // The same file on ways that are not followed.
        for other in [
            r"\\localhost\C$\Windows\System32\msiexec.exe",
            r"System32\msiexec.exe",
            r"C:System32\msiexec.exe",
        ] {
            assert!(replaceable(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn only_programs_from_its_own_folder_count_as_the_app() {
        let dir = Path::new(r"C:\Program Files\Odysync");
        for (program, own) in [
            (r"C:\Program Files\Odysync\odysync-gui.exe", true),
            (r"c:\program files\ODYSYNC\bin\odysync.exe", true),
            (r"C:\Program Files\Odysync-evil\odysync-gui.exe", false),
            (r"C:\Users\x\Odysync\odysync-gui.exe", false),
        ] {
            assert_eq!(is_below(Path::new(program), dir), own, "{program}");
        }
    }
}
