//! What the app and the helper say to each other: one JSON object per line.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadHalf,
};

use odysync_core::model::ApplyOutcome;
use odysync_core::{ProgressEvent, Receipt, Said};

pub const VERSION: u8 = 1;
/// The longest line, without its end.
pub const MAX_LINE: usize = 16 * 1024;
pub const MAX_ITEMS: usize = 64;
const MAX_VERSION: usize = 64;

/// How long the other side may leave a line unread.
const WRITE_LIMIT: Duration = Duration::from_secs(30);

/// One program to update or install. A field more needs a very good reason: this is all
/// a program without rights can tell one that has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Its id in the catalog, and which one it is where several are installed
    /// side by side: `dotnet-desktop:8.0-x64`.
    pub entry: String,
    pub scope: Scope,
    /// Only ever compared with what the publisher offers.
    pub version: String,
}

/// What a user installed for themselves needs no helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Machine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Bring programs that are installed to a version or, if `fresh`, install
    /// programs that are not.
    Update {
        fresh: bool,
        items: Vec<Item>,
        restore_point: bool,
    },
    /// Finish the program that is being installed, then stop.
    Cancel,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Op {
    Update,
    Install,
    Cancel,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    v: u8,
    op: Op,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    items: Option<Vec<Item>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restore_point: Option<bool>,
}

/// Whether a version can be asked for. It is never part of a path, an address
/// or an argument; this makes sure that it could do no harm there either.
pub fn is_version(text: &str) -> bool {
    text.len() <= MAX_VERSION
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
}

impl Message {
    /// `None` for everything that is not exactly right. `known` says whether
    /// the catalog has an entry of that id, and an install can be called that.
    pub fn parse(line: &[u8], known: impl Fn(&str) -> bool) -> Option<Self> {
        if line.len() > MAX_LINE {
            return None;
        }
        let line: Line = serde_json::from_slice(line).ok()?;
        if line.v != VERSION {
            return None;
        }
        match (line.op, line.items, line.restore_point) {
            (Op::Cancel, None, None) => Some(Self::Cancel),
            (op @ (Op::Update | Op::Install), Some(items), restore_point) => {
                let twice = |(i, a): (usize, &Item)| items[..i].iter().any(|b| a.entry == b.entry);
                let fine = !items.is_empty()
                    && items.len() <= MAX_ITEMS
                    && items
                        .iter()
                        .all(|i| known(&i.entry) && is_version(&i.version))
                    && !items.iter().enumerate().any(twice);
                fine.then(|| Self::Update {
                    fresh: matches!(op, Op::Install),
                    items,
                    restore_point: restore_point.unwrap_or(false),
                })
            }
            _ => None,
        }
    }

    pub fn to_line(&self) -> String {
        let (op, items, restore_point) = match self {
            Self::Update {
                fresh,
                items,
                restore_point,
            } => {
                let op = if *fresh { Op::Install } else { Op::Update };
                (op, Some(items.clone()), Some(*restore_point))
            }
            Self::Cancel => (Op::Cancel, None, None),
        };
        line_of(&Line {
            v: VERSION,
            op,
            items,
            restore_point,
        })
    }
}

/// What the helper answers. Reasons travel as an id with values, so the app
/// can say them in the user's language.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
    Progress(ProgressEvent),
    Result {
        entry: String,
        outcome: ApplyOutcome,
        why: Option<Said>,
        /// For the history, which the app keeps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        receipt: Option<Receipt>,
    },
    /// The last one. `restart`: Windows wants one to finish.
    End {
        restart: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct Reply {
    v: u8,
    #[serde(flatten)]
    event: Event,
}

impl Event {
    pub fn parse(line: &[u8]) -> Option<Self> {
        let reply: Reply = serde_json::from_slice(line).ok()?;
        (reply.v == VERSION).then_some(reply.event)
    }

    pub fn to_line(&self) -> String {
        line_of(&Reply {
            v: VERSION,
            event: self.clone(),
        })
    }
}

fn line_of(value: &impl Serialize) -> String {
    // Only maps with keys that are no text can fail, and there are none.
    let mut line = serde_json::to_string(value).unwrap_or_default();
    line.push('\n');
    line
}

/// Reads line by line and never keeps more than one of them.
pub struct Lines<S> {
    from: BufReader<ReadHalf<S>>,
    line: Vec<u8>,
}

impl<S: AsyncRead> Lines<S> {
    pub fn new(from: ReadHalf<S>) -> Self {
        Self {
            from: BufReader::with_capacity(4096, from),
            line: Vec::new(),
        }
    }

    /// The next line without its end. `None` when the other side is gone, or
    /// sends one that is too long or not finished.
    pub async fn next(&mut self) -> Option<&[u8]> {
        self.line.clear();
        (&mut self.from)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut self.line)
            .await
            .ok()?;
        (self.line.pop() == Some(b'\n')).then_some(&self.line)
    }
}

/// `false` when the other side is gone or no longer reads.
pub async fn send(to: &mut (impl AsyncWrite + Unpin), line: &str) -> bool {
    let write = async {
        to.write_all(line.as_bytes()).await?;
        to.flush().await
    };
    matches!(tokio::time::timeout(WRITE_LIMIT, write).await, Ok(Ok(())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<Message> {
        Message::parse(line.as_bytes(), |id| {
            matches!(id, "git" | "vscode") || id.starts_with("app")
        })
    }

    fn with_item(item: &str) -> String {
        format!(r#"{{"v":1,"op":"update","items":[{item}]}}"#)
    }

    fn many(n: usize) -> String {
        let items: Vec<_> = (0..n)
            .map(|i| format!(r#"{{"entry":"app{i}","scope":"machine","version":"1"}}"#))
            .collect();
        with_item(&items.join(","))
    }

    #[test]
    fn a_proper_request_is_understood_and_written_the_same_way() {
        let message = parse(&with_item(
            r#"{"entry":"git","scope":"machine","version":"2.56.1"}"#,
        ))
        .unwrap();
        let Message::Update { items, .. } = &message else {
            panic!("{message:?}");
        };
        assert_eq!(items[0].entry, "git");
        let line = message.to_line();
        assert_eq!(line.matches('\n').count(), 1);
        assert_eq!(parse(line.trim_end()), Some(message));
        assert_eq!(
            parse(Message::Cancel.to_line().trim_end()),
            Some(Message::Cancel)
        );
        assert!(parse(&many(MAX_ITEMS)).is_some());
    }

    #[test]
    fn a_first_install_is_asked_for_in_its_own_words() {
        let update = with_item(r#"{"entry":"git","scope":"machine","version":"2.56.1"}"#);
        let install = update.replace("update", "install");
        for (line, wanted) in [(update, false), (install, true)] {
            let message = parse(&line).unwrap();
            assert!(matches!(&message, Message::Update { fresh, .. } if *fresh == wanted));
            assert_eq!(parse(message.to_line().trim_end()), Some(message));
        }
        assert_eq!(parse(r#"{"v":1,"op":"install"}"#), None);
        let twice = r#"{"entry":"git","scope":"machine","version":"1"}"#;
        let twice = with_item(&format!("{twice},{twice}")).replace("update", "install");
        assert_eq!(parse(&twice), None);
    }

    #[test]
    fn everything_else_is_refused() {
        let item = |entry: &str, scope: &str, version: &str| {
            with_item(&format!(
                r#"{{"entry":"{entry}","scope":"{scope}","version":"{version}"}}"#
            ))
        };
        let good = r#"{"entry":"git","scope":"machine","version":"1.0"}"#;
        assert!(parse(&with_item(good)).is_some());
        for wrong in [
            // No path, address or option in place of an id.
            item(r"C:\\Users\\x\\evil.exe", "machine", "1.0"),
            item("https://example.org/evil.exe", "machine", "1.0"),
            item("../git", "machine", "1.0"),
            item("Git", "machine", "1.0"),
            item("git ", "machine", "1.0"),
            item("machine:git", "machine", "1.0"),
            item("", "machine", "1.0"),
            item("firefox", "machine", "1.0"),
            // Nor in place of a version.
            item("git", "machine", ""),
            item("git", "machine", "1.0/../../evil"),
            item("git", "machine", r"1.0\\evil"),
            item("git", "machine", "1.0 /D=x"),
            item("git", "machine", "-1.0"),
            item("git", "machine", "/S"),
            item("git", "machine", "v1.0"),
            item("git", "machine", "1.0\\u0000"),
            item("git", "machine", "1.0\\n"),
            item("git", "machine", "1.0%TEMP%"),
            item("git", "machine", "１.0"),
            item("git", "machine", &"1".repeat(MAX_VERSION + 1)),
            item("git", "user", "1.0"),
            item("git", "", "1.0"),
            // A field nobody knows, or the same one twice.
            with_item(r#"{"entry":"git","scope":"machine","version":"1.0","url":"x"}"#),
            with_item(r#"{"entry":"git","scope":"machine","version":"1.0","args":[]}"#),
            with_item(r#"{"entry":"git","entry":"vscode","scope":"machine","version":"1.0"}"#),
            with_item(r#"{"entry":"git","scope":"machine"}"#),
            with_item(&format!("{good},{good}")),
            format!(r#"{{"v":1,"op":"update","items":[{good}],"proxy":"x"}}"#),
            format!(r#"{{"v":1,"v":1,"op":"update","items":[{good}]}}"#),
            // Another protocol, or none.
            format!(r#"{{"v":2,"op":"update","items":[{good}]}}"#),
            format!(r#"{{"op":"update","items":[{good}]}}"#),
            format!(r#"{{"v":1,"op":"undo","items":[{good}]}}"#),
            format!(r#"{{"v":1,"op":"cancel","items":[{good}]}}"#),
            r#"{"v":1,"op":"update"}"#.into(),
            r#"{"v":1,"op":"run","command":"cmd"}"#.into(),
            with_item(""),
            many(MAX_ITEMS + 1),
            // Cut off, followed by more, or no JSON at all.
            with_item(good).trim_end_matches('}').into(),
            format!("{}{{}}", with_item(good)),
            String::new(),
            "null".into(),
            "[".repeat(MAX_LINE),
            // Too long, even if only by blanks.
            format!("{}{}", with_item(good), " ".repeat(MAX_LINE)),
        ] {
            let shown: String = wrong.chars().take(200).collect();
            assert_eq!(parse(&wrong), None, "{shown}");
        }
    }

    /// Whoever adds a field here has to look at this test, and at what a
    /// program without rights could do with it.
    #[test]
    fn a_request_has_these_three_fields_and_no_others() {
        let Item {
            entry: _,
            scope: Scope::Machine,
            version: _,
        } = Item {
            entry: "git".into(),
            scope: Scope::Machine,
            version: "1".into(),
        };
        let line = parse(&with_item(
            r#"{"entry":"git","scope":"machine","version":"1"}"#,
        ))
        .unwrap()
        .to_line();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(keys(&value), ["items", "op", "restore_point", "v"]);
        assert_eq!(keys(&value["items"][0]), ["entry", "scope", "version"]);
    }

    /// Noise, and a good request with bytes changed: no panic, and what is
    /// accepted keeps to the rules.
    #[test]
    fn noise_is_never_taken_for_a_request() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let known = |id: &str| id == "git";
        for _ in 0..20_000 {
            let noise: Vec<u8> = (0..next() % 200).map(|_| next() as u8).collect();
            assert_eq!(Message::parse(&noise, known), None);
        }
        let good = with_item(r#"{"entry":"git","scope":"machine","version":"2.56.1"}"#);
        for _ in 0..50_000 {
            let mut line = good.clone().into_bytes();
            for _ in 0..1 + next() % 3 {
                let at = next() as usize % line.len();
                line[at] = next() as u8;
            }
            if let Some(Message::Update { items, .. }) = Message::parse(&line, known) {
                assert!(items.iter().all(|i| i.entry == "git"));
                assert!(items.iter().all(|i| is_version(&i.version)));
            }
        }
    }

    #[test]
    fn an_answer_arrives_as_it_was_sent() {
        let said = Said::new("apply.running", "{name} is running").with("name", "Git");
        let receipt = Receipt {
            url: "https://example.org/git.exe".into(),
            sha256: "ab".into(),
            signer: "CN=Git".into(),
        };
        let line = Event::Result {
            entry: "git".into(),
            outcome: ApplyOutcome::Failed {
                detail: "a\nb".into(),
            },
            why: Some(said.clone()),
            receipt: Some(receipt.clone()),
        }
        .to_line();
        assert_eq!(line.matches('\n').count(), 1, "{line}");
        match Event::parse(line.trim_end().as_bytes()) {
            Some(Event::Result {
                entry,
                why,
                receipt: came,
                ..
            }) => {
                assert_eq!((entry.as_str(), why), ("git", Some(said)));
                assert_eq!(came, Some(receipt));
            }
            other => panic!("{other:?}"),
        }
        let progress = ProgressEvent {
            package: "Git".into(),
            current: 0,
            total: 3,
            phase: "downloading".into(),
            percent: Some(7),
            bytes: Some(1),
            total_bytes: None,
        };
        let line = Event::Progress(progress).to_line();
        assert!(matches!(
            Event::parse(line.trim_end().as_bytes()),
            Some(Event::Progress(p)) if p.percent == Some(7) && p.total == 3
        ));
    }

    #[tokio::test]
    async fn a_line_without_an_end_or_too_long_is_none() {
        for (sent, understood) in [
            (b"abc\n".to_vec(), true),
            ([vec![b'a'; MAX_LINE], vec![b'\n']].concat(), true),
            (b"abc".to_vec(), false),
            (vec![b'a'; MAX_LINE + 1], false),
            (Vec::new(), false),
        ] {
            let (here, mut there) = tokio::io::duplex(2 * MAX_LINE);
            there.write_all(&sent).await.unwrap();
            drop(there);
            let mut lines = Lines::new(tokio::io::split(here).0);
            assert_eq!(lines.next().await.is_some(), understood, "{}", sent.len());
        }
    }
}
