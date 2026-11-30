//! The seven values, each valid by construction.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::Refusal;
use crate::chord::{Chord, Chords, Platform};

/// The agent to run; a command it holds never appears in `Debug` (it may
/// hold a home path or a token).
#[derive(Clone, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
    /// A command that speaks ACP on its standard streams.
    Command(CommandLine),
}

/// A command line that is not blank; built only by [`CommandLine::new`].
#[derive(Clone, PartialEq, Eq)]
pub struct CommandLine(String);

impl CommandLine {
    /// # Errors
    /// `EmptyCommand` for text that is only spaces.
    pub fn new(text: &str) -> Result<Self, Refusal> {
        if text.trim().is_empty() {
            Err(Refusal::EmptyCommand)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Agent {
    /// Reads an agent as srava names it: empty or `claude`, `codex`, or a command.
    ///
    /// # Errors
    /// `EmptyCommand` for text that is only spaces.
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        match text {
            "" | "claude" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            command => CommandLine::new(command).map(Self::Command),
        }
    }

    /// The name Agent Link's `agent` takes.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Command(command) => command.as_str(),
        }
    }
}

impl fmt::Debug for CommandLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CommandLine(..)")
    }
}

impl fmt::Debug for Agent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claude => f.write_str("Claude"),
            Self::Codex => f.write_str("Codex"),
            Self::Command(_) => f.write_str("Command(..)"),
        }
    }
}

/// Where a new session works; its path never appears in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Folder(PathBuf);

impl Folder {
    /// # Errors
    /// `RelativeFolder` for a path that is not absolute.
    pub fn new(path: PathBuf) -> Result<Self, Refusal> {
        if path.is_absolute() {
            Ok(Self(path))
        } else {
            Err(Refusal::RelativeFolder)
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl fmt::Debug for Folder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Folder(..)")
    }
}

/// Which microphone to record from; its id and name never appear in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub enum Microphone {
    SystemDefault,
    Named { id: String, name: String },
}

impl fmt::Debug for Microphone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SystemDefault => f.write_str("SystemDefault"),
            Self::Named { .. } => f.write_str("Named(..)"),
        }
    }
}

/// One setting, named for the page and for what changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    SpeakChord,
    TypeChord,
    Agent,
    Folder,
    Microphone,
    Sounds,
    LaunchAtLogin,
}

/// Everything a person chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub chords: Chords,
    pub agent: Agent,
    pub folder: Option<Folder>,
    pub microphone: Microphone,
    pub sounds: bool,
    pub launch_at_login: bool,
}

impl Settings {
    /// What srava runs with when nothing is chosen.
    ///
    /// # Panics
    /// Never: the defaults are in the platform table and differ, which
    /// `the_defaults_are_fn_on_macos_and_ctrl_pairs_on_linux` pins.
    #[must_use]
    pub fn defaults(platform: Platform) -> Self {
        let (speak, write) = match platform {
            Platform::Macos => ("fn", "fn+shift"),
            Platform::Hyprland => ("ctrl+alt", "ctrl+shift"),
        };
        // The defaults are inside the platform table and differ; a test pins it.
        let chord = |text| Chord::parse(platform, text).expect("a default chord is watchable");
        Self {
            chords: Chords::new(chord(speak), chord(write)).expect("the default chords differ"),
            agent: Agent::Claude,
            folder: None,
            microphone: Microphone::SystemDefault,
            sounds: true,
            launch_at_login: false,
        }
    }

    /// The fields whose values differ from `other`, in `Field` order.
    #[must_use]
    pub fn changed(&self, other: &Self) -> Vec<Field> {
        [
            (
                Field::SpeakChord,
                self.chords.speak() != other.chords.speak(),
            ),
            (
                Field::TypeChord,
                self.chords.write() != other.chords.write(),
            ),
            (Field::Agent, self.agent != other.agent),
            (Field::Folder, self.folder != other.folder),
            (Field::Microphone, self.microphone != other.microphone),
            (Field::Sounds, self.sounds != other.sounds),
            (
                Field::LaunchAtLogin,
                self.launch_at_login != other.launch_at_login,
            ),
        ]
        .into_iter()
        .filter_map(|(field, differs)| differs.then_some(field))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_fn_on_macos_and_ctrl_pairs_on_linux() {
        let mac = Settings::defaults(Platform::Macos);
        assert_eq!(mac.chords.speak().to_string(), "fn");
        assert_eq!(mac.chords.write().to_string(), "shift+fn");
        let linux = Settings::defaults(Platform::Hyprland);
        assert_eq!(linux.chords.speak().to_string(), "ctrl+alt");
        assert_eq!(linux.chords.write().to_string(), "ctrl+shift");
        assert_eq!(linux.agent, Agent::Claude);
        assert!(linux.sounds && !linux.launch_at_login && linux.folder.is_none());
    }

    #[test]
    fn an_agent_is_named_as_srava_agent_names_it() {
        assert_eq!(Agent::parse(""), Ok(Agent::Claude));
        assert_eq!(Agent::parse("codex"), Ok(Agent::Codex));
        assert_eq!(
            Agent::parse("my-agent --acp"),
            Ok(Agent::Command(
                CommandLine::new("my-agent --acp").expect("a command")
            ))
        );
        assert_eq!(Agent::parse("   "), Err(Refusal::EmptyCommand));
    }

    #[test]
    fn a_blank_command_cannot_be_built() {
        assert_eq!(CommandLine::new(" \t"), Err(Refusal::EmptyCommand));
        assert_eq!(
            CommandLine::new("").map(|c| c.as_str().len()),
            Err(Refusal::EmptyCommand)
        );
    }

    #[test]
    fn a_relative_folder_is_refused() {
        assert_eq!(Folder::new("work".into()), Err(Refusal::RelativeFolder));
    }

    #[test]
    fn a_microphone_debugs_without_its_name() {
        let mic = Microphone::Named {
            id: "coreaudio:42".into(),
            name: "Alex's AirPods".into(),
        };
        let shown = format!("{mic:?}");
        assert!(!shown.contains("Alex") && !shown.contains("42"), "{shown}");
    }

    #[test]
    fn an_agent_command_debugs_without_its_command() {
        let agent = Agent::parse("/Users/alex/bin/agent --token abc123").expect("a command");
        let shown = format!(
            "{agent:?} {:?}",
            Settings::defaults(Platform::Macos).with(crate::Value::Agent(agent.clone()),)
        );
        assert!(
            !shown.contains("alex") && !shown.contains("abc123"),
            "{shown}"
        );
        assert_eq!(format!("{:?}", Agent::Codex), "Codex");
    }

    #[test]
    fn a_folder_debugs_without_its_path() {
        let folder = Folder::new(crate::absolute("alex/secret")).expect("a folder");
        let shown = format!("{folder:?}");
        assert!(
            !shown.contains("alex") && !shown.contains("secret"),
            "{shown}"
        );
    }

    #[test]
    fn changed_names_exactly_the_fields_that_differ() {
        let a = Settings::defaults(Platform::Macos);
        let mut b = a.clone();
        b.sounds = false;
        b.agent = Agent::Codex;
        assert_eq!(a.changed(&b), vec![Field::Agent, Field::Sounds]);
    }
}
