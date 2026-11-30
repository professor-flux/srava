//! The Installer (design §7): each package of an agent is assembled under
//! `agents/.staging/`, checked, then renamed into
//! `agents/<agent>/<package>@<version>/`. An installed folder is never
//! written again.

use crate::agents::env::EnvMap;
use crate::agents::npmlock::{self, Lock};
use crate::agents::platform::Platform;
use crate::agents::registry::{self, bin_path, Archive, Artifact, Package};
use crate::contract::agent::Agent;
use crate::contract::error::Error;
use crate::contract::protocol::{
    AgentStatus, AgentsInstallResult, InstalledPackage, PackageStatus,
};
use crate::store::home::Home;
use crate::store::lock::HomeLock;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The largest download bento accepts (opencode's archives are ~60 MB).
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

pub fn status(home: &Home, agent: Agent) -> AgentStatus {
    let packages = registry::entry(agent)
        .packages
        .iter()
        .map(|p| PackageStatus {
            name: p.name().to_owned(),
            pinned: p.version().to_owned(),
            installed: home
                .package_dir(agent, p)
                .is_dir()
                .then(|| p.version().to_owned()),
        })
        .collect();
    AgentStatus { agent, packages }
}

/// npm's environment for an install (design §7): inherited, with every
/// `npm_config_*` variable removed in any case — npm reads each as a
/// setting — then bento's own settings: two empty config files in bento's
/// home (`home.npmrc()` as `userconfig`, `home.npmrc_global()` as
/// `globalconfig` — npm 11 refuses to load the same file as both,
/// `reference/npm.md`), the cache in bento's home, `TMPDIR` in bento's home
/// (I1 — the operator's own `TMPDIR` is never where npm writes), the public
/// registry, no install scripts, and npm's own fetch timeout and retry count
/// set explicitly. Pure.
pub fn npm_env(inherited: &EnvMap, home: &Home) -> EnvMap {
    let mut env: EnvMap = inherited
        .iter()
        .filter(|(k, _)| {
            !k.to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("npm_config_")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (k, v) in [
        ("npm_config_cache", home.npm_cache().into_os_string()),
        ("npm_config_userconfig", home.npmrc().into_os_string()),
        (
            "npm_config_globalconfig",
            home.npmrc_global().into_os_string(),
        ),
        (
            "npm_config_registry",
            OsString::from("https://registry.npmjs.org/"),
        ),
        ("npm_config_ignore_scripts", OsString::from("true")),
        ("npm_config_update_notifier", OsString::from("false")),
        ("npm_config_fund", OsString::from("false")),
        // npm's documented defaults, set so that no npm config outside
        // bento's reach can lengthen them (`reference/npm.md`).
        ("npm_config_fetch_timeout", OsString::from("300000")),
        ("npm_config_fetch_retries", OsString::from("2")),
        ("TMPDIR", home.npm_tmp().into_os_string()),
    ] {
        env.insert(OsString::from(k), v);
    }
    env
}

pub fn install(
    lock: &HomeLock,
    agent: Agent,
    inherited: &EnvMap,
) -> Result<AgentsInstallResult, Error> {
    let home = lock.home();
    let failed = |detail: String| Error::InstallFailed { agent, detail };
    let platform =
        Platform::host().ok_or_else(|| failed("this platform is not supported".into()))?;
    // The lock is held, so nothing else is installing: whatever is staged
    // was left by a crash.
    let staging = home.staging_dir();
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(Error::io)?;
    }
    let e = registry::entry(agent);
    for p in e.packages {
        let dest = home.package_dir(agent, p);
        if dest.is_dir() {
            continue;
        }
        let staged = staging.join(format!("{agent}-{}", p.dir_name()));
        fs::create_dir_all(&staged).map_err(Error::io)?;
        let bins: Vec<String> = [&e.interactive, &e.oneshot, &e.acp]
            .into_iter()
            .filter(|c| c.package == p.name())
            .map(|c| bin_path(&c.bin, platform))
            .collect();
        let built = match p {
            Package::Npm {
                name,
                version,
                integrity,
                lock,
            } => install_npm(
                &staged,
                &NpmPin {
                    name,
                    version,
                    integrity,
                    lock,
                },
                platform,
                &npm_env(inherited, home),
            ),
            Package::Binary { .. } => {
                let artifact = p
                    .artifact(platform)
                    .expect("a binary package has every platform");
                download(artifact.url).and_then(|bytes| unpack_binary(&staged, &bytes, artifact))
            }
        }
        .and_then(|()| check_bins(&staged, &bins));
        if let Err(detail) = built {
            let _ = fs::remove_dir_all(&staged);
            return Err(failed(format!("{}: {detail}", p.name())));
        }
        fs::create_dir_all(dest.parent().expect("an install folder has a parent"))
            .map_err(Error::io)?;
        fs::rename(&staged, &dest).map_err(Error::io)?;
    }
    Ok(AgentsInstallResult {
        agent,
        packages: e
            .packages
            .iter()
            .map(|p| InstalledPackage {
                name: p.name().to_owned(),
                version: p.version().to_owned(),
            })
            .collect(),
    })
}

/// An npm package's pin: its registry entry, or a test's altered copy.
pub struct NpmPin<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub integrity: &'a str,
    pub lock: &'a str,
}

/// `npm ci --ignore-scripts` from the pin's lock into `dir`, then the tree
/// is checked against the lock: npm skips an optional package whose
/// integrity fails and still exits 0 (`reference/npm.md`).
pub fn install_npm(
    dir: &Path,
    pin: &NpmPin,
    platform: Platform,
    env: &EnvMap,
) -> Result<(), String> {
    let lock = npmlock::parse(pin.lock)?;
    let faults = npmlock::faults(&lock, pin.name, pin.version, pin.integrity);
    if !faults.is_empty() {
        return Err(faults.join("; "));
    }
    let write = |file: &str, text: &str| {
        fs::write(dir.join(file), text).map_err(|e| format!("{file}: {e}"))
    };
    write("package.json", &npmlock::manifest(pin.name, pin.version))?;
    write("package-lock.json", pin.lock)?;
    let out = Command::new("npm")
        .args(["ci", "--ignore-scripts", "--no-audit", "--no-fund"])
        .current_dir(dir)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run npm: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
        return Err(format!(
            "npm ci failed: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
        ));
    }
    verify_npm_tree(dir, &lock, platform)
}

/// Every package the lock gives `platform` is installed at its locked
/// version.
pub fn verify_npm_tree(dir: &Path, lock: &Lock, platform: Platform) -> Result<(), String> {
    for (path, version) in npmlock::expected(lock, platform) {
        let installed = fs::read(dir.join(path).join("package.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["version"].as_str().map(str::to_owned));
        if installed.as_deref() != Some(version) {
            return Err(format!("{path} is not installed at {version}"));
        }
    }
    Ok(())
}

/// A connect timeout bounds a stalled TCP/TLS handshake; a global timeout
/// bounds the whole download — both independent of any operator config — so
/// a stalled network can never hang `agents/install` forever while it holds
/// the `HomeLock` (design §7).
fn download_agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(15 * 60)))
            .build(),
    )
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut response = download_agent()
        .get(url)
        .call()
        .map_err(|e| format!("{url}: {e}"))?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Lowercase hex of a digest, the form the registry pins hashes in.
fn hex(digest: &[u8]) -> String {
    use std::fmt::Write as _;
    digest.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Checks `bytes` against the pinned sha256, then unpacks the archive into
/// `dir` and makes every top-level file in `dir` executable. Nothing is unpacked
/// from bytes that do not match.
pub fn unpack_binary(dir: &Path, bytes: &[u8], artifact: &Artifact) -> Result<(), String> {
    let got = hex(&Sha256::digest(bytes));
    if got != artifact.sha256 {
        return Err(format!(
            "sha256 {got} is not the pinned {}",
            artifact.sha256
        ));
    }
    match artifact.archive {
        Archive::TarGz => tar::Archive::new(flate2::read::GzDecoder::new(bytes))
            .unpack(dir)
            .map_err(|e| format!("unpacking: {e}"))?,
        Archive::Zip => zip::ZipArchive::new(Cursor::new(bytes))
            .and_then(|mut z| z.extract(dir))
            .map_err(|e| format!("unpacking: {e}"))?,
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_file() {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn check_bins(dir: &Path, bins: &[String]) -> Result<(), String> {
    match bins.iter().find(|b| !is_executable_file(&dir.join(b))) {
        Some(missing) => Err(format!("{missing} is missing after install")),
        None => Ok(()),
    }
}

/// A regular file with its owner-execute bit set.
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
        && fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o100 != 0)
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::registry::{Archive, Artifact};
    use crate::contract::names::AbsPath;
    use std::ffi::{OsStr, OsString};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    fn home(dir: &tempfile::TempDir) -> Home {
        Home::at(AbsPath::parse(dir.path().join("b").to_str().unwrap()).unwrap())
    }

    const LOCK: &str = r#"{"lockfileVersion": 3, "packages": {
        "": {"dependencies": {"tool": "1.0.0"}},
        "node_modules/tool": {"version": "1.0.0", "resolved": "https://registry.npmjs.org/t.tgz", "integrity": "sha512-T"},
        "node_modules/tool-linux-x64": {"version": "1.0.0", "resolved": "https://registry.npmjs.org/l.tgz", "integrity": "sha512-L",
            "optional": true, "os": ["linux"], "cpu": ["x64"]},
        "node_modules/tool-darwin-arm64": {"version": "1.0.0", "resolved": "https://registry.npmjs.org/d.tgz", "integrity": "sha512-D",
            "optional": true, "os": ["darwin"], "cpu": ["arm64"]}
    }}"#;

    fn plant(dir: &Path, path: &str, version: &str) {
        std::fs::create_dir_all(dir.join(path)).unwrap();
        std::fs::write(
            dir.join(path).join("package.json"),
            format!(r#"{{"version":"{version}"}}"#),
        )
        .unwrap();
    }

    #[test]
    fn verify_npm_tree_accepts_the_tree_the_lock_describes() {
        let tmp = tempfile::tempdir().unwrap();
        plant(tmp.path(), "node_modules/tool", "1.0.0");
        plant(tmp.path(), "node_modules/tool-linux-x64", "1.0.0");
        let lock = npmlock::parse(LOCK).unwrap();
        assert_eq!(
            verify_npm_tree(tmp.path(), &lock, Platform::LinuxX86_64),
            Ok(())
        );
    }

    #[test]
    fn verify_npm_tree_refuses_a_missing_platform_package() {
        let tmp = tempfile::tempdir().unwrap();
        plant(tmp.path(), "node_modules/tool", "1.0.0");
        let lock = npmlock::parse(LOCK).unwrap();
        let err = verify_npm_tree(tmp.path(), &lock, Platform::LinuxX86_64).unwrap_err();
        assert!(err.contains("tool-linux-x64"), "{err}");
    }

    #[test]
    fn verify_npm_tree_refuses_a_package_at_another_version() {
        let tmp = tempfile::tempdir().unwrap();
        plant(tmp.path(), "node_modules/tool", "1.0.1");
        plant(tmp.path(), "node_modules/tool-linux-x64", "1.0.0");
        let lock = npmlock::parse(LOCK).unwrap();
        assert!(verify_npm_tree(tmp.path(), &lock, Platform::LinuxX86_64).is_err());
    }

    fn targz(name: &str, body: &[u8]) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, body).unwrap();
        builder.into_inner().unwrap().finish().unwrap()
    }

    fn zipped(name: &str, body: &[u8]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        w.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        w.write_all(body).unwrap();
        w.finish().unwrap().into_inner()
    }

    fn artifact(bytes: &[u8], archive: Archive) -> Artifact {
        let sha = hex(&<sha2::Sha256 as sha2::Digest>::digest(bytes));
        Artifact {
            url: "https://example.com/a",
            sha256: Box::leak(sha.into_boxed_str()),
            archive,
        }
    }

    #[test]
    fn unpack_binary_checks_the_digest_then_places_an_executable() {
        for (bytes, archive) in [
            (targz("tool", b"#!bin"), Archive::TarGz),
            (zipped("tool", b"#!bin"), Archive::Zip),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            unpack_binary(tmp.path(), &bytes, &artifact(&bytes, archive)).unwrap();
            let meta = std::fs::metadata(tmp.path().join("tool")).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn unpack_binary_refuses_a_digest_mismatch_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = targz("tool", b"#!bin");
        let pinned = artifact(b"other bytes", Archive::TarGz);
        assert!(unpack_binary(tmp.path(), &bytes, &pinned).is_err());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_install_leaves_nothing_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let lock = HomeLock::acquire(&h).unwrap();
        std::fs::create_dir_all(h.staging_dir().join("left-by-a-crash")).unwrap();
        let empty_path = tmp.path().join("empty-bin");
        std::fs::create_dir(&empty_path).unwrap();
        let inherited: EnvMap = [
            (OsString::from("PATH"), empty_path.into_os_string()),
            (
                OsString::from("HOME"),
                tmp.path().join("home").into_os_string(),
            ),
        ]
        .into();
        // No npm on PATH: the install fails before anything is renamed.
        let err = install(&lock, Agent::Gemini, &inherited).unwrap_err();
        assert!(
            matches!(
                err,
                Error::InstallFailed {
                    agent: Agent::Gemini,
                    ..
                }
            ),
            "{err:?}"
        );
        assert!(status(&h, Agent::Gemini)
            .packages
            .iter()
            .all(|p| p.installed.is_none()));
        assert!(!h.staging_dir().join("left-by-a-crash").exists());
    }

    #[test]
    fn download_agent_has_a_connect_and_global_timeout() {
        let timeouts = download_agent().config().timeouts();
        assert_eq!(timeouts.connect, Some(std::time::Duration::from_secs(30)));
        assert_eq!(
            timeouts.global,
            Some(std::time::Duration::from_secs(15 * 60))
        );
    }

    #[test]
    fn check_bins_refuses_a_non_executable_file() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("tool"), b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(
            tmp.path().join("tool"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let err = check_bins(tmp.path(), &["tool".to_owned()]).unwrap_err();
        assert!(err.contains("tool"), "{err}");
    }

    #[test]
    fn check_bins_accepts_an_owner_executable_file() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("tool"), b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(
            tmp.path().join("tool"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        assert_eq!(check_bins(tmp.path(), &["tool".to_owned()]), Ok(()));
    }

    #[test]
    fn an_installed_package_is_reported_at_its_pin() {
        let tmp = tempfile::tempdir().unwrap();
        let h = home(&tmp);
        let p = &registry::entry(Agent::Gemini).packages[0];
        std::fs::create_dir_all(h.package_dir(Agent::Gemini, p)).unwrap();
        let s = status(&h, Agent::Gemini);
        assert_eq!(s.packages[0].installed.as_deref(), Some(p.version()));
    }

    fn env_of(pairs: &[(&str, &str)]) -> EnvMap {
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(*k), OsString::from(*v)))
            .collect()
    }

    #[test]
    fn npm_env_drops_every_operator_npm_setting() {
        let home = Home::at(AbsPath::parse("/b").unwrap());
        let inherited = env_of(&[
            ("PATH", "/usr/bin"),
            ("HOME", "/h"),
            ("TMPDIR", "/tmp"),
            ("npm_config_registry", "https://evil.example/"),
            ("NPM_CONFIG_IGNORE_SCRIPTS", "false"),
            ("npm_config_userconfig", "/h/.npmrc"),
            ("Npm_Config_Cache", "/h/.npm"),
            ("npm_config_fetch_timeout", "999999999"),
            ("NPM_CONFIG_FETCH_RETRIES", "100"),
        ]);
        let out = npm_env(&inherited, &home);
        let get = |k: &str| out.get(OsStr::new(k)).map(|v| v.to_str().unwrap());
        assert_eq!(get("PATH"), Some("/usr/bin"));
        assert_eq!(
            get("npm_config_registry"),
            Some("https://registry.npmjs.org/")
        );
        assert_eq!(get("npm_config_cache"), Some("/b/tools/npm-cache"));
        assert_eq!(get("npm_config_userconfig"), Some("/b/tools/npmrc"));
        assert_eq!(
            get("npm_config_globalconfig"),
            Some("/b/tools/npmrc-global")
        );
        assert_eq!(get("npm_config_ignore_scripts"), Some("true"));
        // An operator's own timeout or retry count is replaced, not kept.
        assert_eq!(get("npm_config_fetch_timeout"), Some("300000"));
        assert_eq!(get("npm_config_fetch_retries"), Some("2"));
        // I1: npm never writes to the operator's own TMPDIR.
        assert_eq!(get("TMPDIR"), Some("/b/tools/tmp"));
        let npm_vars: Vec<_> = out
            .keys()
            .map(|k| k.to_string_lossy().into_owned())
            .filter(|k| k.to_ascii_lowercase().starts_with("npm_config_"))
            .collect();
        assert_eq!(npm_vars.len(), 9, "{npm_vars:?}");
    }
}
