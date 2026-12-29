//! `odysync mcp` as a client sees it: a process that is spoken to on stdin.
//!
//! Every server here has settings of its own in a folder that goes away, and
//! what it is asked to change is only ever in there.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

const PATIENCE: Duration = Duration::from_secs(60);

struct Client {
    process: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    dir: TempDir,
    asked: u64,
}

impl Client {
    fn start(arguments: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_odysync"))
            .arg("--config")
            .arg(dir.path().join("config.json"))
            .arg("mcp")
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(process.stdout.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in stdout.lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self {
            stdin: process.stdin.take(),
            process,
            lines,
            dir,
            asked: 0,
        }
    }

    /// Open a session, as clients did before 2026-07-28.
    fn with_session(arguments: &[&str]) -> Self {
        let mut client = Self::start(arguments);
        let answer = client.ask("initialize", initialize("2025-11-25"));
        assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
        client.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        client
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config.json")
    }

    fn holds(&self) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(self.config()) else {
            return Vec::new();
        };
        let config: Value = serde_json::from_str(&text).unwrap();
        let holds = config["policy"]["holds"].as_array().unwrap();
        holds
            .iter()
            .map(|h| h["package"].as_str().unwrap().to_string())
            .collect()
    }

    fn send(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    /// The next message. Every line has to be one.
    fn next(&self) -> Value {
        let line = self.lines.recv_timeout(PATIENCE).expect("an answer");
        let message: Value = serde_json::from_str(&line).expect("only protocol on stdout");
        assert_eq!(message["jsonrpc"], "2.0");
        message
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        let id = self.asked;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.send(&request.to_string());
        let answer = self.next();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    /// Call a tool that is expected to work.
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let answer = self.ask(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        let result = &answer["result"];
        assert_eq!(result["isError"], false, "{answer}");
        let text = result["content"][0]["text"].as_str().unwrap();
        let same: Value = serde_json::from_str(text).unwrap();
        assert_eq!(same, result["structuredContent"]);
        same
    }

    /// Call a tool that is expected to refuse, and get its reason.
    fn refused(&mut self, tool: &str, arguments: Value) -> String {
        let answer = self.ask(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        assert_eq!(answer["result"]["isError"], true, "{answer}");
        answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn plan(&mut self, tool: &str, arguments: Value) -> String {
        let plan = self.call(tool, arguments);
        plan["plan_id"].as_str().unwrap().to_string()
    }

    /// Close stdin and see the process end by itself.
    fn close(mut self) {
        self.stdin = None;
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "it stays");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn initialize(version: &str) -> Value {
    json!({
        "protocolVersion": version,
        "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" },
    })
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

fn names(list: &Value) -> Vec<&str> {
    let tools = list["result"]["tools"].as_array().unwrap();
    tools.iter().map(|t| t["name"].as_str().unwrap()).collect()
}

#[test]
fn a_session_from_beginning_to_end() {
    let mut client = Client::start(&[]);
    let answer = client.ask("ping", json!({}));
    assert_eq!(answer["result"], json!({}));
    let answer = client.ask("initialize", initialize("2025-06-18"));
    let result = &answer["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "odysync");
    assert!(result["capabilities"]["tools"].is_object());
    client.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let list = client.ask("tools/list", json!({}));
    assert!(names(&list).contains(&"check_updates"));
    assert!(list["result"].get("resultType").is_none());
    assert_eq!(client.call("list_holds", json!({}))["total"], 0);
    client.close();
}

#[test]
fn an_unknown_revision_is_answered_with_the_newest() {
    let mut client = Client::start(&[]);
    let answer = client.ask("initialize", initialize("1999-01-01"));
    assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn requests_without_a_session_bring_their_revision() {
    let mut client = Client::start(&[]);
    let answer = client.ask("server/discover", json!({ "_meta": meta() }));
    let result = &answer["result"];
    assert_eq!(result["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(result["resultType"], "complete");
    assert!(result["ttlMs"].is_u64() && result["cacheScope"].is_string());

    let list = client.ask("tools/list", json!({ "_meta": meta() }));
    assert_eq!(list["result"]["resultType"], "complete");
    assert_eq!(
        list["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "odysync"
    );
    let holds = client.ask(
        "tools/call",
        json!({ "name": "list_holds", "_meta": meta() }),
    );
    assert_eq!(holds["result"]["structuredContent"]["total"], 0);
    assert_eq!(holds["result"]["resultType"], "complete");

    let without = client.ask("tools/list", json!({}));
    assert_eq!(without["error"]["code"], -32602);
    let mut old = meta();
    old["io.modelcontextprotocol/protocolVersion"] = "2025-11-25".into();
    let old = client.ask("tools/list", json!({ "_meta": old }));
    assert_eq!(old["error"]["code"], -32022);
}

#[test]
fn broken_input_is_refused_and_the_server_goes_on() {
    let mut client = Client::with_session(&[]);
    client.send("{ not json");
    let answer = client.next();
    assert_eq!(answer["error"]["code"], -32700);
    assert!(answer.get("id").is_none());
    client.send("[]");
    assert_eq!(client.next()["error"]["code"], -32600);
    client.send(&"x".repeat(1024 * 1024));
    assert_eq!(client.next()["error"]["code"], -32600);
    client.send(&format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"{}"#,
        "[".repeat(9)
    ));
    assert_eq!(client.next()["error"]["code"], -32700);

    let error = |answer: Value| answer["error"]["code"].as_i64();
    assert_eq!(error(client.ask("resources/list", json!({}))), Some(-32601));
    assert_eq!(
        error(client.ask("tools/list", json!({ "cursor": "x" }))),
        Some(-32602)
    );
    for call in [
        json!({}),
        json!({ "name": "format_disk" }),
        json!({ "name": "list_holds", "arguments": [] }),
    ] {
        assert_eq!(error(client.ask("tools/call", call)), Some(-32602));
    }
    // Arguments that do not fit are for the model to correct.
    client.refused("list_holds", json!({ "page": 0 }));
    client.refused("list_holds", json!({ "page": 7 }));
    client.refused("list_holds", json!({ "page": "one" }));
    assert!(
        client
            .refused("list_holds", json!({ "pgae": 1 }))
            .contains("pgae")
    );
    client.refused("check_updates", json!({ "sources": ["no-such-source"] }));
    client.refused("find_duplicates", json!({ "folder": "relative" }));
    client.refused("find_duplicates", json!({ "folder": "//server/share" }));
    client.refused("find_duplicates", json!({ "max_minutes": 1000 }));
    client.close();
}

#[test]
fn without_the_switch_nothing_can_be_changed() {
    let mut client = Client::with_session(&[]);
    let list = client.ask("tools/list", json!({}));
    let offered = names(&list);
    assert!(
        !offered
            .iter()
            .any(|n| n.starts_with("plan_") || *n == "execute_plan"),
        "{offered:?}"
    );
    for tool in list["result"]["tools"].as_array().unwrap() {
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
    }
    for (tool, arguments) in [
        ("plan_updates", json!({ "packages": ["winget:Git.Git"] })),
        ("plan_cleanup", json!({})),
        ("plan_hold", json!({ "package": "winget:Git.Git" })),
        ("plan_release", json!({ "package": "winget:Git.Git" })),
        ("plan_undo", json!({ "change_id": "1" })),
        ("execute_plan", json!({ "plan_id": "1" })),
    ] {
        let why = client.refused(tool, arguments);
        assert!(why.contains("--allow-changes"), "{tool}: {why}");
    }
    assert!(!client.config().exists());
}

/// What can be changed is this and nothing else, whatever Odysync learns to do
/// elsewhere. A new name here is a decision: installing programs that are not
/// there yet, closing programs, switching privacy settings and removing apps or
/// folders are left to people.
#[test]
fn there_is_no_tool_for_what_is_left_to_people() {
    let mut client = Client::with_session(&["--allow-changes"]);
    let list = client.ask("tools/list", json!({}));
    let mut changing = names(&list);
    changing.retain(|n| n.starts_with("plan_") || *n == "execute_plan");
    assert_eq!(
        changing,
        [
            "plan_updates",
            "plan_cleanup",
            "plan_hold",
            "plan_release",
            "plan_undo",
            "execute_plan"
        ]
    );
    let others = names(&list).len() - changing.len();
    assert_eq!(others, if cfg!(windows) { 14 } else { 10 });
    client.close();
}

#[cfg(windows)]
#[test]
fn what_uses_a_file_is_named_and_stays_open() {
    use std::os::windows::process::CommandExt;

    let mut client = Client::with_session(&[]);
    let folder = client.dir.path().join("used");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("log.txt");
    // A console of its own that nobody sees.
    let mut user = Command::new("cmd")
        .args(["/d", "/c", "more"])
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(&file).unwrap())
        .creation_flags(0x0800_0000)
        .spawn()
        .unwrap();

    let one = client.call("who_uses_file", json!({ "path": file }));
    assert_eq!(
        (&one["is_folder"], &one["complete"]),
        (&json!(false), &json!(true))
    );
    assert!(one["total"].as_u64().unwrap() >= 1, "{one}");
    assert!(one["items"][0].get("files").is_none());
    let all = client.call("who_uses_file", json!({ "path": folder }));
    let items = all["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|i| i["files"].as_array().unwrap().contains(&json!("log.txt"))),
        "{all}"
    );
    assert!(user.try_wait().unwrap().is_none(), "it was only looked at");
    let _ = user.kill();
    let _ = user.wait();

    client.refused("who_uses_file", json!({}));
    client.refused("who_uses_file", json!({ "path": "//server/share/a" }));
    client.refused("who_uses_file", json!({ "path": folder.join("none") }));
    client.close();
}

#[cfg(windows)]
#[test]
fn leftovers_privacy_and_apps_are_only_shown() {
    let mut client = Client::with_session(&[]);
    let unknown = json!({ "program": "No program is called this" });
    let why = client.refused("find_leftovers", unknown);
    assert!(why.contains("still installed"), "{why}");
    client.refused("find_leftovers", json!({ "program": " " }));

    let privacy = client.call("privacy_settings", json!({}));
    let settings: Vec<&str> = privacy["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["setting"].as_str().unwrap())
        .collect();
    assert_eq!(
        settings,
        ["advertising_id", "tailored_experiences", "diagnostic_data"]
    );
    client.refused("privacy_settings", json!({ "advertising_id": true }));

    let apps = client.call("list_windows_apps", json!({}));
    for app in apps["items"].as_array().unwrap() {
        assert!(app["name"].is_string() && app.get("key").is_none());
    }
    client.close();
}

#[test]
fn a_change_takes_a_plan_and_works_once() {
    let mut client = Client::with_session(&["--allow-changes"]);
    let list = client.ask("tools/list", json!({}));
    assert!(names(&list).contains(&"execute_plan"));

    let hold = json!({ "package": "winget:Git.Git", "note": "wait\u{202e} for 3.0" });
    let id = client.plan("plan_hold", hold);
    assert!(client.holds().is_empty(), "a plan changes nothing");
    client.refused("execute_plan", json!({ "plan_id": "made-up" }));
    client.call("execute_plan", json!({ "plan_id": id }));
    assert_eq!(client.holds(), ["winget:Git.Git"]);
    client.refused("execute_plan", json!({ "plan_id": id }));
    assert_eq!(client.holds().len(), 1);

    let listed = client.call("list_holds", json!({}));
    assert_eq!(listed["items"][0]["note"], "wait for 3.0");
    client.refused("plan_hold", json!({ "package": "winget:git.git" }));

    let id = client.plan("plan_release", json!({ "package": "winget:Git.Git" }));
    client.call("execute_plan", json!({ "plan_id": id }));
    assert!(client.holds().is_empty());
    client.close();
}

#[test]
fn a_plan_that_no_longer_fits_changes_nothing() {
    let mut client = Client::with_session(&["--allow-changes"]);
    let hold = json!({ "package": "winget:Git.Git" });
    let first = client.plan("plan_hold", hold.clone());
    let second = client.plan("plan_hold", hold.clone());
    client.call("execute_plan", json!({ "plan_id": first }));
    let why = client.refused("execute_plan", json!({ "plan_id": second }));
    assert!(why.contains("no longer"), "{why}");
    assert_eq!(client.holds().len(), 1);

    // Somebody writes down why, while the plan to lift the hold waits.
    let release = client.plan("plan_release", hold);
    let text = std::fs::read_to_string(client.config()).unwrap();
    let mut config: Value = serde_json::from_str(&text).unwrap();
    config["policy"]["holds"][0]["note"] = "3.0 deletes files".into();
    std::fs::write(client.config(), config.to_string()).unwrap();
    client.refused("execute_plan", json!({ "plan_id": release }));
    assert_eq!(client.holds().len(), 1);
}

#[test]
fn only_the_holds_in_the_settings_change() {
    let mut client = Client::with_session(&["--allow-changes"]);
    let before = json!({
        "policy": { "stable-only": true, "exclude": ["Some.App"],
            "holds": [{ "package": "7zip.7zip", "pin": null, "note": null }] },
        "max-retries": 1,
    });
    std::fs::write(client.config(), before.to_string()).unwrap();
    let listed = client.call("list_holds", json!({}));
    assert_eq!(listed["total"], 2);
    let id = client.plan("plan_hold", json!({ "package": "scoop:git" }));
    client.call("execute_plan", json!({ "plan_id": id }));

    let text = std::fs::read_to_string(client.config()).unwrap();
    let after: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(after["policy"]["exclude"], json!(["Some.App"]));
    assert_eq!(client.holds(), ["7zip.7zip", "scoop:git"]);
}

#[test]
fn duplicates_come_in_pages_with_progress() {
    let mut client = Client::with_session(&[]);
    let folder = client.dir.path().join("files");
    std::fs::create_dir(&folder).unwrap();
    for group in 0..11u8 {
        for copy in 0..2 {
            let content = vec![group; 1024 * 1024 + usize::from(group)];
            std::fs::write(folder.join(format!("{group}-{copy}.bin")), content).unwrap();
        }
    }
    let call = |page: u64| {
        json!({ "name": "find_duplicates", "arguments": { "folder": folder, "page": page },
            "_meta": { "progressToken": "p" } })
    };
    let request = json!({ "jsonrpc": "2.0", "id": "d", "method": "tools/call", "params": call(1) });
    client.send(&request.to_string());
    let mut told = -1.0;
    let first = loop {
        let message = client.next();
        if message["method"] != "notifications/progress" {
            break message;
        }
        assert_eq!(message["params"]["progressToken"], "p");
        let done = message["params"]["progress"].as_f64().unwrap();
        assert!(done > told);
        told = done;
    };
    assert_eq!(first["id"], "d");
    assert!(told >= 0.0, "there was progress");
    let first = &first["result"]["structuredContent"];
    assert_eq!((&first["total"], &first["pages"]), (&json!(11), &json!(2)));
    assert_eq!(first["items"].as_array().unwrap().len(), 10);

    // From the same search, so it is there although the files are not.
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    let arguments = json!({ "folder": folder, "page": 2 });
    let second = client.call("find_duplicates", arguments);
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
}

#[test]
fn a_cancelled_call_gets_no_answer() {
    let mut client = Client::with_session(&[]);
    let folder = client.dir.path().join("files");
    std::fs::create_dir(&folder).unwrap();
    for copy in 0..2 {
        let file = std::fs::File::create(folder.join(format!("{copy}.bin"))).unwrap();
        // Long enough to read that the cancellation comes first.
        file.set_len(512 * 1024 * 1024).unwrap();
    }
    let request = json!({ "jsonrpc": "2.0", "id": "slow", "method": "tools/call",
        "params": { "name": "find_duplicates", "arguments": { "folder": folder } } });
    client.send(&request.to_string());
    client.send(
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"slow"}}"#,
    );
    // The next search has its turn, and its answer is the next message.
    let empty = client.dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let after = client.call("find_duplicates", json!({ "folder": empty }));
    assert_eq!(after["total"], 0);
    client.close();
}

#[test]
fn the_log_goes_to_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let mut process = Command::new(env!("CARGO_BIN_EXE_odysync"))
        .env("RUST_LOG", "trace")
        .arg("--config")
        .arg(dir.path().join("config.json"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = process.stdin.take().unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}")
        .unwrap();
    // The last line may end with the input instead of a line break.
    drop(stdin);
    let mut out = String::new();
    process
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    assert!(process.wait().unwrap().success());
    assert_eq!(out, "{\"id\":1,\"jsonrpc\":\"2.0\",\"result\":{}}\n");
}

#[test]
fn the_hardware_is_listed_without_a_serial_number() {
    let mut client = Client::start(&[]);
    client.ask("initialize", initialize("2025-11-25"));
    let found = client.call("list_hardware", json!({}));
    for item in found["items"].as_array().unwrap() {
        assert!(item["name"].is_string() && item["update_note"].is_string());
        assert!(item.get("serial").is_none() && item.get("id").is_none());
    }
    client.close();
}
