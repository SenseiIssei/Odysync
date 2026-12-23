//! Export, update and restore of a real driver package, on a machine that is
//! thrown away afterwards.
//!
//! `.github/scripts/driver-backup-test.ps1` makes two versions of a driver
//! package for a device that does nothing, installs the first and runs this.
//! It changes the driver store, so it refuses to run anywhere but in CI.

use odysync_core::proc;

use super::in_use::matching;
use super::*;

async fn test_device(hardware_id: &str) -> Device {
    let devices = connected().await.unwrap();
    let mut ours = matching(devices, &[hardware_id.to_string()]);
    assert_eq!(ours.len(), 1, "the test device");
    ours.remove(0)
}

async fn version_in_use(hardware_id: &str) -> Option<String> {
    test_device(hardware_id).await.version
}

#[tokio::test]
#[ignore = "changes the driver store; CI only"]
async fn a_replaced_driver_comes_back() {
    // Not `CI`: that is set on self-hosted runners too.
    let runner = std::env::var("RUNNER_ENVIRONMENT");
    assert_eq!(runner.as_deref(), Ok("github-hosted"), "CI only");
    let id = std::env::var("ODYSYNC_TEST_DEVICE").expect("the hardware id");
    let newer = std::env::var("ODYSYNC_TEST_NEWER_INF").expect("the newer INF");
    let ids = [id.clone()];
    assert_eq!(version_in_use(&id).await.as_deref(), Some("1.0.0.0"));
    let older = test_device(&id).await.driver.expect("its package");

    // Nothing is known about this device, so nothing may be installed for it.
    let unknown = ["ROOT\\NOBODY".to_string()];
    let refused = install_once_saved(save_for("x", &unknown), |_| async {
        panic!("installed without a backup");
        #[allow(unreachable_code)]
        Ok(())
    });
    let refused = refused.await.unwrap_err();
    assert_eq!(refused.said().id, "driverBackup.deviceUnknown");

    let saved = install_once_saved(save_for("Test driver 2", &ids), |saved| async {
        let args = ["/add-driver", newer.as_str(), "/install"];
        let out = proc::run("pnputil", &args, RESTORE_TIMEOUT).await?;
        assert!(out.success(), "{}: {}", out.code, out.stdout);
        Ok(saved)
    });
    let backup = saved.await.unwrap().backup.expect("a backup was made");
    assert_eq!(version_in_use(&id).await.as_deref(), Some("2.0.0.0"));

    // The older package leaves the store. Otherwise Windows would find it there
    // later, and a backup that restores nothing would pass.
    let args = ["/delete-driver", older.as_str()];
    let out = proc::run("pnputil", &args, RESTORE_TIMEOUT).await.unwrap();
    assert!(out.success(), "{}: {}", out.code, out.stdout);
    let left = list_packages().await.unwrap();
    assert!(left.iter().all(|p| p.published_name != older), "{left:?}");

    // The newer package is still in the store and wins. That has to be said.
    let report = restore(&backup).await.unwrap();
    println!("after the restore: {report:?}");
    assert!(!report.is_success());
    let newer = report.kept[0].in_use.clone().expect("its name");
    assert_eq!(report.kept[0].version.as_deref(), Some("2.0.0.0"));

    let report = remove_newer(&backup, &newer).await.unwrap();
    println!("after removing {newer}: {report:?}");
    assert!(report.is_success());
    assert_eq!(report.restored.len(), 1);
    assert_eq!(version_in_use(&id).await.as_deref(), Some("1.0.0.0"));

    // Again, now that nothing has to change.
    let report = restore(&backup).await.unwrap();
    assert_eq!(report.already_current.len(), 1, "{report:?}");
}
