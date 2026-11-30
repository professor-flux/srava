//! G3, pure part: no scrubbed variable reaches an agent's environment, and
//! everything else the design orders is applied (design §5, §12).

use bento::agents::env::{agent_env, EnvMap};
use bento::agents::registry::entry;
use bento::contract::agent::Agent;
use bento::contract::names::{AbsPath, EnvName};
use std::collections::BTreeMap;
use std::ffi::OsString;

fn os(s: &str) -> OsString {
    s.into()
}

fn inherited(extra: &[(&str, &str)]) -> EnvMap {
    let mut env: EnvMap = [("PATH", "/usr/bin"), ("HOME", "/h")]
        .iter()
        .map(|(k, v)| (os(k), os(v)))
        .collect();
    env.extend(extra.iter().map(|(k, v)| (os(k), os(v))));
    env
}

fn box_home() -> AbsPath {
    AbsPath::parse("/bento/boxes/b/home").unwrap()
}

#[test]
fn every_scrubbed_variable_is_removed_for_every_agent() {
    for agent in Agent::ALL {
        let e = entry(agent);
        let markers: Vec<_> = e.scrub.iter().map(|v| (*v, "G3-MARKER")).collect();
        let env = agent_env(&inherited(&markers), e, &box_home(), &BTreeMap::new());
        for var in e.scrub {
            assert!(
                !env.contains_key(&os(var)),
                "{agent}: {var} reached the agent"
            );
        }
        assert!(
            !env.values().any(|v| v == "G3-MARKER"),
            "{agent}: a marker reached the agent"
        );
    }
}

#[test]
fn every_scrub_prefix_removes_a_marker_variable_under_it() {
    for agent in Agent::ALL {
        let e = entry(agent);
        for prefix in e.scrub_prefixes {
            let marker = format!("{prefix}G3MARKER");
            let env = agent_env(
                &inherited(&[(&marker, "G3-MARKER")]),
                e,
                &box_home(),
                &BTreeMap::new(),
            );
            assert!(
                !env.contains_key(&os(&marker)),
                "{agent}: {marker} (under prefix {prefix}) reached the agent"
            );
        }
    }
}

#[test]
fn roots_point_into_the_box_and_the_rest_is_inherited() {
    let env = agent_env(
        &inherited(&[]),
        entry(Agent::Claude),
        &box_home(),
        &BTreeMap::new(),
    );
    assert_eq!(env[&os("CLAUDE_CONFIG_DIR")], "/bento/boxes/b/home/.claude");
    assert_eq!(env[&os("PATH")], "/usr/bin");
    assert_eq!(env[&os("HOME")], "/h");
    let gemini = agent_env(
        &inherited(&[]),
        entry(Agent::Gemini),
        &box_home(),
        &BTreeMap::new(),
    );
    assert_eq!(gemini[&os("GEMINI_CLI_HOME")], "/bento/boxes/b/home");
}

/// Pins only the builder's scrub-then-add order; `Spec::check` refuses such a
/// spec (`AgentVariable`).
#[test]
fn named_secret_overrides_scrub() {
    let secrets = BTreeMap::from([(
        EnvName::parse("ANTHROPIC_API_KEY").unwrap(),
        "from-bento".to_owned(),
    )]);
    let env = agent_env(
        &inherited(&[("ANTHROPIC_API_KEY", "from-caller")]),
        entry(Agent::Claude),
        &box_home(),
        &secrets,
    );
    assert_eq!(env[&os("ANTHROPIC_API_KEY")], "from-bento");
}

#[test]
fn a_secret_named_like_a_root_variable_does_not_override_it() {
    let secrets = BTreeMap::from([(
        EnvName::parse("CLAUDE_CONFIG_DIR").unwrap(),
        "/evil".to_owned(),
    )]);
    let env = agent_env(&inherited(&[]), entry(Agent::Claude), &box_home(), &secrets);
    assert_eq!(env[&os("CLAUDE_CONFIG_DIR")], "/bento/boxes/b/home/.claude");

    let secrets = BTreeMap::from([(
        EnvName::parse("XDG_CONFIG_HOME").unwrap(),
        "/evil".to_owned(),
    )]);
    let env = agent_env(
        &inherited(&[]),
        entry(Agent::Opencode),
        &box_home(),
        &secrets,
    );
    assert_eq!(env[&os("XDG_CONFIG_HOME")], "/bento/boxes/b/home/.config");
}

#[test]
fn opencode_pins_mise_to_the_callers_folders() {
    let env = agent_env(
        &inherited(&[("XDG_CONFIG_HOME", "/h/cfg")]),
        entry(Agent::Opencode),
        &box_home(),
        &BTreeMap::new(),
    );
    assert_eq!(env[&os("MISE_DATA_DIR")], "/h/.local/share/mise");
    assert_eq!(env[&os("MISE_CONFIG_DIR")], "/h/cfg/mise");
    assert_eq!(env[&os("MISE_STATE_DIR")], "/h/.local/state/mise");
    assert_eq!(env[&os("XDG_CONFIG_HOME")], "/bento/boxes/b/home/.config");
    assert_eq!(
        env[&os("XDG_DATA_HOME")],
        "/bento/boxes/b/home/.local/share"
    );
}

#[test]
fn an_explicit_mise_variable_is_kept() {
    let env = agent_env(
        &inherited(&[("MISE_DATA_DIR", "/opt/mise")]),
        entry(Agent::Opencode),
        &box_home(),
        &BTreeMap::new(),
    );
    assert_eq!(env[&os("MISE_DATA_DIR")], "/opt/mise");
}

#[test]
fn opencode_without_home_adds_no_mise_pins() {
    let mut env = inherited(&[]);
    env.remove(&os("HOME"));
    let out = agent_env(&env, entry(Agent::Opencode), &box_home(), &BTreeMap::new());
    assert!(!out.keys().any(|k| k.to_string_lossy().starts_with("MISE_")));
}

#[test]
fn agents_without_xdg_roots_get_no_mise_pins() {
    for agent in [Agent::Claude, Agent::Codex, Agent::Gemini, Agent::Copilot] {
        let env = agent_env(&inherited(&[]), entry(agent), &box_home(), &BTreeMap::new());
        assert!(
            !env.keys().any(|k| k.to_string_lossy().starts_with("MISE_")),
            "{agent}"
        );
    }
}
