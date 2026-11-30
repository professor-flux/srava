//! `bento serve` over stdio, end to end, in a temporary home. No network.

use bento::contract::names::AbsPath;
use bento::store::home::Home;
use bento::store::lock::HomeLock;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn bento(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_bento"));
    c.env_clear()
        .env("BENTO_HOME", home.join("b"))
        .env("HOME", home.join("home"))
        .env("PATH", std::env::var_os("PATH").unwrap_or_default());
    c
}

/// Sends each line, closes stdin, and returns every reply line as JSON.
fn session(home: &Path, lines: &[&str]) -> Vec<Value> {
    let mut child = bento(home)
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn request(id: u32, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

#[test]
fn initialize_agrees_on_the_version_or_names_the_supported_one() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            &request(1, "initialize", json!({"protocolVersion": 1})),
            &request(2, "initialize", json!({"protocolVersion": 99})),
        ],
    );
    assert_eq!(r[0]["result"]["protocolVersion"], 1);
    assert_eq!(r[0]["result"]["agents"].as_array().unwrap().len(), 5);
    assert_eq!(r[1]["error"]["code"], -32000);
    assert_eq!(
        r[1]["error"]["data"],
        json!({"kind": "unsupportedVersion", "requested": 99, "supported": 1})
    );
}

#[test]
fn missing_params_are_an_empty_object_and_any_other_non_object_is_invalid() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"secrets/list"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"secrets/list","params":null}"#,
            &request(3, "secrets/list", json!("x")),
            &request(4, "secrets/list", json!(7)),
            &request(5, "secrets/list", json!(true)),
        ],
    );
    assert_eq!(r[0]["result"], json!({"names": []}));
    for reply in &r[1..] {
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
}

/// Design §10: an array is not an object, though serde would match its items
/// to fields by position.
#[test]
fn array_params_are_invalid_and_write_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            &request(1, "initialize", json!([])),
            &request(2, "initialize", json!([1])),
            &request(3, "agents/list", json!([])),
            &request(4, "agents/list", json!([1])),
            &request(5, "secrets/set", json!(["K", "v"])),
            &request(6, "secrets/list", json!({})),
        ],
    );
    for reply in &r[..5] {
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
    assert_eq!(r[5]["result"], json!({"names": []}));
}

#[test]
fn secrets_round_trip_by_name_only() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            &request(
                1,
                "secrets/set",
                json!({"name": "DOCS_TOKEN", "value": "sekrit-value"}),
            ),
            &request(2, "secrets/list", json!({})),
            &request(3, "secrets/delete", json!({"name": "DOCS_TOKEN"})),
            &request(4, "secrets/list", json!({})),
        ],
    );
    assert_eq!(r[0]["result"], json!({}));
    assert_eq!(r[1]["result"], json!({"names": ["DOCS_TOKEN"]}));
    assert_eq!(r[3]["result"], json!({"names": []}));
    assert!(!serde_json::to_string(&r).unwrap().contains("sekrit"));
}

#[test]
fn invalid_secrets_set_params_never_echo_the_value() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            &request(1, "secrets/set", json!({"name": "K", "value": 987654321})),
            &request(
                2,
                "secrets/set",
                json!({"name": "K", "value": {"nested": "sekrit-value"}}),
            ),
            &request(
                3,
                "secrets/set",
                json!({"name": "bad-name", "value": "sekrit-value"}),
            ),
        ],
    );
    for reply in &r {
        assert_eq!(reply["error"]["code"], -32602);
        let text = reply.to_string();
        assert!(
            !text.contains("sekrit") && !text.contains("987654321"),
            "{text}"
        );
    }
}

#[test]
fn malformed_lines_get_protocol_errors_and_the_loop_goes_on() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(
        tmp.path(),
        &[
            "not json",
            r#"[1,2]"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"no/such"}"#,
            r#"{"jsonrpc":"2.0","method":"secrets/list"}"#,
            &request(5, "boxes/list", json!({})),
            &request(6, "agents/install", json!({"agent": "nobody"})),
            &request(7, "secrets/list", json!({})),
        ],
    );
    // The notification (no id) gets no reply: 6 replies for 7 lines.
    assert_eq!(r.len(), 6);
    assert_eq!(r[0]["error"]["code"], -32700);
    assert_eq!(r[0]["id"], Value::Null);
    assert_eq!(r[1]["error"]["code"], -32600);
    assert_eq!(r[2]["error"]["code"], -32601);
    assert_eq!(r[3]["error"]["code"], -32601);
    assert_eq!(r[4]["error"]["code"], -32602);
    assert_eq!(r[5]["result"], json!({"names": []}));
}

#[test]
fn agents_list_reports_every_agent_uninstalled_in_a_fresh_home() {
    let tmp = tempfile::tempdir().unwrap();
    let r = session(tmp.path(), &[&request(1, "agents/list", json!({}))]);
    let agents = r[0]["result"]["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 5);
    for a in agents {
        for p in a["packages"].as_array().unwrap() {
            assert_eq!(p["installed"], Value::Null);
        }
    }
}

#[test]
fn a_non_utf8_line_gets_a_parse_error_and_the_session_continues() {
    let tmp = tempfile::tempdir().unwrap();
    let mut child = bento(tmp.path())
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&[0xff, 0xfe, b'\n']).unwrap();
    stdin
        .write_all(request(2, "secrets/list", json!({})).as_bytes())
        .unwrap();
    stdin.write_all(b"\n").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[1]["result"], json!({"names": []}));
}

#[test]
fn a_mutation_while_the_home_is_locked_is_busy() {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::at(AbsPath::parse(tmp.path().join("b").to_str().unwrap()).unwrap());
    let held = HomeLock::acquire(&home).unwrap();
    let r = session(
        tmp.path(),
        &[
            &request(1, "secrets/set", json!({"name": "K", "value": "v"})),
            &request(2, "secrets/list", json!({})),
        ],
    );
    assert_eq!(r[0]["error"]["data"], json!({"kind": "busy"}));
    assert_eq!(r[1]["result"], json!({"names": []}));
    drop(held);
}

#[test]
fn the_cli_sets_a_secret_from_stdin_and_lists_names_only() {
    let tmp = tempfile::tempdir().unwrap();
    let mut child = bento(tmp.path())
        .args(["secrets", "set", "DOCS_TOKEN"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"sekrit-value\n")
        .unwrap();
    assert!(child.wait().unwrap().success());
    let out = bento(tmp.path())
        .args(["secrets", "list"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("DOCS_TOKEN") && !text.contains("sekrit"),
        "{text}"
    );
    let secrets: Value =
        serde_json::from_slice(&std::fs::read(tmp.path().join("b/secrets")).unwrap()).unwrap();
    assert_eq!(secrets["DOCS_TOKEN"], "sekrit-value");
}
