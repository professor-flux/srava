//! Precedence: the environment over the file over the default, for one run.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::{Agent, Field, Folder, Refusal, Settings};

/// What the environment asks for in this run, and does not save.
#[derive(Clone, PartialEq, Eq)]
pub struct Overrides {
    /// `SRAVA_AGENT`.
    pub agent: Option<Agent>,
    /// `SRAVA_CWD`, as given: a relative one keeps the meaning it has for the
    /// process, so it is not a `Folder`.
    pub folder: Option<PathBuf>,
}

impl fmt::Debug for Overrides {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Overrides")
            .field("agent", &self.agent)
            .field("folder", &self.folder.as_ref().map(|_| ".."))
            .finish()
    }
}

impl Overrides {
    /// Reads `SRAVA_AGENT` and `SRAVA_CWD` through `var`; an empty value is
    /// one not given.
    ///
    /// # Errors
    /// `(Field::Agent, EmptyCommand)` for an agent that is only spaces.
    pub fn read(var: impl Fn(&str) -> Option<OsString>) -> Result<Self, (Field, Refusal)> {
        let given = |key: &str| var(key).filter(|value| !value.is_empty());
        let agent = given("SRAVA_AGENT")
            .map(|named| Agent::parse(&named.to_string_lossy()))
            .transpose()
            .map_err(|refusal| (Field::Agent, refusal))?;
        Ok(Self {
            agent,
            folder: given("SRAVA_CWD").map(PathBuf::from),
        })
    }
}

/// The settings a run works with, and which of them the environment set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    pub settings: Settings,
    /// The fields the environment set, in `Field` order.
    pub from_env: Vec<Field>,
}

/// The stored settings with the overrides laid over them.
#[must_use]
pub fn effective(stored: &Settings, overrides: &Overrides) -> Effective {
    let mut settings = stored.clone();
    let mut from_env = Vec::new();
    if let Some(agent) = &overrides.agent {
        settings.agent = agent.clone();
        from_env.push(Field::Agent);
    }
    if let Some(path) = &overrides.folder {
        // A relative override is no `Folder`; the caller keeps the path itself.
        settings.folder = Folder::new(path.clone()).ok();
        from_env.push(Field::Folder);
    }
    Effective { settings, from_env }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Platform;

    fn over(pairs: &[(&str, &str)]) -> Overrides {
        Overrides::read(|k| {
            pairs
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| OsString::from(v))
        })
        .expect("valid")
    }

    #[test]
    fn the_environment_beats_the_file_beats_the_default() {
        let mut stored = Settings::defaults(Platform::Macos);
        stored.agent = Agent::Codex;
        assert_eq!(
            effective(&stored, &over(&[])).settings.agent,
            Agent::Codex,
            "file beats default"
        );
        let e = effective(&stored, &over(&[("SRAVA_AGENT", "claude")]));
        assert_eq!(e.settings.agent, Agent::Claude, "environment beats file");
        assert_eq!(e.from_env, vec![Field::Agent]);
    }

    #[test]
    fn the_agent_is_claude_when_none_is_named() {
        assert_eq!(over(&[("SRAVA_AGENT", "")]).agent, None);
        assert_eq!(
            effective(&Settings::defaults(Platform::Hyprland), &over(&[]))
                .settings
                .agent,
            Agent::Claude
        );
    }

    #[test]
    fn an_absolute_folder_from_the_environment_replaces_the_saved_one() {
        let stored = Settings::defaults(Platform::Hyprland);
        let work = crate::absolute("work");
        let e = effective(
            &stored,
            &over(&[
                ("SRAVA_AGENT", "codex"),
                ("SRAVA_CWD", work.to_str().expect("utf-8")),
            ]),
        );
        assert_eq!(
            e.settings.folder,
            Some(Folder::new(work).expect("absolute"))
        );
        assert_eq!(e.from_env, vec![Field::Agent, Field::Folder]);
    }

    #[test]
    fn a_relative_folder_is_kept_by_the_overrides_and_is_no_setting() {
        let o = over(&[("SRAVA_CWD", "rel")]);
        assert_eq!(o.folder, Some(PathBuf::from("rel")));
        let e = effective(&Settings::defaults(Platform::Macos), &o);
        assert_eq!(e.settings.folder, None);
        assert_eq!(e.from_env, vec![Field::Folder]);
    }

    #[test]
    fn a_blank_agent_is_refused_as_the_agent() {
        let refused = Overrides::read(|k| (k == "SRAVA_AGENT").then(|| OsString::from("  ")));
        assert_eq!(refused, Err((Field::Agent, Refusal::EmptyCommand)));
    }

    #[test]
    fn the_overrides_debug_hides_the_folder() {
        let text = format!("{:?}", over(&[("SRAVA_CWD", "/secret/place")]));
        assert!(!text.contains("secret"), "{text}");
    }
}
