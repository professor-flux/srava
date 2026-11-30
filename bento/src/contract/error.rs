//! Every failure a caller can act on, as a variant (conventions: Code).

use crate::contract::agent::Agent;
use crate::contract::names::{AbsPath, BoxName, EnvName, ServerName};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a spec is invalid. `DuplicateServer`, `DuplicateSkill`, `EmptyCommand`,
/// `ReservedSecret`, `AgentVariable` and `InvalidSkillPath` need no filesystem and are found
/// by `Spec::check`; `MissingPath` and `SkillNameMismatch` are found at the
/// edge, when a spec is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SpecFault {
    DuplicateServer { name: ServerName },
    DuplicateSkill { name: String },
    EmptyCommand { server: ServerName },
    MissingPath { path: AbsPath },
    SkillNameMismatch { path: AbsPath, declared: String },
    ReservedSecret { name: EnvName },
    AgentVariable { name: EnvName },
    InvalidSkillPath { path: AbsPath },
}

/// One agent's translation failing when a box is applied (design §10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranslateFailure {
    pub agent: Agent,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Error {
    NotInstalled {
        agent: Agent,
    },
    NoSuchBox {
        name: BoxName,
    },
    NotApplied {
        name: BoxName,
    },
    MissingSecret {
        name: EnvName,
    },
    NoSuchWorkspace {
        path: AbsPath,
    },
    InvalidSpec {
        faults: Vec<SpecFault>,
    },
    TranslateFailed {
        failures: Vec<TranslateFailure>,
    },
    InstallFailed {
        agent: Agent,
        detail: String,
    },
    UnsupportedVersion {
        requested: u32,
        supported: u32,
    },
    /// Another mutating request holds bento's home lock (design §10).
    // An empty struct variant, not a unit one: serde ignores
    // `deny_unknown_fields` on unit variants.
    Busy {},
    /// bento's home could not be read or written.
    Io {
        detail: String,
    },
}

impl fmt::Display for SpecFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpecFault::DuplicateServer { name } => write!(f, "MCP server {name} is declared twice"),
            SpecFault::DuplicateSkill { name } => write!(f, "skill {name} is listed twice"),
            SpecFault::EmptyCommand { server } => {
                write!(f, "MCP server {server} has an empty command")
            }
            SpecFault::MissingPath { path } => write!(f, "{path} does not exist"),
            SpecFault::SkillNameMismatch { path, declared } => {
                write!(
                    f,
                    "{path}: SKILL.md declares name {declared:?}, not the folder's name"
                )
            }
            SpecFault::ReservedSecret { name } => write!(
                f,
                "secret {name} would replace a folder bento points into the box"
            ),
            SpecFault::AgentVariable { name } => write!(
                f,
                "secret {name} is named like a variable an agent reads for its own sign-in or settings"
            ),
            SpecFault::InvalidSkillPath { path } => {
                write!(f, "{path}: has no folder name to use as the skill's name")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotInstalled { agent } => write!(f, "{agent} is not installed"),
            Error::NoSuchBox { name } => write!(f, "no box named {name}"),
            Error::NotApplied { name } => {
                write!(f, "box {name} has not been applied since its spec changed")
            }
            Error::MissingSecret { name } => write!(f, "secret {name} is not set"),
            Error::NoSuchWorkspace { path } => write!(f, "workspace {path} is not a folder"),
            Error::InvalidSpec { faults } => {
                write!(f, "invalid spec:")?;
                faults.iter().try_for_each(|x| write!(f, "\n  {x}"))
            }
            Error::TranslateFailed { failures } => {
                write!(f, "translating failed:")?;
                failures
                    .iter()
                    .try_for_each(|x| write!(f, "\n  {}: {}", x.agent, x.detail))
            }
            Error::InstallFailed { agent, detail } => {
                write!(f, "installing {agent} failed: {detail}")
            }
            Error::UnsupportedVersion {
                requested,
                supported,
            } => write!(
                f,
                "protocol version {requested} is not supported; bento supports {supported}"
            ),
            Error::Busy {} => write!(f, "bento's home is locked by another request"),
            Error::Io { detail } => {
                write!(f, "bento's home could not be read or written: {detail}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// bento's home could not be read or written (design §10).
    pub fn io(detail: impl fmt::Display) -> Error {
        Error::Io {
            detail: detail.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TranslateFailure` is published into the schema, like every other
    /// protocol type that carries fields, so an unknown field is rejected
    /// rather than ignored.
    #[test]
    fn translate_failure_rejects_unknown_fields() {
        assert!(
            serde_json::from_value::<TranslateFailure>(serde_json::json!({
                "agent": "codex",
                "detail": "boom",
                "extra": 1
            }))
            .is_err()
        );
    }

    #[test]
    fn error_serializes_as_a_tagged_variant() {
        let e = Error::NotInstalled {
            agent: Agent::Codex,
        };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({"kind": "notInstalled", "agent": "codex"})
        );
    }

    #[test]
    fn translate_failed_carries_a_failure_per_agent() {
        let e = Error::TranslateFailed {
            failures: vec![
                TranslateFailure {
                    agent: Agent::Claude,
                    detail: "boom".into(),
                },
                TranslateFailure {
                    agent: Agent::Codex,
                    detail: "bang".into(),
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({
                "kind": "translateFailed",
                "failures": [
                    {"agent": "claude", "detail": "boom"},
                    {"agent": "codex", "detail": "bang"}
                ]
            })
        );
    }

    #[test]
    fn unsupported_version_busy_and_io_serialize() {
        assert_eq!(
            serde_json::to_value(Error::UnsupportedVersion {
                requested: 2,
                supported: 1
            })
            .unwrap(),
            serde_json::json!({"kind": "unsupportedVersion", "requested": 2, "supported": 1})
        );
        assert_eq!(
            serde_json::to_value(Error::Busy {}).unwrap(),
            serde_json::json!({"kind": "busy"})
        );
        assert_eq!(
            serde_json::to_value(Error::Io {
                detail: "disk full".into()
            })
            .unwrap(),
            serde_json::json!({"kind": "io", "detail": "disk full"})
        );
    }

    #[test]
    fn error_rejects_an_unknown_field() {
        assert!(serde_json::from_value::<Error>(serde_json::json!({
            "kind": "notInstalled",
            "agent": "codex",
            "extra": 1
        }))
        .is_err());
    }

    #[test]
    fn busy_rejects_an_unknown_field() {
        assert!(serde_json::from_value::<Error>(serde_json::json!({
            "kind": "busy",
            "extra": 1
        }))
        .is_err());
    }

    #[test]
    fn spec_fault_rejects_an_unknown_field() {
        assert!(serde_json::from_value::<SpecFault>(serde_json::json!({
            "kind": "emptyCommand",
            "server": "a",
            "extra": 1
        }))
        .is_err());
    }

    #[test]
    fn new_error_variants_have_a_display_line() {
        assert!(!Error::Busy {}.to_string().is_empty());
        assert!(!Error::Io { detail: "x".into() }.to_string().is_empty());
        assert!(!Error::UnsupportedVersion {
            requested: 2,
            supported: 1
        }
        .to_string()
        .is_empty());
        assert!(!Error::TranslateFailed {
            failures: vec![TranslateFailure {
                agent: Agent::Claude,
                detail: "boom".into()
            }]
        }
        .to_string()
        .is_empty());
    }
}
