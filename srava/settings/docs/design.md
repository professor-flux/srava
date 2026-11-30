# Settings — Design

Settings holds what a person chooses about how srava behaves. It checks each
value once, when it is built, so no other part handles an unchecked chord,
agent or folder. It depends on no other srava component
([system design](../../docs/design.md) §4).

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

```
Modifier    = Ctrl | Alt | Shift | Super | Fn
Chord       { modifiers : Set<Modifier> }     sole constructor Chord::new
Chords      { speak : Chord, type : Chord }   sole constructor Chords::new
CommandLine { text : NonBlank<Text> }        sole constructor CommandLine::new
Agent       = Claude | Codex | Command(CommandLine)
Folder      { path : AbsolutePath }           sole constructor Folder::new
Microphone  = SystemDefault | Named { id : Text, name : Text }
Settings    { chords : Chords, agent : Agent, folder : Folder?,
              microphone : Microphone, sounds : Bool, launch_at_login : Bool }
Field       = SpeakChord | TypeChord | Agent | Folder | Microphone | Sounds
            | LaunchAtLogin
Value       = SpeakChord(Chord) | TypeChord(Chord) | Agent(Agent)
            | Folder(Folder?) | Microphone(Microphone) | Sounds(Bool)
            | LaunchAtLogin(Bool)
Loaded      = Missing | Read(Settings) | Unreadable(Text)
Overrides   { agent : Agent?, folder : Path? }
Effective   { settings : Settings, from_env : [Field] }
Refusal     = UnknownModifier(Text) | NoModifier | NotOnThisPlatform
            | SameChords | EmptyCommand | RelativeFolder | WrongType(Text)
            | CannotSave(Text)

Chord::new         : Platform × Set<Modifier> → Chord | Refusal
Chords::new        : Chord × Chord → Chords | Refusal
CommandLine::new   : Text → CommandLine | Refusal
Agent::parse       : Text → Agent | Refusal
Folder::new        : Path → Folder | Refusal
Settings::defaults : Platform → Settings
Settings::changed  : Settings × Settings → [Field]
Settings::with     : Settings × Value → Settings | (Field, Refusal)
check      : Platform × Toml → Settings | (Field, Refusal)
load       : Platform × Path → Loaded
save       : Platform × Path × Value → () | Refusal
Overrides::read : (Name → Text?) → Overrides | (Field, Refusal)
effective  : Settings × Overrides → Effective

SettingsScreen {                       the port a page is drawn through
  start : (Edit → ()) → ()
  show  : Page → ()
}
Edit    = Set(Value) | Confirm(Value) | Open
Page    { settings : Settings, from_env : [Field], choices : Choices,
          outcome : Outcome? }
Choices { modifiers : [Modifier], chord_size : (Nat, Nat),
          microphones : [Microphone] }
Outcome = Saved(Field) | Refused(Field, Refusal) | Ask(Value, ends : Nat)
        | NotApplied(Field, Text)
World   { ends : () → Nat, microphones : () → [Microphone] }
                                       handed in with the store
LoginItem {                            the port that reaches the system
  set     : Bool → () | Text
  enabled : () → Bool | Text
}

Store::new       : Platform × Path? × Overrides × SettingsScreen × World
                   → Store
Store::effective : () → Effective
Store::saved_login : () → Bool?
Store::watch     : (Effective → ()) → ()
Store::not_applied : Field × Text → ()
```

In code the second chord's field is `write`, since `type` is a keyword; a
person sees it as "type".

| term | definition |
|---|---|
| `Platform` | `Macos` or `Hyprland`; the build's own is `Platform::current`, none on any other OS |
| `Chord` | the modifiers held together; written `ctrl+alt`, in the fixed order `ctrl alt shift super fn`, so `shift+fn`, never `fn+shift` |
| `Agent` | `claude` or empty is `Claude`, `codex` is `Codex`, any other non-blank text is a `Command` that speaks ACP on its standard streams |
| `Folder` | where a new session works; its existence is not checked, since a folder can vanish after saving |
| `Microphone` | the system default, or a device by its id, with the name shown to people |
| `changed` | the fields whose values differ, in `Field` order |
| `LoginItem` | whether srava starts at login, through the operating system; Settings defines the port and never calls it |
| `Value` | one setting with the value chosen; `Value::field` names it |

`LoginItem` is defined here because a port belongs to the component depended
on: the parts on either side of it depend on Settings and not on each other.

What a platform can watch. `Chord::new` consults this closed table:

| platform | allowed | why |
|---|---|---|
| macOS | 1–4 of `Ctrl Alt Shift Super Fn` | any modifier set of the five, `fn` included |
| Linux (Hyprland) | exactly 2 of `Ctrl Alt Shift Super` | only pairs are offered; a bare-modifier pair is the one shape whose binding is known to work |

A chord the table allows is one the platform's own watcher takes; that is
held on Linux by a check in the binary
([Launcher](../../launcher/docs/design.md) §4) and is open on macOS (§6).

The two chords must differ. One may hold all of the other's modifiers (the
macOS defaults `fn` and `shift+fn` do): Settings keeps both as chosen, and
which of two nested chords is meant when both are held is decided by
whatever watches them, not here.

Defaults:

| setting | macOS | Linux |
|---|---|---|
| speak | `fn` | `ctrl+alt` |
| type | `shift+fn` | `ctrl+shift` |
| agent | `Claude` | `Claude` |
| folder | none | none |
| microphone | `SystemDefault` | `SystemDefault` |
| sounds | on | on |
| launch at login | off | off |

## 2. The file

The file is `srava/settings.toml` under the operating system's per-user
configuration directory (`dirs::config_dir`). Settings is given the path and
never chooses it; with no configuration directory it is given none, and
every change is refused (§4).

| key | TOML | absent means |
|---|---|---|
| `speak`, `type` | string, `"ctrl+alt"` | the platform default |
| `agent` | string, as `Agent::parse` reads it | `claude` |
| `folder` | string, an absolute path | none |
| `microphone` | `"default"` or `{ id, name }` | `"default"` |
| `sounds` | bool | on |
| `launch_at_login` | bool | off |

`check` reads a parsed file whole. A key of the wrong TOML type is refused
as `WrongType` against its field; two equal chords are reported against
`TypeChord`. A chord that names a modifier or a count only another platform
can watch (`speak = "fn"` read on Linux) is that key's default here, logged
by field name, so a file kept in dotfiles for two machines still reads; a
word that is no modifier at all is refused, and its refusal quotes that one
word.

`load` never touches the file. Its `Unreadable` text names the field and
the refusal, or a parse error's message, and never a value kept in the file
or the line a parse failed on.

`save` sets only the key of its `Value` (`Folder(None)` removes `folder`),
first refuses a file that no longer parses or fails `check` (a hand edit
since it was read), makes the folder when missing, and writes a temporary
file beside the target and renames it over, so a reader sees the old file or
the new one (structural: `tempfile`'s `persist` is a rename). A path that is
a link is followed: the file it points to is written and the link stays; an
existing file keeps its mode.

| case | outcome |
|---|---|
| file missing | `Loaded::Missing`; defaults apply |
| not TOML, or fails `check` | `Loaded::Unreadable(why)`; the reason is logged, srava runs on the defaults, and the file is never overwritten: `Store` refuses every change for the rest of the run (§4) |
| `save` over a file that does not parse or fails `check` | `CannotSave`; file untouched |
| the folder cannot be made, or any I/O failure on `save` | `CannotSave(why)`; file untouched |

## 3. Precedence

For one run the environment beats the file, and the file beats the default
(a missing key is the default, §2). `Overrides::read` takes `SRAVA_AGENT`
and `SRAVA_CWD` through the function it is given, so it reads no environment
itself; an empty value is one not given, and a blank `SRAVA_AGENT` is
refused against `Field::Agent`. `SRAVA_CWD` stays a plain path: a relative
one keeps the meaning it has for the process, so `Effective.settings.folder`
is none for it; the path stays in `Overrides.folder`. `from_env` lists the
fields the environment set, in `Field` order. An override is never saved.

## 4. The store

`Store` holds the stored settings and the `Effective` they make with the
overrides. `new` loads the file itself, once. A file that is `Unreadable` is
logged (the reason, never the contents), the defaults apply, and the store
keeps that fact for the rest of the run: every change is refused, and fixing
or removing the file takes effect at the next start. `saved_login` is the
stored `launch_at_login` only when a file that reads named that key at start;
it is none for a file not there yet, a file without the key, a file that does
not read, and no path, because that value is the default and not the
person's word. `new` starts the screen with a callback that holds the store
weakly, so the screen does not keep it alive.

| edit | outcome |
|---|---|
| `Open` | a fresh `Page`, microphones listed now, no outcome; any other page reuses that list |
| `Set(Agent(a))`, `a` differs from the running agent, the environment does not hold the agent, and `ends` is above 0 | `Ask(value, ends)`; nothing saved, nobody told |
| `Set(v)` otherwise, or `Confirm(v)` | checked, saved, then `Saved(field)`; watchers hear the new `Effective` only if it differs from the old one |
| a change that fails `Settings::with`, or a failed `save` | `Refused(field, why)`; the file and the settings are as they were |
| any change with no path (no config directory) | `Refused(field, CannotSave("no place to keep settings"))` |
| any change while the file does not read | `Refused(field, CannotSave("the file does not read; fix or remove it"))`; the file is untouched |
| `not_applied(field, why)` | `NotApplied(field, why)`; the saved value stays. Choosing the same value again is `Saved` and tells no watcher, so it is applied at the next start, or once another value has been chosen and this one again |

Each `Edit` gets exactly one page. A field the environment holds is saved and
not applied in this run: `effective` does not move, no watcher runs, and the
page lists it in `from_env`. `choices` come from the platform's table
(§1). No lock is held while the screen or a watcher runs. A watcher is
handed the `Effective` as it is when that watcher is told, so two saves
announced out of order still leave every watcher on the latest.

## 5. Guarantees

| property | guard |
|---|---|
| a chord this platform cannot watch cannot be built | `a_chord_outside_the_platform_table_is_refused` |
| a chord is read in any order and case and written in the fixed order | `a_chord_is_read_in_any_order_and_case_and_written_in_the_fixed_one` |
| the two chords never match, but may nest | `equal_chords_are_refused`, `one_chord_may_hold_the_others_modifiers` |
| the defaults are watchable and differ | `the_defaults_are_fn_on_macos_and_ctrl_pairs_on_linux` |
| the Linux chord table is what the Hyprland part binds | held by the binary that sees both ([Launcher](../../launcher/docs/design.md) §4) |
| an agent is named as srava names it | `an_agent_is_named_as_srava_agent_names_it` |
| an agent name means to Settings what it means to whatever runs it | held by the binary that sees both ([Launcher](../../launcher/docs/design.md) §4) |
| a blank command cannot be built | `a_blank_command_cannot_be_built` |
| a folder is absolute | `a_relative_folder_is_refused` |
| a device name never reaches a `Debug` or a log | `a_microphone_debugs_without_its_name` |
| a folder path never reaches a `Debug` or a log | `a_folder_debugs_without_its_path` |
| an agent command never reaches a `Debug` or a log | `an_agent_command_debugs_without_its_command` |
| a change names exactly the fields that differ | `changed_names_exactly_the_fields_that_differ` |
| a missing key takes the default and a bad one is named | `a_missing_key_takes_the_default_and_a_bad_one_is_refused_by_name` |
| a file that fails is never overwritten by reading it | `a_file_that_fails_is_left_as_it_was` |
| what is logged of a file that does not read is never its text | `an_unreadable_file_is_described_without_its_text` |
| a file that fails `check` is never written over by a change | `a_change_over_a_file_that_fails_check_is_refused_and_leaves_it` |
| the login choice is the person's only when a file that reads names it | `the_login_choice_is_the_persons_only_when_a_file_that_reads_names_it` |
| an agent change that would end no session is saved without asking | `an_agent_change_that_ends_no_session_is_saved_without_asking` |
| a chord only another platform can watch is that key's default here, and the rest of the file reads | `a_chord_only_another_platform_can_watch_takes_the_default_and_the_rest_reads` |
| a file that goes bad while srava runs is not written into | `a_file_that_goes_bad_while_srava_runs_is_not_written_into` |
| a key of the wrong TOML type is named as such, not as a save failure | `a_missing_key_takes_the_default_and_a_bad_one_is_refused_by_name` |
| a write through a link keeps the link and the file's mode | `a_write_through_a_symlink_keeps_the_link_and_the_file_mode` |
| a write keeps a person's comments and unknown keys | `a_write_keeps_comments_and_unknown_keys` |
| a write never replaces a file that does not read | `a_write_over_a_file_that_does_not_read_refuses_and_leaves_it` |
| a first write makes the folder and the file | `a_first_write_makes_the_folder_and_the_file` |
| every value survives a write and a read | `every_value_round_trips_through_the_file` |
| a value's `Debug` hides its folder and device name | `a_value_debugs_without_its_folder_or_microphone` |
| the environment beats the file beats the default | `the_environment_beats_the_file_beats_the_default` |
| no agent named is `Claude` | `the_agent_is_claude_when_none_is_named` |
| an absolute `SRAVA_CWD` replaces the saved folder and is listed in `from_env` | `an_absolute_folder_from_the_environment_replaces_the_saved_one` |
| a relative `SRAVA_CWD` is no setting | `a_relative_folder_is_kept_by_the_overrides_and_is_no_setting` |
| a blank `SRAVA_AGENT` is refused against the agent | `a_blank_agent_is_refused_as_the_agent` |
| the overrides' `Debug` hides the folder | `the_overrides_debug_hides_the_folder` |
| a refused change writes nothing | `a_refused_change_writes_nothing` |
| a change is saved before it is announced | `a_change_is_saved_before_it_is_announced` |
| a different agent asks before it is saved | `an_agent_change_asks_before_ending_sessions` |
| the agent already running asks nothing and tells nobody | `choosing_the_agent_already_running_asks_nothing` |
| each edit, `Set`, `Confirm`, `Open` or refused, answers with one page | `each_edit_answers_with_one_outcome` |
| opening the page lists the microphones then | `opening_the_page_lists_the_microphones_now` |
| an edit does not list them again | `the_microphones_are_listed_when_the_page_opens_and_not_after_each_edit` |
| every watcher ends on the latest settings | `a_watcher_told_of_an_older_save_after_a_newer_one_still_ends_on_the_latest` |
| no lock is held while a watcher runs | `a_watcher_told_of_an_older_save_after_a_newer_one_still_ends_on_the_latest` (a save made from inside a watcher would wait on itself) |
| no lock is held while the screen shows a page | `a_screen_shown_a_page_may_ask_the_store_while_it_is_shown` |
| the screen does not keep the store alive | `the_screen_does_not_keep_the_store_alive` |
| an overridden field is saved, not applied, and tells nobody | `an_overridden_field_is_saved_but_not_applied_this_run` |
| a failed apply keeps the saved value and says why | `a_failed_apply_keeps_the_saved_value_and_says_why` |
| with no config directory every change is refused | `with_nowhere_to_keep_settings_every_change_is_refused` |
| the page offers only chords this platform can watch | `the_page_offers_only_chords_this_platform_can_watch` |

## 6. Open assumptions

- **Every Linux is taken to be Hyprland.** `Platform::current` has no other
  Linux table, so a session on another compositor offers chords it may not
  watch.
- **The macOS chord table is unchecked against the macOS watcher.** The
  watcher's helper decides what it accepts, in Swift, and no check runs it
  against this table; the table is taken from the helper's vocabulary by
  review.
- **A hand edit landing between `save`'s re-read and its rename is lost.**
  The re-read narrows the window and does not close it.
