//! What a box gives every agent (design §4).

use crate::contract::error::SpecFault;
use crate::contract::names::{AbsPath, EnvName, HttpUrl, ServerName};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    #[serde(default)]
    pub mcp: Vec<McpServer>,
    #[serde(default)]
    pub skills: Vec<AbsPath>,
    #[serde(default)]
    pub instructions: Vec<AbsPath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpServer {
    pub name: ServerName,
    pub transport: Transport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Transport {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<EnvName, Value>,
    },
    Http {
        url: HttpUrl,
        #[serde(default)]
        headers: BTreeMap<String, Value>,
    },
}

/// A secret appears only by name (I4). Untagged: a plain string is a
/// literal; `{ secret: NAME }` names a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum Value {
    Literal(String),
    Secret { secret: EnvName },
}

/// A skill's name is its folder's name.
pub fn skill_name(path: &AbsPath) -> &str {
    path.as_path()
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
}

/// The names no secret may take (design §4), built by
/// `registry::reserved`: every agent's root variables, and every name its
/// scrub list or prefixes cover — a forwarded secret reaches every agent,
/// so one named like an agent's own variable would change that agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reserved {
    pub roots: BTreeSet<&'static str>,
    pub agent_vars: BTreeSet<&'static str>,
    pub agent_var_prefixes: BTreeSet<&'static str>,
}

impl Spec {
    /// The secret names this spec needs, each once.
    pub fn secrets(&self) -> BTreeSet<EnvName> {
        self.mcp
            .iter()
            .flat_map(|s| match &s.transport {
                Transport::Stdio { env, .. } => env.values().collect::<Vec<_>>(),
                Transport::Http { headers, .. } => headers.values().collect(),
            })
            .filter_map(|v| match v {
                Value::Secret { secret } => Some(secret.clone()),
                Value::Literal(_) => None,
            })
            .collect()
    }

    /// The checks that need no filesystem. Paths existing and `SKILL.md`
    /// names are checked at the edge, when a spec is applied. `reserved` holds
    /// the names no secret may take (`registry::reserved`).
    pub fn check(&self, reserved: &Reserved) -> Result<(), Vec<SpecFault>> {
        let mut faults = Vec::new();
        let mut servers = BTreeSet::new();
        for server in &self.mcp {
            if !servers.insert(&server.name) {
                faults.push(SpecFault::DuplicateServer {
                    name: server.name.clone(),
                });
            }
            if let Transport::Stdio { command, .. } = &server.transport {
                if command.trim().is_empty() {
                    faults.push(SpecFault::EmptyCommand {
                        server: server.name.clone(),
                    });
                }
            }
        }
        let mut skills = BTreeSet::new();
        for path in &self.skills {
            let name = skill_name(path);
            if name.is_empty() {
                faults.push(SpecFault::InvalidSkillPath { path: path.clone() });
            } else if !skills.insert(name) {
                faults.push(SpecFault::DuplicateSkill {
                    name: name.to_owned(),
                });
            }
        }
        for name in self.secrets() {
            let n = name.as_str();
            if reserved.roots.contains(n) {
                faults.push(SpecFault::ReservedSecret { name });
            } else if reserved.agent_vars.contains(n)
                || reserved.agent_var_prefixes.iter().any(|p| n.starts_with(p))
            {
                faults.push(SpecFault::AgentVariable { name });
            }
        }
        if faults.is_empty() {
            Ok(())
        } else {
            Err(faults)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn full() -> serde_json::Value {
        json!({
            "mcp": [
                {"name": "search", "transport": {
                    "type": "stdio", "command": "search-mcp", "args": ["--fast"],
                    "env": {"SEARCH_KEY": {"secret": "SEARCH_KEY"}, "MODE": "quick"}}},
                {"name": "docs", "transport": {
                    "type": "http", "url": "https://docs.example.com/mcp",
                    "headers": {"Authorization": {"secret": "DOCS_TOKEN"}}}}
            ],
            "skills": ["/s/skills/hello"],
            "instructions": ["/s/rules/style.md"]
        })
    }

    fn reserved() -> Reserved {
        crate::agents::registry::reserved()
    }

    fn spec(v: serde_json::Value) -> Spec {
        serde_json::from_value(v).unwrap()
    }

    fn rejects(v: serde_json::Value) -> bool {
        serde_json::from_value::<Spec>(v).is_err()
    }

    fn stdio_env(env: serde_json::Value) -> serde_json::Value {
        json!({"mcp": [{"name": "a", "transport": {"type": "stdio", "command": "c", "env": env}}]})
    }

    #[test]
    fn full_spec_parses_and_checks() {
        let s = spec(full());
        assert_eq!(s.mcp.len(), 2);
        assert_eq!(s.check(&reserved()), Ok(()));
    }

    #[test]
    fn empty_spec_is_valid() {
        assert_eq!(spec(json!({})), Spec::default());
        assert_eq!(Spec::default().check(&reserved()), Ok(()));
    }

    #[test]
    fn secrets_are_collected_once() {
        let names: Vec<_> = spec(full())
            .secrets()
            .into_iter()
            .map(|n| n.to_string())
            .collect();
        assert_eq!(names, ["DOCS_TOKEN", "SEARCH_KEY"]);
    }

    #[test]
    fn unknown_key_is_rejected() {
        assert!(rejects(json!({"skill": ["/s/x"]})));
        assert!(rejects(json!({"mcp": [{"name": "a", "transport":
            {"type": "stdio", "command": "c", "enviro": {}}}]})));
    }

    #[test]
    fn invalid_env_key_is_rejected() {
        assert!(rejects(stdio_env(json!({"api-key": "x"}))));
    }

    #[test]
    fn invalid_secret_name_is_rejected() {
        assert!(rejects(stdio_env(json!({"K": {"secret": "api-key"}}))));
    }

    #[test]
    fn secret_with_extra_key_is_rejected() {
        assert!(rejects(stdio_env(
            json!({"K": {"secret": "FOO", "extra": 1}})
        )));
    }

    #[test]
    fn relative_skill_path_is_rejected() {
        assert!(rejects(json!({"skills": ["skills/hello"]})));
    }

    #[test]
    fn secret_named_like_any_agents_root_variable_is_rejected() {
        for var in ["CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME"] {
            let faults = spec(stdio_env(json!({"K": {"secret": var}})))
                .check(&reserved())
                .unwrap_err();
            assert_eq!(
                faults,
                vec![SpecFault::ReservedSecret {
                    name: EnvName::parse(var).unwrap()
                }]
            );
        }
    }

    #[test]
    fn a_skill_path_with_no_folder_name_is_invalid() {
        for bad in ["/", "//"] {
            let faults = spec(json!({"skills": [bad]}))
                .check(&reserved())
                .unwrap_err();
            assert_eq!(
                faults,
                vec![SpecFault::InvalidSkillPath {
                    path: AbsPath::parse(bad).unwrap()
                }]
            );
        }
    }

    #[test]
    fn secret_named_like_an_agents_own_variable_is_rejected() {
        for var in [
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "GITHUB_TOKEN",
            "COPILOT_X",
            "AWS_BEARER_TOKEN_BEDROCK",
        ] {
            let faults = spec(stdio_env(json!({"K": {"secret": var}})))
                .check(&reserved())
                .unwrap_err();
            assert_eq!(
                faults,
                vec![SpecFault::AgentVariable {
                    name: EnvName::parse(var).unwrap()
                }],
                "{var}"
            );
        }
    }

    #[test]
    fn a_secret_header_named_like_an_agents_variable_is_rejected() {
        let s = spec(json!({"mcp": [{"name": "a", "transport": {
            "type": "http", "url": "https://x.example/mcp",
            "headers": {"Authorization": {"secret": "GH_TOKEN"}}}}]}));
        assert_eq!(
            s.check(&reserved()).unwrap_err(),
            vec![SpecFault::AgentVariable {
                name: EnvName::parse("GH_TOKEN").unwrap()
            }]
        );
    }

    #[test]
    fn a_root_variable_under_an_agent_prefix_is_one_reserved_fault() {
        for var in ["CODEX_HOME", "GEMINI_CLI_HOME"] {
            let faults = spec(stdio_env(json!({"K": {"secret": var}})))
                .check(&reserved())
                .unwrap_err();
            assert_eq!(
                faults,
                vec![SpecFault::ReservedSecret {
                    name: EnvName::parse(var).unwrap()
                }],
                "{var}"
            );
        }
    }

    #[test]
    fn check_reports_every_fault() {
        let s = spec(json!({
            "mcp": [
                {"name": "a", "transport": {"type": "stdio", "command": "x",
                    "env": {"OPENAI_API_KEY": {"secret": "OPENAI_API_KEY"}}}},
                {"name": "a", "transport": {"type": "stdio", "command": ""}}
            ],
            "skills": ["/one/hello", "/two/hello"]
        }));
        let faults = s.check(&reserved()).unwrap_err();
        assert!(faults.contains(&SpecFault::DuplicateServer {
            name: ServerName::parse("a").unwrap()
        }));
        assert!(faults.contains(&SpecFault::EmptyCommand {
            server: ServerName::parse("a").unwrap()
        }));
        assert!(faults.contains(&SpecFault::DuplicateSkill {
            name: "hello".into()
        }));
        assert!(faults.contains(&SpecFault::AgentVariable {
            name: EnvName::parse("OPENAI_API_KEY").unwrap()
        }));
        assert_eq!(faults.len(), 4);
    }
}
