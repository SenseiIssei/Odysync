//! HTTP for the direct backend: HTTPS only, conditional requests, streamed
//! downloads.
//!
//! Three properties matter more than the rest:
//!
//! * **HTTPS on every hop.** The redirect policy refuses a redirect to
//!   `http://`, so a download that starts on `https://github.com` cannot be
//!   bounced onto plaintext where it could be swapped in transit.
//! * **A short memory for metadata.** GitHub allows 60 unauthenticated API
//!   calls an hour, and a scan makes one per installed catalog app. A
//!   `304 Not Modified` counts against that limit unless the request carries a
//!   token (measured: three of them, three calls gone), so a scan reuses an
//!   answer that is a few minutes old instead of asking again. Installing
//!   always asks afresh and neither reads nor writes what is on disk. With
//!   administrator rights nothing is kept at all: the directory belongs to the
//!   user.
//! * **A hard size cap on downloads**, checked while streaming, so a hostile or
//!   broken server cannot fill the disk.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use odysync_core::error::{Error, Result};

const USER_AGENT: &str = concat!(
    "Odysync/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/SenseiIssei/Odysync)"
);

/// Metadata requests are small; a slow answer is a broken answer.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// Installers can be large, and home connections slow.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Nothing in the catalog is anywhere near this; a GPU driver is about 1 GB.
pub const MAX_DOWNLOAD_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// Network and server failures. Reported as transient so the runner's retry
/// logic treats them like any other flaky connection.
fn other(msg: impl Into<String>) -> Error {
    Error::Transient {
        backend: "direct".into(),
        detail: msg.into(),
        attempt: 0,
    }
}

/// How old an answer a scan may reuse without asking again.
pub(super) const SCAN_MAX_AGE: Duration = Duration::from_secs(10 * 60);

/// How old an answer may stand in for one that cannot be had at all. Older
/// than this it says too little about what the publisher offers today.
pub(super) const STALE_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// The proxy from the settings, for every client that is not given its own.
static PROXY: RwLock<Option<String>> = RwLock::new(None);

/// Use `proxy_url` for all downloads and lookups from here on.
///
/// The backends are built without a configuration; the setting used to be
/// shown, saved, and never reach any of them.
pub fn set_proxy(proxy_url: Option<&str>) {
    let value = proxy_url
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    *PROXY.write().unwrap_or_else(|p| p.into_inner()) = value;
}

/// What a request is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Listing what is available: a recent answer is good enough, and an older
    /// one better than none.
    Scan,
    /// Deciding what to install: only what the publisher says right now.
    Install,
}

/// A client that will only ever speak HTTPS, including across redirects.
pub fn client(proxy_url: Option<&str>, timeout: Duration) -> Result<reqwest::Client> {
    let configured = PROXY.read().unwrap_or_else(|p| p.into_inner()).clone();
    let proxy_url = proxy_url.or(configured.as_deref());
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > 10 {
            attempt.error("too many redirects")
        } else if attempt.url().scheme() != "https" {
            attempt.error("refusing a redirect away from HTTPS")
        } else {
            attempt.follow()
        }
    });

    let mut builder = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .redirect(policy)
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .timeout(timeout);
    if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
        match reqwest::Proxy::all(proxy) {
            Ok(proxy) => builder = builder.proxy(proxy),
            Err(e) => tracing::warn!(error = %e, "ignoring an invalid proxy URL"),
        }
    }
    crate::tls::trust(builder)
        .build()
        .map_err(|e| other(format!("could not build an HTTP client: {e}")))
}

/// Where conditional-request state and downloads live.
fn cache_root() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("dev", "SenseiIssei", "Odysync")
        .ok_or_else(|| other("could not resolve the user cache directory"))?;
    Ok(dirs.cache_dir().join("direct"))
}

/// A fresh, empty directory for one download, removed again when dropped.
///
/// The installer runs from here. When Odysync is elevated the directory is
/// one that only administrators can write to: locking the installer file stops
/// anyone from swapping *it*, but a program looks for its libraries next to
/// itself first, and an unprivileged process could put a `version.dll` beside
/// an installer that is about to run with administrator rights.
pub struct DownloadDir {
    path: PathBuf,
    /// Open for as long as the directory is in use. Windows then refuses to
    /// rename it, which is how [`remove_leftovers`] tells it from one whose
    /// process is gone.
    #[cfg(windows)]
    in_use: Option<std::fs::File>,
}

impl DownloadDir {
    pub fn new(label: &str) -> Result<Self> {
        #[cfg(windows)]
        if odysync_core::platform::is_elevated() {
            return Self::hold(super::private_dir::create(label)?);
        }

        let root = cache_root()?.join("downloads");
        std::fs::create_dir_all(&root)?;
        remove_leftovers(&root, "");
        let dir = root.join(format!(
            "{label}-{}",
            jiff::Timestamp::now().as_millisecond()
        ));
        // Not `create_dir_all`: a directory that is already there is not ours.
        std::fs::create_dir(&dir)?;
        Self::hold(dir)
    }

    fn hold(path: PathBuf) -> Result<Self> {
        Ok(Self {
            #[cfg(windows)]
            in_use: Some(hold_directory(&path)?),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for DownloadDir {
    fn drop(&mut self) {
        #[cfg(windows)]
        drop(self.in_use.take());
        if let Err(e) = std::fs::remove_dir_all(&self.path) {
            tracing::debug!(dir = %self.path.display(), error = %e, "download not removed yet");
        }
    }
}

/// Others may read and write in it, but not rename or delete it.
#[cfg(windows)]
fn hold_directory(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ_WRITE: u32 = 0x0000_0003;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}

/// Remove the downloads of runs that were killed, wherever this process may.
///
/// Part of every scan, so that they do not stay until the next update.
pub fn remove_abandoned() {
    if let Ok(root) = cache_root() {
        remove_leftovers(&root.join("downloads"), "");
    }
    #[cfg(windows)]
    if odysync_core::platform::is_elevated() {
        super::private_dir::remove_abandoned();
    }
}

/// Between creating a directory and holding it lies a moment.
#[cfg(windows)]
const JUST_MADE: Duration = Duration::from_secs(60);

#[cfg(windows)]
const ABANDONED: &str = ".abandoned";

/// Whether nobody uses `dir`, and what it is called now.
#[cfg(windows)]
fn take_over(dir: &Path, age: Duration) -> Option<PathBuf> {
    if dir.extension().is_some_and(|e| *e == ABANDONED[1..]) {
        return Some(dir.to_path_buf());
    }
    if age < JUST_MADE {
        return None;
    }
    // Refused while a process holds the directory or a file in it.
    let mut name = dir.file_name()?.to_os_string();
    name.push(ABANDONED);
    let new = dir.with_file_name(name);
    std::fs::rename(dir, &new).ok().map(|()| new)
}

/// Elsewhere an open file stops nobody, so only its age tells.
#[cfg(not(windows))]
fn take_over(dir: &Path, age: Duration) -> Option<PathBuf> {
    (age > STALE_MAX_AGE).then(|| dir.to_path_buf())
}

/// Remove what an interrupted update left behind: directories in `root` that
/// start with `prefix` and that no running process uses.
pub(super) fn remove_leftovers(root: &Path, prefix: &str) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        // A date in the future comes from a clock that was wrong.
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .unwrap_or_default();
        if entry.file_name().to_string_lossy().starts_with(prefix)
            && entry.file_type().is_ok_and(|t| t.is_dir())
            && let Some(dir) = take_over(&entry.path(), age)
        {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[derive(Serialize, Deserialize)]
struct CachedResponse {
    etag: Option<String>,
    last_modified: Option<String>,
    body: String,
}

fn cache_file_for(url: &str) -> Result<PathBuf> {
    let key = hex::encode(Sha256::digest(url.as_bytes()));
    Ok(cache_root()?.join("http").join(format!("{key}.json")))
}

/// Where the answer for `url` may be kept, if anywhere.
fn cache_for(url: &str, purpose: Purpose, elevated: bool) -> Option<PathBuf> {
    match purpose {
        Purpose::Scan if !elevated => cache_file_for(url).ok(),
        _ => None,
    }
}

/// The stored answer for `url` and how old it is.
fn read_cached(path: &Path) -> Option<(CachedResponse, Duration)> {
    let text = std::fs::read_to_string(path).ok()?;
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        // Written "in the future": the clock was changed, so its age is
        // unknown and it counts as old.
        .unwrap_or(Duration::MAX);
    Some((serde_json::from_str(&text).ok()?, age))
}

/// GET `url` as text for listing what is available.
pub async fn get_text(client: &reqwest::Client, url: &str) -> Result<String> {
    get_text_for(client, url, Purpose::Scan).await
}

/// GET `url` as text.
///
/// For [`Purpose::Scan`] an answer from the last few minutes is reused, an
/// older one is revalidated, and one from the last day stands in when the
/// network fails: a slightly stale "latest version" is still a version to
/// compare against. For [`Purpose::Install`] nothing on disk is consulted or
/// changed.
pub async fn get_text_for(client: &reqwest::Client, url: &str, purpose: Purpose) -> Result<String> {
    if !url.starts_with("https://") {
        return Err(Error::security(
            "direct",
            format!("refusing a non-HTTPS URL: {url}"),
        ));
    }
    let elevated = odysync_core::platform::is_elevated();
    fetch(client, url, cache_for(url, purpose, elevated)).await
}

/// GET `url`, with what is known from last time in `cache_path`, if that is
/// allowed.
async fn fetch(client: &reqwest::Client, url: &str, cache_path: Option<PathBuf>) -> Result<String> {
    let cached = cache_path.as_deref().and_then(read_cached);
    if let Some((c, age)) = &cached
        && *age < SCAN_MAX_AGE
    {
        return Ok(c.body.clone());
    }
    let fallback = |why: String| match &cached {
        Some((c, age)) if *age < STALE_MAX_AGE => {
            tracing::info!(url, why, "using the last known answer");
            Ok(c.body.clone())
        }
        _ => Err(other(why)),
    };

    let mut request = client.get(url).timeout(METADATA_TIMEOUT);
    if url.starts_with("https://api.github.com/") {
        request = request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        // A token, when the user has one, raises the limit from 60 to 5 000
        // requests an hour. Only ever sent to api.github.com.
        if let Ok(token) = std::env::var("GITHUB_TOKEN")
            && !token.trim().is_empty()
        {
            request = request.bearer_auth(token.trim());
        }
    }
    if let Some((c, _)) = &cached {
        if let Some(etag) = &c.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(lm) = &c.last_modified {
            request = request.header("If-Modified-Since", lm);
        }
    }

    let response = match request.send().await {
        Ok(r) => r,
        Err(e) => return fallback(format!("could not fetch {url}: {e}")),
    };

    let status = response.status();
    let (etag, last_modified, body) = if status == reqwest::StatusCode::NOT_MODIFIED
        && let Some((c, _)) = cached
    {
        (c.etag, c.last_modified, c.body)
    } else if status.is_success() {
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let (etag, last_modified) = (header("etag"), header("last-modified"));
        let body = response
            .text()
            .await
            .map_err(|e| other(format!("could not read {url}: {e}")))?;
        (etag, last_modified, body)
    } else {
        let hint = if status == reqwest::StatusCode::FORBIDDEN && url.contains("api.github.com") {
            " (GitHub's hourly limit for anonymous requests; set GITHUB_TOKEN to raise it)"
        } else {
            ""
        };
        return fallback(format!("{url} answered {status}{hint}"));
    };

    // Written after a 304 as well, so that the answer counts as fresh again.
    // A large one that only an install asks for is of no use to a scan.
    if let Some(path) = cache_path
        && (purpose == Purpose::Scan || body.len() < 256 * 1024)
    {
        let entry = CachedResponse {
            etag,
            last_modified,
            body: body.clone(),
        };
        write_cached(&path, &entry);
    }

    Ok(body)
}

fn write_cached(path: &Path, entry: &CachedResponse) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(entry) {
        let _ = std::fs::write(path, text);
    }
}

/// What [`remember`] stored under `key`, and how old it is.
pub(super) fn remembered(key: &str) -> Option<(String, Duration)> {
    let (stored, age) = read_cached(&cache_file_for(key).ok()?)?;
    Some((stored.body, age))
}

/// Keep something worked out from an answer, beside the answers themselves.
pub(super) fn remember(key: &str, body: String) {
    if let Ok(path) = cache_file_for(key) {
        let entry = CachedResponse {
            etag: None,
            last_modified: None,
            body,
        };
        write_cached(&path, &entry);
    }
}

/// Send `request`; an answer that is not a success is an error.
async fn send(url: &str, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let response = request
        .timeout(METADATA_TIMEOUT)
        .send()
        .await
        .map_err(|e| other(format!("could not fetch {url}: {e}")))?;
    if !response.status().is_success() {
        return Err(other(format!("{url} answered {}", response.status())));
    }
    Ok(response)
}

/// The first line of the text at `url` that `pick` takes. Nothing but one line
/// is kept in memory, and nothing on disk.
pub(super) async fn find_line<T>(
    client: &reqwest::Client,
    url: &str,
    pick: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>> {
    let mut response = send(url, client.get(url)).await?;
    let mut lines = Lines::default();
    while let Some(piece) = response
        .chunk()
        .await
        .map_err(|e| other(format!("could not read {url}: {e}")))?
    {
        if let Some(found) = lines.push(&piece, &pick) {
            return Ok(Some(found));
        }
    }
    Ok(lines.push(b"\n", &pick))
}

/// Puts lines together that arrive in pieces.
#[derive(Default)]
struct Lines {
    rest: Vec<u8>,
}

impl Lines {
    /// Longer than any line that is looked for; what follows is dropped.
    const LONGEST: usize = 4096;

    fn push<T>(&mut self, piece: &[u8], pick: &impl Fn(&str) -> Option<T>) -> Option<T> {
        for part in piece.split_inclusive(|b| *b == b'\n') {
            let room = Self::LONGEST.saturating_sub(self.rest.len());
            self.rest.extend_from_slice(&part[..part.len().min(room)]);
            if part.ends_with(b"\n") {
                let found = std::str::from_utf8(&self.rest)
                    .ok()
                    .and_then(|line| pick(line.trim_end()));
                self.rest.clear();
                if found.is_some() {
                    return found;
                }
            }
        }
        None
    }
}

/// POST `question` and read the answer as JSON. Nothing is kept on disk.
pub(super) async fn ask_json(
    client: &reqwest::Client,
    url: &str,
    question: &serde_json::Value,
) -> Result<serde_json::Value> {
    let text = send(url, client.post(url).json(question))
        .await?
        .text()
        .await
        .map_err(|e| other(format!("could not read {url}: {e}")))?;
    // Google puts this in front, so that no web page can run the answer.
    let json = text.trim_start().trim_start_matches(")]}'");
    serde_json::from_str(json).map_err(|e| other(format!("{url} did not return JSON: {e}")))
}

/// A piece of a file on a server.
pub(super) struct Piece {
    pub bytes: Vec<u8>,
    /// Where the address led.
    pub url: String,
    /// Size of the whole file.
    pub total: u64,
}

/// Read `len` bytes of the file at `url`, starting at `from`.
///
/// A server that sends the whole file instead is refused before it is read.
pub(super) async fn read_range(
    client: &reqwest::Client,
    url: &str,
    from: u64,
    len: u64,
) -> Result<Piece> {
    let last = (from + len).saturating_sub(1);
    let request = client
        .get(url)
        .header("Range", format!("bytes={from}-{last}"));
    let mut response = send(url, request).await?;
    let total = response
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next()?.parse().ok());
    let (reqwest::StatusCode::PARTIAL_CONTENT, Some(total)) = (response.status(), total) else {
        return Err(other(format!("{url} cannot be read in pieces")));
    };
    let final_url = response.url().to_string();
    let mut bytes = Vec::new();
    while let Some(piece) = response
        .chunk()
        .await
        .map_err(|e| other(format!("could not read {url}: {e}")))?
    {
        if (bytes.len() + piece.len()) as u64 > len {
            return Err(other(format!("{url} sent more than was asked for")));
        }
        bytes.extend_from_slice(&piece);
    }
    Ok(Piece {
        bytes,
        url: final_url,
        total,
    })
}

/// GET `url` and parse it as JSON, for listing what is available.
pub async fn get_json(client: &reqwest::Client, url: &str) -> Result<serde_json::Value> {
    get_json_for(client, url, Purpose::Scan).await
}

/// GET `url` and parse it as JSON.
pub async fn get_json_for(
    client: &reqwest::Client,
    url: &str,
    purpose: Purpose,
) -> Result<serde_json::Value> {
    let text = get_text_for(client, url, purpose).await?;
    serde_json::from_str(&text).map_err(|e| other(format!("{url} did not return JSON: {e}")))
}

/// Stream `url` to `dest`, returning the SHA-256 of what was written.
///
/// `on_progress` receives `(bytes so far, total if known)`. The file is
/// removed again if anything fails, so a half-written installer is never left
/// where it could be mistaken for a finished one. Nobody else can write to it
/// meanwhile. Dropping the future closes it, so that its directory can go.
pub async fn download(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<String> {
    let result = async {
        let mut response = client
            .get(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .map_err(|e| other(format!("download failed: {e}")))?;
        if !response.status().is_success() {
            return Err(other(format!(
                "download answered {} for {url}",
                response.status()
            )));
        }
        let total = response.content_length();
        if total.is_some_and(|t| t > MAX_DOWNLOAD_BYTES) {
            return Err(other("the download is larger than Odysync accepts"));
        }

        // Written on the spot: a piece is a few kilobytes and goes to the
        // system's cache. Handed to another thread, the file would stay open
        // for a while after a cancelled download.
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ
        }
        let mut file = options.open(dest)?;
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| other(format!("download interrupted: {e}")))?
        {
            written += chunk.len() as u64;
            if written > MAX_DOWNLOAD_BYTES {
                return Err(other("the download exceeded the size limit"));
            }
            hasher.update(&chunk);
            file.write_all(&chunk)?;
            on_progress(written, total);
        }
        if let Some(total) = total
            && written != total
        {
            return Err(other(format!(
                "the download ended early ({written} of {total} bytes)"
            )));
        }
        Ok(hex::encode(hasher.finalize()))
    }
    .await;

    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

/// A safe local file name for a download, derived from its URL.
pub fn file_name_for(url: &str, fallback: &str) -> String {
    let last = url
        .split(['?', '#'])
        .next()
        .and_then(|u| u.rsplit('/').next())
        .unwrap_or("");
    let decoded = last.replace("%20", " ");
    let cleaned: String = decoded
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_file_names_are_reduced_to_a_safe_leaf() {
        assert_eq!(
            file_name_for(
                "https://github.com/o/r/releases/download/v1/npp.8.9.8.1.Installer.x64.exe",
                "x"
            ),
            "npp.8.9.8.1.Installer.x64.exe"
        );
        assert_eq!(
            file_name_for("https://h/a/Firefox%20Setup%201.0.exe?x=1", "x"),
            "Firefox Setup 1.0.exe"
        );
        // Traversal and separators cannot survive.
        assert_eq!(
            file_name_for("https://h/..%2F..%2Fevil.exe", "x"),
            "..2F..2Fevil.exe".trim_start_matches('.')
        );
        assert_eq!(file_name_for("https://h/", "fallback.bin"), "fallback.bin");
        assert_eq!(
            file_name_for("https://h/...", "fallback.bin"),
            "fallback.bin"
        );
    }

    /// One answer to one request.
    fn serve(body: &'static str) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let _ = connection.read(&mut [0u8; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = connection.write_all((head + body).as_bytes());
        });
        url
    }

    #[tokio::test]
    async fn only_a_scan_without_administrator_rights_writes_anything_down() {
        let url = "https://example.org/latest";
        assert!(cache_for(url, Purpose::Scan, false).is_some());
        assert_eq!(cache_for(url, Purpose::Scan, true), None);
        assert_eq!(cache_for(url, Purpose::Install, false), None);
        assert_eq!(cache_for(url, Purpose::Install, true), None);

        // The place is the only one `fetch` knows. Nothing is written when an
        // answer is wanted for an install, wherever that would have been.
        let client = reqwest::Client::new();
        let own = cache_file_for(url).unwrap();
        let before = std::fs::metadata(&own).and_then(|m| m.modified()).ok();
        let nowhere = cache_for(url, Purpose::Install, false);
        let answer = fetch(&client, &serve("1.2"), nowhere).await;
        assert_eq!(answer.unwrap(), "1.2");
        let after = std::fs::metadata(&own).and_then(|m| m.modified()).ok();
        assert_eq!(before, after);

        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().join("http").join("x.json");
        let answer = fetch(&client, &serve("1.3"), Some(place.clone())).await;
        assert_eq!(answer.unwrap(), "1.3");
        assert_eq!(read_cached(&place).expect("stored").0.body, "1.3");
    }

    #[test]
    fn a_line_is_found_however_the_text_arrives() {
        let text = "aa  one\r\nbb  two\ncc  three";
        let pick = |line: &str| line.strip_suffix("  two").map(str::to_string);
        for size in 1..text.len() {
            let mut lines = Lines::default();
            let found = text
                .as_bytes()
                .chunks(size)
                .find_map(|piece| lines.push(piece, &pick));
            assert_eq!(found.as_deref(), Some("bb"), "pieces of {size}");
        }
        // The last line has no end of its own.
        let mut lines = Lines::default();
        let last = |line: &str| line.ends_with("three").then_some(());
        assert_eq!(lines.push(text.as_bytes(), &last), None);
        assert_eq!(lines.push(b"\n", &last), Some(()));
        // A line without end does not fill the memory.
        lines.push(&[b'x'; 100_000], &last);
        assert!(lines.rest.len() <= Lines::LONGEST);
    }

    #[test]
    fn a_stored_answer_knows_its_age() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.json");
        assert!(read_cached(&path).is_none());
        std::fs::write(&path, r#"{"etag":null,"last_modified":null,"body":"hi"}"#).unwrap();
        let (c, age) = read_cached(&path).expect("stored");
        assert_eq!(c.body, "hi");
        assert!(age < SCAN_MAX_AGE);

        let old = SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let (_, age) = read_cached(&path).expect("stored");
        assert!(age > SCAN_MAX_AGE && age < STALE_MAX_AGE);

        // A clock that was set back must not make an answer fresh for ever.
        let future = SystemTime::now() + Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(future)
            .unwrap();
        assert_eq!(read_cached(&path).expect("stored").1, Duration::MAX);
    }

    #[test]
    fn a_download_directory_is_new_empty_and_gone_afterwards() {
        let dir = DownloadDir::new("unit-test").expect("create");
        let path = dir.path().to_path_buf();
        assert!(path.is_dir());
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        std::fs::write(path.join("installer.exe"), b"x").unwrap();
        drop(dir);
        assert!(!path.exists());
    }

    #[test]
    fn new_leftovers_and_those_of_others_stay() {
        let root = tempfile::tempdir().unwrap();
        for name in ["mine-new", "theirs"] {
            std::fs::create_dir(root.path().join(name)).unwrap();
        }
        remove_leftovers(root.path(), "mine-");
        assert!(root.path().join("mine-new").exists(), "just made");
        assert!(root.path().join("theirs").exists(), "not ours");
    }

    /// A run that was killed leaves a directory nobody holds.
    #[cfg(windows)]
    #[test]
    fn a_download_in_use_stays_and_an_abandoned_one_goes() {
        let root = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let dir = root.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("installer.exe"), b"half").unwrap();
            dir
        };
        let used = DownloadDir::hold(make("used")).unwrap();
        // One of 3.2.0: only its file is open.
        let older = make("older");
        let open = std::fs::File::open(older.join("installer.exe")).unwrap();
        let later = JUST_MADE * 2;
        assert_eq!(take_over(used.path(), later), None);
        assert_eq!(take_over(&older, later), None);
        assert!(used.path().join("installer.exe").exists());

        let gone = make("gone");
        assert_eq!(take_over(&gone, Duration::ZERO), None, "just made");
        let taken = take_over(&gone, later).expect("nobody uses it");
        assert!(!gone.exists() && taken.exists());
        // Even if removing it was interrupted once.
        remove_leftovers(root.path(), "");
        assert!(!taken.exists());
        drop((open, used));
        assert!(!root.path().join("used").exists());
    }

    /// Answers one request with `body`, announced as `length` bytes, and then
    /// keeps the connection open if it is told to.
    fn serve(body: Vec<u8>, length: usize, hang: bool) -> String {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/setup.exe", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let _ = connection.read(&mut [0u8; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
            let _ = connection.write_all(head.as_bytes());
            let _ = connection.write_all(&body);
            if hang {
                // Until the other side gives up.
                let _ = connection.read(&mut [0u8; 1]);
            }
        });
        url
    }

    #[tokio::test]
    async fn a_download_arrives_in_pieces_and_whole() {
        let body: Vec<u8> = (0..3_000_000u32).map(|n| n as u8).collect();
        let url = serve(body.clone(), body.len(), false);
        let dir = DownloadDir::new("unit-whole").unwrap();
        let file = dir.path().join("setup.exe");
        let mut heard = Vec::new();
        let sha = download(&reqwest::Client::new(), &url, &file, |now, all| {
            heard.push((now, all));
        })
        .await
        .unwrap();
        assert_eq!(sha, hex::encode(Sha256::digest(&body)));
        assert_eq!(std::fs::read(&file).unwrap(), body);
        assert!(heard.len() > 10, "{} pieces", heard.len());
        assert_eq!(heard.last(), Some(&(3_000_000, Some(3_000_000))));
    }

    #[tokio::test]
    async fn a_download_that_ends_early_leaves_no_file() {
        let url = serve(vec![1; 1000], 2000, false);
        let dir = DownloadDir::new("unit-short").unwrap();
        let file = dir.path().join("setup.exe");
        let error = download(&reqwest::Client::new(), &url, &file, |_, _| {})
            .await
            .unwrap_err();
        assert!(error.is_retryable(), "{error}");
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn a_download_that_is_dropped_leaves_nothing() {
        let url = serve(vec![1; 1000], 2000, true);
        let dir = DownloadDir::new("unit-dropped").unwrap();
        let place = dir.path().to_path_buf();
        let file = place.join("setup.exe");
        let client = reqwest::Client::new();
        let some = tokio::sync::Notify::new();
        {
            let load = download(&client, &url, &file, |_, _| some.notify_one());
            tokio::select! {
                biased;
                () = some.notified() => {}
                r = load => panic!("it hangs: {r:?}"),
            }
        }
        assert!(file.exists(), "it had begun");
        drop(dir);
        assert!(!place.exists());
    }

    #[test]
    fn the_client_refuses_plain_http() {
        let c = client(None, Duration::from_secs(5)).expect("client");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let err = rt
            .block_on(get_text(&c, "http://example.com/"))
            .expect_err("plain HTTP must be refused");
        assert!(err.to_string().contains("non-HTTPS"));
    }
}
