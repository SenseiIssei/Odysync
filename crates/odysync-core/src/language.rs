//! Which language to speak where no WebView can answer that: in the tray, in
//! notifications, on the command line.
//!
//! The rules are those of the app's `src/i18n/languages.ts`, so that the tray
//! never speaks another language than the window.

/// The parts of a tag that decide which file serves it.
#[derive(Debug, PartialEq, Eq)]
struct Tag {
    language: String,
    script: Option<&'static str>,
    portugal: bool,
}

/// Read `de-AT`, `zh-Hant-TW` or, as Unix spells it, `pt_PT.UTF-8`.
fn parse(tag: &str) -> Option<Tag> {
    let tag = tag.split(['.', '@']).next()?.replace('_', "-");
    let mut parts = tag.split('-');
    let language = parts.next()?.to_ascii_lowercase();
    if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let language = match language.as_str() {
        "no" | "nn" => "nb".to_string(),
        "iw" => "he".to_string(),
        "in" => "id".to_string(),
        "tl" => "fil".to_string(),
        _ => language,
    };
    let rest: Vec<String> = parts.map(str::to_ascii_lowercase).collect();
    let has = |wanted: &[&str]| rest.iter().any(|p| wanted.contains(&p.as_str()));
    let script = match language.as_str() {
        "zh" if has(&["hant"]) || (!has(&["hans"]) && has(&["tw", "hk", "mo"])) => Some("Hant"),
        "zh" => Some("Hans"),
        // Montenegro writes Serbian in Latin letters unless it says otherwise.
        "sr" if has(&["latn"]) || (!has(&["cyrl"]) && has(&["me"])) => Some("Latn"),
        "sr" => Some("Cyrl"),
        _ => None,
    };
    // Portuguese outside Brazil follows Portugal; without a region it is Brazil's.
    let portugal =
        language == "pt" && !has(&["br"]) && rest.iter().any(|p| matches!(p.len(), 2 | 3));
    Some(Tag {
        language,
        script,
        portugal,
    })
}

/// The one of `offered` to use: the chosen one, else the first the system asks
/// for that there is, else English.
pub fn resolve<'a>(chosen: Option<&str>, system: &[String], offered: &[&'a str]) -> &'a str {
    if let Some(chosen) = chosen
        && let Some(exact) = offered.iter().find(|o| **o == chosen)
    {
        return exact;
    }
    system
        .iter()
        .filter_map(|tag| parse(tag))
        .find_map(|wanted| {
            let near = |o: &&&str| {
                parse(o).is_some_and(|t| t.language == wanted.language && t.script == wanted.script)
            };
            offered
                .iter()
                .filter(near)
                .find(|o| parse(o).is_some_and(|t| t.portugal == wanted.portugal))
                .or_else(|| offered.iter().find(near))
        })
        .copied()
        .unwrap_or("en")
}

/// Which plural form `n` things take in `language`: the CLDR rules for whole
/// numbers, as `Intl.PluralRules` has them. The form some languages have for
/// whole millions is left out, nothing here counts that far.
pub fn plural(language: &str, n: usize) -> &'static str {
    let (ones, tens) = (n % 10, n % 100);
    let teen = (11..=14).contains(&tens);
    match language.split('-').next().unwrap_or(language) {
        "ja" | "ko" | "zh" | "th" | "vi" | "id" | "ms" => "other",
        "fr" | "hi" | "bn" | "fa" => pick(n <= 1),
        "pt" if language != "pt-PT" => pick(n <= 1),
        "pl" => match n {
            1 => "one",
            _ if (2..=4).contains(&ones) && !teen => "few",
            _ => "many",
        },
        "ru" | "uk" => match ones {
            1 if !teen => "one",
            2..=4 if !teen => "few",
            _ => "many",
        },
        "hr" | "sr" => match ones {
            1 if !teen => "one",
            2..=4 if !teen => "few",
            _ => "other",
        },
        "sl" => match tens {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        "lt" => match ones {
            _ if (11..=19).contains(&tens) => "other",
            0 => "other",
            1 => "one",
            _ => "few",
        },
        "lv" => match ones {
            _ if (11..=19).contains(&tens) => "zero",
            0 => "zero",
            1 => "one",
            _ => "other",
        },
        // Every number that does not end in 4, 6 or 9.
        "fil" => pick(!matches!(ones, 4 | 6 | 9)),
        "cs" | "sk" => match n {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "ro" => match n {
            1 => "one",
            0 => "few",
            _ if (1..=19).contains(&tens) => "few",
            _ => "other",
        },
        "ar" => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ if (3..=10).contains(&tens) => "few",
            _ if tens >= 11 => "many",
            _ => "other",
        },
        "he" if n == 2 => "two",
        _ => pick(n == 1),
    }
}

fn pick(one: bool) -> &'static str {
    if one { "one" } else { "other" }
}

/// The languages the user's system is set to, the preferred one first.
#[cfg(windows)]
pub fn system() -> Vec<String> {
    const MUI_LANGUAGE_NAME: u32 = 8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(
            flags: u32,
            count: *mut u32,
            buffer: *mut u16,
            length: *mut u32,
        ) -> i32;
    }

    let (mut count, mut length) = (0u32, 0u32);
    // SAFETY: without a buffer it only says how long one must be.
    let ok = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut length,
        )
    };
    if ok == 0 || length == 0 {
        return Vec::new();
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: the buffer has the `length` that is passed with it.
    let ok = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    if ok == 0 {
        return Vec::new();
    }
    // Each name ends with a zero, the list with another one.
    buffer
        .split(|&unit| unit == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The languages the user's system is set to, the preferred one first.
///
/// An app started from the Finder has no `LANG`, so macOS is asked itself.
#[cfg(target_os = "macos")]
pub fn system() -> Vec<String> {
    std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The languages the user's system is set to, the preferred one first.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn system() -> Vec<String> {
    // The first that is set decides; `LANGUAGE` is a list of its own.
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .map(|value| value.split(':').map(str::to_string).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFERED: &[&str] = &[
        "en", "de", "nb", "pt-BR", "pt-PT", "sr-Cyrl", "sr-Latn", "zh-Hans", "zh-Hant",
    ];

    fn system_asks(tags: &[&str]) -> &'static str {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        resolve(None, &tags, OFFERED)
    }

    #[test]
    fn the_choice_comes_before_the_system() {
        let system = ["de-DE".to_string()];
        assert_eq!(resolve(Some("pt-PT"), &system, OFFERED), "pt-PT");
        assert_eq!(resolve(Some("xx"), &system, OFFERED), "de");
        assert_eq!(resolve(None, &system, OFFERED), "de");
    }

    #[test]
    fn the_first_language_of_the_system_with_texts_wins() {
        assert_eq!(system_asks(&["de-AT"]), "de");
        assert_eq!(system_asks(&["fi-FI", "de-DE"]), "de");
        assert_eq!(system_asks(&["nn-NO"]), "nb");
        assert_eq!(system_asks(&["pt"]), "pt-BR");
        assert_eq!(system_asks(&["pt-AO"]), "pt-PT");
        assert_eq!(system_asks(&["pt_PT.UTF-8"]), "pt-PT");
        assert_eq!(system_asks(&["zh-CN"]), "zh-Hans");
        assert_eq!(system_asks(&["zh-TW"]), "zh-Hant");
        assert_eq!(system_asks(&["zh-Hans-HK"]), "zh-Hans");
        assert_eq!(system_asks(&["sr-Cyrl-RS"]), "sr-Cyrl");
        assert_eq!(system_asks(&["sr-Latn-RS"]), "sr-Latn");
        assert_eq!(system_asks(&["sr_RS.UTF-8"]), "sr-Cyrl");
        assert_eq!(system_asks(&["sr-ME"]), "sr-Latn");
        assert_eq!(system_asks(&["C", "fi"]), "en");
        assert_eq!(system_asks(&[]), "en");
    }

    #[test]
    fn plural_forms_follow_the_language() {
        let forms =
            |language| [0, 1, 2, 5, 12, 21, 22, 25, 101, 102, 111].map(|n| plural(language, n));
        let (o, x, f, m) = ("one", "other", "few", "many");
        assert_eq!(forms("de"), [x, o, x, x, x, x, x, x, x, x, x]);
        assert_eq!(forms("fr"), [o, o, x, x, x, x, x, x, x, x, x]);
        assert_eq!(forms("pt-BR"), forms("fr"));
        assert_eq!(forms("pt-PT"), forms("de"));
        assert_eq!(forms("ja"), [x; 11]);
        assert_eq!(forms("pl"), [m, o, f, m, m, m, f, m, m, f, m]);
        assert_eq!(forms("ru"), [m, o, f, m, m, o, f, m, o, f, m]);
        assert_eq!(forms("cs"), [x, o, f, x, x, x, x, x, x, x, x]);
        assert_eq!(forms("sk"), forms("cs"));
        assert_eq!(forms("hr"), [x, o, f, x, x, o, f, x, o, f, x]);
        assert_eq!(forms("sr-Latn"), forms("hr"));
        assert_eq!(forms("sl"), [x, o, "two", x, x, x, x, x, o, "two", x]);
        assert_eq!(forms("lt"), [x, o, f, f, x, o, f, f, o, f, x]);
        let z = "zero";
        assert_eq!(forms("lv"), [z, o, x, x, z, o, x, x, o, x, z]);
        for language in ["bg", "ca", "et", "mr", "ta", "te", "ur"] {
            assert_eq!(forms(language), forms("de"));
        }
        assert_eq!(forms("bn"), forms("fr"));
        assert_eq!(forms("fa"), forms("fr"));
        assert_eq!(forms("ms"), forms("ja"));
        assert_eq!(forms("fil"), [o; 11]);
        assert_eq!([4, 6, 9, 14, 26].map(|n| plural("fil", n)), [x; 5]);
        assert_eq!(forms("ro"), [f, o, f, f, f, x, x, x, f, f, f]);
        assert_eq!(forms("he"), [x, o, "two", x, x, x, x, x, x, x, x]);
        assert_eq!(forms("ar"), ["zero", o, "two", f, m, m, m, m, x, x, m]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_names_its_language() {
        let tags = system();
        assert!(!tags.is_empty());
        assert!(tags.iter().all(|t| parse(t).is_some()), "{tags:?}");
    }
}
