//! What the settings page is told and what it may say, typed on both sides;
//! `app/src/bindings.ts` is generated from these.
//!
//! The page is told a `Page` of Settings as words: modifiers as their names,
//! a folder as its path, a microphone as `{ id, name }`. None of these has a
//! `Debug` that shows them: a device name and a folder path go to the page,
//! which must show them, and nowhere else.

use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;
use srava_settings::{Agent, Field, Microphone, Modifier, Outcome, Page, Platform, Refusal, Value};

use crate::bridge::newest::Said;
use crate::bridge::page::Told;
use crate::screens::settings as rule;

/// A setting, named as the page names it.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SettingsField {
    SpeakChord,
    TypeChord,
    Agent,
    Folder,
    Microphone,
    Sounds,
    LaunchAtLogin,
}

impl From<Field> for SettingsField {
    fn from(field: Field) -> Self {
        match field {
            Field::SpeakChord => Self::SpeakChord,
            Field::TypeChord => Self::TypeChord,
            Field::Agent => Self::Agent,
            Field::Folder => Self::Folder,
            Field::Microphone => Self::Microphone,
            Field::Sounds => Self::Sounds,
            Field::LaunchAtLogin => Self::LaunchAtLogin,
        }
    }
}

/// A microphone a person can choose, as the page names it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub(crate) struct SettingsDevice {
    id: String,
    name: String,
}

/// A microphone the page lists.
#[derive(Clone, PartialEq, Eq, Serialize, Type)]
pub(crate) struct SettingsMicrophone {
    id: String,
    name: String,
    /// Chosen, and not present now.
    missing: bool,
}

/// One setting with a value: what the page sets, and what it is told to ask
/// about.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "field", rename_all = "camelCase")]
pub(crate) enum SettingsValue {
    SpeakChord {
        modifiers: Vec<String>,
    },
    TypeChord {
        modifiers: Vec<String>,
    },
    /// `claude`, `codex`, or a command.
    Agent {
        name: String,
    },
    Folder {
        path: Option<String>,
    },
    /// None: the system default.
    Microphone {
        microphone: Option<SettingsDevice>,
    },
    Sounds {
        on: bool,
    },
    LaunchAtLogin {
        on: bool,
    },
}

// The words are a person's (a folder, a device, a command): the field alone.
impl fmt::Debug for SettingsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SettingsValue({:?})", self.field())
    }
}

/// `Field`'s `Debug`, through the page's spelling of it.
impl fmt::Debug for SettingsField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SpeakChord => "speakChord",
            Self::TypeChord => "typeChord",
            Self::Agent => "agent",
            Self::Folder => "folder",
            Self::Microphone => "microphone",
            Self::Sounds => "sounds",
            Self::LaunchAtLogin => "launchAtLogin",
        })
    }
}

impl SettingsValue {
    fn field(&self) -> SettingsField {
        match self {
            Self::SpeakChord { .. } => SettingsField::SpeakChord,
            Self::TypeChord { .. } => SettingsField::TypeChord,
            Self::Agent { .. } => SettingsField::Agent,
            Self::Folder { .. } => SettingsField::Folder,
            Self::Microphone { .. } => SettingsField::Microphone,
            Self::Sounds { .. } => SettingsField::Sounds,
            Self::LaunchAtLogin { .. } => SettingsField::LaunchAtLogin,
        }
    }

    fn of(value: &Value) -> Self {
        let modifiers = |chord: &srava_settings::Chord| {
            chord.modifiers().map(|m| m.as_str().to_owned()).collect()
        };
        match value {
            Value::SpeakChord(chord) => Self::SpeakChord {
                modifiers: modifiers(chord),
            },
            Value::TypeChord(chord) => Self::TypeChord {
                modifiers: modifiers(chord),
            },
            Value::Agent(agent) => Self::Agent {
                name: agent.name().to_owned(),
            },
            Value::Folder(folder) => Self::Folder {
                path: folder
                    .as_ref()
                    .map(|folder| folder.path().to_string_lossy().into_owned()),
            },
            Value::Microphone(mic) => Self::Microphone {
                microphone: device(mic),
            },
            Value::Sounds(on) => Self::Sounds { on: *on },
            Value::LaunchAtLogin(on) => Self::LaunchAtLogin { on: *on },
        }
    }

    /// The value Settings is asked to take, built only by checking the words:
    /// a chord `platform` cannot watch or a relative folder is refused here.
    ///
    /// # Errors
    /// The field the words were for, and why they make no value.
    pub(crate) fn into_value(
        self,
        platform: Option<Platform>,
    ) -> Result<Value, (SettingsField, Refusal)> {
        let field = self.field();
        let refused = |refusal| (field, refusal);
        match self {
            Self::SpeakChord { modifiers } => rule::chord(platform, &modifiers)
                .map(Value::SpeakChord)
                .map_err(refused),
            Self::TypeChord { modifiers } => rule::chord(platform, &modifiers)
                .map(Value::TypeChord)
                .map_err(refused),
            Self::Agent { name } => Agent::parse(&name).map(Value::Agent).map_err(refused),
            Self::Folder { path: None } => Ok(Value::Folder(None)),
            Self::Folder { path: Some(path) } => rule::folder(&path)
                .map(|folder| Value::Folder(Some(folder)))
                .map_err(refused),
            Self::Microphone { microphone } => Ok(Value::Microphone(
                microphone.map_or(Microphone::SystemDefault, |SettingsDevice { id, name }| {
                    Microphone::Named { id, name }
                }),
            )),
            Self::Sounds { on } => Ok(Value::Sounds(on)),
            Self::LaunchAtLogin { on } => Ok(Value::LaunchAtLogin(on)),
        }
    }
}

fn device(mic: &Microphone) -> Option<SettingsDevice> {
    match mic {
        Microphone::SystemDefault => None,
        Microphone::Named { id, name } => Some(SettingsDevice {
            id: id.clone(),
            name: name.clone(),
        }),
    }
}

/// What became of the edit that caused a page.
#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum SettingsOutcome {
    Saved {
        field: SettingsField,
    },
    /// `reason` is the sentence Settings gives.
    Refused {
        field: SettingsField,
        reason: String,
    },
    /// The change would end `ends` open sessions; sent as `confirm` once the
    /// person agrees.
    Ask {
        value: SettingsValue,
        ends: u32,
    },
    NotApplied {
        field: SettingsField,
        why: String,
    },
}

impl SettingsOutcome {
    fn of(outcome: &Outcome) -> Self {
        match outcome {
            Outcome::Saved(field) => Self::Saved {
                field: (*field).into(),
            },
            Outcome::Refused(field, refusal) => Self::refused((*field).into(), refusal),
            Outcome::Ask(value, ends) => Self::Ask {
                value: SettingsValue::of(value),
                ends: u32::try_from(*ends).unwrap_or(u32::MAX),
            },
            Outcome::NotApplied(field, why) => Self::NotApplied {
                field: (*field).into(),
                why: why.clone(),
            },
        }
    }

    pub(crate) fn refused(field: SettingsField, refusal: &Refusal) -> Self {
        Self::Refused {
            field,
            reason: refusal.to_string(),
        }
    }
}

/// The settings a person has now.
#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsNow {
    /// The modifiers of the speak chord, in the platform's order.
    speak: Vec<String>,
    /// The modifiers of the type chord; `type` on the page.
    #[serde(rename = "type")]
    write: Vec<String>,
    /// `claude`, `codex`, or a command.
    agent: String,
    folder: Option<String>,
    /// None: the system default.
    microphone: Option<SettingsDevice>,
    sounds: bool,
    launch_at_login: bool,
}

/// What a person can pick from on this computer.
#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsChoices {
    modifiers: Vec<String>,
    /// The fewest and the most modifiers a chord holds.
    chord_size: (u32, u32),
    microphones: Vec<SettingsMicrophone>,
}

/// Settings' `Page`, as the window is told it.
#[derive(Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsPage {
    settings: SettingsNow,
    /// The fields the environment set; drawn locked.
    from_env: Vec<SettingsField>,
    choices: SettingsChoices,
    outcome: Option<SettingsOutcome>,
}

// Names and paths of a person's: how many, never which.
impl fmt::Debug for SettingsPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SettingsPage(..)")
    }
}

impl SettingsPage {
    pub(crate) fn of(page: &Page) -> Self {
        let chord = |chord: &srava_settings::Chord| {
            chord
                .modifiers()
                .map(|modifier| modifier.as_str().to_owned())
                .collect()
        };
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let settings = &page.settings;
        Self {
            settings: SettingsNow {
                speak: chord(settings.chords.speak()),
                write: chord(settings.chords.write()),
                agent: settings.agent.name().to_owned(),
                folder: settings
                    .folder
                    .as_ref()
                    .map(|folder| folder.path().to_string_lossy().into_owned()),
                microphone: device(&settings.microphone),
                sounds: settings.sounds,
                launch_at_login: settings.launch_at_login,
            },
            from_env: page.from_env.iter().copied().map(Into::into).collect(),
            choices: SettingsChoices {
                modifiers: page
                    .choices
                    .modifiers
                    .iter()
                    .map(|modifier: &Modifier| modifier.as_str().to_owned())
                    .collect(),
                chord_size: (
                    count(page.choices.chord_size.0),
                    count(page.choices.chord_size.1),
                ),
                microphones: rule::listed(&page.choices, &settings.microphone)
                    .into_iter()
                    .map(|mic| SettingsMicrophone {
                        id: mic.id,
                        name: mic.name,
                        missing: mic.missing,
                    })
                    .collect(),
            },
            outcome: page.outcome.as_ref().map(SettingsOutcome::of),
        }
    }

    /// This page again, with what became of an edit that never reached
    /// Settings.
    pub(crate) fn with_outcome(&self, outcome: SettingsOutcome) -> Self {
        Self {
            outcome: Some(outcome),
            ..self.clone()
        }
    }
}

/// Everything the settings page can be told.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum SettingsTold {
    Page(SettingsPage),
}

impl Told for SettingsTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Page(_) => "page",
        }
    }
}

/// Everything the settings page may say.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum SettingsSaid {
    /// The page's `receive` exists; what was sent before it reached nothing.
    Ready,
    /// A change to apply at once.
    Set { value: SettingsValue },
    /// A change the person was asked about and agreed to.
    Confirm { value: SettingsValue },
    /// Open the folder picker.
    PickFolder,
    /// Put the window away.
    Close,
}

impl Said for SettingsSaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Set { .. } => "set",
            Self::Confirm { .. } => "confirm",
            Self::PickFolder => "pickFolder",
            Self::Close => "close",
        }
    }
    fn latest_wins(&self) -> bool {
        false
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for SettingsSaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        match self {
            Self::Set { .. } | Self::Confirm { .. } | Self::PickFolder => {
                Some(crate::table::Screen::Settings)
            }
            Self::Ready | Self::Close => None,
        }
    }
}

/// What the settings command reaches.
pub(crate) struct Wired {
    pub(crate) present: std::sync::Arc<super::SettingsPresent>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Everything the settings page says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn settings(
    webview: tauri::Webview,
    seq: u64,
    said: SettingsSaid,
    wired: tauri::State<'_, Wired>,
) {
    if !super::SPEC.speaks(webview.label()) {
        tracing::warn!(
            from = webview.label(),
            kind = said.kind(),
            "a window posted something that is not its to say"
        );
        return;
    }
    if !crate::table::belongs(&said, crate::table::Window::Settings) {
        tracing::warn!(
            kind = said.kind(),
            "a page sent a message for a screen its window does not show"
        );
        return;
    }
    let fresh = wired
        .newest
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .fresh(super::SPEC.label, seq, &said);
    if !fresh {
        tracing::debug!(
            seq,
            kind = said.kind(),
            "a post overtaken by a later one of its kind was dropped"
        );
        return;
    }
    match said {
        SettingsSaid::Ready => wired.present.ready(),
        SettingsSaid::Set { value } => wired.present.edited(value, false),
        SettingsSaid::Confirm { value } => wired.present.edited(value, true),
        SettingsSaid::PickFolder => wired.present.pick_folder(),
        SettingsSaid::Close => wired.present.close(),
    }
}

#[cfg(test)]
mod tests {
    use srava_settings::{Choices, Folder, Settings};

    use super::*;

    /// Every message this window's page can send reaches only a screen this
    /// window shows (`surface/docs/design.md` §2, Each screen shown once).
    #[test]
    fn mounted_a_windows_messages_reach_only_its_screens() {
        use crate::table::{Mounted as _, Screen, Window, window};
        let value = || SettingsValue::Sounds { on: true };
        let all = [
            (SettingsSaid::Ready, None),
            (SettingsSaid::Set { value: value() }, Some(Screen::Settings)),
            (
                SettingsSaid::Confirm { value: value() },
                Some(Screen::Settings),
            ),
            (SettingsSaid::PickFolder, Some(Screen::Settings)),
            (SettingsSaid::Close, None),
        ];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Settings, "{}", said.kind());
            }
        }
    }

    /// The page's folder: absolute on any host, where `/work/app` is
    /// relative on Windows.
    fn work_app() -> std::path::PathBuf {
        std::env::temp_dir().join("work").join("app")
    }

    fn page(outcome: Option<Outcome>) -> Page {
        let mut settings = Settings::defaults(Platform::Macos);
        settings.folder = Some(Folder::new(work_app()).expect("a folder"));
        settings.microphone = Microphone::Named {
            id: "gone".into(),
            name: "Desk mic".into(),
        };
        Page {
            settings,
            from_env: vec![Field::Agent],
            choices: Choices {
                modifiers: Platform::Macos.modifiers().to_vec(),
                chord_size: (1, 4),
                microphones: vec![
                    Microphone::SystemDefault,
                    Microphone::Named {
                        id: "usb".into(),
                        name: "USB mic".into(),
                    },
                ],
            },
            outcome,
        }
    }

    /// The page, in the spelling the settings page reads.
    #[test]
    fn a_page_reaches_the_window_as_it_was_shown() {
        let told = SettingsTold::Page(SettingsPage::of(&page(Some(Outcome::Saved(Field::Sounds)))));
        let json = serde_json::to_value(&told).expect("serialisable");
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "page",
                "value": {
                    "settings": {
                        "speak": ["fn"],
                        "type": ["shift", "fn"],
                        "agent": "claude",
                        "folder": work_app().to_str().expect("utf-8"),
                        "microphone": { "id": "gone", "name": "Desk mic" },
                        "sounds": true,
                        "launchAtLogin": false,
                    },
                    "fromEnv": ["agent"],
                    "choices": {
                        "modifiers": ["ctrl", "alt", "shift", "super", "fn"],
                        "chordSize": [1, 4],
                        "microphones": [
                            { "id": "usb", "name": "USB mic", "missing": false },
                            { "id": "gone", "name": "Desk mic", "missing": true },
                        ],
                    },
                    "outcome": { "kind": "saved", "field": "sounds" },
                },
            })
        );
    }

    #[test]
    fn each_outcome_reaches_the_window_in_its_own_kind() {
        let told = |outcome| {
            let page = SettingsPage::of(&page(Some(outcome)));
            serde_json::to_value(&page).expect("serialisable")["outcome"].clone()
        };
        assert_eq!(
            told(Outcome::Refused(Field::Folder, Refusal::RelativeFolder)),
            serde_json::json!({
                "kind": "refused",
                "field": "folder",
                "reason": "the folder must be an absolute path",
            })
        );
        assert_eq!(
            told(Outcome::Ask(Value::Agent(Agent::Codex), 2)),
            serde_json::json!({
                "kind": "ask",
                "value": { "field": "agent", "name": "codex" },
                "ends": 2,
            })
        );
        assert_eq!(
            told(Outcome::NotApplied(Field::LaunchAtLogin, "no".into())),
            serde_json::json!({ "kind": "notApplied", "field": "launchAtLogin", "why": "no" })
        );
    }

    /// What the page says is read back as the value it names.
    #[test]
    fn a_value_the_page_sets_is_read_as_the_value_it_names() {
        let said: SettingsSaid = serde_json::from_str(
            r#"{"kind":"set","value":{"field":"speakChord","modifiers":["shift","fn"]}}"#,
        )
        .expect("the shape the page posts");
        let SettingsSaid::Set { value } = said else {
            panic!("a set");
        };
        let Ok(Value::SpeakChord(chord)) = value.into_value(Some(Platform::Macos)) else {
            panic!("a chord");
        };
        assert_eq!(chord.to_string(), "shift+fn");
        for on in [true, false] {
            let value = SettingsValue::LaunchAtLogin { on };
            assert_eq!(
                value
                    .into_value(None)
                    .map(|v| v == Value::LaunchAtLogin(on)),
                Ok(true)
            );
        }
        let folder = SettingsValue::Folder { path: None };
        assert_eq!(
            folder.into_value(None).map(|v| v == Value::Folder(None)),
            Ok(true)
        );
    }

    /// A modifier set the platform cannot watch never reaches Settings: the
    /// page is shown its latest page again, with the refusal on it.
    #[test]
    fn a_chord_this_platform_cannot_watch_is_refused_on_the_page() {
        let shown = SettingsPage::of(&page(None));
        let said = SettingsValue::SpeakChord {
            modifiers: vec!["fn".into(), "ctrl".into()],
        };
        let Err((field, refusal)) = said.into_value(Some(Platform::Hyprland)) else {
            panic!("Linux watches no Fn");
        };
        assert_eq!(field, SettingsField::SpeakChord);
        assert_eq!(refusal, Refusal::NotOnThisPlatform);

        let refused = shown.with_outcome(SettingsOutcome::refused(field, &refusal));
        let json = serde_json::to_value(&refused).expect("serialisable");
        assert_eq!(
            json["outcome"],
            serde_json::json!({
                "kind": "refused",
                "field": "speakChord",
                "reason": "this computer cannot watch that chord",
            })
        );
        assert_eq!(
            json["settings"],
            serde_json::to_value(&shown).expect("json")["settings"]
        );
    }

    #[test]
    fn a_relative_folder_is_refused_on_the_page() {
        let said = SettingsValue::Folder {
            path: Some("work".into()),
        };
        assert_eq!(
            said.into_value(None).map(|_| ()),
            Err((SettingsField::Folder, Refusal::RelativeFolder))
        );
        let said = SettingsValue::Agent { name: "  ".into() };
        assert_eq!(
            said.into_value(None).map(|_| ()),
            Err((SettingsField::Agent, Refusal::EmptyCommand))
        );
    }

    /// A device name and a folder path go to the page and are in no `Debug`.
    #[test]
    fn a_device_and_a_folder_are_in_no_debug() {
        // The page is built from the private words themselves, or a `Debug`
        // that printed them would go unseen.
        let mut private = page(Some(Outcome::Ask(
            Value::Folder(Some(
                Folder::new(std::env::temp_dir().join("alex").join("secret")).expect("a folder"),
            )),
            1,
        )));
        private.settings.folder =
            Some(Folder::new(std::env::temp_dir().join("alex").join("secret")).expect("a folder"));
        private.settings.microphone = Microphone::Named {
            id: "coreaudio:42".into(),
            name: "Alex's AirPods".into(),
        };
        private.choices.microphones = vec![private.settings.microphone.clone()];
        let shown = format!(
            "{:?} {:?} {:?}",
            SettingsPage::of(&private),
            SettingsValue::Folder {
                path: Some("/home/alex/secret".into())
            },
            SettingsValue::Microphone {
                microphone: Some(SettingsDevice {
                    id: "coreaudio:42".into(),
                    name: "Alex's AirPods".into()
                })
            },
        );
        for private in ["alex", "secret", "AirPods", "42"] {
            assert!(!shown.contains(private), "{shown}");
        }
    }
}
