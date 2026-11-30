//! The bento protocol over stdio (design §10): JSON-RPC 2.0, one message per
//! line. Replies are written in request order, one line each.

pub mod core;

use crate::contract::error::Error;
use crate::contract::protocol::*;
use crate::serve::core::Bento;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
/// Any bento `Error`; the variant is the error's `data`.
pub const BENTO_ERROR: i64 = -32000;

/// Protocol methods whose implementation is deferred (design §11); each
/// answers `METHOD_NOT_FOUND` until it exists.
pub const NOT_YET_SERVED: [&str; 5] = [
    "boxes/list",
    "boxes/get",
    "boxes/apply",
    "boxes/delete",
    "launch/prepare",
];

pub fn serve(bento: &Bento, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        while matches!(buf.last(), Some(b'\n' | b'\r')) {
            buf.pop();
        }
        if buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        // A line that is not UTF-8 is -32700, the same as one that is not
        // JSON (design §10); the loop continues on the next line either way.
        let reply = match std::str::from_utf8(&buf) {
            Ok(line) => handle(bento, line),
            Err(e) => Some(error(Value::Null, PARSE_ERROR, &e.to_string(), None)),
        };
        if let Some(reply) = reply {
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The reply to one line, or `None` for a notification: bento defines
/// none, so each is ignored.
pub fn handle(bento: &Bento, line: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string(), None)),
    };
    let Some(object) = message.as_object() else {
        return Some(error(
            Value::Null,
            INVALID_REQUEST,
            "a request is a JSON object",
            None,
        ));
    };
    let id = object.get("id").cloned();
    let method = object.get("method").and_then(Value::as_str);
    let (true, Some(method)) = (object.get("jsonrpc") == Some(&json!("2.0")), method) else {
        let id = id.unwrap_or(Value::Null);
        return Some(error(
            id,
            INVALID_REQUEST,
            "a request needs jsonrpc \"2.0\" and a method",
            None,
        ));
    };
    let id = id?;
    // A request with no params is one with empty params; present params are
    // an object (serde would also read an array's items as fields by
    // position).
    let params = match object.get("params") {
        None => json!({}),
        Some(p) if p.is_object() => p.clone(),
        Some(_) => {
            return Some(error(
                id,
                INVALID_PARAMS,
                "params must be a JSON object",
                None,
            ))
        }
    };
    Some(match dispatch(bento, method, params) {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(Call::NotFound) => error(id, METHOD_NOT_FOUND, &format!("no method {method}"), None),
        Err(Call::InvalidParams(detail)) => error(id, INVALID_PARAMS, &detail, None),
        Err(Call::Bento(e)) => {
            let data = serde_json::to_value(&e).expect("an Error serializes");
            error(id, BENTO_ERROR, &e.to_string(), Some(data))
        }
    })
}

enum Call {
    NotFound,
    InvalidParams(String),
    Bento(Error),
}

fn params<T: DeserializeOwned>(v: Value) -> Result<T, Call> {
    serde_json::from_value(v).map_err(|e| Call::InvalidParams(e.to_string()))
}

fn reply<T: Serialize>(r: Result<T, Error>) -> Result<Value, Call> {
    r.map(|v| serde_json::to_value(v).expect("a result serializes"))
        .map_err(Call::Bento)
}

fn dispatch(bento: &Bento, method: &str, p: Value) -> Result<Value, Call> {
    match method {
        "initialize" => reply(bento.initialize(params(p)?)),
        "agents/list" => {
            let Empty {} = params(p)?;
            reply(Ok(bento.agents_list()))
        }
        "agents/install" => reply(bento.agents_install(params(p)?)),
        // serde's message can quote the offending value, which here may be
        // the secret itself (I4), so it is not passed on.
        "secrets/set" => {
            let p = serde_json::from_value(p).map_err(|_| {
                Call::InvalidParams(
                    "secrets/set takes { name, value }: an environment variable name and a string"
                        .into(),
                )
            })?;
            reply(bento.secrets_set(p))
        }
        "secrets/delete" => reply(bento.secrets_delete(params(p)?)),
        "secrets/list" => {
            let Empty {} = params(p)?;
            reply(bento.secrets_list())
        }
        _ => Err(Call::NotFound),
    }
}

fn error(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = json!({"code": code, "message": message});
    if let Some(data) = data {
        e["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::protocol::METHODS;

    /// Every protocol method is either served or listed as not yet served.
    #[test]
    fn every_method_is_served_or_listed_as_not_yet_served() {
        let tmp = tempfile::tempdir().unwrap();
        let bento = Bento {
            home: crate::store::home::Home::at(
                crate::contract::names::AbsPath::parse(tmp.path().join("b").to_str().unwrap())
                    .unwrap(),
            ),
            inherited: Default::default(),
        };
        for m in METHODS {
            let r = handle(
                &bento,
                &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": m}).to_string(),
            )
            .unwrap();
            let not_found = r["error"]["code"] == METHOD_NOT_FOUND;
            assert_eq!(not_found, NOT_YET_SERVED.contains(&m), "{m}: {r}");
        }
    }
}
