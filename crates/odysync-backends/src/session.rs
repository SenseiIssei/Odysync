//! Who sits in front of this computer.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, LookupAccountNameW, PSID, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTS_INFO_CLASS, WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW,
    WTSUserName,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

/// Whether this process runs as the user who is signed in. A user without
/// administrator rights starts it as somebody else to get them, and then
/// "the current user" is that one. False also when Windows does not say.
pub(crate) fn is_of_signed_in_user() -> bool {
    signed_in()
        .zip(own())
        // SAFETY: both buffers hold what Windows wrote, and live here.
        .is_some_and(|(theirs, own)| unsafe {
            let own = &*own.as_ptr().cast::<TOKEN_USER>();
            EqualSid(PSID(theirs.as_ptr().cast_mut().cast()), own.User.Sid).is_ok()
        })
}

/// The identifier of the user of this session, aligned for a `SID`.
fn signed_in() -> Option<[u64; 9]> {
    let account = HSTRING::from(format!("{}\\{}", ask(WTSDomainName)?, ask(WTSUserName)?));
    let mut sid = [0u64; 9];
    let mut size = size_of_val(&sid) as u32;
    let mut domain = [0u16; 256];
    let mut length = domain.len() as u32;
    let mut kind = SID_NAME_USE::default();
    // SAFETY: a terminated string, and buffers as large as Windows is told.
    unsafe {
        LookupAccountNameW(
            None,
            &account,
            Some(PSID(sid.as_mut_ptr().cast())),
            &mut size,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut length,
            &mut kind,
        )
        .ok()?;
    }
    Some(sid)
}

fn ask(what: WTS_INFO_CLASS) -> Option<String> {
    let mut data = PWSTR::null();
    let mut length = 0;
    // SAFETY: Windows allocates a terminated string, read once and freed once.
    let text = unsafe {
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, what, &mut data, &mut length)
            .ok()?;
        let text = data.to_string();
        WTSFreeMemory(data.as_ptr().cast());
        text.ok()?
    };
    (!text.is_empty()).then_some(text)
}

/// A `TOKEN_USER` with its identifier, aligned for it. It points into itself,
/// so it must not move: the numbers stay where they are on the heap.
fn own() -> Option<Vec<u64>> {
    let mut buffer = vec![0u64; 32];
    // SAFETY: the handle is closed again, and the buffer is as large as
    // Windows is told.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let answer = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer[..]) as u32,
            &mut 0,
        );
        _ = CloseHandle(token);
        answer.ok()?;
    }
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever runs the tests in a window of their own is signed in there.
    #[test]
    fn the_user_in_front_of_the_computer_is_recognised() {
        let me = std::env::var("USERNAME").unwrap_or_default();
        let is_me = ask(WTSUserName).is_some_and(|name| name.eq_ignore_ascii_case(&me));
        assert_eq!(is_of_signed_in_user(), is_me);
    }
}
