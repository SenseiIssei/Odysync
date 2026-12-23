//! Drafts catalog entries, proves them against the real installers, and checks
//! the ones that exist. For maintainers and CI; not part of Odysync itself.
//!
//! ```text
//! cargo run -p odysync-backends --example catalog_tool -- <command>
//!
//!   draft <winget-id>[@version] [id]  propose an entry; downloads no installer
//!   prove <id>|--drafts [out-dir]     download and read an entry's installers (CI)
//!   check [--drafts]                  resolve every entry, compare with winget
//!   inspect <file>                    read a file that is already here
//! ```
//!
//! No command ever runs an installer.

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use odysync_backends::direct::catalog::{self, Catalog, CatalogApp, InstalledApp, Release, Scope};
use odysync_backends::direct::http::{self, Purpose};
use odysync_backends::direct::{resolve, signer, sources};
use odysync_core::version::Version;
use odysync_verify::SignatureStatus;
use serde_json::Value;

mod draft;
mod evidence;
mod inspect;

use evidence::{Evidence, FileEvidence};

const DRAFTS: &str = include_str!("../../catalog/drafts.json");
/// Catalog id to winget id, for a second opinion on version and hash.
const WINGET_IDS: &str = include_str!("../../catalog/winget-ids.json");

const MANIFESTS: &str = "manifests";
const RAW: &str = "https://raw.githubusercontent.com/microsoft/winget-pkgs/master";
const API: &str = "https://api.github.com/repos/microsoft/winget-pkgs/contents";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["draft", winget] => draft_entry(winget, None).await,
        ["draft", winget, id] => draft_entry(winget, Some(id)).await,
        ["prove", what] => prove(what, Path::new("catalog-evidence")).await,
        ["prove", what, out] => prove(what, Path::new(out)).await,
        ["check"] => check(&Catalog::embedded().apps).await,
        ["check", "--drafts"] => check_drafts().await,
        ["inspect", file] => inspect_file(Path::new(file)).await,
        _ => Err(anyhow!(
            "usage: draft <winget-id>[@version] [id] | prove <id>|--drafts [out-dir] | check [--drafts] | inspect <file>"
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(http::client(None, Duration::from_secs(60))?)
}

/// GET without the app's own answer cache: this tool leaves no trace there.
async fn text(client: &reqwest::Client, url: &str) -> Result<String> {
    let mut request = client.get(url).timeout(Duration::from_secs(30));
    if url.starts_with("https://api.github.com/")
        && let Ok(token) = std::env::var("GITHUB_TOKEN")
        && !token.trim().is_empty()
    {
        request = request.bearer_auth(token.trim());
    }
    let response = request.send().await?.error_for_status()?;
    Ok(response.text().await?)
}

// ── winget ──────────────────────────────────────────────────────────────────

fn manifest_dir(winget: &str) -> Result<String> {
    let first = winget
        .chars()
        .next()
        .filter(char::is_ascii_alphanumeric)
        .ok_or_else(|| anyhow!("{winget:?} is not a winget id"))?
        .to_ascii_lowercase();
    if winget.contains(['/', '\\', '?', '#']) || !winget.contains('.') {
        bail!("{winget:?} is not a winget id");
    }
    Ok(format!("{MANIFESTS}/{first}/{}", winget.replace('.', "/")))
}

/// The newest version winget has a manifest for.
async fn winget_version(client: &reqwest::Client, winget: &str) -> Result<String> {
    let body = text(client, &format!("{API}/{}", manifest_dir(winget)?)).await?;
    let list: Value = serde_json::from_str(&body)?;
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["type"] == "dir")
        .filter_map(|e| e["name"].as_str())
        .filter(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        .map(|n| (Version::parse(n), n))
        .filter(|(v, _)| v.is_known() && !v.is_prerelease())
        .reduce(|best, next| {
            if best.0.is_upgrade_to(&next.0) {
                next
            } else {
                best
            }
        })
        .map(|(_, n)| n.to_string())
        .ok_or_else(|| anyhow!("winget lists no version of {winget}"))
}

async fn manifest(
    client: &reqwest::Client,
    winget: &str,
    version: &str,
    part: &str,
) -> Result<String> {
    let dir = manifest_dir(winget)?;
    let url = format!("{RAW}/{dir}/{version}/{winget}.{part}.yaml");
    text(client, &url).await.with_context(|| url)
}

fn winget_id(id: &str) -> Option<String> {
    let ids: Value = serde_json::from_str(WINGET_IDS).ok()?;
    ids[id].as_str().map(str::to_string)
}

/// The hash winget records for exactly this download.
async fn winget_hash(client: &reqwest::Client, id: &str, release: &Release) -> Option<String> {
    let winget = winget_id(id)?;
    let yaml = manifest(client, &winget, &release.version, "installer")
        .await
        .ok()?;
    draft::installers(&yaml)
        .into_iter()
        .find(|i| i.get("InstallerUrl") == Some(&release.url))?
        .get("InstallerSha256")
        .filter(|h| catalog::is_sha256_hex(h))
        .map(|h| h.to_ascii_lowercase())
}

// ── draft ───────────────────────────────────────────────────────────────────

async fn draft_entry(winget: &str, id: Option<&str>) -> Result<()> {
    let client = client()?;
    let (winget, version) = match winget.split_once('@') {
        Some((winget, version)) => (winget, version.to_string()),
        None => (winget, winget_version(&client, winget).await?),
    };
    let id = id.map(str::to_string).unwrap_or_else(|| {
        winget
            .rsplit('.')
            .next()
            .unwrap_or(winget)
            .to_ascii_lowercase()
    });
    let installer = manifest(&client, winget, &version, "installer").await?;
    let locale = manifest(&client, winget, &version, "locale.en-US").await?;
    let (entry, notes) =
        draft::entry_from_manifest(&id, &installer, &locale).map_err(|e| anyhow!(e))?;
    println!("{}", serde_json::to_string_pretty(&entry)?);
    eprintln!("\nfrom {winget} {version}; nothing here is proven yet");
    for note in notes {
        eprintln!("- {note}");
    }
    Ok(())
}

// ── prove ───────────────────────────────────────────────────────────────────

/// An install that would be offered this entry's file.
fn install_of(entry: &CatalogApp, scope: &str, arch: &str) -> Result<InstalledApp> {
    let scope = if scope == "user" {
        Scope::User
    } else {
        Scope::Machine
    };
    let arch = match arch {
        "x64" => "x64",
        "x86" => "x86",
        "arm64" => "arm64",
        other => bail!("unknown architecture {other}"),
    };
    Ok(entry.example(scope, arch))
}

/// SHA-512 of a file, for the publisher who names that one.
fn sha512_of(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha512};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha512::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex::encode(hasher.finalize())),
            n => hasher.update(&buf[..n]),
        }
    }
}

async fn prove(what: &str, out: &Path) -> Result<()> {
    if !cfg!(windows) {
        bail!("signatures of Windows installers can only be read on Windows");
    }
    // Installers belong on a machine that is thrown away.
    if std::env::var("CI").as_deref() != Ok("true") {
        bail!("prove downloads installers and runs in CI only; use inspect for a file you have");
    }
    let run = format!(
        "{}/{}/actions/runs/{}",
        std::env::var("GITHUB_SERVER_URL").context("GITHUB_SERVER_URL")?,
        std::env::var("GITHUB_REPOSITORY").context("GITHUB_REPOSITORY")?,
        std::env::var("GITHUB_RUN_ID").context("GITHUB_RUN_ID")?,
    );

    let drafts: Value = serde_json::from_str(DRAFTS)?;
    let mut entries: Vec<(CatalogApp, Option<Value>)> = Vec::new();
    for raw in drafts["apps"].as_array().into_iter().flatten() {
        let entry: CatalogApp = serde_json::from_value(raw.clone())?;
        if what == "--drafts" || entry.id == what {
            entries.push((entry, Some(raw.clone())));
        }
    }
    if let Some(entry) = Catalog::embedded().find(what) {
        entries.push((entry.clone(), None));
    }
    if entries.is_empty() {
        bail!("{what} is neither a draft nor in the catalog");
    }

    std::fs::create_dir_all(out)?;
    let client = client()?;
    let mut failed = Vec::new();
    for (entry, raw) in entries {
        println!("== {}", entry.id);
        if let Err(e) = prove_entry(&client, entry.clone(), raw, &run, out).await {
            println!("   NOT PROVEN: {e:#}");
            failed.push(entry.id);
        }
    }
    if !failed.is_empty() {
        bail!("not proven: {}", failed.join(", "));
    }
    Ok(())
}

async fn prove_entry(
    client: &reqwest::Client,
    mut entry: CatalogApp,
    raw: Option<Value>,
    run: &str,
    out: &Path,
) -> Result<()> {
    let mut files: Vec<FileEvidence> = Vec::new();
    let mut version: Option<String> = None;
    for (scope, arch) in evidence::targets(&entry) {
        let app = install_of(&entry, &scope, &arch)?;
        let release = resolve(client, &entry, &app, Purpose::Install)
            .await?
            .ok_or_else(|| anyhow!("no release for {scope} {arch}"))?;
        // A release published between two files would mix two versions.
        if version.as_ref().is_some_and(|v| *v != release.version) {
            bail!("the publisher released {} meanwhile", release.version);
        }
        // One installer may serve several architectures; read it once.
        let file = match files.iter().find(|f| f.url == release.url) {
            Some(same) => FileEvidence {
                scope,
                arch,
                ..same.clone()
            },
            None => read_release(client, &entry.id, &release, scope, arch).await?,
        };
        println!(
            "   {} {} {} {} | {} | confirmed by {:?}",
            file.scope,
            file.arch,
            file.kind,
            release.version,
            file.signer_subject,
            file.hash_confirmed_by
        );
        version = Some(release.version);
        files.push(file);
    }

    // A draft names no signer. The one that was read becomes the proposal, and
    // a person decides whether that is the publisher.
    if entry.signer == draft::UNPROVEN_SIGNER {
        let subject = files.first().map(|f| f.signer_subject.as_str());
        entry.signer = signer::parse_subject(subject.unwrap_or_default())
            .into_iter()
            .find(|(k, _)| k == "CN")
            .map(|(_, v)| v)
            .ok_or_else(|| anyhow!("the signer has no name"))?;
        println!("   proposed signer: {}", entry.signer);
    }

    let evidence = Evidence {
        schema: evidence::SCHEMA,
        id: entry.id.clone(),
        version: version.unwrap_or_default(),
        checked_at: jiff::Timestamp::now().to_string(),
        run: run.to_string(),
        files,
    };
    let mut json = serde_json::to_string_pretty(&evidence)?;
    json.push('\n');
    std::fs::write(out.join(format!("{}.json", entry.id)), json)?;
    if let Some(mut raw) = raw {
        raw["signer"] = Value::String(entry.signer.clone());
        std::fs::write(
            out.join(format!("{}.entry.json", entry.id)),
            serde_json::to_string_pretty(&raw)?,
        )?;
    }

    let problems = evidence::problems(&entry, &evidence);
    if !problems.is_empty() {
        bail!("{}", problems.join("; "));
    }
    Ok(())
}

/// Download one installer, read it, and delete it again.
async fn read_release(
    client: &reqwest::Client,
    id: &str,
    release: &Release,
    scope: String,
    arch: String,
) -> Result<FileEvidence> {
    let dir = http::DownloadDir::new(&format!("prove-{id}-{arch}"))?;
    let path = dir
        .path()
        .join(http::file_name_for(&release.url, "installer.bin"));
    let sha256 = http::download(client, &release.url, &path, |_, _| {}).await?;

    let mut hash_confirmed_by = Vec::new();
    for (who, hash) in [
        ("publisher", release.sha256.clone()),
        ("winget", winget_hash(client, id, release).await),
    ] {
        match hash {
            Some(h) if h == sha256 => hash_confirmed_by.push(who.to_string()),
            Some(h) => bail!("{who} says {h}, the download is {sha256}"),
            None => {}
        }
    }
    if let Some(named) = &release.sha512 {
        let own = sha512_of(&path)?;
        if own != *named {
            bail!("publisher says {named}, the download is {own}");
        }
        hash_confirmed_by.push("publisher".to_string());
    }
    let read = read_file(&path).await?;
    Ok(FileEvidence {
        scope,
        arch,
        url: release.url.clone(),
        size_bytes: std::fs::metadata(&path)?.len(),
        sha256,
        hash_confirmed_by,
        signer_subject: read.subject?,
        kind: read.kind.to_string(),
        file_version: read.version,
        product_name: read.product,
    })
}

struct FileFacts {
    kind: &'static str,
    subject: Result<String>,
    version: Option<String>,
    product: Option<String>,
}

async fn read_file(path: &Path) -> Result<FileFacts> {
    let kind = inspect::kind_of(std::fs::File::open(path)?)?;
    let subject = match odysync_verify::verify_signature(path).await {
        SignatureStatus::Valid { subject } => Ok(subject),
        SignatureStatus::Unsigned => Err(anyhow!("the installer is not signed")),
        SignatureStatus::Invalid { detail } => Err(anyhow!("bad signature: {detail}")),
        SignatureStatus::Unsupported => Err(anyhow!("signatures cannot be read here")),
    };
    let (version, product) = names_in(path, kind == "msi").await?;
    Ok(FileFacts {
        kind,
        subject,
        version,
        product,
    })
}

/// The version and product name a file carries. Reads, never installs.
#[cfg(windows)]
async fn names_in(path: &Path, msi: bool) -> Result<(Option<String>, Option<String>)> {
    let path = path.display().to_string().replace('\'', "''");
    let script = if msi {
        // 0 opens the package's tables read-only.
        format!(
            r#"$ErrorActionPreference='Stop'
function Invoke-Com($o, $n, $k, $a) {{ $o.GetType().InvokeMember($n, $k, $null, $o, $a) }}
$i = New-Object -ComObject WindowsInstaller.Installer
$d = Invoke-Com $i 'OpenDatabase' 'InvokeMethod' @('{path}', 0)
foreach ($p in 'ProductVersion','ProductName') {{
  $v = Invoke-Com $d 'OpenView' 'InvokeMethod' @("SELECT Value FROM Property WHERE Property='$p'")
  [void](Invoke-Com $v 'Execute' 'InvokeMethod' $null)
  $r = Invoke-Com $v 'Fetch' 'InvokeMethod' $null
  if ($r) {{ Write-Output ($p + '=' + (Invoke-Com $r 'StringData' 'GetProperty' @(1))) }}
}}"#
        )
    } else {
        format!(
            r#"$ErrorActionPreference='Stop'
$v = (Get-Item -LiteralPath '{path}').VersionInfo
Write-Output ('ProductVersion=' + $v.FileVersion)
Write-Output ('ProductName=' + $v.ProductName)"#
        )
    };
    let out = odysync_core::proc::powershell(&script, Duration::from_secs(60)).await?;
    let find = |key: &str| {
        out.stdout
            .lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Ok((find("ProductVersion="), find("ProductName=")))
}

#[cfg(not(windows))]
async fn names_in(_: &Path, _: bool) -> Result<(Option<String>, Option<String>)> {
    Ok((None, None))
}

async fn inspect_file(path: &Path) -> Result<()> {
    let read = read_file(path).await?;
    println!("kind     {}", read.kind);
    println!("version  {}", read.version.as_deref().unwrap_or("-"));
    println!("product  {}", read.product.as_deref().unwrap_or("-"));
    match read.subject {
        Ok(subject) => println!("signer   {subject}"),
        Err(e) => println!("signer   {e:#}"),
    }
    Ok(())
}

// ── check ───────────────────────────────────────────────────────────────────

/// Every entry still leads to an installer, and winget knows nothing newer.
async fn check(entries: &[CatalogApp]) -> Result<()> {
    let client = client()?;
    let mut broken = Vec::new();
    for entry in entries {
        for (scope, arch) in evidence::targets(entry) {
            let app = install_of(entry, &scope, &arch)?;
            let label = format!("{} {scope} {arch}", entry.id);
            match resolve(&client, entry, &app, Purpose::Install).await {
                Err(e) => broken.push(format!("{label}: {e}")),
                Ok(None) => broken.push(format!("{label}: no release or no file")),
                Ok(Some(release)) => {
                    println!("{label:<34} {:<14} {}", release.version, release.url);
                    if release.sha256.is_none() && release.sha512.is_none() {
                        println!("  note: the publisher names no hash");
                    }
                    if arch == "x64" && !stays_on_a_line(entry) {
                        compare_with_winget(&client, entry, &release).await;
                    }
                }
            }
        }
    }
    if !broken.is_empty() {
        bail!("{}", broken.join("\n"));
    }
    Ok(())
}

/// Whether the drafts' patterns find a file at all, before CI downloads one.
async fn check_drafts() -> Result<()> {
    let drafts: Catalog = serde_json::from_str(DRAFTS)?;
    check(&drafts.apps).await
}

/// These offer an older line on purpose, so "winget has more" says nothing.
fn stays_on_a_line(entry: &CatalogApp) -> bool {
    matches!(
        entry.source,
        catalog::Source::Nodejs
            | catalog::Source::DotnetDesktop
            | catalog::Source::Github {
                same_line: Some(_),
                ..
            }
    )
}

/// A note, never a failure: winget is somebody else's list, and it is as often
/// behind as ahead.
async fn compare_with_winget(client: &reqwest::Client, entry: &CatalogApp, release: &Release) {
    let Some(winget) = winget_id(&entry.id) else {
        println!("  note: no winget id to compare with");
        return;
    };
    match winget_version(client, &winget).await {
        Ok(theirs) => {
            if Version::parse(&release.version).is_upgrade_to(&Version::parse(&theirs)) {
                println!("  note: winget already has {theirs}");
            }
        }
        Err(e) => println!("  note: winget could not be asked: {e:#}"),
    }
}
