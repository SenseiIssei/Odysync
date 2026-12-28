//! `odysync care` on the terminal.

use std::path::Path;

use anyhow::Result;
use jiff::Timestamp;
use odysync_auto::care::{self, CarePlan};
#[cfg(windows)]
use odysync_auto::store::Store;
use odysync_core::Backend;
use odysync_core::config::Config;
use odysync_core::report::RunReport;

use crate::render::{self, Style};
use crate::{run_updates, scan_all, select_backends};

/// `odysync care`: the updates that pass every rule, then the safe cleanup.
///
/// Without filters, and with the restore point setting from the config. What
/// it covers is decided in [`odysync_auto::care`], together with the run that
/// has no window.
pub async fn run(
    config: &Config,
    config_path: &Path,
    yes: bool,
    dry_run: bool,
    json: bool,
    style: &Style,
) -> Result<u8> {
    let done = work(config, config_path, yes, dry_run, json, style).await;
    // This is what the task of 3.1.1 starts. Its last run with a window sees
    // to it that the next one has none, also when nobody opens the app.
    #[cfg(windows)]
    if yes && !dry_run {
        let moved = tokio::task::spawn_blocking(|| {
            let file = Config::default_path()?;
            let store = Store::at(file.parent().unwrap_or(&file));
            odysync_auto::task::move_old_tasks(&store)
        });
        if let Ok(Err(e)) = moved.await {
            tracing::warn!(error = %e, "the scheduled task could not be brought up to date");
        }
    }
    done
}

async fn work(
    config: &Config,
    config_path: &Path,
    yes: bool,
    dry_run: bool,
    json: bool,
    style: &Style,
) -> Result<u8> {
    // ── Look ──
    let backends = select_backends(config, &[]).await?;
    let scan = scan_all(config, &backends).await;
    let nothing_answered = scan.nothing_answered;
    let findings = odysync_backends::cleanup::scan().await;
    let sources: Vec<&dyn Backend> = backends.iter().map(|b| b.as_ref()).collect();
    let dir = config_path.parent().unwrap_or(config_path);
    let ages = care::learn_ages(dir, &sources, &scan.failed, &scan.candidates, !dry_run);
    let mut care = CarePlan::new(config, scan.candidates, &findings);
    // With `--yes` nobody is asked, so it counts as a run by itself.
    if yes {
        care.wait_for_new(config, &ages, Timestamp::now());
    }
    let actionable = care.actionable();
    let CarePlan {
        updates: plan,
        attended,
        to_clean,
        programs,
        reclaimable_bytes: reclaimable,
    } = care;

    if !json {
        print!("{}", render::plan_table(&plan, style, false));
        println!(
            "{} {} in {} cleanup categor{} that are safe to clear.",
            style.bold("Cleanup:"),
            render::human_bytes(reclaimable),
            to_clean.len(),
            if to_clean.len() == 1 { "y" } else { "ies" }
        );
        if !attended.is_empty() {
            println!(
                "{}",
                style.dim(&format!(
                    "{} driver, firmware, system or developer-package update(s) are left for you \
                     to start with `odysync apply`.",
                    attended.len()
                ))
            );
        }
    }

    if actionable == 0 && to_clean.is_empty() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "updates": serde_json::Value::Null,
                    "cleanup": [],
                    "reclaimed_bytes": 0,
                }))?
            );
        } else if nothing_answered {
            println!("\nNo update source could be reached, so there may still be updates.");
        } else {
            println!("\nNothing to do: this machine is up to date and tidy.");
        }
        return Ok(if nothing_answered { 2 } else { 0 });
    }

    if dry_run {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "dry_run": true,
                    "updates": plan,
                    "cleanup": to_clean.iter().map(|c| c.id()).collect::<Vec<_>>(),
                    "cleanup_programs": programs,
                    "reclaimable_bytes": reclaimable,
                    "left_for_you": attended,
                }))?
            );
        } else {
            println!(
                "\n{}",
                style.dim("Dry run: nothing was installed or deleted.")
            );
        }
        return Ok(0);
    }

    if !yes {
        use std::io::BufRead;
        eprint!(
            "\nInstall {actionable} update(s) and clear {}? [y/N] ",
            render::human_bytes(reclaimable)
        );
        let mut line = String::new();
        // A closed stdin is never consent.
        if std::io::stdin().lock().read_line(&mut line)? == 0
            || !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
        {
            println!("Cancelled.");
            return Ok(0);
        }
    }

    // ── Updates ──
    let report = if actionable > 0 {
        run_updates(config, &backends, &plan, false, config.restore_point).await?
    } else {
        RunReport::new()
    };

    // ── Cleanup ──
    let results = if to_clean.is_empty() {
        Vec::new()
    } else {
        odysync_backends::cleanup::clean_parts(to_clean, Some(programs)).await
    };
    let reclaimed: u64 = results.iter().map(|(_, o)| o.removed_bytes).sum();

    if json {
        let cleanup: Vec<_> = results
            .iter()
            .map(|(c, o)| serde_json::json!({ "category": c.id(), "outcome": o }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "updates": report,
                "cleanup": cleanup,
                "reclaimed_bytes": reclaimed,
            }))?
        );
    } else {
        if actionable > 0 {
            print!("{}", render::summary(&report, style));
        }
        if !results.is_empty() {
            println!(
                "{} {}",
                style.bold("Cleared:"),
                render::human_bytes(reclaimed)
            );
        }
    }

    Ok(report.exit_code() as u8)
}
