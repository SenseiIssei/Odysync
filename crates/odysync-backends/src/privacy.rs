//! Three privacy settings of Windows, each with its way back.
//!
//! They are the policies Microsoft describes for them, one value each. What
//! was there before is written to the list of changes first, and switching off
//! puts exactly that back. What somebody else has set stays, and so does
//! everything on a computer an organization manages.

#[cfg(windows)]
mod windows;

use odysync_core::changes::PrivacyPolicy;
use odysync_core::error::Result;
use odysync_core::said::Said;
use serde::Serialize;

#[cfg(windows)]
pub(crate) use self::windows::place;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrivacySwitch {
    pub id: PrivacyPolicy,
    /// Less is passed on.
    pub on: bool,
    pub can_switch: bool,
    /// It could be switched as administrator.
    pub needs_admin: bool,
    /// Why it cannot be switched.
    pub why: Option<Said>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PrivacyReport {
    /// Only Windows has them.
    pub supported: bool,
    pub switches: Vec<PrivacySwitch>,
}

/// How they stand. Only reads.
pub async fn switches() -> Result<PrivacyReport> {
    #[cfg(windows)]
    {
        blocking(|| place().report(&odysync_core::changes::ChangeLog::open())).await
    }
    #[cfg(not(windows))]
    Ok(PrivacyReport::default())
}

/// Switch one, and tell how they stand then.
pub async fn set(id: PrivacyPolicy, on: bool) -> Result<PrivacyReport> {
    #[cfg(windows)]
    {
        blocking(move || {
            let log = odysync_core::changes::ChangeLog::open();
            let place = place();
            place.set(&log, id, on)?;
            place.report(&log)
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (id, on);
        Err(crate::startup_items::other_system())
    }
}

#[cfg(windows)]
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads these names.
    #[test]
    fn the_window_gets_the_fields_it_expects() {
        let switch = |id| PrivacySwitch {
            id,
            on: true,
            can_switch: false,
            needs_admin: true,
            why: None,
        };
        let report = PrivacyReport {
            supported: true,
            switches: PrivacyPolicy::ALL.map(switch).to_vec(),
        };
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["supported"], true);
        assert_eq!(
            json["switches"][0],
            serde_json::json!({
                "id": "advertising_id", "on": true, "can_switch": false,
                "needs_admin": true, "why": null,
            })
        );
        assert_eq!(json["switches"][1]["id"], "tailored_experiences");
        assert_eq!(json["switches"][2]["id"], "diagnostic_data");
    }
}
