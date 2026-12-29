//! `odysync programs` and `odysync install`: programs that are not on this
//! computer yet, and the list of those that are.

use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use odysync_backends::direct::fresh::{self, FreshBackend, InstallChoice, InstallPlan};
use odysync_core::config::Config;
use odysync_core::{Backend, Said, program_list};

use crate::render::{self, Style};
use crate::{confirm_question, run_updates};

/// How an install was asked for.
pub struct How {
    pub yes: bool,
    pub dry_run: bool,
    pub json: bool,
}

fn told(said: Said) -> anyhow::Error {
    anyhow::anyhow!(said.en)
}

/// What the catalog has, and what of it is installed.
pub async fn list(json: bool, style: &Style) -> Result<u8> {
    let choices = fresh::choices().await.map_err(told)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&choices)?);
    } else {
        print!("{}", choices_table(&choices, style));
    }
    Ok(0)
}

/// Write the list to `path`, or to stdout for `-`.
pub async fn export(path: &Path) -> Result<u8> {
    let (text, count) = fresh::list_text().await.map_err(told)?;
    if path == Path::new("-") {
        print!("{text}");
    } else {
        odysync_core::files::write_named(path, text.as_bytes())
            .with_context(|| format!("writing the list to {}", path.display()))?;
        eprintln!("{count} program(s) written to {}", path.display());
    }
    Ok(0)
}

/// Read a list from another computer and install what is missing here.
pub async fn import(path: &Path, how: How, config: &Config, style: &Style) -> Result<u8> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let wanted = fresh::read_list(&read_some(file)?).map_err(told)?;
    if wanted.unknown > 0 {
        eprintln!(
            "{} program(s) in the list are not known to this version of Odysync.",
            wanted.unknown
        );
    }
    install(&wanted.ids, how, config, style).await
}

/// No more of a file than a list can be long.
fn read_some(from: impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    from.take(program_list::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > program_list::MAX_BYTES {
        return Err(told(program_list::too_large()));
    }
    String::from_utf8(bytes).context("this file is not a text")
}

/// Show what would be installed, ask, and install it.
pub async fn install(ids: &[String], how: How, config: &Config, style: &Style) -> Result<u8> {
    let plans = fresh::plan(ids).await.map_err(told)?;
    let unmet = plans.iter().filter(|p| is_unmet(p)).count();
    if how.json {
        // The report has only what is handed to an installer.
        for p in &plans {
            if let Some(why) = &p.blocked {
                eprintln!("{}: {why}", p.id);
            }
        }
    } else {
        print!("{}", plan_table(&plans, style));
    }
    let candidates = plans.into_iter().filter_map(|p| p.candidate).collect();
    let plan = config.policy.plan_installs(candidates);
    let ready = plan.iter().filter(|p| p.is_actionable()).count();
    if !how.json && ready < plan.len() {
        println!(
            "\n{} {} program(s) are installed for everyone. Run this in a terminal with \
             administrator rights to install them.",
            style.bold("Note:"),
            plan.len() - ready
        );
    }
    let question = format!("Install {ready} program(s)?");
    if ready > 0 && !how.yes && !how.dry_run && !confirm_question(&question)? {
        eprintln!("Cancelled.");
        return Ok(0);
    }

    // With nothing to do the report says why, in the same shape.
    let backends: Vec<Box<dyn Backend>> = vec![Box::new(FreshBackend::new())];
    let dry_run = how.dry_run || ready == 0;
    let restore = config.restore_point;
    let report = run_updates(config, &backends, &plan, dry_run, restore).await?;
    if how.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if how.dry_run {
        println!("{}", style.dim("Dry run: nothing was installed."));
    } else if ready > 0 {
        print!("{}", render::summary(&report, style));
    }
    let code = report.exit_code() as u8;
    Ok(if code == 0 && unmet > 0 { 1 } else { code })
}

/// Asked for, not there, and not going to be.
fn is_unmet(plan: &InstallPlan) -> bool {
    plan.blocked
        .as_ref()
        .is_some_and(|why| !why.id.starts_with("install.alreadyThere"))
}

fn choices_table(choices: &[InstallChoice], style: &Style) -> String {
    let mut out = String::new();
    let (there, missing): (Vec<_>, Vec<_>) = choices.iter().partition(|c| c.installed.is_some());
    out.push_str(&format!("{}\n", style.bold("Installed")));
    for c in there {
        let version = c.installed.as_deref().unwrap_or_default();
        out.push_str(&format!("  {:<24}  {:<32}  {version}\n", c.id, c.name));
    }
    out.push_str(&format!("\n{}\n", style.bold("Can be installed")));
    for c in missing.iter().filter(|c| c.blocked.is_none()) {
        let whom = whom(c.for_everyone);
        out.push_str(&format!("  {:<24}  {:<32}  {whom}\n", c.id, c.name));
    }
    out
}

fn whom(for_everyone: bool) -> &'static str {
    if for_everyone {
        "for everyone"
    } else {
        "for you"
    }
}

fn plan_table(plans: &[InstallPlan], style: &Style) -> String {
    let mut out = String::new();
    for p in plans {
        match (&p.blocked, &p.version) {
            (None, Some(version)) => {
                let size = p.size_bytes.map(render::human_bytes).unwrap_or_default();
                out.push_str(&format!(
                    "  {}  {:<32}  {version:<16}  {:<12}  {size:>9}  {}\n",
                    style.green("+"),
                    p.name,
                    whom(p.for_everyone),
                    style.dim(&p.homepage),
                ));
            }
            (why, _) => {
                let why = why.as_ref().map(|w| w.en.as_str()).unwrap_or_default();
                out.push_str(&format!("  {}  {:<32}  {why}\n", style.dim("-"), p.name));
            }
        }
    }
    if plans.iter().any(|p| p.blocked.is_none()) {
        out.push_str(&style.dim(
            "\nThe installers come from the publishers and run without questions. \
             The publishers' license terms apply.\n",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(id: &str, blocked: Option<Said>) -> InstallPlan {
        InstallPlan {
            id: id.into(),
            name: id.into(),
            homepage: "https://example.org".into(),
            version: blocked.is_none().then(|| "3.0".into()),
            for_everyone: true,
            size_bytes: Some(1024),
            blocked,
            candidate: None,
        }
    }

    #[test]
    fn a_program_that_is_there_already_is_no_failure() {
        let there = Said::new("install.alreadyThere", "vlc 3 is installed already");
        let unknown = Said::new("install.unknownProgram", "no such program");
        assert!(!is_unmet(&plan("vlc", None)));
        assert!(!is_unmet(&plan("vlc", Some(there.clone()))));
        assert!(is_unmet(&plan("evil", Some(unknown))));

        let style = Style::detect();
        let table = plan_table(&[plan("git", None), plan("vlc", Some(there))], &style);
        assert!(table.contains("for everyone") && table.contains("1.0 KB"));
        assert!(table.contains("vlc 3 is installed already"));
        assert!(table.contains("license terms"));
    }

    #[test]
    fn a_file_that_is_no_list_is_never_read_whole() {
        assert!(read_some(std::io::repeat(b'x')).is_err());
        assert!(read_some(&[0xff, 0xfe][..]).is_err());
        assert_eq!(read_some(&b"{}"[..]).unwrap(), "{}");
    }
}
