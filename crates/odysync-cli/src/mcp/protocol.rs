//! The Model Context Protocol on the wire: one JSON-RPC message per line.
//!
//! There are two kinds of clients. Since revision 2026-07-28 every request
//! says on its own which revision it speaks; before that a session was opened
//! with `initialize`. Both are served, and a request that brings its own
//! revision is always taken at its word.

use std::io::{BufRead, Write};
use std::sync::Mutex;

use serde_json::{Map, Value, json};
use tokio::sync::mpsc::Sender;

/// The revision without a session.
pub const STATELESS: &str = "2026-07-28";
/// The ones with `initialize`, newest first. 2025-03-26 is missing because it
/// demands batches, which all later ones forbid.
pub const WITH_SESSION: &[&str] = &["2025-11-25", "2025-06-18"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// No request here needs more than a list of package ids.
const LONGEST_LINE: usize = 256 * 1024;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
const UNSUPPORTED_VERSION: i64 = -32022;

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// Which rules a request goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Era {
    Stateless,
    Session,
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    Request {
        id: Value,
        method: String,
        params: Map<String, Value>,
    },
    Notification {
        method: String,
        params: Map<String, Value>,
    },
    /// An answer to something never asked.
    Ignored,
}

/// Understand one line, or say what is wrong with it and whose it was.
pub fn parse(line: &[u8]) -> Result<Incoming, (Option<Value>, RpcError)> {
    let message: Value = serde_json::from_slice(line)
        .map_err(|_| (None, RpcError::new(PARSE_ERROR, "Not valid JSON")))?;
    let Value::Object(mut message) = message else {
        let why = "A message is one JSON object; batches are not supported";
        return Err((None, RpcError::new(INVALID_REQUEST, why)));
    };
    let id = message.remove("id");
    let known = id.clone().filter(is_id);
    let invalid = |why: &str| (known.clone(), RpcError::new(INVALID_REQUEST, why));

    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(invalid("\"jsonrpc\" must be \"2.0\""));
    }
    let method = match message.remove("method") {
        Some(Value::String(method)) => method,
        None if message.contains_key("result") || message.contains_key("error") => {
            return Ok(Incoming::Ignored);
        }
        _ => return Err(invalid("\"method\" must be a text")),
    };
    if id.is_some() && known.is_none() {
        return Err(invalid("\"id\" must be a text or a whole number"));
    }
    let params = match message.remove("params") {
        None => Map::new(),
        Some(Value::Object(params)) => params,
        // Nobody waits for an answer to a notification.
        Some(_) if id.is_none() => return Ok(Incoming::Ignored),
        Some(_) => {
            let why = RpcError::new(INVALID_PARAMS, "\"params\" must be an object");
            return Err((known, why));
        }
    };
    Ok(match id {
        Some(id) => Incoming::Request { id, method, params },
        None => Incoming::Notification { method, params },
    })
}

fn is_id(id: &Value) -> bool {
    id.is_string() || id.is_i64() || id.is_u64()
}

/// Which rules a request with these `params` goes by. `session` is whether
/// `initialize` came before.
pub fn era(params: &Map<String, Value>, session: bool) -> Result<Era, RpcError> {
    let meta = params.get("_meta");
    let Some(version) = meta.and_then(|m| m.get(VERSION_KEY)) else {
        if session {
            return Ok(Era::Session);
        }
        let why = format!("\"_meta\" must name \"{VERSION_KEY}\", or send \"initialize\" first");
        return Err(RpcError::new(INVALID_PARAMS, why));
    };
    let Some(version) = version.as_str() else {
        let why = format!("\"{VERSION_KEY}\" must be a text");
        return Err(RpcError::new(INVALID_PARAMS, why));
    };
    if version != STATELESS {
        return Err(RpcError {
            data: Some(json!({ "supported": [STATELESS], "requested": version })),
            ..RpcError::new(UNSUPPORTED_VERSION, "Unsupported protocol version")
        });
    }
    if !meta
        .and_then(|m| m.get(CAPABILITIES_KEY))
        .is_some_and(Value::is_object)
    {
        let why = format!("\"_meta\" must contain the object \"{CAPABILITIES_KEY}\"");
        return Err(RpcError::new(INVALID_PARAMS, why));
    }
    Ok(Era::Stateless)
}

pub fn server_info() -> Value {
    json!({ "name": "odysync", "version": env!("CARGO_PKG_VERSION") })
}

/// `result` with what the rules of `era` want in every answer.
pub fn complete(mut result: Value, era: Era) -> Value {
    if era == Era::Stateless
        && let Value::Object(fields) = &mut result
    {
        fields.insert("resultType".into(), "complete".into());
        fields.insert("_meta".into(), json!({ SERVER_KEY: server_info() }));
    }
    result
}

/// The only way to stdout.
pub struct Out(Mutex<Box<dyn Write + Send>>);

impl Out {
    pub fn new(to: impl Write + Send + 'static) -> Self {
        Self(Mutex::new(Box::new(to)))
    }

    /// Writing fails once the client is gone. Its end of stdin is gone then
    /// too, and that is what ends the server, after any installation.
    fn send(&self, message: &Value) {
        let mut line = message.to_string();
        line.push('\n');
        let mut out = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = out.write_all(line.as_bytes()).and_then(|()| out.flush()) {
            tracing::debug!(error = %e, "the client no longer listens");
        }
    }

    pub fn result(&self, id: &Value, result: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub fn error(&self, id: Option<&Value>, error: RpcError) {
        let mut body = json!({ "code": error.code, "message": super::text::plain(&error.message) });
        if let Some(mut data) = error.data {
            super::text::scrub(&mut data);
            body["data"] = data;
        }
        let mut message = json!({ "jsonrpc": "2.0", "error": body });
        // Left out when it could not be read; `null` is no id in this protocol.
        if let Some(id) = id {
            message["id"] = id.clone();
        }
        self.send(&message);
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text(Vec<u8>),
    TooLong,
}

/// Pass on every line of `input` until it ends or nobody wants them any more.
/// Of one that is too long nothing is kept. Blocks.
pub fn read_lines(mut input: impl BufRead, to: &Sender<Line>) {
    let mut line = Vec::new();
    let mut too_long = false;
    loop {
        let (used, ended) = match input.fill_buf() {
            Ok([]) => break,
            Ok(bytes) => {
                let end = bytes.iter().position(|b| *b == b'\n');
                let part = &bytes[..end.unwrap_or(bytes.len())];
                if line.len() + part.len() > LONGEST_LINE {
                    too_long = true;
                    line = Vec::new();
                } else if !too_long {
                    line.extend_from_slice(part);
                }
                (part.len() + usize::from(end.is_some()), end.is_some())
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                tracing::warn!(error = %e, "stdin could not be read");
                break;
            }
        };
        input.consume(used);
        if ended && !pass_on(&mut line, &mut too_long, to) {
            return;
        }
    }
    pass_on(&mut line, &mut too_long, to);
}

fn pass_on(line: &mut Vec<u8>, too_long: &mut bool, to: &Sender<Line>) -> bool {
    let line = std::mem::take(line);
    if std::mem::take(too_long) {
        return to.blocking_send(Line::TooLong).is_ok();
    }
    line.iter().all(u8::is_ascii_whitespace) || to.blocking_send(Line::Text(line)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(line: &str) -> (Option<Value>, i64) {
        let (id, error) = parse(line.as_bytes()).unwrap_err();
        (id, error.code)
    }

    #[test]
    fn broken_messages_are_told_apart() {
        assert_eq!(code("{"), (None, PARSE_ERROR));
        assert_eq!(code("\"\u{0}\""), (None, PARSE_ERROR));
        assert_eq!(code("[]"), (None, INVALID_REQUEST));
        assert_eq!(code("7"), (None, INVALID_REQUEST));
        assert_eq!(
            code(r#"{"id":1,"method":"ping"}"#),
            (Some(json!(1)), INVALID_REQUEST)
        );
        for id in ["null", "1.5", "[]", "true"] {
            let line = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#);
            assert_eq!(code(&line), (None, INVALID_REQUEST), "{id}");
        }
        assert_eq!(
            code(r#"{"jsonrpc":"2.0","id":"a","method":"ping","params":[1]}"#),
            (Some(json!("a")), INVALID_PARAMS)
        );
        // Too deep for the parser, which must not take the process with it.
        assert_eq!(code(&"[".repeat(100_000)), (None, PARSE_ERROR));
    }

    #[test]
    fn answers_and_broken_notifications_are_ignored() {
        for line in [
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":3}"#,
        ] {
            assert_eq!(parse(line.as_bytes()).unwrap(), Incoming::Ignored);
        }
    }

    #[test]
    fn a_request_says_which_rules_it_goes_by() {
        let params = |meta: Value| match json!({ "_meta": meta }) {
            Value::Object(params) => params,
            _ => unreachable!(),
        };
        let whole = params(json!({ VERSION_KEY: STATELESS, CAPABILITIES_KEY: {} }));
        assert_eq!(era(&whole, false), Ok(Era::Stateless));
        assert_eq!(era(&whole, true), Ok(Era::Stateless));
        assert_eq!(era(&Map::new(), true), Ok(Era::Session));
        assert_eq!(era(&Map::new(), false).unwrap_err().code, INVALID_PARAMS);

        let without = params(json!({ VERSION_KEY: STATELESS }));
        assert_eq!(era(&without, true).unwrap_err().code, INVALID_PARAMS);

        let old = params(json!({ VERSION_KEY: "1900-01-01", CAPABILITIES_KEY: {} }));
        let error = era(&old, true).unwrap_err();
        assert_eq!(error.code, UNSUPPORTED_VERSION);
        assert_eq!(
            error.data,
            Some(json!({ "supported": [STATELESS], "requested": "1900-01-01" }))
        );
    }

    fn lines(input: &[u8]) -> Vec<Line> {
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        // A small buffer, so that lines come in pieces.
        read_lines(std::io::BufReader::with_capacity(7, input), &tx);
        drop(tx);
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_line_that_is_too_long_does_not_spoil_the_next() {
        let mut input = vec![b'x'; LONGEST_LINE + 1];
        input.extend_from_slice(b"\n\r\n\nshort one\nlast");
        assert_eq!(
            lines(&input),
            [
                Line::TooLong,
                Line::Text(b"short one".to_vec()),
                Line::Text(b"last".to_vec())
            ]
        );
        let whole = vec![b'x'; LONGEST_LINE];
        assert_eq!(lines(&whole), [Line::Text(whole)]);
    }
}
