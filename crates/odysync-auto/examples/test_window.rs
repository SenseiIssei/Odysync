//! A program with a window nobody sees, for `tests/open_programs.rs` and
//! `tests/blocking.rs`.
//!
//! `test_window agree|refuse|question <file> [<used>]`: closes when it is asked to, says
//! no, or says yes and then stays, like one that asks about unsaved work.
//! Windows starts it again with `again`, and then it leaves `file` behind.
//! `used` is a file it keeps open, and which nobody can delete meanwhile. With `family` instead of `agree`, a second
//! process without a window does that, and ends with the first. With `map` it
//! only has `used` in its memory.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::io::Write;
    use windows::Win32::System::Recovery::{
        REGISTER_APPLICATION_RESTART_FLAGS, RegisterApplicationRestart,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, SetTimer, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HSTRING, w};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mode, file, used) = match args.as_slice() {
        [mode, file] => (mode, file, None),
        [mode, file, used] => (mode, file, Some(used)),
        _ => std::process::exit(2),
    };
    if mode == "again" {
        std::fs::write(file, "again").unwrap();
        return;
    }
    let _open = used
        .filter(|_| mode != "family" && mode != "map")
        .map(|used| {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ and FILE_SHARE_WRITE, but not FILE_SHARE_DELETE.
            let mut how = std::fs::OpenOptions::new();
            how.read(true).share_mode(3).open(used).unwrap()
        });
    if let Some(used) = used.filter(|_| mode == "map") {
        map(used);
    }
    if mode == "helper" {
        println!("ready");
        std::io::stdout().flush().unwrap();
        // Until the first process is gone.
        let _ = std::io::stdin().read_line(&mut String::new());
        return;
    }
    let _helper = used.filter(|_| mode == "family").map(|used| {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let mut helper = Command::new(std::env::current_exe().unwrap())
            .args(["helper", file, used])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let said = helper.stdout.take().unwrap();
        std::io::BufReader::new(said).read_line(&mut line).unwrap();
        helper
    });
    let _ = MODE.set(mode.clone());

    let class = WNDCLASSW {
        lpfnWndProc: Some(answer),
        lpszClassName: w!("OdysyncTestWindow"),
        ..Default::default()
    };
    // SAFETY: a window of this program, which is never shown.
    unsafe {
        assert_ne!(RegisterClassW(&class), 0);
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("Odysync test"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        // Never forgotten, whatever becomes of the test.
        SetTimer(Some(window), 1, 120_000, None);
        if mode == "agree" {
            let command = HSTRING::from(format!("again \"{file}\""));
            RegisterApplicationRestart(&command, REGISTER_APPLICATION_RESTART_FLAGS(0)).unwrap();
        }
        println!("ready");
        std::io::stdout().flush().unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

/// Every handle is closed again, and the file is in use all the same.
#[cfg(windows)]
fn map(used: &str) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY,
    };
    let file = std::fs::File::open(used).unwrap();
    // SAFETY: the view is never looked at, and ends with the program.
    unsafe {
        let whole = HANDLE(file.as_raw_handle());
        let section = CreateFileMappingW(whole, None, PAGE_READONLY, 0, 0, None).unwrap();
        assert!(
            !MapViewOfFile(section, FILE_MAP_READ, 0, 0, 0)
                .Value
                .is_null()
        );
        CloseHandle(section).unwrap();
    }
}

#[cfg(windows)]
static MODE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(windows)]
unsafe extern "system" fn answer(
    window: windows::Win32::Foundation::HWND,
    message: u32,
    w: windows::Win32::Foundation::WPARAM,
    l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, PostQuitMessage, WM_CLOSE, WM_DESTROY, WM_QUERYENDSESSION, WM_TIMER,
    };
    let mode = MODE.get().map_or("", String::as_str);
    match (message, mode) {
        (WM_QUERYENDSESSION, "refuse") => LRESULT(0),
        (WM_CLOSE, "refuse" | "question") => LRESULT(0),
        (WM_DESTROY | WM_TIMER, _) => {
            // SAFETY: ends the loop of this thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: passed on as it came.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
