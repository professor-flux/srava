//! G6 (design §12): every pinned package installs with its digests
//! checked, and a tampered digest is refused. Live — needs the network and
//! `npm` on PATH — so it is ignored by default:
//!
//!   cargo test -j 4 --test g6_install -- --ignored --test-threads 1
//!
//! A missing prerequisite fails the run; it is never a pass.

use bento::agents::env::EnvMap;
use bento::agents::platform::Platform;
use bento::agents::registry::{self, bin_path, Package};
use bento::contract::agent::Agent;
use bento::contract::names::AbsPath;
use bento::install::npm_env;
use bento::install::{self, NpmPin};
use bento::store::home::Home;
use bento::store::lock::HomeLock;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn prerequisites() -> Platform {
    let platform = Platform::host().expect("prerequisite missing: a supported platform");
    let npm = Command::new("npm")
        .arg("--version")
        .stdout(Stdio::null())
        .status();
    assert!(
        npm.is_ok_and(|s| s.success()),
        "prerequisite missing: npm on PATH"
    );
    platform
}

fn home(dir: &Path) -> Home {
    Home::at(AbsPath::parse(dir.join("b").to_str().unwrap()).unwrap())
}

/// A temporary folder under cargo's target tmpdir: G6 unpacks gigabytes,
/// and `/tmp` is often a small tmpfs.
fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// The process environment with `HOME` moved into `dir`, so nothing bento
/// or npm does can reach the real home. `npm_env` points `TMPDIR` at
/// `home.npm_tmp()` itself, so nothing npm does can land on the host's
/// (often small) `/tmp` either — no test-side redirect is needed for it.
fn inherited(dir: &Path) -> EnvMap {
    let mut env: EnvMap = std::env::vars_os().collect();
    let fake = dir.join("home");
    std::fs::create_dir_all(&fake).unwrap();
    env.insert(OsString::from("HOME"), fake.into_os_string());
    env
}

/// Runs `program --version` with `HOME` in `dir`, for at most a minute.
fn runs(program: &Path, dir: &Path) -> bool {
    let run_home = dir.join("run-home");
    std::fs::create_dir_all(&run_home).unwrap();
    let mut child = Command::new(program)
        .arg("--version")
        .env("HOME", &run_home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.success();
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "G6: live — needs the network and npm"]
fn every_agent_installs_with_its_digests_checked() {
    let platform = prerequisites();
    for agent in Agent::ALL {
        let tmp = tempdir();
        let h = home(tmp.path());
        let env = inherited(tmp.path());
        let lock = HomeLock::acquire(&h).unwrap();
        install::install(&lock, agent, &env).unwrap_or_else(|e| panic!("{agent}: {e}"));
        // I1: the install wrote nothing into HOME.
        assert_eq!(
            std::fs::read_dir(tmp.path().join("home")).unwrap().count(),
            0,
            "{agent} wrote into HOME"
        );
        assert!(install::status(&h, agent)
            .packages
            .iter()
            .all(|p| p.installed.is_some()));
        let e = registry::entry(agent);
        let interactive = h
            .package_dir(agent, registry::package_of(e, &e.interactive))
            .join(bin_path(&e.interactive.bin, platform));
        assert!(
            runs(&interactive, tmp.path()),
            "{agent}: {} --version failed",
            interactive.display()
        );
        // Installing again changes nothing and succeeds.
        install::install(&lock, agent, &env).unwrap();
    }
}

/// Flips one base64 character of `lock`'s integrity for `key`.
fn tamper(lock: &str, key: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(lock).unwrap();
    let integrity = v["packages"][key]["integrity"].as_str().unwrap().to_owned();
    let (head, tail) = integrity.split_at(20);
    let flipped = if tail.starts_with('A') { "B" } else { "A" };
    v["packages"][key]["integrity"] = format!("{head}{flipped}{}", &tail[1..]).into();
    v.to_string()
}

#[test]
#[ignore = "G6: live — needs the network and npm"]
fn a_tampered_platform_integrity_is_refused() {
    let platform = prerequisites();
    let Package::Npm {
        name,
        version,
        integrity,
        lock,
    } = &registry::entry(Agent::Claude).packages[0]
    else {
        panic!("Claude's CLI is an npm package");
    };
    let key = match platform {
        Platform::LinuxX86_64 => "node_modules/@anthropic-ai/claude-code-linux-x64",
        Platform::MacosAarch64 => "node_modules/@anthropic-ai/claude-code-darwin-arm64",
    };
    let tmp = tempdir();
    let h = home(tmp.path());
    h.ensure().unwrap();
    let dir = tmp.path().join("staged");
    std::fs::create_dir(&dir).unwrap();
    let tampered = tamper(lock, key);
    let pin = NpmPin {
        name,
        version,
        integrity,
        lock: &tampered,
    };
    let err = install::install_npm(&dir, &pin, platform, &npm_env(&inherited(tmp.path()), &h))
        .unwrap_err();
    assert!(err.contains("claude-code-"), "{err}");
}

#[test]
#[ignore = "G6: live — needs the network and npm"]
fn a_tampered_top_level_integrity_is_refused() {
    let platform = prerequisites();
    let Package::Npm {
        name,
        version,
        integrity,
        lock,
    } = &registry::entry(Agent::Gemini).packages[0]
    else {
        panic!("Gemini is an npm package");
    };
    let tmp = tempdir();
    let h = home(tmp.path());
    h.ensure().unwrap();
    let dir = tmp.path().join("staged");
    std::fs::create_dir(&dir).unwrap();
    // The lock and the pin agree with each other, and not with the registry.
    let tampered = tamper(lock, &format!("node_modules/{name}"));
    let v: serde_json::Value = serde_json::from_str(&tampered).unwrap();
    let forged = v["packages"][format!("node_modules/{name}")]["integrity"]
        .as_str()
        .unwrap();
    assert_ne!(forged, *integrity);
    let pin = NpmPin {
        name,
        version,
        integrity: forged,
        lock: &tampered,
    };
    // A required package's tampered integrity fails `npm ci` with
    // EINTEGRITY (`reference/npm.md`); the 5-line stderr tail carries it
    // (observed), so the detail must name it, not merely be an error.
    let err = install::install_npm(&dir, &pin, platform, &npm_env(&inherited(tmp.path()), &h))
        .unwrap_err();
    assert!(err.contains("EINTEGRITY"), "{err}");
}

#[test]
#[ignore = "G6: live — needs the network"]
fn a_tampered_binary_is_refused() {
    let platform = prerequisites();
    let p = &registry::entry(Agent::Opencode).packages[0];
    let artifact = p.artifact(platform).unwrap();
    let mut response = ureq::get(artifact.url).call().unwrap();
    let mut body = response
        .body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_vec()
        .unwrap();
    let mid = body.len() / 2;
    body[mid] ^= 1;
    let tmp = tempdir();
    assert!(install::unpack_binary(tmp.path(), &body, artifact).is_err());
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}
