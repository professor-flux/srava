//! The settings file: read whole, checked, and written one key at a time.

use std::io::{ErrorKind, Write};
use std::path::Path;

use toml_edit::{DocumentMut, InlineTable, Item};

use crate::chord::{Chord, Chords, Platform};
use crate::{Agent, Field, Folder, Microphone, Refusal, Settings};

/// One setting with the value a person chose; what [`save`] writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    SpeakChord(Chord),
    TypeChord(Chord),
    Agent(Agent),
    Folder(Option<Folder>),
    Microphone(Microphone),
    Sounds(bool),
    LaunchAtLogin(bool),
}

impl Value {
    #[must_use]
    pub const fn field(&self) -> Field {
        match self {
            Self::SpeakChord(_) => Field::SpeakChord,
            Self::TypeChord(_) => Field::TypeChord,
            Self::Agent(_) => Field::Agent,
            Self::Folder(_) => Field::Folder,
            Self::Microphone(_) => Field::Microphone,
            Self::Sounds(_) => Field::Sounds,
            Self::LaunchAtLogin(_) => Field::LaunchAtLogin,
        }
    }
}

impl Settings {
    /// These settings with one value replaced.
    ///
    /// # Errors
    /// The field and `SameChords` when a new chord matches the other one.
    pub fn with(&self, value: Value) -> Result<Self, (Field, Refusal)> {
        let mut next = self.clone();
        match value {
            Value::SpeakChord(chord) => {
                next.chords = Chords::new(chord, self.chords.write().clone())
                    .map_err(|refusal| (Field::SpeakChord, refusal))?;
            }
            Value::TypeChord(chord) => {
                next.chords = Chords::new(self.chords.speak().clone(), chord)
                    .map_err(|refusal| (Field::TypeChord, refusal))?;
            }
            Value::Agent(agent) => next.agent = agent,
            Value::Folder(folder) => next.folder = folder,
            Value::Microphone(microphone) => next.microphone = microphone,
            Value::Sounds(on) => next.sounds = on,
            Value::LaunchAtLogin(on) => next.launch_at_login = on,
        }
        Ok(next)
    }
}

/// The key each setting has in the file.
const fn key(field: Field) -> &'static str {
    match field {
        Field::SpeakChord => "speak",
        Field::TypeChord => "type",
        Field::Agent => "agent",
        Field::Folder => "folder",
        Field::Microphone => "microphone",
        Field::Sounds => "sounds",
        Field::LaunchAtLogin => "launch_at_login",
    }
}

fn wrong_type(field: Field, expected: &str) -> (Field, Refusal) {
    (field, Refusal::WrongType(expected.to_owned()))
}

fn text(doc: &DocumentMut, field: Field) -> Result<Option<&str>, (Field, Refusal)> {
    match doc.get(key(field)) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .map(Some)
            .ok_or_else(|| wrong_type(field, "a string")),
    }
}

fn flag(doc: &DocumentMut, field: Field) -> Result<Option<bool>, (Field, Refusal)> {
    match doc.get(key(field)) {
        None => Ok(None),
        Some(item) => item
            .as_bool()
            .map(Some)
            .ok_or_else(|| wrong_type(field, "true or false")),
    }
}

fn chord(
    platform: Platform,
    doc: &DocumentMut,
    field: Field,
    default: &Chord,
) -> Result<Chord, (Field, Refusal)> {
    match text(doc, field)? {
        None => Ok(default.clone()),
        Some(words) => match Chord::parse(platform, words) {
            Ok(chord) => Ok(chord),
            // A file kept in dotfiles and read on two platforms may name a
            // chord only the other can watch. This one runs on its default
            // for it, and the file is left as it is.
            Err(Refusal::NotOnThisPlatform) => {
                tracing::warn!(
                    field = key(field),
                    "the file names a chord this platform cannot watch; the default applies"
                );
                Ok(default.clone())
            }
            Err(refusal) => Err((field, refusal)),
        },
    }
}

/// Whether the file at `path` reads as TOML and holds a key for `field`.
pub(crate) fn names(path: &Path, field: Field) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse::<DocumentMut>().ok())
        .is_some_and(|doc| doc.contains_key(key(field)))
}

fn microphone(doc: &DocumentMut) -> Result<Microphone, (Field, Refusal)> {
    let field = Field::Microphone;
    let Some(item) = doc.get(key(field)) else {
        return Ok(Microphone::SystemDefault);
    };
    if item.as_str() == Some("default") {
        return Ok(Microphone::SystemDefault);
    }
    let table = item
        .as_table_like()
        .ok_or_else(|| wrong_type(field, "\"default\" or a table"))?;
    let part = |name: &str| {
        table
            .get(name)
            .and_then(Item::as_str)
            .map(str::to_owned)
            .ok_or_else(|| wrong_type(field, "a table of id and name"))
    };
    Ok(Microphone::Named {
        id: part("id")?,
        name: part("name")?,
    })
}

/// Reads every setting from a parsed file; a missing key is the default.
///
/// # Errors
/// The first setting that is refused, named. Two equal chords are reported
/// against `TypeChord`.
pub fn check(platform: Platform, doc: &DocumentMut) -> Result<Settings, (Field, Refusal)> {
    let defaults = Settings::defaults(platform);
    let speak = chord(platform, doc, Field::SpeakChord, defaults.chords.speak())?;
    let write = chord(platform, doc, Field::TypeChord, defaults.chords.write())?;
    let chords = Chords::new(speak, write).map_err(|refusal| (Field::TypeChord, refusal))?;
    let agent = match text(doc, Field::Agent)? {
        None => defaults.agent,
        Some(name) => Agent::parse(name).map_err(|refusal| (Field::Agent, refusal))?,
    };
    let folder = match text(doc, Field::Folder)? {
        None => None,
        Some(path) => Some(Folder::new(path.into()).map_err(|refusal| (Field::Folder, refusal))?),
    };
    Ok(Settings {
        chords,
        agent,
        folder,
        microphone: microphone(doc)?,
        sounds: flag(doc, Field::Sounds)?.unwrap_or(defaults.sounds),
        launch_at_login: flag(doc, Field::LaunchAtLogin)?.unwrap_or(defaults.launch_at_login),
    })
}

/// What reading the file found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    Missing,
    Read(Settings),
    /// Why the file was not used, for the log; never the file's text.
    Unreadable(String),
}

/// Reads and checks the file. The file is not touched.
#[must_use]
pub fn load(platform: Platform, path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Loaded::Missing,
        Err(e) => return Loaded::Unreadable(e.to_string()),
    };
    // A parse error's own display quotes the offending line; only its message is kept.
    let doc = match text.parse::<DocumentMut>() {
        Ok(doc) => doc,
        Err(e) => return Loaded::Unreadable(format!("not TOML: {}", e.message())),
    };
    match check(platform, &doc) {
        Ok(settings) => Loaded::Read(settings),
        Err((field, refusal)) => Loaded::Unreadable(format!("{}: {refusal}", key(field))),
    }
}

fn cannot_save(why: &impl ToString) -> Refusal {
    Refusal::CannotSave(why.to_string())
}

/// The TOML for a value; `None` removes the key.
fn toml_value(value: &Value) -> Result<Option<toml_edit::Value>, Refusal> {
    Ok(Some(match value {
        Value::SpeakChord(c) | Value::TypeChord(c) => c.to_string().into(),
        Value::Agent(agent) => agent.name().into(),
        Value::Folder(None) => return Ok(None),
        Value::Folder(Some(folder)) => folder
            .path()
            .to_str()
            .ok_or_else(|| cannot_save(&"the folder path is not text"))?
            .into(),
        Value::Microphone(Microphone::SystemDefault) => "default".into(),
        Value::Microphone(Microphone::Named { id, name }) => {
            let mut table = InlineTable::new();
            table.insert("id", id.as_str().into());
            table.insert("name", name.as_str().into());
            table.into()
        }
        Value::Sounds(on) | Value::LaunchAtLogin(on) => (*on).into(),
    }))
}

/// Writes one key and leaves the rest of the file as it was: comments, order
/// and keys srava does not know. The write is atomic.
///
/// # Errors
/// `CannotSave` when the existing file does not parse or fails [`check`] on
/// `platform` (a hand edit since it was read), or on any I/O failure.
pub fn save(platform: Platform, path: &Path, value: &Value) -> Result<(), Refusal> {
    // A file kept elsewhere and linked here (dotfile managers do) is written
    // where it lives, so the link stays a link.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = path.as_path();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| cannot_save(&e))?;
    let mut doc = match std::fs::read_to_string(path) {
        Ok(text) => text
            .parse::<DocumentMut>()
            .map_err(|_| cannot_save(&"the file does not read; fix or remove it"))?,
        Err(e) if e.kind() == ErrorKind::NotFound => DocumentMut::new(),
        Err(e) => return Err(cannot_save(&e)),
    };
    // A file that has gone bad since it was read is not written into: the
    // next start would call it unreadable.
    check(platform, &doc).map_err(|_| cannot_save(&"the file does not read; fix or remove it"))?;
    let name = key(value.field());
    match toml_value(value)? {
        None => {
            doc.remove(name);
        }
        Some(mut new) => {
            // The comment after the old value stays with the new one.
            if let Some(old) = doc.get(name).and_then(Item::as_value) {
                *new.decor_mut() = old.decor().clone();
            }
            doc[name] = Item::Value(new);
        }
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| cannot_save(&e))?;
    temp.write_all(doc.to_string().as_bytes())
        .map_err(|e| cannot_save(&e))?;
    temp.as_file().sync_all().map_err(|e| cannot_save(&e))?;
    // The file keeps the mode its owner gave it; a new file keeps the
    // temporary file's private one.
    if let Ok(existing) = std::fs::metadata(path) {
        temp.as_file()
            .set_permissions(existing.permissions())
            .map_err(|e| cannot_save(&e))?;
    }
    temp.persist(path).map_err(|e| cannot_save(&e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Agent, Chord, Field, Folder, Microphone, Platform, Refusal, Settings};

    #[test]
    fn a_missing_key_takes_the_default_and_a_bad_one_is_refused_by_name() {
        let doc: DocumentMut = "sounds = false\n".parse().expect("toml");
        let s = check(Platform::Macos, &doc).expect("valid");
        assert!(!s.sounds);
        assert_eq!(s.chords.speak().to_string(), "fn");
        let bad: DocumentMut = "speak = \"ctrl+hyper\"\n".parse().expect("toml");
        assert_eq!(
            check(Platform::Macos, &bad),
            Err((Field::SpeakChord, Refusal::UnknownModifier("hyper".into())))
        );
        let same: DocumentMut = "speak = \"fn\"\ntype = \"fn\"\n".parse().expect("toml");
        assert_eq!(
            check(Platform::Macos, &same),
            Err((Field::TypeChord, Refusal::SameChords))
        );
        let typed: DocumentMut = "sounds = 3\n".parse().expect("toml");
        assert_eq!(
            check(Platform::Macos, &typed),
            Err((Field::Sounds, Refusal::WrongType("true or false".into())))
        );
    }

    #[test]
    fn a_file_that_fails_is_left_as_it_was() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "speak = \"ctrl+hyper\" # mine\n").expect("write");
        assert!(matches!(
            load(Platform::Macos, &path),
            Loaded::Unreadable(_)
        ));
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "speak = \"ctrl+hyper\" # mine\n"
        );
    }

    /// What is logged of a file that does not read is the field and the
    /// refusal; a value kept in it, or the line a parse failed on, is not.
    #[test]
    fn an_unreadable_file_is_described_without_its_text() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.toml");
        for text in [
            "sounds = \"hunter2\"\n",
            "folder = \"relative/hunter2\"\n",
            "agent = \"x\" hunter2\n",
            "microphone = { id = \"hunter2\" }\n",
        ] {
            std::fs::write(&path, text).expect("write");
            let Loaded::Unreadable(why) = load(Platform::Macos, &path) else {
                panic!("{text:?} should not read");
            };
            assert!(!why.contains("hunter2"), "{why}");
        }
    }

    /// A dotfile shared between machines: the other platform's chord is that
    /// key's default here, the rest of the file still applies, and a typo is
    /// still a refusal.
    #[test]
    fn a_chord_only_another_platform_can_watch_takes_the_default_and_the_rest_reads() {
        let doc: DocumentMut = "speak = \"fn\"\nsounds = false\n".parse().expect("toml");
        let s = check(Platform::Hyprland, &doc).expect("valid");
        assert_eq!(s.chords.speak().to_string(), "ctrl+alt");
        assert!(!s.sounds, "the rest of the file was dropped");
        let typo: DocumentMut = "speak = \"ctrl+hyper\"\n".parse().expect("toml");
        assert!(check(Platform::Hyprland, &typo).is_err());
    }

    #[test]
    fn a_write_keeps_comments_and_unknown_keys() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "# my srava\nfuture_key = 3\nsounds = true # loud\n").expect("write");
        save(Platform::Macos, &path, &Value::Sounds(false)).expect("saved");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            text.contains("# my srava") && text.contains("future_key = 3"),
            "{text}"
        );
        assert!(text.contains("sounds = false # loud"), "{text}");
    }

    #[test]
    fn a_write_over_a_file_that_does_not_read_refuses_and_leaves_it() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "speak = [unterminated").expect("write");
        assert!(matches!(
            save(Platform::Macos, &path, &Value::Sounds(false)),
            Err(Refusal::CannotSave(_))
        ));
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "speak = [unterminated"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_write_through_a_symlink_keeps_the_link_and_the_file_mode() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().expect("dir");
        let real = dir.path().join("dotfiles").join("settings.toml");
        std::fs::create_dir_all(real.parent().expect("parent")).expect("dirs");
        std::fs::write(&real, "sounds = true\n").expect("write");
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o644)).expect("mode");
        let link = dir.path().join("settings.toml");
        symlink(&real, &link).expect("link");
        save(Platform::Macos, &link, &Value::Sounds(false)).expect("saved");
        assert!(
            std::fs::symlink_metadata(&link)
                .expect("meta")
                .file_type()
                .is_symlink(),
            "the link is still a link"
        );
        assert_eq!(
            std::fs::read_to_string(&real).expect("read"),
            "sounds = false\n"
        );
        let mode = std::fs::metadata(&real).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
    }

    #[test]
    fn a_first_write_makes_the_folder_and_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("srava").join("settings.toml");
        save(Platform::Hyprland, &path, &Value::LaunchAtLogin(true)).expect("saved");
        let mut want = Settings::defaults(Platform::Hyprland);
        want.launch_at_login = true;
        assert_eq!(load(Platform::Hyprland, &path), Loaded::Read(want));
    }

    #[test]
    fn every_value_round_trips_through_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.toml");
        let p = Platform::Macos;
        let values = [
            Value::SpeakChord(Chord::parse(p, "ctrl+alt").expect("chord")),
            Value::TypeChord(Chord::parse(p, "ctrl+shift").expect("chord")),
            Value::Agent(Agent::parse("my-agent --acp").expect("a command")),
            Value::Folder(Some(Folder::new(crate::absolute("work")).expect("abs"))),
            Value::Microphone(Microphone::Named {
                id: "coreaudio:42".into(),
                name: "Desk mic".into(),
            }),
            Value::Sounds(false),
            Value::LaunchAtLogin(true),
        ];
        let mut want = Settings::defaults(p);
        for v in values {
            want = want.with(v.clone()).expect("valid");
            save(p, &path, &v).expect("saved");
        }
        assert_eq!(load(p, &path), Loaded::Read(want));
    }

    #[test]
    fn a_value_debugs_without_its_folder_or_microphone() {
        let folder = Value::Folder(Some(
            Folder::new(crate::absolute("alex/secret")).expect("abs"),
        ));
        let mic = Value::Microphone(Microphone::Named {
            id: "id42".into(),
            name: "Alex's AirPods".into(),
        });
        let shown = format!("{folder:?} {mic:?}");
        assert!(
            !shown.contains("alex") && !shown.contains("Alex") && !shown.contains("42"),
            "{shown}"
        );
    }
}
