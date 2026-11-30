//! The environment, read once, at start, and nowhere else
//! (`launcher/docs/design.md` §1, Configuration). A setting read later is one
//! that can change under a running srava (`launcher/docs/conventions.md`,
//! Writing).

use std::path::{Path, PathBuf};

use srava_settings::Overrides;

/// What the environment asks for in this run. An override that does not read
/// is logged and left out, so the saved setting stands; each is read on its
/// own, so a bad one takes no other with it.
pub(crate) fn from_environment() -> Overrides {
    overrides_from(|key| std::env::var_os(key))
}

fn overrides_from(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Overrides {
    let only = |name: &'static str| {
        let var = &var;
        Overrides::read(move |key| if key == name { var(key) } else { None })
            .map_err(|(field, refusal)| {
                tracing::warn!(?field, %refusal, "an environment override was ignored");
            })
            .unwrap_or(Overrides {
                agent: None,
                folder: None,
            })
    };
    Overrides {
        agent: only("SRAVA_AGENT").agent,
        folder: only("SRAVA_CWD").folder,
    }
}

/// Where a new session works: the folder chosen (`SRAVA_CWD`, else the
/// saved setting), else where srava was started — unless that is the root of
/// the disk, which is what a process opened from the Finder is given, and an
/// agent working there is working nowhere a person meant. Then the person's
/// home, and `.` only when there is neither.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux", test)),
    expect(dead_code, reason = "only a platform with a crate starts an agent")
)]
pub(crate) fn directory(
    chosen: Option<&Path>,
    started: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    if let Some(directory) = chosen {
        return directory.to_path_buf();
    }
    started
        .filter(|dir| dir.parent().is_some())
        .or(home)
        .unwrap_or_else(|| ".".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blank agent is ignored on its own: the folder still applies.
    #[test]
    fn a_blank_agent_does_not_discard_the_folder() {
        let given = overrides_from(|key| match key {
            "SRAVA_AGENT" => Some("   ".into()),
            "SRAVA_CWD" => Some("/work".into()),
            _ => None,
        });
        assert_eq!(given.agent, None);
        assert_eq!(given.folder, Some(PathBuf::from("/work")));
    }

    /// A session opens where it was asked to, then where srava was started,
    /// and never in the root a Finder launch is given.
    #[test]
    fn a_session_never_opens_in_the_root_of_the_disk() {
        let home = || Some(PathBuf::from("/Users/someone"));
        assert_eq!(
            directory(Some(Path::new("/work")), Some("/".into()), home()),
            PathBuf::from("/work")
        );
        assert_eq!(
            directory(None, Some("/work/srava".into()), home()),
            PathBuf::from("/work/srava")
        );
        assert_eq!(
            directory(None, Some("/".into()), home()),
            PathBuf::from("/Users/someone")
        );
        assert_eq!(
            directory(None, None, home()),
            PathBuf::from("/Users/someone")
        );
        assert_eq!(directory(None, Some("/".into()), None), PathBuf::from("."));
    }
}
