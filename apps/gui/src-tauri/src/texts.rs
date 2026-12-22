//! The few words the app says without a window: the tray menu and the
//! notifications.
//!
//! One small file per language in `lang/`, built into the program. Only the
//! one in use is unpacked. The language is the window's: `language` in the
//! config, else the system's.

use std::collections::BTreeMap;

use odysync_core::language;

/// A new language needs its file in `lang/` and its line here.
const FILES: &[(&str, &str)] = &[
    ("en", include_str!("../lang/en.json")),
    ("de", include_str!("../lang/de.json")),
];

type Messages = BTreeMap<String, String>;

pub struct Texts {
    language: &'static str,
    messages: Messages,
}

impl Texts {
    pub fn load(chosen: Option<&str>) -> Self {
        // The system is asked only if nothing was chosen.
        let system = if chosen.is_some_and(|c| FILES.iter().any(|(tag, _)| *tag == c)) {
            Vec::new()
        } else {
            language::system()
        };
        let offered: Vec<&'static str> = FILES.iter().map(|(tag, _)| *tag).collect();
        Self::of(language::resolve(chosen, &system, &offered))
    }

    fn of(tag: &'static str) -> Self {
        let file = FILES.iter().find(|(t, _)| *t == tag).map_or("{}", |f| f.1);
        Self {
            language: tag,
            messages: serde_json::from_str(file).unwrap_or_default(),
        }
    }

    #[cfg(test)]
    pub fn language(&self) -> &'static str {
        self.language
    }

    pub fn get(&self, key: &str) -> String {
        self.messages
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// The form of `key` for `n`, with the number in its place.
    fn count(&self, key: &str, n: usize) -> String {
        let form = language::plural(self.language, n);
        self.messages
            .get(&format!("{key}.{form}"))
            .or_else(|| self.messages.get(&format!("{key}.other")))
            .map_or_else(|| key.to_string(), |t| t.replace("{n}", &n.to_string()))
    }

    /// A background scan found something.
    pub fn updates_ready(&self, n: usize) -> String {
        self.count("ready", n)
    }

    /// How an install ended, for somebody who closed the window meanwhile. One
    /// whole sentence per line: languages join sentences differently.
    pub fn install_summary(&self, updated: usize, failed: usize, restart: bool) -> String {
        let mut lines = Vec::new();
        if updated > 0 {
            lines.push(self.count("installed", updated));
        }
        if failed > 0 {
            lines.push(self.count("failed", failed));
        }
        if lines.is_empty() {
            lines.push(self.get("nothing"));
        }
        if restart {
            lines.push(self.get("restart"));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a file with the plural forms taken off.
    fn base(messages: &Messages) -> std::collections::BTreeSet<&str> {
        let forms = ["zero", "one", "two", "few", "many", "other"];
        messages
            .keys()
            .map(|k| match k.rsplit_once('.') {
                Some((base, form)) if forms.contains(&form) => base,
                _ => k,
            })
            .collect()
    }

    /// Every file is listed, says everything, and has each form its language
    /// uses and no other.
    #[test]
    fn every_language_is_complete() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lang");
        let on_disk = std::fs::read_dir(folder).unwrap().count();
        assert_eq!(on_disk, FILES.len(), "a file in lang/ is not in FILES");

        let english: Messages = serde_json::from_str(FILES[0].1).unwrap();
        for (tag, file) in FILES {
            let messages: Messages = serde_json::from_str(file).expect(tag);
            assert_eq!(base(&messages), base(&english), "{tag}");
            let used: std::collections::BTreeSet<_> =
                (0..200).map(|n| language::plural(tag, n)).collect();
            for key in ["ready", "installed", "failed"] {
                let there: std::collections::BTreeSet<_> = messages
                    .keys()
                    .filter_map(|k| k.strip_prefix(key)?.strip_prefix('.'))
                    .collect();
                assert_eq!(there, used, "{tag}: {key}");
                assert!(messages[&format!("{key}.other")].contains("{n}"), "{tag}");
            }
        }
    }

    #[test]
    fn an_install_is_summed_up_in_whole_sentences() {
        let english = Texts::of("en");
        assert_eq!(
            english.install_summary(0, 0, false),
            "Nothing was installed."
        );
        assert_eq!(
            english.install_summary(3, 1, true),
            "3 updates installed.\n1 update could not be installed.\nA restart is needed to finish."
        );
        let german = Texts::load(Some("de"));
        assert_eq!(german.language(), "de");
        assert_eq!(german.updates_ready(1), "1 Update kann installiert werden.");
        assert_eq!(
            german.updates_ready(2),
            "2 Updates können installiert werden."
        );
    }
}
