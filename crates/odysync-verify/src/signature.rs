//! Per-platform code-signature verification.
//!
//! We ask the platform's own verifier rather than reimplementing PKI:
//! Authenticode on Windows (see `authenticode.rs`) and `codesign` on macOS
//! both consult the live system
//! trust store, so revoked certificates and expired chains are caught without
//! us shipping and refreshing a root bundle.
//!
//! Linux has no equivalent per-binary notion — packages are signed at the
//! repository level and `apt`/`dnf`/`pacman` verify that themselves — so the
//! status there is [`SignatureStatus::Unsupported`] and integrity rests on the
//! package manager's own GPG checks.

use std::path::Path;
#[cfg(any(windows, target_os = "macos"))]
use std::time::Duration;

use odysync_core::Said;

/// Outcome of checking a file's code signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureStatus {
    /// Signed, and the platform trusts the chain right now.
    Valid { subject: String },
    /// Carries no signature at all.
    Unsigned,
    /// Signed, but the signature does not validate (expired, revoked,
    /// tampered, untrusted root).
    Invalid { detail: Said },
    /// This platform has no per-file signature model.
    Unsupported,
}

/// Timeout for the verifier itself. Certificate revocation checks hit the
/// network, so this is generous — but bounded, because a captive portal can
/// otherwise stall it indefinitely.
/// Only Windows and macOS have a verifier to wait for; on other platforms
/// signature checking is unsupported, so this is unreferenced there and
/// `-D warnings` makes an unused constant fatal.
#[cfg(any(windows, target_os = "macos"))]
const VERIFY_TIMEOUT: Duration = Duration::from_secs(45);

#[cfg(windows)]
pub async fn verify_signature(path: &Path) -> SignatureStatus {
    let path = path.to_path_buf();
    let (answer, asked) = tokio::sync::oneshot::channel();
    // A thread of its own, not the runtime's: a check that hangs on the network
    // is given up on, and must not hold up the end of the program either.
    std::thread::spawn(move || {
        let _ = answer.send(crate::authenticode::check(&path));
    });
    match tokio::time::timeout(VERIFY_TIMEOUT, asked).await {
        Ok(Ok(status)) => status,
        Ok(Err(_)) => SignatureStatus::Invalid {
            detail: Said::new(
                "signature.noAnswer",
                "the signature check ended without an answer",
            ),
        },
        Err(_) => SignatureStatus::Invalid {
            detail: Said::new(
                "signature.timeout",
                "the signature check took longer than {n} seconds",
            )
            .with("n", VERIFY_TIMEOUT.as_secs()),
        },
    }
}

#[cfg(target_os = "macos")]
pub async fn verify_signature(path: &Path) -> SignatureStatus {
    use odysync_core::proc;

    let path_str = path.display().to_string();
    let out = match proc::run(
        "codesign",
        &["--verify", "--deep", "--strict", "-vv", &path_str],
        VERIFY_TIMEOUT,
    )
    .await
    {
        Ok(o) => o,
        Err(e) => {
            return SignatureStatus::Invalid {
                detail: Said::new("signature.tool", "could not run codesign: {detail}")
                    .with("detail", e.to_string()),
            };
        }
    };

    // codesign writes its findings to stderr even on success.
    let text = format!("{}{}", out.stdout, out.stderr);

    if out.success() {
        SignatureStatus::Valid {
            subject: text
                .lines()
                .find_map(|l| l.trim().strip_prefix("Authority=").map(str::to_string))
                .unwrap_or_else(|| "unknown signer".into()),
        }
    } else if text.contains("code object is not signed") {
        SignatureStatus::Unsigned
    } else {
        SignatureStatus::Invalid {
            detail: Said::new("signature.refused", "the system refused it: {detail}")
                .with("detail", text.trim().lines().next().unwrap_or("invalid")),
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub async fn verify_signature(_path: &Path) -> SignatureStatus {
    // Linux package managers verify repository signatures themselves.
    SignatureStatus::Unsupported
}
