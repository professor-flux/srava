//! The bento protocol's types (design §10). The JSON Schema is generated from
//! them (G5); never edit `schema/protocol.json` by hand.

use crate::contract::agent::Agent;
use crate::contract::error::{Error, TranslateFailure};
use crate::contract::names::{AbsPath, BoxName, EnvName};
use crate::contract::spec::Spec;
use schemars::{JsonSchema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const PROTOCOL_VERSION: u32 = 1;

pub const METHODS: [&str; 11] = [
    "initialize",
    "agents/list",
    "agents/install",
    "boxes/list",
    "boxes/get",
    "boxes/apply",
    "boxes/delete",
    "secrets/set",
    "secrets/delete",
    "secrets/list",
    "launch/prepare",
];

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializeParams {
    pub protocol_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializeResult {
    pub protocol_version: u32,
    pub bento_version: String,
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageStatus {
    pub name: String,
    pub pinned: String,
    pub installed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentStatus {
    pub agent: Agent,
    pub packages: Vec<PackageStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentsListResult {
    pub agents: Vec<AgentStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentParams {
    pub agent: Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstalledPackage {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentsInstallResult {
    pub agent: Agent,
    pub packages: Vec<InstalledPackage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoxesListResult {
    pub boxes: Vec<BoxName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoxParams {
    pub name: BoxName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApplyReport {
    /// One entry per agent whose translation failed; empty is a clean apply.
    pub failures: Vec<TranslateFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoxesGetResult {
    pub name: BoxName,
    pub spec: Spec,
    /// The stored spec is the one last translated cleanly for every agent.
    pub applied: bool,
    pub last_apply: Option<ApplyReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoxesApplyParams {
    pub name: BoxName,
    pub spec: Spec,
}

/// A secret's value: never shown by `Debug`, so it cannot land in a log
/// or a panic message by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl From<String> for SecretValue {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl std::fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SecretValue(<redacted>)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretsSetParams {
    pub name: EnvName,
    pub value: SecretValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretParams {
    pub name: EnvName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretsListResult {
    pub names: Vec<EnvName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Mode {
    Interactive {},
    OneShot { prompt: String },
    Acp {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Workspace {
    Project {
        path: AbsPath,
    },
    /// The box's own `work/` folder.
    Default {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchPrepareParams {
    #[serde(rename = "box")]
    pub box_name: BoxName,
    pub agent: Agent,
    pub mode: Mode,
    pub workspace: Workspace,
}

/// Opaque to the caller: spawn exactly this (design §9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Launch {
    pub program: AbsPath,
    pub args: Vec<String>,
}

/// The whole protocol as one JSON Schema document: each method's params and
/// result, the error union, and every type they use.
pub fn schema() -> Value {
    let mut generator = SchemaGenerator::default();
    let mut methods = Map::new();
    macro_rules! method {
        ($name:literal, $params:ty, $result:ty) => {{
            let params = generator.subschema_for::<$params>();
            let result = generator.subschema_for::<$result>();
            methods.insert($name.into(), json!({ "params": params, "result": result }));
        }};
    }
    method!("initialize", InitializeParams, InitializeResult);
    method!("agents/list", Empty, AgentsListResult);
    method!("agents/install", AgentParams, AgentsInstallResult);
    method!("boxes/list", Empty, BoxesListResult);
    method!("boxes/get", BoxParams, BoxesGetResult);
    method!("boxes/apply", BoxesApplyParams, ApplyReport);
    method!("boxes/delete", BoxParams, Empty);
    method!("secrets/set", SecretsSetParams, Empty);
    method!("secrets/delete", SecretParams, Empty);
    method!("secrets/list", Empty, SecretsListResult);
    method!("launch/prepare", LaunchPrepareParams, Launch);
    let error = generator.subschema_for::<Error>();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "bento protocol",
        "protocolVersion": PROTOCOL_VERSION,
        "methods": methods,
        "error": error,
        "$defs": generator.take_definitions(true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn launch_prepare_uses_the_box_key_and_kind_tags() {
        let p: LaunchPrepareParams = serde_json::from_value(json!({
            "box": "default",
            "agent": "codex",
            "mode": {"kind": "oneShot", "prompt": "hi"},
            "workspace": {"kind": "project", "path": "/w"}
        }))
        .unwrap();
        assert_eq!(p.box_name.as_str(), "default");
        assert_eq!(
            p.mode,
            Mode::OneShot {
                prompt: "hi".into()
            }
        );
        let d: Workspace = serde_json::from_value(json!({"kind": "default"})).unwrap();
        assert_eq!(d, Workspace::Default {});
    }

    /// Every `"$ref"` string found anywhere under `v`, walked recursively.
    fn collect_refs(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                for (key, val) in map {
                    if key == "$ref" {
                        if let Value::String(s) = val {
                            out.push(s.clone());
                        }
                    }
                    collect_refs(val, out);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect_refs(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn schema_names_every_method_and_resolves_every_ref() {
        let s = schema();
        let methods = s["methods"].as_object().unwrap();
        for m in METHODS {
            assert!(methods.contains_key(m), "{m} missing");
        }
        let defs = s["$defs"].as_object().unwrap();
        let mut refs = Vec::new();
        collect_refs(&s, &mut refs);
        assert!(!refs.is_empty(), "no $ref was found in the schema");
        for r in &refs {
            let name = r
                .strip_prefix("#/$defs/")
                .unwrap_or_else(|| panic!("$ref {r} is not under #/$defs/"));
            assert!(defs.contains_key(name), "dangling $ref {name}");
        }
        assert_eq!(s["protocolVersion"], PROTOCOL_VERSION);
    }

    #[test]
    fn unknown_param_fields_are_rejected() {
        assert!(serde_json::from_value::<BoxParams>(json!({"name": "a", "nmae": "b"})).is_err());
    }

    #[test]
    fn unit_variants_reject_extra_keys() {
        assert!(serde_json::from_value::<Mode>(json!({"kind": "acp", "x": 1})).is_err());
        assert!(serde_json::from_value::<Workspace>(json!({"kind": "default", "x": 1})).is_err());
    }

    #[test]
    fn agent_status_carries_a_status_per_package() {
        let s = AgentStatus {
            agent: Agent::Claude,
            packages: vec![PackageStatus {
                name: "@anthropic-ai/claude-code".into(),
                pinned: "2.1.285".into(),
                installed: None,
            }],
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["packages"][0]["pinned"], "2.1.285");
        assert_eq!(v["packages"][0]["installed"], serde_json::Value::Null);
    }

    #[test]
    fn agents_install_result_carries_an_installed_package_per_package() {
        let r = AgentsInstallResult {
            agent: Agent::Claude,
            packages: vec![InstalledPackage {
                name: "@anthropic-ai/claude-code".into(),
                version: "2.1.285".into(),
            }],
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["packages"][0]["version"], "2.1.285");
    }

    #[test]
    fn boxes_get_result_carries_the_last_apply_report() {
        let r = BoxesGetResult {
            name: BoxName::parse("b").unwrap(),
            spec: Spec::default(),
            applied: false,
            last_apply: Some(ApplyReport {
                failures: vec![crate::contract::error::TranslateFailure {
                    agent: Agent::Codex,
                    detail: "boom".into(),
                }],
            }),
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["lastApply"]["failures"][0]["agent"], "codex");
    }

    #[test]
    fn secret_value_never_appears_in_debug_output() {
        let params = SecretsSetParams {
            name: EnvName::parse("DOCS_TOKEN").unwrap(),
            value: SecretValue::from("sh-super-secret".to_owned()),
        };
        let debug = format!("{params:?}");
        assert!(!debug.contains("sh-super-secret"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
        assert_eq!(params.value.expose(), "sh-super-secret");
    }

    #[test]
    fn secret_value_schema_is_a_plain_string() {
        let s = schema();
        assert_eq!(s["$defs"]["SecretValue"]["type"], "string");
    }

    #[test]
    fn boxes_apply_returns_an_apply_report_not_empty() {
        let s = schema();
        assert_eq!(
            s["methods"]["boxes/apply"]["result"]["$ref"],
            "#/$defs/ApplyReport"
        );
    }

    #[test]
    fn acp_without_fields_parses() {
        let m: Mode = serde_json::from_value(json!({"kind": "acp"})).unwrap();
        assert_eq!(m, Mode::Acp {});
    }

    #[test]
    fn abs_path_schema_forbids_a_parent_dir_component() {
        let schema = schema();
        assert_eq!(
            schema["$defs"]["AbsPath"]["not"]["pattern"],
            "(^|/)\\.\\.(/|$)"
        );
    }

    #[test]
    fn abs_path_schema_has_a_leading_slash_pattern() {
        let schema = schema();
        assert_eq!(schema["$defs"]["AbsPath"]["pattern"], "^/");
    }
}
