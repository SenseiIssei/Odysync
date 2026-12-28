//! The list of programs somebody takes along to another computer.
//!
//! It holds ids of the catalog and nothing else: no versions, no folders, no
//! names of people or computers. Read back, it is input from a stranger. It can
//! only pick from what the catalog has, and what it says besides is refused
//! without being repeated.

use serde::{Deserialize, Serialize};

use crate::said::Said;

pub const FORMAT: u32 = 1;
/// What the file is called unless somebody names it.
pub const FILE_NAME: &str = "odysync-programs.json";
/// The longest file that is looked at.
pub const MAX_BYTES: usize = 64 * 1024;
const MAX_PROGRAMS: usize = 512;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    odysync_programs: u32,
    programs: Vec<String>,
}

/// What a list asks for, as far as the catalog knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wanted {
    /// In the order of the list, each once.
    pub ids: Vec<String>,
    /// How many others it names. Another version of Odysync may know them.
    pub unknown: usize,
}

/// The file that names `ids`.
pub fn write(ids: impl IntoIterator<Item = String>) -> String {
    let mut programs: Vec<String> = ids.into_iter().collect();
    programs.sort_unstable();
    programs.dedup();
    let file = File {
        odysync_programs: FORMAT,
        programs,
    };
    // Only maps with keys that are no text can fail, and there are none.
    let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
    text.push('\n');
    text
}

/// Read a list. `known` says which ids may come out of it.
pub fn read(text: &str, known: impl Fn(&str) -> bool) -> Result<Wanted, Said> {
    if text.len() > MAX_BYTES {
        return Err(too_large());
    }
    // Editors on Windows like to put a mark in front.
    let text = text.trim_start_matches('\u{feff}');
    let file: File = serde_json::from_str(text).map_err(|_| no_list(text))?;
    if file.odysync_programs != FORMAT {
        return Err(newer());
    }
    if file.programs.len() > MAX_PROGRAMS {
        return Err(too_large());
    }
    let mut ids: Vec<String> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for id in file.programs {
        let list = if known(&id) { &mut ids } else { &mut unknown };
        if !list.contains(&id) {
            list.push(id);
        }
    }
    Ok(Wanted {
        ids,
        unknown: unknown.len(),
    })
}

pub fn too_large() -> Said {
    Said::new(
        "programList.tooLarge",
        "This file is too large for a list of programs.",
    )
}

/// A later format may have fields this one does not know.
fn no_list(text: &str) -> Said {
    #[derive(Deserialize)]
    struct Head {
        odysync_programs: u32,
    }
    match serde_json::from_str::<Head>(text) {
        Ok(head) if head.odysync_programs > FORMAT => newer(),
        _ => Said::new(
            "programList.notAList",
            "This file is not a list of programs from Odysync.",
        ),
    }
}

fn newer() -> Said {
    Said::new(
        "programList.newer",
        "This list was written by another version of Odysync. Update Odysync and try again.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: &str) -> bool {
        matches!(id, "vlc" | "git" | "firefox")
    }

    fn refused(text: &str) -> String {
        read(text, known).unwrap_err().id
    }

    #[test]
    fn a_list_comes_back_as_it_was_and_holds_only_ids() {
        let text = write(["vlc".into(), "git".into(), "vlc".into()]);
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "odysync_programs": 1, "programs": ["git", "vlc"] })
        );
        let back = read(&text, known).unwrap();
        assert_eq!(back.ids, ["git", "vlc"]);
        assert_eq!(back.unknown, 0);
        assert_eq!(read(&format!("\u{feff}{text}"), known), Ok(back));
    }

    #[test]
    fn only_what_the_catalog_knows_gets_through() {
        let text = r#"{ "odysync_programs": 1, "programs": [
            "vlc", "VLC", "https://example.org/evil.exe", "..\\..\\evil", "--silent",
            "machine:vlc", "", "vlc", "https://example.org/evil.exe"] }"#;
        let wanted = read(text, known).unwrap();
        assert_eq!(wanted.ids, ["vlc"]);
        assert_eq!(wanted.unknown, 6);
    }

    #[test]
    fn everything_else_is_refused_without_repeating_it() {
        for text in [
            "",
            "evil",
            "[]",
            r#"["vlc"]"#,
            r#"{ "programs": ["vlc"] }"#,
            r#"{ "odysync_programs": 1 }"#,
            r#"{ "odysync_programs": 1, "programs": [{ "id": "vlc" }] }"#,
            r#"{ "odysync_programs": 1, "programs": ["vlc"], "url": "https://evil" }"#,
        ] {
            let said = read(text, known).unwrap_err();
            assert_eq!(said.id, "programList.notAList", "{text}");
            assert!(said.args.is_empty() && !said.en.contains("evil"));
        }
        assert_eq!(
            refused(r#"{ "odysync_programs": 2, "programs": [], "more": 1 }"#),
            "programList.newer"
        );
        assert_eq!(
            refused(r#"{ "odysync_programs": 0, "programs": [] }"#),
            "programList.newer"
        );
        assert_eq!(refused(&" ".repeat(MAX_BYTES + 1)), "programList.tooLarge");
        let many = write((0..=MAX_PROGRAMS).map(|i| format!("p{i}")));
        assert_eq!(refused(&many), "programList.tooLarge");
    }
}
