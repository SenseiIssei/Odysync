//! Programs of the catalog that are not on this computer yet.
//!
//! The same chain as for an update: the address from the publisher, the
//! checksum, the signer, the file locked until its installer has ended, and
//! the version read back. What differs is the beginning. There is no install
//! that says for whom, in which language and on which line it is, so
//!
//! * for whom comes from the catalog, and only where a real first install has
//!   shown it ([`CatalogApp::installs_for`]);
//! * the language of Mozilla's programs is that of Windows;
//! * the line is the newest one, for Node.js the newest with long support.
//!
//! And there is one more thing to refuse: a program that is there already, in
//! whatever way it got there. A second copy beside the first helps nobody.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use odysync_core::backend::{Backend, OnBytes, Prepared};
use odysync_core::error::{Error, Result};
use odysync_core::model::{BackendKind, UpdateCandidate};
use odysync_core::program_list::{self, Wanted};
use odysync_core::{InstalledPackage, Said};

use super::catalog::{
    Catalog, CatalogApp, InstalledApp, Recommended, Release, Scope, Source, TextSource,
};
use super::http::{self, Purpose};
use super::{DirectBackend, candidate_for, installed_apps, resolve};

/// A program of the catalog, as this computer sees it. Nobody was asked.
#[derive(Debug, Clone, Serialize)]
pub struct InstallChoice {
    pub id: String,
    pub name: String,
    pub homepage: String,
    /// The version that is there. Empty if Windows does not say which.
    pub installed: Option<String>,
    /// For every user: Windows asks for administrator rights.
    pub for_everyone: bool,
    /// Why it cannot be installed.
    pub blocked: Option<Said>,
}

/// What would be installed, before anything is.
#[derive(Debug, Clone, Serialize)]
pub struct InstallPlan {
    pub id: String,
    pub name: String,
    pub homepage: String,
    pub version: Option<String>,
    pub for_everyone: bool,
    pub size_bytes: Option<u64>,
    /// Why it will not be installed.
    pub blocked: Option<Said>,
    /// What to hand to [`FreshBackend`].
    #[serde(skip)]
    pub candidate: Option<UpdateCandidate>,
}

pub fn only_windows() -> Said {
    Said::new(
        "install.onlyWindows",
        "Odysync installs new programs only on Windows.",
    )
}

pub fn unknown_program() -> Said {
    Said::new(
        "install.unknownProgram",
        "Odysync has no program of that name.",
    )
}

/// The install of `entry`, for whomever and by whatever kind of installer.
fn present<'a>(entry: &CatalogApp, installed: &'a [InstalledApp]) -> Option<&'a InstalledApp> {
    installed.iter().find(|app| entry.matcher.matches(app))
}

/// Firefox and Firefox ESR install into the same folder, and so do both
/// Thunderbirds: the second one would replace the first.
fn shares_folder(a: &CatalogApp, b: &CatalogApp) -> bool {
    match (&a.source, &b.source) {
        (Source::Mozilla { product: a_is, .. }, Source::Mozilla { product: b_is, .. }) => {
            a.id != b.id && a_is == b_is
        }
        _ => false,
    }
}

/// Why `entry` is not installed here. `chosen` are those before it that will be.
fn refusal(
    catalog: &Catalog,
    installed: &[InstalledApp],
    entry: &CatalogApp,
    chosen: &[&CatalogApp],
) -> Option<Said> {
    let name = entry.name.as_str();
    if entry.side_by_side {
        let en = "{name} comes with the programs that need it";
        return Some(Said::new("install.runtime", en).with("name", name));
    }
    if let Some(app) = present(entry, installed) {
        let said = match app.display_version.as_deref() {
            Some(version) => {
                let en = "{name} {version} is installed already";
                Said::new("install.alreadyThere", en).with("version", version)
            }
            None => Said::new("install.alreadyThereUnknown", "{name} is installed already"),
        };
        return Some(said.with("name", name));
    }
    let other = catalog
        .apps
        .iter()
        .filter(|other| shares_folder(entry, other))
        .find(|other| {
            present(other, installed).is_some() || chosen.iter().any(|c| c.id == other.id)
        });
    if let Some(other) = other {
        let en = "{name} would replace {other}, which uses the same folder";
        let said = Said::new("install.sharesFolder", en);
        return Some(said.with("name", name).with("other", other.name.as_str()));
    }
    if entry.installs_for.is_none() {
        let en = "nobody has checked yet how {name} behaves on a computer without it";
        return Some(Said::new("install.noProof", en).with("name", name));
    }
    None
}

/// Everything in the catalog that could be on this computer. Asks nobody.
pub async fn choices() -> std::result::Result<Vec<InstallChoice>, Said> {
    if !cfg!(windows) {
        return Err(only_windows());
    }
    Ok(choices_among(&Catalog::embedded(), &installed_apps().await))
}

fn choices_among(catalog: &Catalog, installed: &[InstalledApp]) -> Vec<InstallChoice> {
    let mut out: Vec<InstallChoice> = catalog
        .apps
        .iter()
        .filter(|entry| !entry.side_by_side)
        .map(|entry| InstallChoice {
            id: entry.id.clone(),
            name: entry.name.clone(),
            homepage: entry.homepage.clone(),
            installed: present(entry, installed)
                .map(|app| app.display_version.clone().unwrap_or_default()),
            for_everyone: entry.installs_for == Some(Scope::Machine),
            blocked: refusal(catalog, installed, entry, &[]),
        })
        .collect();
    out.sort_by_key(|choice| choice.name.to_lowercase());
    out
}

/// The publisher's page of a program. It is a piece of the catalog in this
/// program, which its type says: nothing from outside can stand in for it.
pub fn page_of(id: &str) -> Option<&'static str> {
    #[derive(Deserialize)]
    struct Pages<'a> {
        #[serde(borrow)]
        apps: Vec<Page<'a>>,
    }
    #[derive(Deserialize)]
    struct Page<'a> {
        id: &'a str,
        homepage: &'a str,
    }
    let pages: Pages<'static> = serde_json::from_str(super::catalog::EMBEDDED).ok()?;
    let page = pages.apps.into_iter().find(|page| page.id == id)?;
    Some(page.homepage)
}

/// The list of the programs on this computer, and how many it names.
pub async fn list_text() -> std::result::Result<(String, usize), Said> {
    let there: Vec<String> = choices()
        .await?
        .into_iter()
        .filter(|choice| choice.installed.is_some())
        .map(|choice| choice.id)
        .collect();
    let count = there.len();
    Ok((program_list::write(there), count))
}

/// Read a list from another computer.
pub fn read_list(text: &str) -> std::result::Result<Wanted, Said> {
    let catalog = Catalog::embedded();
    program_list::read(text, |id| {
        catalog.find(id).is_some_and(|entry| !entry.side_by_side)
    })
}

/// Ask the publishers of `ids` what would be installed. One plan for each, in
/// their order; the same one twice counts once.
pub async fn plan(ids: &[String]) -> std::result::Result<Vec<InstallPlan>, Said> {
    if !cfg!(windows) {
        return Err(only_windows());
    }
    let catalog = Catalog::embedded();
    let installed = installed_apps().await;
    let client = DirectBackend::new()
        .client(Duration::from_secs(60))
        .map_err(|e| e.said())?;
    let asked = settle(&catalog, &installed, ids).into_iter().map(|found| {
        let client = &client;
        async move {
            let (entry, scope) = match found {
                Ok(found) => found,
                Err(refused) => return *refused,
            };
            let mut plan = empty_plan(entry);
            match find(client, entry, scope, Purpose::Scan).await {
                Ok(Some((app, release))) => {
                    let candidate = candidate_for(&app, entry, &release);
                    plan.version = Some(release.version);
                    plan.size_bytes = release.size_bytes;
                    plan.candidate = Some(UpdateCandidate {
                        installed: odysync_core::Version::parse(""),
                        ..candidate
                    });
                }
                Ok(None) => plan.blocked = Some(not_for_this_computer(&entry.name)),
                Err(e) => plan.blocked = Some(e.said()),
            }
            plan
        }
    });
    Ok(futures::future::join_all(asked).await)
}

fn empty_plan(entry: &CatalogApp) -> InstallPlan {
    InstallPlan {
        id: entry.id.clone(),
        name: entry.name.clone(),
        homepage: entry.homepage.clone(),
        version: None,
        for_everyone: entry.installs_for == Some(Scope::Machine),
        size_bytes: None,
        blocked: None,
        candidate: None,
    }
}

type Settled<'c> = std::result::Result<(&'c CatalogApp, Scope), Box<InstallPlan>>;

/// What can be said about `ids` without asking anybody.
fn settle<'c>(
    catalog: &'c Catalog,
    installed: &[InstalledApp],
    ids: &[String],
) -> Vec<Settled<'c>> {
    let mut chosen: Vec<&CatalogApp> = Vec::new();
    let mut out = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if ids[..i].contains(id) {
            continue;
        }
        let Some(entry) = catalog.find(id) else {
            out.push(Err(Box::new(InstallPlan {
                id: id.clone(),
                name: id.clone(),
                homepage: String::new(),
                version: None,
                for_everyone: false,
                size_bytes: None,
                blocked: Some(unknown_program()),
                candidate: None,
            })));
            continue;
        };
        match (
            refusal(catalog, installed, entry, &chosen),
            entry.installs_for,
        ) {
            (None, Some(scope)) => {
                chosen.push(entry);
                out.push(Ok((entry, scope)));
            }
            (blocked, _) => out.push(Err(Box::new(InstallPlan {
                blocked,
                ..empty_plan(entry)
            }))),
        }
    }
    out
}

fn not_for_this_computer(name: &str) -> Said {
    let en = "the publisher of {name} offers no installer for this computer";
    Said::new("install.notForThisComputer", en).with("name", name)
}

fn arch() -> &'static str {
    #[cfg(windows)]
    {
        super::inventory::machine_arch()
    }
    #[cfg(not(windows))]
    {
        "x64"
    }
}

/// The languages to ask Mozilla for, best first, as its files are called.
fn mozilla_languages(system: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in system {
        // Longer ones name a script as well: `sr-Latn-RS`.
        let mut parts = tag.split('-');
        let language = parts.next().unwrap_or_default().to_ascii_lowercase();
        let region = parts.next_back().filter(|r| r.len() == 2);
        let plain = |t: &str| t.bytes().all(|b| b.is_ascii_alphabetic());
        if !(2..=3).contains(&language.len()) || !plain(&language) {
            continue;
        }
        if let Some(region) = region.filter(|r| plain(r)) {
            out.push(format!("{language}-{}", region.to_ascii_uppercase()));
        }
        // These exist only with a region.
        out.push(match language.as_str() {
            "en" => "en-US".into(),
            "es" => "es-ES".into(),
            "pt" => "pt-PT".into(),
            "sv" => "sv-SE".into(),
            "nb" | "no" => "nb-NO".into(),
            "nn" => "nn-NO".into(),
            "zh" => "zh-CN".into(),
            _ => language,
        });
        // The first one is the language of Windows. Further ones are only
        // languages somebody can read as well.
        break;
    }
    out.push("en-US".into());
    let mut seen = Vec::new();
    out.retain(|l| {
        !seen.contains(l) && {
            seen.push(l.clone());
            true
        }
    });
    out
}

/// The newest line of Node.js that is supported for long, as a version on it.
fn nodejs_line(index: &serde_json::Value) -> Option<String> {
    // Newest first; `lts` is a name, or `false`.
    index
        .as_array()?
        .iter()
        .find(|release| release.get("lts").is_some_and(serde_json::Value::is_string))?
        .get("version")?
        .as_str()
        .map(|v| v.trim_start_matches('v').to_string())
}

fn recommended_version(recommended: &Recommended, page: &str) -> Option<String> {
    let pattern = regex::Regex::new(&recommended.version).ok()?;
    Some(pattern.captures(page)?.name("v")?.as_str().to_string())
}

/// What a first install of `entry` would be, and its installer.
async fn find(
    client: &reqwest::Client,
    entry: &CatalogApp,
    scope: Scope,
    purpose: Purpose,
) -> Result<Option<(InstalledApp, Release)>> {
    // An install as the catalog describes it: the sources read from it for
    // whom, for which processor and on which line.
    let mut app = entry.example(scope, arch());
    match &entry.source {
        Source::Mozilla { .. } => {
            let english = app.display_name.clone();
            for language in mozilla_languages(&odysync_core::language::system()) {
                app.display_name = english.replace("en-US", &language);
                // A scan does not look whether the file exists, so a language
                // that does not is noticed by the install, which goes on here.
                if let Some(release) = resolve(client, entry, &app, purpose).await? {
                    return Ok(Some((app, release)));
                }
            }
            return Ok(None);
        }
        Source::Nodejs => {
            let index = "https://nodejs.org/dist/index.json";
            let index = http::get_json_for(client, index, purpose).await?;
            let Some(version) = nodejs_line(&index) else {
                return Ok(None);
            };
            app.display_version = Some(version);
        }
        Source::Text(TextSource {
            recommended: Some(recommended),
            ..
        }) => {
            let page = http::get_text_for(client, &recommended.page, purpose).await?;
            // Without an answer nothing is installed: the highest version may
            // be one the publisher does not mean for everybody yet.
            let version = recommended_version(recommended, &page).ok_or_else(|| {
                Error::parse(
                    format!("{} versions", entry.id),
                    "no version is recommended",
                )
            })?;
            app.display_version = Some(version);
        }
        _ => {}
    }
    let release = resolve(client, entry, &app, purpose).await?;
    Ok(release.map(|release| (app, release)))
}

/// The installer of `entry`, asked for right before it is downloaded.
#[cfg(windows)]
pub(super) async fn release_of(
    client: &reqwest::Client,
    entry: &CatalogApp,
    scope: Scope,
) -> Result<Release> {
    find(client, entry, scope, Purpose::Install)
        .await?
        .map(|(_, release)| release)
        .ok_or_else(|| Error::Said(not_for_this_computer(&entry.name)))
}

/// An error unless `entry` may be installed right now.
pub(super) fn still_missing(
    catalog: &Catalog,
    installed: &[InstalledApp],
    entry: &CatalogApp,
) -> Result<Scope> {
    match (refusal(catalog, installed, entry, &[]), entry.installs_for) {
        (None, Some(scope)) => Ok(scope),
        (Some(why), _) => Err(Error::Said(why)),
        (None, None) => Err(Error::Said(unknown_program())),
    }
}

/// The arguments for an installer that picks its folder itself.
#[cfg(any(windows, test))]
pub(super) fn without_folder(args: Vec<String>) -> Vec<String> {
    args.into_iter()
        .filter(|a| !a.contains("{install_dir}"))
        .collect()
}

/// A program somebody asked for, by its name.
pub struct Picked {
    pub name: String,
    pub candidate: Result<UpdateCandidate>,
}

/// What was asked for by id and version, in that order. Nobody is asked: the
/// install compares the version with what the publisher offers then.
pub async fn pick(asked: &[(String, String)]) -> Vec<Picked> {
    let catalog = Catalog::embedded();
    let installed = installed_apps().await;
    asked
        .iter()
        .map(|(id, version)| Picked {
            name: catalog.find(id).map_or(id, |entry| &entry.name).clone(),
            candidate: candidate(&catalog, &installed, id, version),
        })
        .collect()
}

/// What the helper with administrator rights is asked to install. It believes
/// nothing: whether a program is missing here, and installed for every user,
/// is looked up again.
pub async fn machine_installs(asked: &[(String, String)]) -> Vec<Result<UpdateCandidate>> {
    pick(asked)
        .await
        .into_iter()
        .map(|picked| for_every_user(picked.candidate?))
        .collect()
}

fn for_every_user(candidate: UpdateCandidate) -> Result<UpdateCandidate> {
    if candidate.requires_elevation() {
        Ok(candidate)
    } else {
        Err(Error::invalid_package_id(
            &candidate.id.native,
            "not installed for every user",
        ))
    }
}

fn candidate(
    catalog: &Catalog,
    installed: &[InstalledApp],
    id: &str,
    version: &str,
) -> Result<UpdateCandidate> {
    let entry = catalog
        .find(id)
        .ok_or_else(|| Error::Said(unknown_program()))?;
    let scope = still_missing(catalog, installed, entry)?;
    let wanted = Release {
        version: version.into(),
        ..Release::default()
    };
    let app = entry.example(scope, arch());
    Ok(UpdateCandidate {
        installed: odysync_core::Version::parse(""),
        ..candidate_for(&app, entry, &wanted)
    })
}

/// Installs what is missing. A source of its own, so that an update can never
/// turn into a first install: [`DirectBackend`] still refuses what is not there.
#[derive(Default)]
pub struct FreshBackend(DirectBackend);

impl FreshBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl Backend for FreshBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Direct
    }

    fn display_name(&self) -> &str {
        self.0.display_name()
    }

    async fn is_available(&self) -> bool {
        cfg!(windows)
    }

    /// Nothing is ever found: what is installed anew is picked by a person.
    async fn scan(&self) -> Result<Vec<UpdateCandidate>> {
        Ok(Vec::new())
    }

    async fn list_installed(&self) -> Result<Vec<InstalledPackage>> {
        self.0.list_installed().await
    }

    fn prepares(&self) -> bool {
        cfg!(windows)
    }

    async fn prepare(
        &self,
        candidate: &UpdateCandidate,
        on_bytes: OnBytes<'_>,
    ) -> Result<Box<dyn Prepared>> {
        #[cfg(windows)]
        {
            let loaded = super::windows_apply::load_fresh(&self.0, candidate, on_bytes).await?;
            Ok(Box::new(loaded))
        }
        #[cfg(not(windows))]
        {
            let _ = (candidate, on_bytes);
            Err(Error::Said(only_windows()))
        }
    }

    async fn apply(&self, candidate: &UpdateCandidate) -> Result<()> {
        self.prepare(candidate, &|_, _| {}).await?.install().await
    }

    async fn installed_version(&self, candidate: &UpdateCandidate) -> Result<Option<String>> {
        self.0.installed_version(candidate).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::Technology;
    use super::*;

    fn there(id: &str, scope: Scope, technology: Option<Technology>) -> InstalledApp {
        let catalog = Catalog::embedded();
        let entry = catalog.find(id).unwrap();
        let mut app = entry.example(scope, "x64");
        app.display_version = Some("1.2".into());
        app.publisher = entry
            .matcher
            .publisher
            .as_ref()
            .map(|p| p.trim_matches(['^', '$']).replace('\\', ""));
        if let Some(technology) = technology {
            app.technology = technology;
        }
        app
    }

    fn why(id: &str, installed: &[InstalledApp], chosen: &[&str]) -> Option<String> {
        let catalog = Catalog::embedded();
        let chosen: Vec<_> = chosen.iter().map(|c| catalog.find(c).unwrap()).collect();
        refusal(&catalog, installed, catalog.find(id).unwrap(), &chosen).map(|s| s.id)
    }

    fn is(id: &str) -> Option<String> {
        Some(id.into())
    }

    #[test]
    fn a_program_that_is_there_in_any_way_is_not_installed_again() {
        assert_eq!(why("vlc", &[], &[]), None);
        let there_already = is("install.alreadyThere");
        // For somebody else, or by another kind of installer.
        for app in [
            there("vlc", Scope::Machine, None),
            there("vlc", Scope::User, None),
            there("vlc", Scope::Machine, Some(Technology::Msi)),
        ] {
            assert_eq!(why("vlc", &[app], &[]), there_already);
        }
        let mut app = there("vlc", Scope::Machine, None);
        app.display_version = None;
        assert_eq!(why("vlc", &[app], &[]), is("install.alreadyThereUnknown"));
        assert_eq!(why("gimp", &[there("vlc", Scope::User, None)], &[]), None);
    }

    #[test]
    fn two_programs_never_take_the_same_folder() {
        let shares = is("install.sharesFolder");
        let firefox = [there("firefox", Scope::Machine, None)];
        assert_eq!(why("firefox-esr", &firefox, &[]), shares);
        assert_eq!(why("firefox-esr", &[], &["firefox"]), shares);
        assert_eq!(why("thunderbird", &[], &["thunderbird-esr"]), shares);
        assert_eq!(why("thunderbird", &firefox, &["firefox"]), None);

        let catalog = Catalog::embedded();
        let ids = ["firefox", "firefox", "firefox-esr", "evil", "vlc"].map(String::from);
        let settled = settle(&catalog, &[], &ids);
        let shown: Vec<_> = settled
            .iter()
            .map(|s| match s {
                Ok((entry, _)) => entry.id.clone(),
                Err(plan) => plan.blocked.as_ref().unwrap().id.clone(),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "firefox",
                "install.sharesFolder",
                "install.unknownProgram",
                "vlc"
            ]
        );
    }

    /// Whatever is opened came from the catalog and is an address on the web.
    #[test]
    fn only_pages_of_the_catalog_are_opened() {
        assert_eq!(page_of("git"), Some("https://gitforwindows.org/"));
        for id in [
            "",
            "evil",
            "https://example.org",
            "machine:git",
            "vc-redist:x64",
        ] {
            assert_eq!(page_of(id), None, "{id}");
        }
        for entry in Catalog::embedded().apps {
            assert!(entry.homepage.starts_with("https://"), "{}", entry.id);
            assert_eq!(page_of(&entry.id), Some(entry.homepage.as_str()));
        }
    }

    #[test]
    fn only_what_was_proven_is_installed() {
        assert_eq!(why("powershell", &[], &[]), is("install.noProof"));
        assert_eq!(why("vc-redist", &[], &[]), is("install.runtime"));
        let catalog = Catalog::embedded();
        let unproven: Vec<_> = catalog
            .apps
            .iter()
            .filter(|a| a.installs_for.is_none())
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(unproven, ["powershell", "vc-redist", "dotnet-desktop"]);
        // Mozilla's own setup would turn one for a single user into one for all.
        for entry in &catalog.apps {
            if matches!(entry.source, Source::Mozilla { .. } | Source::Chrome) {
                assert_eq!(entry.installs_for, Some(Scope::Machine), "{}", entry.id);
            }
        }
    }

    #[test]
    fn the_choices_say_what_is_there_and_hold_no_runtimes() {
        let catalog = Catalog::embedded();
        let choices = choices_among(&catalog, &[there("vlc", Scope::Machine, None)]);
        assert_eq!(choices.len(), catalog.apps.len() - 2);
        let of = |id: &str| choices.iter().find(|c| c.id == id).unwrap();
        assert_eq!(of("vlc").installed.as_deref(), Some("1.2"));
        assert!(of("vlc").blocked.is_some());
        assert_eq!(of("git").installed, None);
        assert!(of("git").blocked.is_none() && of("git").for_everyone);
        assert!(!of("signal").for_everyone);
    }

    #[test]
    fn the_helper_installs_only_what_is_missing_and_for_everyone() {
        let catalog = Catalog::embedded();
        let ask = |id: &str, installed: &[InstalledApp]| {
            candidate(&catalog, installed, id, "3.0.24").and_then(for_every_user)
        };
        let vlc = ask("vlc", &[]).unwrap();
        assert_eq!(vlc.id.native, "machine:vlc");
        assert_eq!(vlc.available.raw(), "3.0.24");
        assert!(!vlc.installed.is_known());
        for (id, installed) in [
            ("vlc", vec![there("vlc", Scope::Machine, None)]),
            ("signal", vec![]),
            ("powershell", vec![]),
            ("vc-redist", vec![]),
            ("vc-redist:x64", vec![]),
            ("evil", vec![]),
            ("machine:vlc", vec![]),
        ] {
            assert!(ask(id, &installed).is_err(), "{id}");
        }
    }

    #[test]
    fn an_installer_without_a_folder_picks_its_own() {
        let catalog = Catalog::embedded();
        for entry in catalog.apps.iter().filter(|a| a.installs_for.is_some()) {
            let scope = entry.installs_for.unwrap();
            let (_, args) = entry.install_command(scope, "file.bin".into());
            let args = without_folder(args);
            assert!(!args.is_empty(), "{} would ask questions", entry.id);
            assert!(!args.iter().any(|a| a.contains(['{', '}'])), "{args:?}");
        }
        let firefox = catalog.find("firefox").unwrap();
        let (_, args) = firefox.install_command(Scope::Machine, "file.bin".into());
        assert_eq!(without_folder(args)[0], "/S");
    }

    #[test]
    fn mozilla_is_asked_for_the_language_of_windows_and_then_for_english() {
        let ask = |tags: &[&str]| {
            mozilla_languages(&tags.iter().map(|t| t.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(ask(&["de-DE", "fr-FR"]), ["de-DE", "de", "en-US"]);
        assert_eq!(ask(&["en-GB"]), ["en-GB", "en-US"]);
        assert_eq!(ask(&["en-US"]), ["en-US"]);
        assert_eq!(ask(&["pt-BR"]), ["pt-BR", "pt-PT", "en-US"]);
        assert_eq!(ask(&["zh-Hant-TW"]), ["zh-TW", "zh-CN", "en-US"]);
        assert_eq!(ask(&["../evil"]), ["en-US"]);
        assert_eq!(ask(&[]), ["en-US"]);
        // Whatever comes out is understood as a language of the entry.
        let catalog = Catalog::embedded();
        let entry = catalog.find("firefox").unwrap();
        let mut app = entry.example(Scope::Machine, "x64");
        app.display_name = app.display_name.replace("en-US", "de");
        assert_eq!(entry.matcher.part(&app, "lang").as_deref(), Some("de"));
    }

    #[test]
    fn nodejs_starts_on_the_newest_line_with_long_support() {
        let index = serde_json::json!([
            { "version": "v27.1.0", "lts": false },
            { "version": "v26.4.0", "lts": "Name" },
            { "version": "v24.9.0", "lts": "Krypton" },
        ]);
        assert_eq!(nodejs_line(&index).as_deref(), Some("26.4.0"));
        let none = serde_json::json!([{ "version": "v27.1.0", "lts": false }]);
        assert_eq!(nodejs_line(&none), None);
    }

    /// Krita lists 6.0 beside 5.3 and offers 5.3 to everybody.
    #[test]
    fn krita_starts_on_the_line_its_publisher_recommends() {
        let catalog = Catalog::embedded();
        let Source::Text(source) = &catalog.find("krita").unwrap().source else {
            panic!("krita is read from a page");
        };
        let recommended = source.recommended.as_ref().unwrap();
        let of = |page: &str| recommended_version(recommended, page);
        let page = "<h1 style=\"margin:.25rem 0\">Download Krita 5.3.5</h1> Krita 6.0.5";
        assert_eq!(of(page).as_deref(), Some("5.3.5"));
        assert_eq!(of("<h1>Krita 6.0.5</h1>"), None);
    }

    #[test]
    fn a_list_names_programs_and_not_runtimes() {
        let text = r#"{ "odysync_programs": 1, "programs": ["vlc", "vc-redist", "evil"] }"#;
        let wanted = read_list(text).unwrap();
        assert_eq!((wanted.ids, wanted.unknown), (vec!["vlc".to_string()], 2));
        let all = Catalog::embedded().apps.into_iter().map(|a| a.id);
        assert!(read_list(&program_list::write(all)).unwrap().ids.len() > 60);
    }

    /// Asks every publisher once, like `catalog_entries_resolve`; installs
    /// nothing. Run by hand.
    #[tokio::test]
    #[ignore = "asks the network"]
    async fn a_first_install_finds_its_installer() {
        let client = http::client(None, Duration::from_secs(60)).unwrap();
        let mut wrong = Vec::new();
        for entry in Catalog::embedded().apps {
            let Some(scope) = entry.installs_for else {
                continue;
            };
            match find(&client, &entry, scope, Purpose::Install).await {
                Ok(Some((app, release))) => println!(
                    "{} {} {} {}",
                    entry.id, release.version, app.display_name, release.url
                ),
                Ok(None) => wrong.push(format!("{}: nothing", entry.id)),
                Err(e) => wrong.push(format!("{}: {e}", entry.id)),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
