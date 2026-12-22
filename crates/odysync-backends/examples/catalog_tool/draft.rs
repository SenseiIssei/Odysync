//! Turning a public winget manifest into a proposed catalog entry.
//!
//! A manifest saves typing and proves nothing. What comes out names no signer:
//! only `prove`, which reads the real installer, can.

use std::collections::BTreeMap;

use regex::Regex;
use serde_json::{Value, json};

/// Stands where the signer goes until an installer has been read.
pub const UNPROVEN_SIGNER: &str = "UNPROVEN";

/// One installer of a manifest, with what it inherits from the top level.
pub type Installer = BTreeMap<String, String>;

/// `key: value` with YAML's quotes removed.
fn pair(line: &str) -> Option<(String, String)> {
    let (key, value) = line.trim().split_once(':')?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let value = value.trim();
    let value = value
        .strip_prefix('\'')
        .and_then(|v| v.strip_suffix('\''))
        .map(|v| v.replace("''", "'"))
        .or_else(|| {
            value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .map(str::to_string)
        })
        .unwrap_or_else(|| value.to_string());
    Some((key.to_string(), value))
}

/// The top-level `key: value` pairs of a manifest.
pub fn top_level(yaml: &str) -> BTreeMap<String, String> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '-', '#']))
        .filter_map(pair)
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The `Installers` of a winget installer manifest.
///
/// Not a YAML parser, and it does not need to be one: winget's own tools write
/// these files, always in this layout. Nested values are left out except the
/// custom switches, which somebody has to look at.
pub fn installers(yaml: &str) -> Vec<Installer> {
    let top = top_level(yaml);
    let mut out: Vec<Installer> = Vec::new();
    let mut inside = false;
    for line in yaml.lines() {
        if !line.starts_with([' ', '-']) {
            inside = line.trim_end() == "Installers:";
            continue;
        }
        if !inside {
            continue;
        }
        let (own, line) = if let Some(rest) = line.strip_prefix("- ") {
            out.push(top.clone());
            (true, rest)
        } else {
            let indent = line.len() - line.trim_start().len();
            (indent == 2 && !line.trim_start().starts_with('-'), line)
        };
        if let (Some((key, value)), Some(current)) = (pair(line), out.last_mut())
            && !value.is_empty()
            && (own || key == "Custom")
        {
            current.insert(key, value);
        }
    }
    out
}

/// The catalog's name for a winget installer type, if it can run that kind.
pub fn installer_kind(winget: &str) -> Option<&'static str> {
    match winget {
        "nullsoft" => Some("nsis"),
        "inno" => Some("inno"),
        "msi" | "wix" => Some("msi"),
        _ => None,
    }
}

/// `(repo, tag, file)` of a GitHub release download.
pub fn github_asset(url: &str) -> Option<(String, String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let (repo, rest) = rest.split_once("/releases/download/")?;
    let (tag, file) = rest.rsplit_once('/')?;
    (repo.split('/').count() == 2).then(|| {
        (
            repo.to_string(),
            tag.replace("%2B", "+"),
            file.replace("%20", " "),
        )
    })
}

/// The version inside a tag: its longest run of dotted numbers.
fn version_in(tag: &str) -> Option<String> {
    Regex::new(r"\d+(?:\.\d+)+")
        .ok()?
        .find_iter(tag)
        .map(|m| m.as_str())
        .max_by_key(|v| v.len())
        .map(str::to_string)
}

/// A pattern for every tag shaped like `tag`, with the version as `v`.
pub fn tag_pattern(tag: &str) -> Option<String> {
    let version = version_in(tag)?;
    let (before, after) = tag.split_once(&version)?;
    let numbers = version.split('.').count();
    let group = if numbers == 3 {
        r"(?P<v>\d+\.\d+\.\d+)".to_string()
    } else {
        r"(?P<v>\d+(?:\.\d+)+)".to_string()
    };
    Some(format!(
        "^{}{group}{}$",
        regex::escape(before),
        regex::escape(after)
    ))
}

/// A pattern for `file` in any release, not just the one with `version`.
pub fn asset_pattern(file: &str, version: &str) -> String {
    let parts: Vec<String> = file.split(version).map(plain_escape).collect();
    format!("^{}$", parts.join(r"[\d.]+"))
}

/// `regex::escape` also escapes `-`, which only makes the catalog harder to
/// read.
fn plain_escape(text: &str) -> String {
    regex::escape(text).replace(r"\-", "-")
}

/// Propose an entry from an installer manifest and its English locale.
///
/// Returns the entry and what a person has to look at.
pub fn entry_from_manifest(
    id: &str,
    installer_yaml: &str,
    locale_yaml: &str,
) -> Result<(Value, Vec<String>), String> {
    let locale = top_level(locale_yaml);
    let name = locale.get("PackageName").ok_or("no PackageName")?;
    let homepage = locale
        .get("PackageUrl")
        .or_else(|| locale.get("PublisherUrl"))
        .cloned()
        .unwrap_or_default();

    let mut notes = Vec::new();
    let mut chosen: Option<(&'static str, String, String)> = None;
    let mut assets: BTreeMap<String, String> = BTreeMap::new();
    let mut user_assets: BTreeMap<String, String> = BTreeMap::new();
    let mut scope_args: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for item in installers(installer_yaml) {
        let get = |k: &str| item.get(k).map(String::as_str).unwrap_or_default();
        let url = get("InstallerUrl");
        let Some(kind) = installer_kind(get("InstallerType")) else {
            notes.push(format!(
                "skipped a {} installer: {url}",
                get("InstallerType")
            ));
            continue;
        };
        let Some((repo, tag, file)) = github_asset(url) else {
            notes.push(format!("not a GitHub release, needs its own source: {url}"));
            continue;
        };
        let version = version_in(&tag).ok_or(format!("no version in the tag {tag}"))?;
        let tag = tag_pattern(&tag).ok_or(format!("no pattern for the tag {tag}"))?;
        match &chosen {
            None => chosen = Some((kind, repo, tag)),
            Some(first) if *first == (kind, repo.clone(), tag) => {}
            Some(first) => {
                notes.push(format!(
                    "a second kind or place ({kind}, {repo}) beside {first:?}"
                ));
                continue;
            }
        }
        let custom = get("Custom");
        let scope = if get("Scope") == "user" {
            "user"
        } else {
            "machine"
        };
        if ["/currentuser", "/allusers"].contains(&custom.to_ascii_lowercase().as_str()) {
            scope_args.insert(scope.to_string(), vec![custom.to_string()]);
        } else if !custom.is_empty() {
            notes.push(format!("winget adds switches, decide on them: {custom}"));
        }
        let into = if scope == "user" {
            &mut user_assets
        } else {
            &mut assets
        };
        let pattern = asset_pattern(&file, &version);
        if let Some(before) = into.insert(get("Architecture").to_string(), pattern.clone())
            && before != pattern
        {
            notes.push(format!(
                "two files for one architecture: {before} and {pattern}"
            ));
        }
    }

    let (kind, repo, tag) = chosen
        .ok_or_else(|| format!("nothing the catalog can use yet:\n  {}", notes.join("\n  ")))?;
    // Only per-user files: the publisher has one installer, not a second one.
    if assets.is_empty() {
        assets = std::mem::take(&mut user_assets);
    }
    let mut source = json!({ "type": "github", "repo": repo, "tag": tag, "assets": assets });
    if !user_assets.is_empty() && user_assets != assets {
        source["user_assets"] = json!(user_assets);
    }
    let mut entry = json!({
        "id": id,
        "name": name,
        "homepage": homepage,
        "match": { "display_name": format!("^{}\\b", plain_escape(name)) },
        "source": source,
        "installer": kind,
        "signer": UNPROVEN_SIGNER,
    });
    if !scope_args.is_empty() {
        entry["scope_args"] = json!(scope_args);
    }
    if kind == "msi" {
        entry["processes"] = json!([]);
        notes.push("name the programs to look for before installing (processes)".into());
    }
    notes.dedup();
    Ok((entry, notes))
}
