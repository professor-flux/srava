//! A pinned npm package's lockfile (design §5): parsed, checked against its
//! registry pin, and read for the packages an install must contain. Pure.
//! The platform rule mirrors npm's own `checkPlatform`
//! (`reference/npm.md`).

use crate::agents::platform::Platform;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Where every locked package must come from.
pub const REGISTRY: &str = "https://registry.npmjs.org/";

/// The parts of a `package-lock.json` (lockfileVersion 3) bento reads.
/// Unknown fields are ignored: the lock is npm's format, not bento's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lock {
    pub lockfile_version: u32,
    pub packages: BTreeMap<String, LockEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LockEntry {
    pub version: Option<String>,
    pub resolved: Option<String>,
    pub integrity: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub dev: bool,
    #[serde(default)]
    pub link: bool,
    #[serde(default)]
    pub os: Vec<String>,
    #[serde(default)]
    pub cpu: Vec<String>,
    #[serde(default)]
    pub libc: Vec<String>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub bin: BTreeMap<String, String>,
}

pub fn parse(text: &str) -> Result<Lock, String> {
    serde_json::from_str(text).map_err(|e| format!("the lockfile does not parse: {e}"))
}

/// The `package.json` an install folder gets: one exact dependency, the
/// same one `scripts/lock-npm.sh` resolved the lock from.
pub fn manifest(name: &str, version: &str) -> String {
    serde_json::json!({
        "name": "bento-pin",
        "private": true,
        "dependencies": { name: version },
    })
    .to_string()
}

/// Every way `lock` fails to pin `name@version` at `integrity` with a
/// sha512 digest from `REGISTRY` for every other package (design §7, "Every
/// package installs with its digest checked"). Empty is a
/// lock bento may install from.
pub fn faults(lock: &Lock, name: &str, version: &str, integrity: &str) -> Vec<String> {
    let mut faults = Vec::new();
    if lock.lockfile_version != 3 {
        faults.push(format!(
            "lockfileVersion is {}, not 3",
            lock.lockfile_version
        ));
    }
    let want = BTreeMap::from([(name.to_owned(), version.to_owned())]);
    if lock.packages.get("").map(|root| &root.dependencies) != Some(&want) {
        faults.push(format!(
            "the root does not depend on exactly {name}@{version}"
        ));
    }
    let top = format!("node_modules/{name}");
    match lock.packages.get(&top) {
        None => faults.push(format!("{top} is missing")),
        Some(e) => {
            if e.version.as_deref() != Some(version) {
                faults.push(format!("{top} is not at {version}"));
            }
            if e.integrity.as_deref() != Some(integrity) {
                faults.push(format!("{top}'s integrity is not the registry pin"));
            }
        }
    }
    for (path, e) in lock.packages.iter().filter(|(p, _)| !p.is_empty()) {
        if e.link {
            faults.push(format!("{path} is a link, not a registry package"));
        } else if !e
            .resolved
            .as_deref()
            .is_some_and(|r| r.starts_with(REGISTRY))
        {
            faults.push(format!("{path} is not resolved from {REGISTRY}"));
        } else if !e
            .integrity
            .as_deref()
            .is_some_and(|i| i.starts_with("sha512-"))
        {
            faults.push(format!("{path} has no sha512 integrity"));
        }
    }
    faults
}

/// The packages an install for `platform` must contain, as
/// `(lock path, version)`: every entry but the root and dev entries, except
/// an optional entry whose `os`, `cpu` or `libc` excludes `platform`.
pub fn expected(lock: &Lock, platform: Platform) -> Vec<(&str, &str)> {
    lock.packages
        .iter()
        .filter(|(path, e)| !path.is_empty() && !e.dev)
        .filter(|(_, e)| !e.optional || admits(e, platform))
        .map(|(path, e)| (path.as_str(), e.version.as_deref().unwrap_or("")))
        .collect()
}

/// npm's `checkPlatform`: each present list must admit the host's value,
/// and an entry that names a `libc` is refused where npm reports none.
fn admits(e: &LockEntry, platform: Platform) -> bool {
    let libc_ok = match platform.npm_libc() {
        _ if e.libc.is_empty() => true,
        Some(libc) => check_list(libc, &e.libc),
        None => false,
    };
    (e.os.is_empty() || check_list(platform.npm_os(), &e.os))
        && (e.cpu.is_empty() || check_list(platform.npm_cpu(), &e.cpu))
        && libc_ok
}

/// npm's `checkList`: `["any"]` admits everything; otherwise no negated
/// (`!`) value may match, and at least one plain value must match unless
/// every value is negated.
fn check_list(value: &str, list: &[String]) -> bool {
    if list.len() == 1 && list[0] == "any" {
        return true;
    }
    let mut negated = 0;
    let mut matched = false;
    for entry in list {
        match entry.strip_prefix('!') {
            Some(test) => {
                negated += 1;
                if test == value {
                    return false;
                }
            }
            None => matched |= entry == value,
        }
    }
    matched || negated == list.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::platform::Platform;

    const INTEGRITY: &str = "sha512-TOP";

    fn lock(extra: serde_json::Value) -> Lock {
        let mut packages = serde_json::json!({
            "": {"name": "bento-pin", "dependencies": {"tool": "1.0.0"}},
            "node_modules/tool": {
                "version": "1.0.0",
                "resolved": "https://registry.npmjs.org/tool/-/tool-1.0.0.tgz",
                "integrity": INTEGRITY,
                "bin": {"tool": "cli.js"}
            }
        });
        for (k, v) in extra.as_object().unwrap() {
            packages[k] = v.clone();
        }
        parse(&serde_json::json!({"lockfileVersion": 3, "packages": packages}).to_string()).unwrap()
    }

    fn dep(extra: serde_json::Value) -> serde_json::Value {
        let mut e = serde_json::json!({
            "version": "2.0.0",
            "resolved": "https://registry.npmjs.org/dep/-/dep-2.0.0.tgz",
            "integrity": "sha512-DEP"
        });
        for (k, v) in extra.as_object().unwrap() {
            e[k] = v.clone();
        }
        e
    }

    #[test]
    fn a_lock_that_pins_its_package_has_no_faults() {
        let l = lock(serde_json::json!({"node_modules/dep": dep(serde_json::json!({}))}));
        assert_eq!(faults(&l, "tool", "1.0.0", INTEGRITY), Vec::<String>::new());
    }

    #[test]
    fn a_top_level_integrity_other_than_the_pin_is_a_fault() {
        let l = lock(serde_json::json!({}));
        assert_eq!(faults(&l, "tool", "1.0.0", "sha512-OTHER").len(), 1);
    }

    #[test]
    fn a_root_that_depends_on_anything_else_is_a_fault() {
        assert_eq!(
            faults(&lock(serde_json::json!({})), "tool", "1.0.1", INTEGRITY).len(),
            2
        );
    }

    #[test]
    fn a_dependency_without_a_sha512_integrity_is_a_fault() {
        for bad in [
            serde_json::json!({"integrity": null}),
            serde_json::json!({"integrity": "sha1-X"}),
        ] {
            let l = lock(serde_json::json!({"node_modules/dep": dep(bad)}));
            assert_eq!(faults(&l, "tool", "1.0.0", INTEGRITY).len(), 1);
        }
    }

    #[test]
    fn a_dependency_from_elsewhere_or_a_link_is_a_fault() {
        for bad in [
            serde_json::json!({"resolved": "https://evil.example/dep.tgz"}),
            serde_json::json!({"resolved": "git+ssh://git@example.com/dep.git"}),
            serde_json::json!({"link": true}),
        ] {
            let l = lock(serde_json::json!({"node_modules/dep": dep(bad)}));
            assert_eq!(
                faults(&l, "tool", "1.0.0", INTEGRITY).len(),
                1,
                "{:?}",
                l.packages["node_modules/dep"]
            );
        }
    }

    #[test]
    fn a_lockfile_version_other_than_3_is_a_fault() {
        let text = serde_json::json!({"lockfileVersion": 2, "packages": {
            "": {"dependencies": {"tool": "1.0.0"}},
            "node_modules/tool": {"version": "1.0.0", "resolved": "https://registry.npmjs.org/t.tgz", "integrity": INTEGRITY}
        }});
        assert_eq!(
            faults(
                &parse(&text.to_string()).unwrap(),
                "tool",
                "1.0.0",
                INTEGRITY
            )
            .len(),
            1
        );
    }

    #[test]
    fn expected_keeps_required_and_matching_optional_entries_only() {
        let l = lock(serde_json::json!({
            "node_modules/plain": dep(serde_json::json!({})),
            "node_modules/opt-any": dep(serde_json::json!({"optional": true})),
            "node_modules/linux-x64": dep(serde_json::json!({"optional": true, "os": ["linux"], "cpu": ["x64"]})),
            "node_modules/linux-x64-musl": dep(serde_json::json!({"optional": true, "os": ["linux"], "cpu": ["x64"], "libc": ["musl"]})),
            "node_modules/linux-x64-glibc": dep(serde_json::json!({"optional": true, "os": ["linux"], "cpu": ["x64"], "libc": ["glibc"]})),
            "node_modules/darwin-arm64": dep(serde_json::json!({"optional": true, "os": ["darwin"], "cpu": ["arm64"]})),
            "node_modules/not-win": dep(serde_json::json!({"optional": true, "os": ["!win32"]})),
            "node_modules/any-os": dep(serde_json::json!({"optional": true, "os": ["any"]})),
            "node_modules/devtool": dep(serde_json::json!({"dev": true}))
        }));
        let paths = |p| {
            let mut v: Vec<&str> = expected(&l, p).into_iter().map(|(path, _)| path).collect();
            v.sort();
            v
        };
        assert_eq!(
            paths(Platform::LinuxX86_64),
            [
                "node_modules/any-os",
                "node_modules/linux-x64",
                "node_modules/linux-x64-glibc",
                "node_modules/not-win",
                "node_modules/opt-any",
                "node_modules/plain",
                "node_modules/tool",
            ]
        );
        // npm reports no libc off Linux, so a libc-gated entry never installs there.
        assert_eq!(
            paths(Platform::MacosAarch64),
            [
                "node_modules/any-os",
                "node_modules/darwin-arm64",
                "node_modules/not-win",
                "node_modules/opt-any",
                "node_modules/plain",
                "node_modules/tool",
            ]
        );
    }

    #[test]
    fn expected_carries_each_entrys_version() {
        let l = lock(serde_json::json!({}));
        assert_eq!(
            expected(&l, Platform::LinuxX86_64),
            [("node_modules/tool", "1.0.0")]
        );
    }

    #[test]
    fn manifest_depends_on_exactly_the_pin() {
        let m: serde_json::Value = serde_json::from_str(&manifest("@s/tool", "1.2.3")).unwrap();
        assert_eq!(m["dependencies"], serde_json::json!({"@s/tool": "1.2.3"}));
        assert_eq!(m["private"], true);
    }
}
