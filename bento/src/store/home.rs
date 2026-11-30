//! bento's home and where each thing lives in it (design §6). Paths are
//! pure; `ensure` is the one function here that writes.

use crate::agents::env::EnvMap;
use crate::agents::registry::Package;
use crate::contract::agent::Agent;
use crate::contract::error::Error;
use crate::contract::names::AbsPath;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    root: AbsPath,
}

impl Home {
    /// `BENTO_HOME` when set and non-empty, else `$HOME/.bento`.
    pub fn resolve(env: &EnvMap) -> Result<Home, Error> {
        let get = |k: &str| env.get(OsStr::new(k)).filter(|v| !v.is_empty());
        let (name, base) = match (get("BENTO_HOME"), get("HOME")) {
            (Some(b), _) => ("BENTO_HOME", PathBuf::from(b)),
            (None, Some(h)) => ("HOME", Path::new(h).join(".bento")),
            (None, None) => return Err(Error::io("neither BENTO_HOME nor HOME is set")),
        };
        // A path that is not UTF-8 is refused, not converted to a different
        // path: bento writes only inside its own home (I1).
        let Some(root) = base.to_str() else {
            return Err(Error::io(format!("{name} is not valid UTF-8")));
        };
        AbsPath::parse(root).map(Home::at).map_err(Error::io)
    }

    pub fn at(root: AbsPath) -> Home {
        Home { root }
    }

    pub fn root(&self) -> &Path {
        self.root.as_path()
    }

    /// Creates the root and `tools/` with its two empty npm config files
    /// and its tmp dir. The root is owner-only whether or not it existed.
    pub fn ensure(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(self.root())?;
        fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))?;
        fs::create_dir_all(self.root().join("tools"))?;
        fs::create_dir_all(self.npm_tmp())?;
        for f in [self.npmrc(), self.npmrc_global()] {
            if !f.exists() {
                crate::store::fsx::write_atomic(&f, b"", 0o600)?;
            }
        }
        Ok(())
    }

    pub fn package_dir(&self, agent: Agent, package: &Package) -> PathBuf {
        self.root()
            .join("agents")
            .join(agent.id())
            .join(package.dir_name())
    }

    /// Where an install is assembled before it is renamed into place.
    pub fn staging_dir(&self) -> PathBuf {
        self.root().join("agents/.staging")
    }

    pub fn npm_cache(&self) -> PathBuf {
        self.root().join("tools/npm-cache")
    }

    /// Where npm (and anything it shells out to) is pointed for `TMPDIR`,
    /// so an npm install writes no temporary file outside bento's home (I1).
    pub fn npm_tmp(&self) -> PathBuf {
        self.root().join("tools/tmp")
    }

    /// An empty file npm reads as its user config.
    pub fn npmrc(&self) -> PathBuf {
        self.root().join("tools/npmrc")
    }

    /// An empty file npm reads as its global config: a distinct path from
    /// `npmrc`, not the same file reused — npm 11 refuses to load one file
    /// as both `user` and `global` (`reference/npm.md`).
    pub fn npmrc_global(&self) -> PathBuf {
        self.root().join("tools/npmrc-global")
    }

    pub fn secrets_file(&self) -> PathBuf {
        self.root().join("secrets")
    }

    pub fn lock_file(&self) -> PathBuf {
        self.root().join("lock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::registry;
    use crate::contract::agent::Agent;
    use std::ffi::OsString;

    fn env(pairs: &[(&str, &str)]) -> EnvMap {
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(*k), OsString::from(*v)))
            .collect()
    }

    #[test]
    fn bento_home_wins_over_home() {
        let h = Home::resolve(&env(&[("BENTO_HOME", "/b"), ("HOME", "/h")])).unwrap();
        assert_eq!(h.root(), Path::new("/b"));
    }

    #[test]
    fn home_falls_back_to_dot_bento_under_home() {
        let h = Home::resolve(&env(&[("HOME", "/h")])).unwrap();
        assert_eq!(h.root(), Path::new("/h/.bento"));
        let h = Home::resolve(&env(&[("BENTO_HOME", ""), ("HOME", "/h")])).unwrap();
        assert_eq!(h.root(), Path::new("/h/.bento"));
    }

    #[test]
    fn a_relative_bento_home_or_no_home_at_all_is_an_io_error() {
        for e in [
            env(&[("BENTO_HOME", "rel")]),
            env(&[]),
            env(&[("HOME", "")]),
        ] {
            assert!(matches!(Home::resolve(&e), Err(Error::Io { .. })), "{e:?}");
        }
    }

    #[test]
    fn layout_matches_the_design() {
        let h = Home::at(AbsPath::parse("/b").unwrap());
        let claude = &registry::entry(Agent::Claude).packages[0];
        assert_eq!(
            h.package_dir(Agent::Claude, claude),
            Path::new("/b/agents/claude/anthropic-ai-claude-code@2.1.285")
        );
        assert_eq!(h.staging_dir(), Path::new("/b/agents/.staging"));
        assert_eq!(h.npm_cache(), Path::new("/b/tools/npm-cache"));
        assert_eq!(h.npm_tmp(), Path::new("/b/tools/tmp"));
        assert_eq!(h.npmrc(), Path::new("/b/tools/npmrc"));
        assert_eq!(h.npmrc_global(), Path::new("/b/tools/npmrc-global"));
        assert_eq!(h.secrets_file(), Path::new("/b/secrets"));
        assert_eq!(h.lock_file(), Path::new("/b/lock"));
    }

    #[test]
    fn ensure_creates_an_owner_only_root_with_an_empty_npmrc() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("bento");
        let h = Home::at(AbsPath::parse(root.to_str().unwrap()).unwrap());
        h.ensure().unwrap();
        h.ensure().unwrap();
        assert_eq!(
            std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(std::fs::read(h.npmrc()).unwrap(), b"");
        assert_eq!(std::fs::read(h.npmrc_global()).unwrap(), b"");
        assert!(h.npm_tmp().is_dir());
    }

    #[test]
    fn ensure_makes_a_pre_existing_root_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("bento");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        let h = Home::at(AbsPath::parse(root.to_str().unwrap()).unwrap());
        h.ensure().unwrap();
        assert_eq!(
            std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn a_non_utf8_bento_home_or_home_is_an_io_error_and_creates_nothing() {
        use std::os::unix::ffi::OsStringExt;
        let tmp = tempfile::tempdir().unwrap();
        let mut bad = tmp.path().as_os_str().to_os_string().into_vec();
        bad.extend_from_slice(b"/\xff\xfe");
        let bad = OsString::from_vec(bad);
        for key in ["BENTO_HOME", "HOME"] {
            let e: EnvMap = [(OsString::from(key), bad.clone())].into_iter().collect();
            let err = Home::resolve(&e).unwrap_err();
            assert!(matches!(err, Error::Io { .. }), "{key}: {err:?}");
            assert!(!err.to_string().contains('\u{fffd}'), "{key}: {err}");
        }
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
