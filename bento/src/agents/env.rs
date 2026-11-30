//! The agent's environment (design §5): inherited, then adjusted — mise
//! pinned, scrubbed (by exact name and by prefix, I2), secrets added, then
//! roots pointed into the box last, so a root always wins over a same-named
//! secret. Pure.

use crate::agents::registry::Entry;
use crate::contract::names::{AbsPath, EnvName};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub type EnvMap = BTreeMap<OsString, OsString>;

const XDG: [&str; 4] = [
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
];

pub fn agent_env(
    inherited: &EnvMap,
    entry: &Entry,
    box_home: &AbsPath,
    secrets: &BTreeMap<EnvName, String>,
) -> EnvMap {
    let mut env = inherited.clone();
    if entry.roots.iter().any(|(var, _)| XDG.contains(var)) {
        env.extend(mise_pins(inherited));
    }
    remove_scrubbed(&mut env, entry.scrub, entry.scrub_prefixes);
    for (name, value) in secrets {
        env.insert(OsString::from(name.as_str()), OsString::from(value));
    }
    for (var, rel) in entry.roots {
        env.insert(
            OsString::from(var),
            box_home.join(rel).as_path().as_os_str().to_owned(),
        );
    }
    env
}

/// Removes every variable named exactly in `exact`, then every remaining
/// variable whose name starts with one of `prefixes` (I2, design §5).
fn remove_scrubbed(env: &mut EnvMap, exact: &[&str], prefixes: &[&str]) {
    for var in exact {
        env.remove(OsStr::new(var));
    }
    if prefixes.is_empty() {
        return;
    }
    let doomed: Vec<OsString> = env
        .keys()
        .filter(|k| {
            let name = k.to_string_lossy();
            prefixes.iter().any(|p| name.starts_with(p))
        })
        .cloned()
        .collect();
    for k in doomed {
        env.remove(&k);
    }
}

/// mise finds its tools through the XDG folders; pin each of its own folder
/// variables to where it resolves for the caller, unless already set.
fn mise_pins(inherited: &EnvMap) -> Vec<(OsString, OsString)> {
    let get = |k: &str| {
        inherited
            .get(OsStr::new(k))
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let Some(home) = get("HOME") else {
        return Vec::new();
    };
    let cache = if cfg!(target_os = "macos") {
        home.join("Library/Caches")
    } else {
        home.join(".cache")
    };
    [
        ("MISE_DATA_DIR", "XDG_DATA_HOME", home.join(".local/share")),
        ("MISE_CONFIG_DIR", "XDG_CONFIG_HOME", home.join(".config")),
        (
            "MISE_STATE_DIR",
            "XDG_STATE_HOME",
            home.join(".local/state"),
        ),
        ("MISE_CACHE_DIR", "XDG_CACHE_HOME", cache),
    ]
    .into_iter()
    .filter(|(pin, _, _)| get(pin).is_none())
    .map(|(pin, xdg, default)| {
        (
            OsString::from(pin),
            get(xdg).unwrap_or(default).join("mise").into_os_string(),
        )
    })
    .collect()
}
