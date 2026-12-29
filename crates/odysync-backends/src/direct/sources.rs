//! Publishers whose releases follow rules of their own.
//!
//! * **Mozilla** keeps several lines alive at once. Which one an install is on
//!   is written in its own folder, so a beta is never taken for the release.
//! * **Google** hands a new Chrome to a few computers first. Only the version
//!   that everybody gets is offered.
//! * **Microsoft** keeps the same address for the newest Visual C++ runtime.
//!   Which version lies there is read from the first kilobytes of the file.
//! * **.NET** stays on the installed line, as the components page does.
//! * **Everybody else** writes the newest version on some page of their own.
//!   The entry says where, and what the address of the installer is made of.
//!
//! All of them name a checksum. It is asked for only when something is going
//! to be installed; a scan reads versions.

#[cfg(any(windows, test))]
use std::path::Path;

use odysync_core::error::{Error, Result};
use odysync_core::version::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::catalog::{self, CatalogApp, InstalledApp, Release, Scope, Source, TextSource};
use super::http::{self, Purpose};
use crate::components;

/// Whether `app` is on the line its entry updates.
///
/// An error means that it cannot be told, and nothing is offered then.
pub fn on_the_line(entry: &CatalogApp, app: &InstalledApp) -> Result<bool> {
    match &entry.source {
        Source::Mozilla { channel, .. } => {
            let unknown = |why: String| Error::parse(format!("{} update channel", entry.id), why);
            let dir = app
                .install_dir
                .as_deref()
                .ok_or_else(|| unknown("no install folder is recorded".into()))?;
            let file = dir.join("defaults").join("pref").join("channel-prefs.js");
            let text = std::fs::read_to_string(&file)
                .map_err(|e| unknown(format!("{}: {e}", file.display())))?;
            let found = mozilla_channel(&text)
                .ok_or_else(|| unknown(format!("{} names none", file.display())))?;
            Ok(found == channel)
        }
        Source::Chrome => Ok(chrome_is_stable(app.uninstall.as_deref().unwrap_or(""))),
        _ => Ok(true),
    }
}

/// The channel in a `channel-prefs.js`.
fn mozilla_channel(prefs: &str) -> Option<&str> {
    let rest = prefs.split_once("\"app.update.channel\"")?.1;
    let value = rest.trim_start().strip_prefix(',')?.trim_start();
    value.strip_prefix('"')?.split('"').next()
}

/// Chrome's uninstall command names the channel. Companies can choose the
/// extended one, which stays on a version for longer and has the same name.
fn chrome_is_stable(uninstall: &str) -> bool {
    match uninstall.split_once("--channel=") {
        None => true,
        Some((_, rest)) => rest.split([' ', '"']).next() == Some("stable"),
    }
}

// ── Mozilla ─────────────────────────────────────────────────────────────────

const MOZILLA_FILES: &str = "https://download-installer.cdn.mozilla.net/pub";

pub fn mozilla_prefix(product: &str) -> String {
    format!("{MOZILLA_FILES}/{product}/releases/")
}

/// The newest version of `channel`, as Mozilla writes it: `153.9.0esr`.
fn mozilla_version(versions: &Value, product: &str, channel: &str) -> Option<String> {
    let key = match (product, channel) {
        ("firefox", "release") => "LATEST_FIREFOX_VERSION",
        ("firefox", "esr") => "FIREFOX_ESR",
        ("thunderbird", "release") => "LATEST_THUNDERBIRD_VERSION",
        ("thunderbird", "esr") => "THUNDERBIRD_ESR",
        _ => return None,
    };
    let version = versions.get(key)?.as_str()?;
    let numbers = if channel == "esr" {
        version.strip_suffix("esr")?
    } else {
        version
    };
    is_plain_version(numbers).then(|| version.to_string())
}

/// When the first computers got `version`.
fn chrome_published(releases: &Value, version: &str) -> Option<jiff::Timestamp> {
    releases
        .get("releases")?
        .as_array()?
        .iter()
        .filter(|r| r.get("version").and_then(Value::as_str) == Some(version))
        .filter_map(|r| r.pointer("/serving/startTime")?.as_str()?.parse().ok())
        .min()
}

/// The day of the newest release on `line`, and whether Microsoft calls it a
/// security update.
fn dotnet_facts(index: &Value, line: &str) -> (Option<jiff::Timestamp>, bool) {
    let channels = index.get("releases-index").and_then(Value::as_array);
    let Some(channel) = channels
        .into_iter()
        .flatten()
        .find(|c| c.get("channel-version").and_then(Value::as_str) == Some(line))
    else {
        return (None, false);
    };
    let day = channel.get("latest-release-date").and_then(Value::as_str);
    (
        day.and_then(|d| format!("{d}T00:00:00Z").parse().ok()),
        channel.get("security").and_then(Value::as_bool) == Some(true),
    )
}

fn is_plain_version(version: &str) -> bool {
    version
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The path of an installer below its release, as `SHA256SUMS` writes it.
fn mozilla_file(product: &str, version: &str, arch: &str, lang: &str) -> Option<String> {
    let folder = match arch {
        "x64" => "win64",
        "x86" => "win32",
        "arm64" => "win64-aarch64",
        _ => return None,
    };
    let name = match product {
        "firefox" => "Firefox",
        "thunderbird" => "Thunderbird",
        _ => return None,
    };
    Some(format!("{folder}/{lang}/{name} Setup {version}.exe"))
}

/// The hash in a line of `SHA256SUMS` that is for `file`. Names have spaces.
fn hash_in_line(line: &str, file: &str) -> Option<String> {
    let (hash, name) = line.split_once(' ')?;
    (name.trim() == file && catalog::is_sha256_hex(hash)).then(|| hash.to_ascii_lowercase())
}

pub async fn mozilla(
    client: &reqwest::Client,
    entry: &CatalogApp,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    let Source::Mozilla {
        product,
        channel,
        arches,
    } = &entry.source
    else {
        return Ok(None);
    };
    // An install for one user has to be updated without administrator rights:
    // with them, Mozilla's setup turns it into one for everybody.
    if app.scope != Scope::Machine || !arches.iter().any(|a| a == app.arch) {
        return Ok(None);
    }
    let Some(lang) = entry.matcher.part(app, "lang") else {
        return Ok(None);
    };
    let feed = format!("https://product-details.mozilla.org/1.0/{product}_versions.json");
    let versions = http::get_json_for(client, &feed, purpose).await?;
    let version = mozilla_version(&versions, product, channel).ok_or_else(|| {
        Error::parse(
            format!("{} versions", entry.id),
            format!("no {channel} version"),
        )
    })?;
    let Some(file) = mozilla_file(product, &version, app.arch, &lang) else {
        return Ok(None);
    };
    let base = format!("{}{version}/", mozilla_prefix(product));
    let sha256 = match purpose {
        Purpose::Scan => None,
        // Half a megabyte for one line, so it is not kept.
        Purpose::Install => {
            let sums = format!("{base}SHA256SUMS");
            match http::find_line(client, &sums, |line| hash_in_line(line, &file)).await? {
                Some(hash) => Some(hash),
                // This language or architecture is not released any more.
                None => return Ok(None),
            }
        }
    };
    Ok(Some(Release {
        // What the uninstall entry says; "esr" would look like a pre-release.
        version: version.trim_end_matches("esr").to_string(),
        url: format!("{base}{}", file.replace(' ', "%20")),
        sha256,
        ..Release::default()
    }))
}

// ── Chrome ──────────────────────────────────────────────────────────────────

pub const CHROME_FILES: &str = "https://dl.google.com/release2/chrome/";
/// Chrome's own id at Google's update service, the same for everybody.
const CHROME_ID: &str = "{8A69D345-D564-463C-AFF1-A69D9E530F96}";
/// Of an older one with an ARM processor, Google assumes that it needs the
/// 32-bit Chrome. The same answer for everybody else.
const WINDOWS: &str = "10.0.26100.0";
/// Google keeps a few computers aside to compare, so the version everybody
/// else has can stand at 0.99.
const EVERYBODY: f64 = 0.95;

/// The newest version that is not still being handed out step by step.
fn chrome_version(releases: &Value) -> Option<String> {
    releases
        .get("releases")?
        .as_array()?
        .iter()
        .filter(|r| r.get("fraction").and_then(Value::as_f64) >= Some(EVERYBODY))
        .filter_map(|r| r.get("version")?.as_str())
        .filter(|v| is_plain_version(v))
        .reduce(|best, next| {
            if Version::parse(best).is_upgrade_to(&Version::parse(next)) {
                next
            } else {
                best
            }
        })
        .map(str::to_string)
}

/// The installer of exactly `version` in an answer of the update service.
fn chrome_installer(answer: &Value, version: &str) -> Option<Release> {
    let check = answer.pointer("/response/app/0/updatecheck")?;
    let manifest = check.get("manifest")?;
    if manifest.get("version")?.as_str()? != version {
        return None;
    }
    let base = check
        .pointer("/urls/url")?
        .as_array()?
        .iter()
        .filter_map(|u| u.get("codebase")?.as_str())
        .find(|u| u.starts_with(CHROME_FILES))?;
    let package = manifest.pointer("/packages/package/0")?;
    let name = package.get("name")?.as_str()?;
    let hash = package.get("hash_sha256")?.as_str()?;
    if !name.ends_with(".exe") || name.contains(['/', '\\']) || !catalog::is_sha256_hex(hash) {
        return None;
    }
    Some(Release {
        version: version.to_string(),
        url: format!("{base}{name}"),
        sha256: Some(hash.to_ascii_lowercase()),
        size_bytes: package.get("size").and_then(Value::as_u64),
        ..Release::default()
    })
}

pub async fn chrome(
    client: &reqwest::Client,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    let (platform, ap) = match app.arch {
        "x64" => ("win64", "x64-stable"),
        "x86" => ("win", ""),
        "arm64" => ("win_arm64", "arm64-stable"),
        _ => return Ok(None),
    };
    let feed = format!(
        "https://versionhistory.googleapis.com/v1/chrome/platforms/{platform}\
         /channels/stable/versions/all/releases?filter=endtime=none"
    );
    let releases = http::get_json_for(client, &feed, purpose).await?;
    let version = chrome_version(&releases)
        .ok_or_else(|| Error::parse("chrome versions", "no version that everybody gets"))?;
    if purpose == Purpose::Scan {
        return Ok(Some(Release {
            published: chrome_published(&releases, &version),
            version,
            ..Release::default()
        }));
    }

    // The question Google's own updater asks, without anything that would tell
    // this computer from another one.
    let question = json!({ "request": {
        "protocol": "3.1",
        "ismachine": app.scope == Scope::Machine,
        "os": { "platform": "win", "version": WINDOWS, "arch": app.arch },
        "app": [{
            "appid": CHROME_ID,
            "version": "",
            "ap": ap,
            "updatecheck": { "targetversionprefix": version },
        }],
    }});
    let service = "https://update.googleapis.com/service/update2/json";
    let answer = http::ask_json(client, service, &question).await?;
    let release = chrome_installer(&answer, &version)
        .ok_or_else(|| Error::parse("chrome installer", format!("none for {version}")))?;

    // The answer does not say what the file is for, and Google hands out the
    // 32-bit one when in doubt. Its first kilobytes tell, before half a
    // gigabyte is downloaded.
    let head = http::read_range(client, &release.url, 0, HEADER).await?;
    if built_for(&head.bytes) != Some(app.arch) {
        return Err(Error::parse(
            "chrome installer",
            format!("{} is not for {}", release.url, app.arch),
        ));
    }
    Ok(Some(release))
}

// ── .NET Desktop Runtime ────────────────────────────────────────────────────

pub const DOTNET_FILES: &str = "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/";

pub async fn dotnet_desktop(
    client: &reqwest::Client,
    entry: &CatalogApp,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    let Some(line) = entry.matcher.part(app, "line") else {
        return Ok(None);
    };
    let index = http::get_json_for(client, components::DOTNET_INDEX, purpose).await?;
    let Some(channel) = components::parse_dotnet_index(&index)
        .into_iter()
        .find(|c| c.channel == line)
    else {
        return Ok(None);
    };
    // Also for a line that is out of support: its last fixes are still fixes.
    if !is_plain_version(&channel.latest_runtime) {
        return Ok(None);
    }
    if purpose == Purpose::Scan {
        let (published, security) = dotnet_facts(&index, &line);
        return Ok(Some(Release {
            published,
            security,
            version: channel.latest_runtime,
            ..Release::default()
        }));
    }
    let releases = http::get_json_for(client, &channel.releases_json, purpose).await?;
    let rid = format!("win-{}", app.arch);
    let Some((version, url, sha512)) =
        components::dotnet_installer(&releases, "windowsdesktop", &rid)
    else {
        return Ok(None);
    };
    if !url.starts_with(DOTNET_FILES) {
        return Err(outside(entry, DOTNET_FILES));
    }
    Ok(Some(Release {
        version,
        url,
        sha512: Some(sha512),
        ..Release::default()
    }))
}

fn outside(entry: &CatalogApp, prefix: &str) -> Error {
    Error::security(
        "direct",
        format!("{}: download URL is outside {prefix}", entry.id),
    )
}

// ── A page that names the newest version ────────────────────────────────────

/// `template` with the groups `found` in the publisher's page filled in.
///
/// What a page says ends up in an address, so only what a version is made of
/// gets through: nothing that could lead to another folder or another host.
fn filled(template: &str, found: &regex::Captures, names: &[&str]) -> Option<String> {
    let mut out = template.to_string();
    for name in names {
        let value = found.name(name).map_or("", |m| m.as_str());
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_');
        if !value.bytes().all(plain) || value.contains("..") {
            return None;
        }
        out = out.replace(&format!("{{{name}}}"), value);
    }
    (!out.contains(['{', '}'])).then_some(out)
}

/// What the page of `source` offers an install of `installed`: the version as
/// the installer records it, its address and where the checksum is.
fn offered(
    source: &TextSource,
    body: &str,
    installed: &str,
    arch: &str,
) -> Option<(String, String, Option<String>)> {
    let file = source.files.get(arch)?;
    let pattern = regex::Regex::new(&source.version).ok()?;
    let names: Vec<&str> = pattern.capture_names().flatten().collect();
    let line = |v: &str| -> Option<Vec<u64>> {
        let parts = source.same_line?;
        let numbers = v.split('.').take(parts).map(|n| n.parse().ok());
        let numbers: Option<Vec<u64>> = numbers.collect();
        numbers.filter(|n| n.len() == parts)
    };
    let own = line(installed.trim());
    let newest = |same_line: bool| {
        pattern
            .captures_iter(body)
            .filter_map(|found| {
                let v = found.name("v")?.as_str();
                (!same_line || line(v) == own).then(|| (Version::parse(v), found))
            })
            .reduce(|best, next| match best.0.is_upgrade_to(&next.0) {
                true => next,
                false => best,
            })
    };
    let (_, found) = own
        .is_some()
        .then(|| newest(true))
        .flatten()
        .or_else(|| newest(false))?;
    let fill = |template: &str| filled(template, &found, &names);
    let checksum = match &source.checksum {
        Some(checksum) => Some(fill(&checksum.page)?),
        None => None,
    };
    Some((
        fill(source.recorded.as_deref().unwrap_or("{v}"))?,
        fill(file)?,
        checksum,
    ))
}

/// A checksum in hex or, as Electron's update feeds have it, in base64.
/// KeePass writes it in groups of eight.
fn digest(text: &str, bytes: usize) -> Option<String> {
    use base64::Engine;
    let text: String = text.split_whitespace().collect();
    if text.len() == bytes * 2 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(text.to_ascii_lowercase());
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(&text)
        .ok()?;
    (raw.len() == bytes).then(|| hex::encode(raw))
}

/// The SHA-256 and SHA-512 that `body` names for the installer at `url`.
fn named_checksums(
    pattern: &str,
    body: &str,
    url: &str,
) -> Option<(Option<String>, Option<String>)> {
    let file = url.rsplit('/').next()?.replace("%20", " ");
    let pattern = pattern.replace("{file}", &regex::escape(&file));
    let found = regex::Regex::new(&pattern).ok()?.captures(body)?;
    let of = |name: &str, bytes| digest(found.name(name)?.as_str(), bytes);
    let both = (of("sha256", 32), of("sha512", 64));
    (both.0.is_some() || both.1.is_some()).then_some(both)
}

pub async fn text(
    client: &reqwest::Client,
    entry: &CatalogApp,
    source: &TextSource,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    if !source.files.contains_key(app.arch) {
        return Ok(None);
    }
    let unreadable = |why: &str| Error::parse(format!("{} versions", entry.id), why);
    let body = http::get_text_for(client, &source.page, purpose).await?;
    let installed = app.display_version.as_deref().unwrap_or_default();
    let (version, url, checksum) = offered(source, &body, installed, app.arch)
        .ok_or_else(|| unreadable("the publisher's page names no version"))?;
    let mut release = Release {
        version,
        url,
        ..Release::default()
    };
    if let (Purpose::Install, Some(checksum), Some(page)) = (purpose, &source.checksum, checksum) {
        let body = if page == source.page {
            body
        } else {
            http::get_text_for(client, &page, purpose).await?
        };
        (release.sha256, release.sha512) = named_checksums(&checksum.pattern, &body, &release.url)
            .ok_or_else(|| unreadable("the publisher names no checksum for the installer"))?;
    }
    Ok(Some(release))
}

// ── One address for whatever is newest ──────────────────────────────────────

/// What lies behind an address that never changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Found {
    /// Where the address leads right now.
    url: String,
    version: String,
    size: u64,
}

const HEADER: u64 = 4096;
/// Version, icons and manifest of an installer are a few kilobytes.
const MAX_RESOURCES: u64 = 4 * 1024 * 1024;

pub async fn latest(
    client: &reqwest::Client,
    entry: &CatalogApp,
    app: &InstalledApp,
    purpose: Purpose,
) -> Result<Option<Release>> {
    let Source::Latest {
        urls,
        download_prefix,
    } = &entry.source
    else {
        return Ok(None);
    };
    let Some(address) = urls.get(app.arch) else {
        return Ok(None);
    };
    let found = look(client, address, purpose).await?;
    if !found.url.starts_with(download_prefix.as_str()) {
        return Err(outside(entry, download_prefix));
    }
    Ok(Some(Release {
        version: found.version,
        sha256: sha256_in_url(&found.url),
        // Where it leads now, so that what was looked at is what is downloaded.
        url: found.url,
        size_bytes: Some(found.size),
        ..Release::default()
    }))
}

/// Read which version `address` leads to, without downloading the installer.
async fn look(client: &reqwest::Client, address: &str, purpose: Purpose) -> Result<Found> {
    let key = format!("version of {address}");
    let known = http::remembered(&key, purpose)
        .and_then(|(text, age)| Some((serde_json::from_str::<Found>(&text).ok()?, age)));
    if let Some((found, age)) = &known
        && *age < http::SCAN_MAX_AGE
    {
        return Ok(found.clone());
    }
    let head = match http::read_range(client, address, 0, HEADER).await {
        Ok(head) => head,
        Err(e) => {
            return match known {
                Some((found, age)) if age < http::STALE_MAX_AGE => Ok(found),
                _ => Err(e),
            };
        }
    };
    let found = match known {
        // The address of the file contains its hash: same address, same file.
        Some((found, _)) if found.url == head.url && sha256_in_url(&head.url).is_some() => found,
        _ => {
            let unreadable = |why: &str| Error::parse(address, why);
            let (from, len) =
                resources(&head.bytes).ok_or_else(|| unreadable("not a Windows program"))?;
            if len > MAX_RESOURCES {
                return Err(unreadable("its resources are too large to be read"));
            }
            let part = http::read_range(client, &head.url, from, len).await?;
            Found {
                version: file_version(&part.bytes)
                    .ok_or_else(|| unreadable("the installer names no version"))?,
                url: head.url,
                size: head.total,
            }
        }
    };
    if let Ok(text) = serde_json::to_string(&found) {
        http::remember(&key, purpose, text);
    }
    Ok(found)
}

/// Microsoft puts the hash of a download into its address:
/// `.../<build>/<SHA-256>/VC_redist.x64.exe`.
fn sha256_in_url(url: &str) -> Option<String> {
    let folder = url.rsplit('/').nth(1)?;
    catalog::is_sha256_hex(folder).then(|| folder.to_ascii_lowercase())
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Where the header of a Windows program starts.
fn pe_header(head: &[u8]) -> Option<usize> {
    let pe = u32_at(head, 0x3c)? as usize;
    let is_one = head.get(..2)? == b"MZ" && head.get(pe..pe.checked_add(4)?)? == b"PE\0\0";
    is_one.then_some(pe)
}

/// The architecture a program was built for, from its first bytes.
fn built_for(head: &[u8]) -> Option<&'static str> {
    match u16_at(head, pe_header(head)? + 4)? {
        0x8664 => Some("x64"),
        0xaa64 => Some("arm64"),
        0x014c => Some("x86"),
        _ => None,
    }
}

/// Where the resources of a program lie in its file, from its first bytes.
fn resources(head: &[u8]) -> Option<(u64, u64)> {
    let pe = pe_header(head)?;
    let sections = pe + 24 + usize::from(u16_at(head, pe + 20)?);
    (0..usize::from(u16_at(head, pe + 6)?)).find_map(|i| {
        let section = sections + i * 40;
        (head.get(section..section + 8)? == b".rsrc\0\0\0").then_some(())?;
        Some((
            u32_at(head, section + 20)?.into(),
            u32_at(head, section + 16)?.into(),
        ))
    })
}

/// The file version in the resources of a program.
fn file_version(resources: &[u8]) -> Option<String> {
    // VS_FIXEDFILEINFO: its signature, then the version of the structure.
    const MARK: [u8; 8] = [0xBD, 0x04, 0xEF, 0xFE, 0, 0, 1, 0];
    let at = resources.windows(MARK.len()).position(|w| w == MARK)? + MARK.len();
    let half = |i: usize| u16_at(resources, at + i * 2);
    // Two numbers of 32 bits, the higher half of each comes second.
    Some(format!(
        "{}.{}.{}.{}",
        half(1)?,
        half(0)?,
        half(3)?,
        half(2)?
    ))
}

/// `args` with `{install_dir}` replaced by where the program lives.
///
/// Mozilla's setup looks for its switches outside of quotes only, and Rust
/// quotes an argument with a space in it as a whole. So the folder is handed
/// over in the pieces between its spaces, which end up on the command line
/// exactly as they were. A folder for which that is not so is refused.
#[cfg(any(windows, test))]
pub fn with_install_dir(args: Vec<String>, dir: Option<&Path>) -> Result<Vec<String>> {
    const PLACE: &str = "{install_dir}";
    if !args.iter().any(|a| a.contains(PLACE)) {
        return Ok(args);
    }
    let dir = dir.map(|d| d.to_string_lossy()).unwrap_or_default();
    let dir = dir.trim_end_matches('\\');
    if dir.is_empty()
        || dir != dir.trim()
        || dir.contains("  ")
        || dir.contains(['\t', '"', '\'', '`', '/'])
    {
        return Err(Error::unavailable(
            "direct",
            format!("the installer cannot be told to use the folder {dir:?}"),
        ));
    }
    Ok(args
        .iter()
        .flat_map(|a| {
            let filled = a.replace(PLACE, dir);
            filled.split(' ').map(str::to_string).collect::<Vec<_>>()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mozillas_lines_are_never_mixed_up() {
        let firefox = json!({
            "FIREFOX_ESR": "153.9.0esr",
            "FIREFOX_ESR115": "115.47.0esr",
            "FIREFOX_ESR_NEXT": "",
            "LATEST_FIREFOX_DEVEL_VERSION": "163.0b7",
            "LATEST_FIREFOX_VERSION": "162.0.2",
        });
        let of = |channel: &str| mozilla_version(&firefox, "firefox", channel);
        assert_eq!(of("release").as_deref(), Some("162.0.2"));
        assert_eq!(of("esr").as_deref(), Some("153.9.0esr"));
        for other in ["beta", "aurora", "nightly", "default", ""] {
            assert_eq!(of(other), None, "{other}");
        }
        // A beta where the release belongs is not a release.
        let wrong = json!({ "LATEST_FIREFOX_VERSION": "163.0b7", "FIREFOX_ESR": "162.0.2" });
        assert_eq!(mozilla_version(&wrong, "firefox", "release"), None);
        assert_eq!(mozilla_version(&wrong, "firefox", "esr"), None);
    }

    #[test]
    fn the_day_of_a_release_is_read_where_the_publisher_names_it() {
        let at = |text: &str| Some(text.parse::<jiff::Timestamp>().unwrap());
        let chrome = json!({ "releases": [
            { "version": "159.0.1.2", "serving": { "startTime": "2026-12-21T18:42:19.454611Z" } },
            { "version": "159.0.1.2", "serving": { "startTime": "2026-12-17T19:37:00Z" } },
            { "version": "158.0.1.2", "serving": { "startTime": "2026-12-01T19:37:00Z" } }
        ]});
        assert_eq!(
            chrome_published(&chrome, "159.0.1.2"),
            at("2026-12-17T19:37:00Z")
        );
        assert_eq!(chrome_published(&chrome, "160.0.1.2"), None);

        let dotnet = json!({ "releases-index": [
            { "channel-version": "10.0", "latest-release-date": "2026-12-08", "security": true },
            { "channel-version": "9.0", "latest-release-date": "soon" }
        ]});
        assert_eq!(
            dotnet_facts(&dotnet, "10.0"),
            (at("2026-12-08T00:00:00Z"), true)
        );
        assert_eq!(dotnet_facts(&dotnet, "9.0"), (None, false));
        assert_eq!(dotnet_facts(&dotnet, "8.0"), (None, false));
    }

    fn text_source(value: Value) -> TextSource {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_page_names_the_version_and_the_address_is_made_from_it() {
        let gimp = text_source(json!({
            "page": "https://www.gimp.org/gimp_versions.json",
            "version": r#""gimp-(?P<v>(?P<line>\d+\.\d+)\.\d+)-setup(?P<again>-\d+)?\.exe""#,
            "files": { "x64": "https://download.gimp.org/gimp/v{line}/windows/gimp-{v}-setup{again}.exe" }
        }));
        let page = r#""gimp-3.2.8-setup.exe" "gimp-3.2.10-setup-1.exe" "gimp-3.4.0-RC1-setup.exe""#;
        let (version, url, checksum) = offered(&gimp, page, "3.0.4", "x64").unwrap();
        assert_eq!(version, "3.2.10");
        assert_eq!(
            url,
            "https://download.gimp.org/gimp/v3.2/windows/gimp-3.2.10-setup-1.exe"
        );
        assert_eq!(checksum, None);
        assert_eq!(offered(&gimp, page, "3.0.4", "arm64"), None);
        assert_eq!(offered(&gimp, "maintenance", "3.0.4", "x64"), None);

        // Zoom's package leaves out the third number.
        let zoom = text_source(json!({
            "page": "https://zoom.us/x",
            "version": r"(?P<v>(?P<a>\d+)\.(?P<b>\d+)\.\d+\.(?P<d>\d+))",
            "recorded": "{a}.{b}.{d}",
            "files": { "x64": "https://cdn.zoom.us/prod/{v}/x64/Z.msi" }
        }));
        let (version, url, _) = offered(&zoom, "7.3.0.55624", "7.2.1", "x64").unwrap();
        assert_eq!(version, "7.3.55624");
        assert_eq!(url, "https://cdn.zoom.us/prod/7.3.0.55624/x64/Z.msi");
    }

    #[test]
    fn a_line_is_kept_only_while_the_publisher_lists_it() {
        let office = text_source(json!({
            "page": "https://download.documentfoundation.org/libreoffice/stable/",
            "version": r#"href="(?P<v>\d+\.\d+\.\d+)/""#,
            "files": { "x64": "https://download.documentfoundation.org/{v}/L.msi" },
            "same_line": 2
        }));
        let page = r#"href="26.2.7/" href="26.8.3/" href="26.8.4/""#;
        let of = |installed: &str| offered(&office, page, installed, "x64").unwrap().0;
        assert_eq!(of("26.2.3.2"), "26.2.7");
        assert_eq!(of("26.8.1.1"), "26.8.4");
        assert_eq!(of("25.2.7.2"), "26.8.4", "that line is gone");
        assert_eq!(of("unknown"), "26.8.4");
    }

    #[test]
    fn a_page_cannot_lead_anywhere_else() {
        let source = text_source(json!({
            "page": "https://example.org/",
            "version": r"version=(?P<v>\S+)",
            "files": { "x64": "https://example.org/files/{v}/setup.exe" }
        }));
        let of = |page: &str| offered(&source, page, "1.0", "x64").map(|o| o.1);
        assert_eq!(
            of("version=1.2").as_deref(),
            Some("https://example.org/files/1.2/setup.exe")
        );
        for bad in ["1/../../evil", "1..2", "1@evil.org", "1?x=", "1%2f", "1{v}"] {
            assert_eq!(of(&format!("version={bad}")), None, "{bad}");
        }
    }

    #[test]
    fn the_checksum_belongs_to_the_very_file() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let sums =
            format!("{a}  w64/putty-64bit-0.85-installer.msi\n{b}  w32/putty-0.85-installer.msi\n");
        let pattern = r"(?P<sha256>[0-9a-f]{64})\s+\S*/{file}\n";
        let of = |url: &str| named_checksums(pattern, &sums, url);
        assert_eq!(
            of("https://the.earth.li/0.85/w32/putty-0.85-installer.msi"),
            Some((Some(b), None))
        );
        assert_eq!(
            of("https://the.earth.li/0.85/w32/putty-0.86-installer.msi"),
            None
        );

        // Electron's feeds: base64, and names with spaces.
        let sha512 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, [7u8; 64]);
        let feed = format!("files:\n  - url: Notion Setup 7.48.0.exe\n    sha512: {sha512}\n");
        let pattern = r"url: {file}\s+sha512: (?P<sha512>\S+)";
        let url = "https://desktop-release.notion-static.com/Notion%20Setup%207.48.0.exe";
        assert_eq!(
            named_checksums(pattern, &feed, url),
            Some((None, Some("07".repeat(64))))
        );
        assert_eq!(
            named_checksums(pattern, &feed.replace(&sha512, "c2hvcnQ="), url),
            None
        );

        // KeePass: capitals in groups of eight.
        let page = format!("SHA-256: <code>{}</code>", ["ABCDEF01"; 8].join(" "));
        let pattern = r"SHA-256: <code>(?P<sha256>[0-9A-F ]+)</code>";
        let of = |page: &str| named_checksums(pattern, page, url);
        assert_eq!(of(&page), Some((Some("abcdef01".repeat(8)), None)));
        assert_eq!(of(&page.replace("01 ", " ")), None);
    }

    #[test]
    fn the_channel_is_read_from_the_program_itself() {
        let prefs = |c: &str| format!("// comment\npref(\"app.update.channel\", \"{c}\");\n");
        assert_eq!(mozilla_channel(&prefs("release")), Some("release"));
        assert_eq!(mozilla_channel(&prefs("beta")), Some("beta"));
        assert_eq!(mozilla_channel("pref(\"other\", \"release\");"), None);
    }

    fn install(entry: &CatalogApp, dir: Option<&Path>) -> InstalledApp {
        InstalledApp {
            install_dir: dir.map(Path::to_path_buf),
            ..entry.example(Scope::Machine, "x64")
        }
    }

    #[test]
    fn a_beta_or_an_unreadable_channel_is_not_updated() {
        let entry = catalog::with_drafts().find("firefox").unwrap().clone();
        let dir = tempfile::tempdir().unwrap();
        let app = install(&entry, Some(dir.path()));
        assert!(on_the_line(&entry, &app).is_err(), "no file");
        assert!(on_the_line(&entry, &install(&entry, None)).is_err());

        let prefs = dir.path().join("defaults").join("pref");
        std::fs::create_dir_all(&prefs).unwrap();
        for (channel, expected) in [("release", true), ("beta", false), ("esr", false)] {
            let text = format!("pref(\"app.update.channel\", \"{channel}\");");
            std::fs::write(prefs.join("channel-prefs.js"), text).unwrap();
            assert_eq!(on_the_line(&entry, &app).unwrap(), expected, "{channel}");
        }
    }

    #[test]
    fn a_hash_belongs_to_one_language_and_architecture() {
        let hash = "a".repeat(64);
        let file = mozilla_file("firefox", "162.0.2", "x64", "de").unwrap();
        assert_eq!(file, "win64/de/Firefox Setup 162.0.2.exe");
        let line = |name: &str| format!("{hash}  {name}");
        assert_eq!(hash_in_line(&line(&file), &file), Some(hash.clone()));
        for other in [
            "win32/de/Firefox Setup 162.0.2.exe",
            "win64/en-US/Firefox Setup 162.0.2.exe",
            "win64/de/Firefox Setup 162.0.2.msi",
            "update/win64/de/Firefox Setup 162.0.2.exe",
        ] {
            assert_eq!(hash_in_line(&line(other), &file), None, "{other}");
        }
    }

    /// Google's answer on 23 December 2026, shortened.
    #[test]
    fn chrome_waits_until_everybody_gets_a_version() {
        let mut list = json!({ "releases": [
            { "version": "160.0.8195.45", "fraction": 0 },
            { "version": "160.0.8195.44", "fraction": 0.005 },
            { "version": "159.0.8154.113", "fraction": 0.99 },
            { "version": "158.0.8127.110", "fraction": 1 },
        ]});
        assert_eq!(chrome_version(&list).as_deref(), Some("159.0.8154.113"));
        list["releases"][2]["fraction"] = json!(0.25);
        assert_eq!(chrome_version(&list).as_deref(), Some("158.0.8127.110"));
        list["releases"][3]["fraction"] = json!(0.5);
        assert_eq!(chrome_version(&list), None);
    }

    #[test]
    fn only_the_stable_chrome_is_updated() {
        assert!(chrome_is_stable(
            r#""C:\x\setup.exe" --uninstall --channel=stable --system-level"#
        ));
        assert!(chrome_is_stable(r#""C:\x\setup.exe" --uninstall"#));
        assert!(!chrome_is_stable(
            "setup.exe --uninstall --channel=extended"
        ));
        assert!(!chrome_is_stable(
            "setup.exe --uninstall --channel=beta --x"
        ));
    }

    #[test]
    fn chromes_installer_is_the_one_that_was_asked_for() {
        let answer = |url: &str, version: &str, hash: &str| {
            json!({ "response": { "app": [{ "updatecheck": {
                "urls": { "url": [
                    { "codebase": "http://dl.google.com/release2/chrome/a_1/" },
                    { "codebase": url },
                ]},
                "manifest": { "version": version, "packages": { "package": [
                    { "name": "1.2.3.4_chrome_installer.exe", "size": 7, "hash_sha256": hash },
                ]}},
            }}]}})
        };
        let good = "https://dl.google.com/release2/chrome/a_1/";
        let hash = "B".repeat(64);
        let found = chrome_installer(&answer(good, "1.2.3.4", &hash), "1.2.3.4").unwrap();
        assert_eq!(found.url, format!("{good}1.2.3.4_chrome_installer.exe"));
        assert_eq!(found.sha256, Some("b".repeat(64)));
        assert_eq!(found.size_bytes, Some(7));

        assert!(chrome_installer(&answer(good, "1.2.3.5", &hash), "1.2.3.4").is_none());
        assert!(chrome_installer(&answer(good, "1.2.3.4", "abc"), "1.2.3.4").is_none());
        let elsewhere = answer("https://example.org/chrome/", "1.2.3.4", &hash);
        assert!(chrome_installer(&elsewhere, "1.2.3.4").is_none());
    }

    #[test]
    fn microsofts_address_names_the_hash() {
        let hash = "7ACA0477C32519E54D888102ECF02495C8C05F83D61858A73BF75958DDC29835";
        let base = "https://download.visualstudio.microsoft.com/download/pr/c5d455ba";
        assert_eq!(
            sha256_in_url(&format!("{base}/{hash}/VC_redist.x64.exe")),
            Some(hash.to_ascii_lowercase())
        );
        assert_eq!(sha256_in_url(&format!("{base}/VC_redist.x64.exe")), None);
    }

    #[test]
    fn a_version_is_read_from_two_pieces_of_the_file() {
        let mut head = vec![0u8; 512];
        head[..2].copy_from_slice(b"MZ");
        head[0x3c] = 0x80;
        head[0x80..0x84].copy_from_slice(b"PE\0\0");
        head[0x86] = 2; // sections
        assert_eq!(built_for(&head), None);
        for (machine, arch) in [(0x8664u16, "x64"), (0xaa64, "arm64"), (0x014c, "x86")] {
            head[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
            assert_eq!(built_for(&head), Some(arch));
        }
        head[0x94] = 0x10; // size of the optional header
        let first = 0x80 + 24 + 0x10;
        head[first..first + 5].copy_from_slice(b".text");
        let second = first + 40;
        head[second..second + 5].copy_from_slice(b".rsrc");
        head[second + 16..second + 20].copy_from_slice(&15_360u32.to_le_bytes());
        head[second + 20..second + 24].copy_from_slice(&448_000u32.to_le_bytes());
        assert_eq!(resources(&head), Some((448_000, 15_360)));
        assert_eq!(resources(&head[..second + 10]), None, "cut off");
        assert_eq!(resources(b"<html>"), None);
        head[0x3c..0x40].copy_from_slice(&[0xFF; 4]);
        assert_eq!(resources(&head), None, "a header beyond the end");

        // 14.52.37025.0, as Microsoft's installer has it.
        let mut part = vec![1u8; 100];
        for value in [0xFEEF_04BDu32, 0x0001_0000, 0x000E_0034, 0x90A1_0000] {
            part.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(file_version(&part).as_deref(), Some("14.52.37025.0"));
        assert_eq!(file_version(&part[..112]), None);
    }

    #[test]
    fn the_folder_reaches_the_setup_unquoted() {
        let args = || {
            vec![
                "/S".to_string(),
                "/InstallDirectoryPath={install_dir}".into(),
            ]
        };
        let line = |dir: &str| {
            with_install_dir(args(), Some(Path::new(dir))).map(|args| {
                // An argument with a space would be put in quotes.
                assert!(args.iter().all(|a| !a.contains(' ') && !a.is_empty()));
                args.join(" ")
            })
        };
        assert_eq!(
            line(r"C:\Program Files\Mozilla Firefox\").unwrap(),
            r"/S /InstallDirectoryPath=C:\Program Files\Mozilla Firefox"
        );
        for odd in ["", r"C:\two  spaces", r"C:\it's", "C:/a", r#"C:\a" /x"#] {
            assert!(line(odd).is_err(), "{odd}");
        }
        assert!(with_install_dir(args(), None).is_err());
        let plain = vec!["/a b".to_string()];
        assert_eq!(with_install_dir(plain.clone(), None).unwrap(), plain);
    }
}
