//! Authenticode, asked of Windows directly.
//!
//! `WinVerifyTrust` is what Explorer, SmartScreen and PowerShell's
//! `Get-AuthenticodeSignature` end up in. Calling it here instead of starting
//! PowerShell saves a process per installer, and it closes a way in: a .NET
//! program loads whatever profiler the environment names, and the environment
//! of an elevated process comes from the user's own registry.
//!
//! Two kinds of signature count, as they do for Windows: one inside the file,
//! and one in a catalog that lists the file's hash (most of Windows itself).
//! A file with a signature of its own is judged by that one alone. If it is
//! broken, no catalog can make up for it.
//!
//! Windows also accepts root certificates that only the current user trusts.
//! Those are no basis for software that is installed with administrator rights,
//! so every chain has to be trusted by the computer as well.
//!
//! Whatever cannot be decided is [`SignatureStatus::Invalid`], never valid.
//! That includes not being able to ask whether a certificate was revoked.

use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr;

use windows::Win32::Foundation::{
    CERT_E_CHAINING, CERT_E_EXPIRED, CERT_E_REVOCATION_FAILURE, CERT_E_REVOKED,
    CERT_E_UNTRUSTEDROOT, CRYPT_E_REVOCATION_OFFLINE, CRYPT_E_REVOKED, FILETIME, HANDLE, HWND,
    TRUST_E_BAD_DIGEST, TRUST_E_EXPLICIT_DISTRUST, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN,
    TRUST_E_SUBJECT_FORM_UNKNOWN,
};
use windows::Win32::Security::Cryptography::Catalog::{
    CATALOG_INFO, CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2,
    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext,
    CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext,
};
use windows::Win32::Security::Cryptography::{
    CERT_CHAIN_PARA, CERT_CONTEXT, CERT_NAME_STR_REVERSE_FLAG, CERT_OPEN_STORE_FLAGS,
    CERT_QUERY_ENCODING_TYPE, CERT_STORE_ADD_ALWAYS, CERT_STORE_PROV_MEMORY, CERT_STRING_TYPE,
    CERT_USAGE_MATCH, CERT_X500_NAME_STR, CTL_USAGE, CertAddCertificateContextToStore,
    CertCloseStore, CertCreateCertificateContext, CertFreeCertificateChain,
    CertFreeCertificateContext, CertGetCertificateChain, CertNameToStrW, CertOpenStore,
    HCERTCHAINENGINE, USAGE_MATCH_TYPE_AND, X509_ASN_ENCODING, szOID_PKIX_KP_CODE_SIGNING,
    szOID_PKIX_KP_SERVER_AUTH, szOID_PKIX_KP_TIMESTAMP_SIGNING,
};
use windows::Win32::Security::WinTrust::{
    CRYPT_PROVIDER_SGNR, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA,
    WINTRUST_DATA_0, WINTRUST_DATA_UNION_CHOICE, WINTRUST_FILE_INFO, WTD_CHOICE_CATALOG,
    WTD_CHOICE_FILE, WTD_DISABLE_MD2_MD4, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
    WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::core::{GUID, HRESULT, PCSTR, PCWSTR, PSTR, w};

use odysync_core::Said;

use crate::SignatureStatus;

/// `DRIVER_ACTION_VERIFY`: the catalog database Windows keeps its own in. Only
/// administrators can add to it.
const SYSTEM_CATALOGS: GUID = GUID::from_u128(0xf750e6c3_38ee_11d1_85e5_00c04fc295ee);

/// Check the signature of `path`. Blocks, and may ask the certificate's issuer
/// over the network whether it was revoked.
pub fn check(path: &Path) -> SignatureStatus {
    // One handle for everything below, so that all of it is about one file.
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) => {
            return invalid(
                Said::new(
                    "signature.unreadable",
                    "the file could not be read: {detail}",
                )
                .with("detail", e.to_string()),
            );
        }
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    match embedded(&file, &wide, accepted) {
        SignatureStatus::Unsigned => from_catalog(&file, &wide, accepted),
        decided => decided,
    }
}

fn invalid(detail: Said) -> SignatureStatus {
    SignatureStatus::Invalid { detail }
}

/// The catalogs could not be asked, so nobody knows.
fn no_catalogs(e: &windows::core::Error) -> SignatureStatus {
    let en = "the signature catalogs could not be searched: {detail}";
    invalid(Said::new("signature.catalogs", en).with("detail", e.to_string()))
}

/// The signature inside the file.
fn embedded(file: &File, path: &[u16], judge: Judge) -> SignatureStatus {
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        hFile: HANDLE(file.as_raw_handle()),
        ..Default::default()
    };
    // SAFETY: `info`, `path` and `file` outlive the call.
    unsafe { ask(WTD_CHOICE_FILE, WINTRUST_DATA_0 { pFile: &mut info }, judge) }
}

/// A signature in one of Windows' own catalogs that covers this file's hash.
fn from_catalog(file: &File, path: &[u16], judge: Judge) -> SignatureStatus {
    struct Admin(isize);
    impl Drop for Admin {
        fn drop(&mut self) {
            // SAFETY: acquired below and released once.
            unsafe { _ = CryptCATAdminReleaseContext(self.0, 0) };
        }
    }

    let handle = HANDLE(file.as_raw_handle());
    let mut admin = Admin(0);
    let mut hash = [0u8; 64];
    let mut len = hash.len() as u32;
    // SAFETY: every pointer is to a live local, and `len` is the size of `hash`.
    let hashed = unsafe {
        CryptCATAdminAcquireContext2(
            &mut admin.0,
            Some(&SYSTEM_CATALOGS),
            w!("SHA256"),
            None,
            None,
        )
        .and_then(|()| {
            CryptCATAdminCalcHashFromFileHandle2(
                admin.0,
                handle,
                &mut len,
                Some(hash.as_mut_ptr()),
                None,
            )
        })
    };
    if let Err(e) = hashed {
        return no_catalogs(&e);
    }
    let hash = &mut hash[..len as usize];
    // The name a catalog lists a file under is its hash in upper case.
    let tag: Vec<u16> = hash
        .iter()
        .flat_map(|b| format!("{b:02X}").into_bytes())
        .map(u16::from)
        .chain([0])
        .collect();

    let mut answer = SignatureStatus::Unsigned;
    // SAFETY: the context is released by the next search, or below when the
    // loop ends early.
    let mut found = unsafe { CryptCATAdminEnumCatalogFromHash(admin.0, hash, None, None) };
    while found != 0 {
        let mut catalog = CATALOG_INFO {
            cbStruct: size_of::<CATALOG_INFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `found` is a live context, `catalog` has its size set.
        answer = match unsafe { CryptCATCatalogInfoFromContext(found, &mut catalog, 0) } {
            Err(e) => no_catalogs(&e),
            Ok(()) => {
                let mut info = WINTRUST_CATALOG_INFO {
                    cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
                    pcwszCatalogFilePath: PCWSTR(catalog.wszCatalogFile.as_ptr()),
                    pcwszMemberTag: PCWSTR(tag.as_ptr()),
                    pcwszMemberFilePath: PCWSTR(path.as_ptr()),
                    hMemberFile: handle,
                    pbCalculatedFileHash: hash.as_mut_ptr(),
                    cbCalculatedFileHash: hash.len() as u32,
                    hCatAdmin: admin.0,
                    ..Default::default()
                };
                // SAFETY: everything `info` points to outlives the call.
                unsafe {
                    ask(
                        WTD_CHOICE_CATALOG,
                        WINTRUST_DATA_0 {
                            pCatalog: &mut info,
                        },
                        judge,
                    )
                }
            }
        };
        // SAFETY: `found` is live; the search releases the one it is given.
        unsafe {
            if matches!(answer, SignatureStatus::Valid { .. }) {
                _ = CryptCATAdminReleaseCatalogContext(admin.0, found, 0);
                break;
            }
            let mut previous = found;
            found = CryptCATAdminEnumCatalogFromHash(admin.0, hash, None, Some(&mut previous));
        }
    }
    answer
}

/// One question to `WinVerifyTrust`, with the signer read from its own answer.
///
/// The name comes from the certificate that was verified, not from a second
/// look at the file, which could find another one.
///
/// # Safety
/// `subject` must be the variant `choice` names and point to live data.
unsafe fn ask(
    choice: WINTRUST_DATA_UNION_CHOICE,
    subject: WINTRUST_DATA_0,
    judge: Judge,
) -> SignatureStatus {
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: choice,
        Anonymous: subject,
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | WTD_DISABLE_MD2_MD4,
        ..Default::default()
    };
    // No window, and nobody to ask.
    let nobody = HWND(ptr::without_provenance_mut(usize::MAX));

    // SAFETY: `data` is complete and its subject is live. The state it returns
    // is read before it is closed, and closed exactly once.
    unsafe {
        let code = WinVerifyTrust(nobody, &mut action, ptr::from_mut(&mut data).cast());
        // Before anything else can overwrite it.
        let reason = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        let status = if code == 0 {
            judge(data.hWVTStateData)
        } else {
            refusal(HRESULT(code), HRESULT(reason))
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(nobody, &mut action, ptr::from_mut(&mut data).cast());
        status
    }
}

/// What to make of a verification that Windows says succeeded.
///
/// # Safety
/// The handle must be the state of that verification, not closed yet.
type Judge = unsafe fn(HANDLE) -> SignatureStatus;

/// The computer has to trust the signer too, and the signer has to have a name.
///
/// # Safety
/// As for [`Judge`].
unsafe fn accepted(state: HANDLE) -> SignatureStatus {
    // SAFETY: passed on from the caller.
    unsafe {
        if trusted_by_computer(state) {
            named(state)
        } else {
            refusal(CERT_E_UNTRUSTEDROOT, CERT_E_UNTRUSTEDROOT)
        }
    }
}

/// # Safety
/// As for [`Judge`].
unsafe fn named(state: HANDLE) -> SignatureStatus {
    // SAFETY: passed on from the caller.
    match unsafe { signer(state) } {
        Some(subject) => SignatureStatus::Valid { subject },
        None => invalid(Said::new(
            "signature.noSigner",
            "the signature names no signer",
        )),
    }
}

/// Whether the certificates behind a signature, and behind its timestamps,
/// lead to roots this computer trusts for that purpose.
///
/// # Safety
/// As for [`Judge`].
unsafe fn trusted_by_computer(state: HANDLE) -> bool {
    // SAFETY: each pointer is checked before it is followed, and all of them
    // belong to `state`.
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return false;
        }
        let Some(signer) = WTHelperGetProvSignerFromChain(provider, 0, false, 0).as_ref() else {
            return false;
        };
        let stamps = match signer.csCounterSigners {
            0 => &[][..],
            _ if signer.pasCounterSigners.is_null() => return false,
            n => std::slice::from_raw_parts(signer.pasCounterSigners, n as usize),
        };
        let trusted = |signer: &CRYPT_PROVIDER_SGNR, purpose| {
            if signer.csCertChain == 0 || signer.pasCertChain.is_null() {
                return false;
            }
            let chain =
                std::slice::from_raw_parts(signer.pasCertChain, signer.csCertChain as usize);
            let certificates: Vec<_> = chain.iter().map(|c| c.pCert).collect();
            computer_trusts(&certificates, &signer.sftVerifyAsOf, purpose)
        };
        trusted(signer, szOID_PKIX_KP_CODE_SIGNING)
            && stamps
                .iter()
                .all(|s| trusted(s, szOID_PKIX_KP_TIMESTAMP_SIGNING))
    }
}

/// Build the chain of the first of `certificates` again, the way the computer
/// itself would: with its own roots and none of the user's. Windows fetches a
/// root it knows but has not stored yet, as it always does.
///
/// The others only help to find the way. Whether one was revoked has been
/// answered before, by the question this one follows.
///
/// # Safety
/// The certificates must be null or alive.
unsafe fn computer_trusts(
    certificates: &[*const CERT_CONTEXT],
    at: &FILETIME,
    purpose: PCSTR,
) -> bool {
    /// `HCCE_LOCAL_MACHINE`
    const COMPUTER: usize = 1;

    let Some(&first) = certificates.first() else {
        return false;
    };
    if certificates.iter().any(|c| c.is_null()) {
        return false;
    }
    // SAFETY: `first` is alive, every other pointer is to a live local, and
    // what Windows allocates is released once.
    unsafe {
        let Ok(store) = CertOpenStore(
            CERT_STORE_PROV_MEMORY,
            CERT_QUERY_ENCODING_TYPE(0),
            None,
            CERT_OPEN_STORE_FLAGS(0),
            None,
        ) else {
            return false;
        };
        let known = certificates.iter().all(|&c| {
            CertAddCertificateContextToStore(Some(store), c, CERT_STORE_ADD_ALWAYS, None).is_ok()
        });
        let mut purposes = [PSTR(purpose.0.cast_mut())];
        let wanted = CERT_CHAIN_PARA {
            cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
            RequestedUsage: CERT_USAGE_MATCH {
                dwType: USAGE_MATCH_TYPE_AND,
                Usage: CTL_USAGE {
                    cUsageIdentifier: 1,
                    rgpszUsageIdentifier: purposes.as_mut_ptr(),
                },
            },
            ..Default::default()
        };
        let mut chain = ptr::null_mut();
        let built = known
            && CertGetCertificateChain(
                Some(HCERTCHAINENGINE(ptr::without_provenance_mut(COMPUTER))),
                first,
                Some(at),
                Some(store),
                &wanted,
                0,
                None,
                &mut chain,
            )
            .is_ok();
        let trusted = built
            && chain
                .as_ref()
                .is_some_and(|c| c.TrustStatus.dwErrorStatus == 0);
        if !chain.is_null() {
            CertFreeCertificateChain(chain);
        }
        _ = CertCloseStore(Some(store), 0);
        trusted
    }
}

/// Whether the computer, without the user's own roots, trusts a server that
/// shows these certificates (DER), its own first.
///
/// Says nothing about the server's name or about revocation.
pub fn computer_trusts_server(certificates: &[&[u8]]) -> bool {
    let Ok(since_1970) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return false;
    };
    // Windows counts steps of 100 ns, from 1601 on.
    let now = (since_1970.as_nanos() / 100) as u64 + 116_444_736_000_000_000;
    let now = FILETIME {
        dwLowDateTime: now as u32,
        dwHighDateTime: (now >> 32) as u32,
    };
    // SAFETY: Windows copies the bytes. Each context lives until it is
    // released, once, after it was used. A certificate that cannot be read is
    // null, which is refused.
    unsafe {
        let contexts: Vec<_> = certificates
            .iter()
            .map(|der| CertCreateCertificateContext(X509_ASN_ENCODING, der).cast_const())
            .collect();
        let trusted = computer_trusts(&contexts, &now, szOID_PKIX_KP_SERVER_AUTH);
        for context in contexts {
            if !context.is_null() {
                _ = CertFreeCertificateContext(Some(context));
            }
        }
        trusted
    }
}

/// What a refusal means.
///
/// "No signature" is also the answer when there is one that could not be read
/// or that a policy forbids; only the reason tells them apart.
fn refusal(code: HRESULT, reason: HRESULT) -> SignatureStatus {
    const NOT_SIGNED: [HRESULT; 3] = [
        TRUST_E_NOSIGNATURE,
        TRUST_E_SUBJECT_FORM_UNKNOWN,
        TRUST_E_PROVIDER_UNKNOWN,
    ];
    if NOT_SIGNED.contains(&code) {
        return if code != TRUST_E_NOSIGNATURE || NOT_SIGNED.contains(&reason) {
            SignatureStatus::Unsigned
        } else {
            let en = "a signature that Windows does not accept ({code})";
            invalid(Said::new("signature.notAccepted", en).with("code", hex(reason)))
        };
    }
    let (id, en) = match code {
        TRUST_E_BAD_DIGEST => (
            "signature.changed",
            "the file was changed after it was signed ({code})",
        ),
        CERT_E_REVOKED | CRYPT_E_REVOKED => (
            "signature.revoked",
            "the signer's certificate was revoked ({code})",
        ),
        CERT_E_REVOCATION_FAILURE | CRYPT_E_REVOCATION_OFFLINE => (
            "signature.revocationUnknown",
            "whether the signer's certificate was revoked could not be checked ({code})",
        ),
        CERT_E_EXPIRED => (
            "signature.expired",
            "the signer's certificate has expired ({code})",
        ),
        CERT_E_UNTRUSTEDROOT | CERT_E_CHAINING => (
            "signature.untrusted",
            "the signer's certificate is not trusted ({code})",
        ),
        TRUST_E_EXPLICIT_DISTRUST => (
            "signature.blocked",
            "the signer is blocked on this computer ({code})",
        ),
        _ => ("signature.refused", "the system refused it: {detail}"),
    };
    let said = Said::new(id, en);
    invalid(if id == "signature.refused" {
        said.with("detail", hex(code))
    } else {
        said.with("code", hex(code))
    })
}

fn hex(code: HRESULT) -> String {
    format!("{:#010X}", code.0)
}

/// The subject of the certificate the file was signed with, spelled the way
/// .NET and PowerShell spell it, which is how the catalog's signers were read.
///
/// # Safety
/// `state` must come from a successful verification that is not closed yet.
unsafe fn signer(state: HANDLE) -> Option<String> {
    // SAFETY: each pointer is checked before it is followed, and all of them
    // belong to `state`.
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0).as_ref()?;
        if signer.csCertChain == 0 {
            return None;
        }
        let certificate = signer.pasCertChain.as_ref()?.pCert.as_ref()?;
        let name = &certificate.pCertInfo.as_ref()?.Subject;
        let style = CERT_STRING_TYPE(CERT_X500_NAME_STR.0 | CERT_NAME_STR_REVERSE_FLAG);
        let len = CertNameToStrW(X509_ASN_ENCODING, name, style, None) as usize;
        let mut text = vec![0u16; len];
        let written = CertNameToStrW(X509_ASN_ENCODING, name, style, Some(&mut text)) as usize;
        // Both counts include the terminating zero.
        let text = String::from_utf16(text.get(..written.checked_sub(1)?)?).ok()?;
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Security::Cryptography::{
        CertCreateCertificateContext, CertFreeCertificateContext,
    };
    use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    fn own_signature(path: &Path) -> SignatureStatus {
        embedded(&File::open(path).unwrap(), &wide(path), accepted)
    }

    /// The certificate `der`, as the only one of its chain, now.
    fn computer_trusts_alone(der: &[u8]) -> bool {
        // SAFETY: the context lives until it is freed.
        unsafe {
            let certificate = CertCreateCertificateContext(X509_ASN_ENCODING, der);
            assert!(!certificate.is_null());
            let now = GetSystemTimeAsFileTime();
            let trusted = computer_trusts(&[certificate], &now, szOID_PKIX_KP_CODE_SIGNING);
            _ = CertFreeCertificateContext(Some(certificate));
            trusted
        }
    }

    #[test]
    fn a_root_the_computer_does_not_know_is_not_trusted() {
        let der = include_bytes!("../tests/data/root-nobody-trusts.der");
        assert!(!computer_trusts_alone(der));
        // SAFETY: no pointer is followed.
        unsafe {
            let now = FILETIME::default();
            assert!(!computer_trusts(&[], &now, szOID_PKIX_KP_CODE_SIGNING));
            assert!(!computer_trusts(
                &[ptr::null()],
                &now,
                szOID_PKIX_KP_CODE_SIGNING
            ));
        }
    }

    /// Every program Windows accepts here is accepted still: signed in the file
    /// or in a catalog, with and without a timestamp, expired since or not.
    /// `ODYSYNC_SIGNED` names more folders to look in.
    #[test]
    fn what_the_computer_trusts_keeps_its_signature() {
        let more = std::env::var_os("ODYSYNC_SIGNED").unwrap_or_default();
        let mut files = vec![signed_itself(), in_a_catalog(), system32("notepad.exe")];
        let mut folders: Vec<_> = std::env::split_paths(&more).collect();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                match entry.file_type() {
                    Ok(t) if t.is_dir() => folders.push(path),
                    Ok(t) if t.is_file() && path.extension().is_some_and(|e| e == "exe") => {
                        files.push(path);
                    }
                    _ => {}
                }
            }
        }
        let mut lost = Vec::new();
        let mut kept = 0;
        for path in files {
            let Ok(file) = File::open(&path) else {
                continue;
            };
            let wide = wide(&path);
            let ask = |judge: Judge| match embedded(&file, &wide, judge) {
                SignatureStatus::Unsigned => from_catalog(&file, &wide, judge),
                decided => decided,
            };
            if matches!(ask(named), SignatureStatus::Valid { .. }) {
                match ask(accepted) {
                    SignatureStatus::Valid { .. } => kept += 1,
                    // The issuer can be out of reach the second time.
                    SignatureStatus::Invalid { detail }
                        if detail.id == "signature.revocationUnknown" => {}
                    other => lost.push((path, other)),
                }
            }
        }
        println!("{kept} signatures kept");
        assert!(kept >= 3);
        assert!(lost.is_empty(), "{} lost: {lost:#?}", lost.len());
    }

    #[test]
    fn a_server_nobody_vouches_for_is_not_trusted() {
        let unknown = include_bytes!("../tests/data/root-nobody-trusts.der");
        assert!(!computer_trusts_server(&[unknown]));
        assert!(!computer_trusts_server(&[]));
        assert!(!computer_trusts_server(&[b"no certificate"]));
        assert!(!computer_trusts_server(&[unknown, b"no certificate"]));
    }

    /// `.github/scripts/user-root-test.ps1` makes a certificate whose root only the user
    /// trusts, and signs a program with it. For machines that are thrown away.
    #[test]
    #[ignore = "needs a changed certificate store"]
    fn a_root_only_the_user_trusts_is_not_enough() {
        let path = PathBuf::from(std::env::var_os("ODYSYNC_USER_SIGNED").unwrap());
        let file = File::open(&path).unwrap();
        // Or the refusal below would prove nothing.
        let windows = embedded(&file, &wide(&path), named);
        assert!(
            matches!(windows, SignatureStatus::Valid { .. }),
            "{windows:?}"
        );
        match check(&path) {
            SignatureStatus::Invalid { detail } => assert_eq!(detail.id, "signature.untrusted"),
            other => panic!("{other:?}"),
        }
    }

    fn system32(name: &str) -> PathBuf {
        odysync_core::proc::system_directory()
            .expect("System32")
            .join(name)
    }

    /// Part of Windows, signed through a catalog only.
    fn in_a_catalog() -> PathBuf {
        system32("msiexec.exe")
    }

    /// Part of Windows with a signature of its own, besides the catalog's.
    fn signed_itself() -> PathBuf {
        system32("services.exe")
    }

    fn copy_with_a_changed_byte(source: &Path, dir: &Path) -> PathBuf {
        let mut bytes = std::fs::read(source).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xFF;
        let copy = dir.join("changed.exe");
        std::fs::write(&copy, bytes).unwrap();
        copy
    }

    fn subject(status: SignatureStatus) -> String {
        match status {
            SignatureStatus::Valid { subject } => subject,
            other => panic!("not valid: {other:?}"),
        }
    }

    #[test]
    fn a_signature_inside_the_file_is_verified_and_names_its_signer() {
        let file = signed_itself();
        let name = subject(own_signature(&file));
        assert!(name.contains("O=Microsoft Corporation"), "{name}");
        assert_eq!(subject(check(&file)), name);
    }

    #[test]
    fn a_file_listed_in_a_windows_catalog_is_verified_wherever_it_lies() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("a copy with späces.exe");
        std::fs::copy(in_a_catalog(), &copy).unwrap();
        assert_eq!(own_signature(&copy), SignatureStatus::Unsigned);
        assert!(subject(check(&copy)).starts_with("CN=Microsoft Windows, "));
    }

    #[test]
    fn one_changed_byte_breaks_a_signature_inside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let changed = copy_with_a_changed_byte(&signed_itself(), dir.path());
        match check(&changed) {
            SignatureStatus::Invalid { detail } => {
                assert_eq!(detail.id, "signature.changed", "{detail}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn one_changed_byte_takes_a_file_out_of_the_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let changed = copy_with_a_changed_byte(&in_a_catalog(), dir.path());
        assert_eq!(check(&changed), SignatureStatus::Unsigned);
    }

    #[test]
    fn a_truncated_file_does_not_verify() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = std::fs::read(signed_itself()).unwrap();
        let cut = dir.path().join("cut.exe");
        std::fs::write(&cut, &bytes[..bytes.len() - 100]).unwrap();
        let status = check(&cut);
        assert!(!matches!(status, SignatureStatus::Valid { .. }));
    }

    #[test]
    fn what_is_no_program_is_not_signed() {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in [("empty.exe", &b""[..]), ("text.exe", b"hello")] {
            let file = dir.path().join(name);
            std::fs::write(&file, content).unwrap();
            let status = check(&file);
            assert!(!matches!(status, SignatureStatus::Valid { .. }), "{name}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let refused = |path: &Path| matches!(check(path), SignatureStatus::Invalid { .. });
        assert!(refused(&dir.path().join("missing.exe")));
        assert!(refused(dir.path()), "a directory");

        // A genuine file that somebody else has locked.
        let file = dir.path().join("locked.exe");
        std::fs::copy(in_a_catalog(), &file).unwrap();
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        assert!(refused(&file));
        drop(lock);
        assert!(!refused(&file));
    }

    /// No answer is not a good answer.
    #[test]
    fn only_a_missing_signature_counts_as_unsigned() {
        let unsigned = |code, reason| refusal(code, reason) == SignatureStatus::Unsigned;
        assert!(unsigned(TRUST_E_NOSIGNATURE, TRUST_E_NOSIGNATURE));
        assert!(unsigned(TRUST_E_SUBJECT_FORM_UNKNOWN, HRESULT(0)));
        assert!(!unsigned(TRUST_E_NOSIGNATURE, HRESULT(0)));
        for code in [
            TRUST_E_BAD_DIGEST,
            CERT_E_REVOKED,
            CERT_E_REVOCATION_FAILURE,
            CRYPT_E_REVOCATION_OFFLINE,
            CERT_E_UNTRUSTEDROOT,
            TRUST_E_EXPLICIT_DISTRUST,
            HRESULT(-1),
        ] {
            assert!(!unsigned(code, code), "{code:?}");
            assert!(matches!(
                refusal(code, code),
                SignatureStatus::Invalid { .. }
            ));
        }
    }

    /// Front-ends translate by these ids. Renaming one loses the sentence in
    /// every language.
    #[test]
    fn every_refusal_has_an_id_of_its_own() {
        for (code, id) in [
            (TRUST_E_BAD_DIGEST, "signature.changed"),
            (CERT_E_REVOKED, "signature.revoked"),
            (CRYPT_E_REVOCATION_OFFLINE, "signature.revocationUnknown"),
            (CERT_E_EXPIRED, "signature.expired"),
            (CERT_E_UNTRUSTEDROOT, "signature.untrusted"),
            (TRUST_E_EXPLICIT_DISTRUST, "signature.blocked"),
            (HRESULT(-1), "signature.refused"),
        ] {
            let SignatureStatus::Invalid { detail } = refusal(code, code) else {
                panic!("{id}");
            };
            assert_eq!(detail.id, id);
            assert!(!detail.en.contains('{'), "{detail}");
        }
    }

    /// What PowerShell said until now is the reference: the same verdict and
    /// the same spelling of the signer, which the catalog's names rely on.
    #[tokio::test]
    async fn the_answer_is_the_one_powershell_gives() {
        let dir = tempfile::tempdir().unwrap();
        // Signed themselves. Not every computer has all of them.
        let programs = Path::new(r"C:\Program Files");
        let mut files: Vec<PathBuf> = [
            system32("vcruntime140.dll"),
            programs.join(r"GitHub CLI\gh.exe"),
            programs.join(r"nodejs\node.exe"),
            programs.join(r"Git\cmd\git.exe"),
        ]
        .into_iter()
        .filter(|f| f.is_file())
        .collect();
        assert!(!files.is_empty(), "nothing with only its own signature");
        let signed_themselves = files.len();
        files.push(in_a_catalog());
        files.push(system32("notepad.exe"));
        files.push(copy_with_a_changed_byte(&signed_itself(), dir.path()));
        let list: Vec<String> = files.iter().map(|f| format!("'{}'", f.display())).collect();
        let script = format!(
            "{} | ForEach-Object {{ $s = Get-AuthenticodeSignature -LiteralPath $_; \
             \"$($s.SignatureType)|$($s.Status)|$($s.SignerCertificate.Subject)\" }}",
            list.join(",")
        );
        let out = odysync_core::proc::powershell(&script, std::time::Duration::from_secs(60))
            .await
            .unwrap();
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines.len(), files.len(), "{}", out.stdout);
        for (at, (file, line)) in files.iter().zip(lines).enumerate() {
            let (kind, rest) = line.split_once('|').unwrap();
            let (status, signer) = rest.split_once('|').unwrap();
            match check(file) {
                // Some versions of Windows have such a file in a catalog as
                // well. PowerShell then names the signer of the catalog.
                SignatureStatus::Valid { .. } if at < signed_themselves && kind == "Catalog" => {
                    assert_eq!(status, "Valid", "{file:?}");
                }
                SignatureStatus::Valid { subject } => {
                    assert_eq!((status, signer), ("Valid", subject.as_str()), "{file:?}");
                }
                other => assert_ne!(status, "Valid", "{file:?}: {other:?}"),
            }
        }
    }
}
