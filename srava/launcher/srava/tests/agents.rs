//! An agent is named in two components, held equal where both are seen
//! (`docs/conventions.md`, Code): Settings reads a name into an `Agent` and
//! writes it back with `name`, and Agent Link's `agent` runs a name. Neither
//! may read the other, so the binary, which depends on both, checks them.

use srava_agent_link::agent;
use srava_settings::Agent;

fn run(name: &str) -> Result<String, ()> {
    agent(name)
        .map(|agent| format!("{agent:?}"))
        .map_err(|_| ())
}

/// `claude` (or nothing), `codex` and a command line each mean to Settings
/// what they mean to Agent Link, and what Settings refuses Agent Link does
/// not run.
#[test]
fn settings_and_agent_link_name_the_same_agents() {
    for text in ["", "claude", "codex", "my-agent --acp", "   "] {
        match Agent::parse(text) {
            Ok(kept) => assert_eq!(
                run(kept.name()),
                run(text),
                "{text:?} is run as another agent once Settings has kept it"
            ),
            Err(_) => assert!(
                run(text).is_err(),
                "Settings refuses {text:?}, Agent Link runs it"
            ),
        }
    }
    assert_eq!(
        Agent::parse("codex").map(|a| a.name().to_owned()),
        Ok("codex".to_owned())
    );
    assert_ne!(run("claude"), run("codex"));
}
