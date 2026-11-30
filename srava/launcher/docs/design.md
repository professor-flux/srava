# Launcher — Design

Launcher is srava's process. It builds Agent Link, Session Manager,
Prompt Builder, Turn View, Settings and Surface, gives each the ports it
needs, connects them, and runs them; when a person changes a setting it
applies the change to the parts it built. It decides only what lies
between them. It uses all six ([system design](../../docs/design.md) §4).

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Launcher provides no contract to another component. It meets a person
through how srava is started.

```
directory    : Path? × Path? × Path? → Path
```

`Agent`, `Overrides` (the environment's word on the agent and folder),
`Effective` (the stored settings with the overrides laid over them) and the
stored settings are [Settings'](../../settings/docs/design.md).

| term | definition |
|---|---|
| agent | the effective agent ([Settings](../../settings/docs/design.md) §3) |
| `directory` | where a new session works: the effective folder; when none, where srava was started, unless that is the root of the disk, then the person's home |

### Configuration

`SRAVA_AGENT` and `SRAVA_CWD` are read once, each on its own, into
`Overrides`, and Launcher runs on `Effective`: Settings' `Store` reads the
file at start, with the overrides over it, and is what writes it when a
person changes a setting ([Settings](../../settings/docs/design.md) §2–§4).
Launcher hands the `Store` the file's path and never writes the file.
`SRAVA_SHOW`, `SRAVA_EXCLUDE_SELF` and `RUST_LOG` are diagnostics, read
where they are used.

| name | meaning |
|---|---|
| `SRAVA_AGENT` | overrides the saved agent for one run, as [Settings](../../settings/docs/design.md) §3 reads it; blank → logged, and the saved agent runs; a name Agent Link cannot run is the agent that runs, and it is reported `Left`, so a prompt is shown failed |
| `SRAVA_CWD` | overrides the saved folder for one run, sets `directory` above; unset or empty is none given |
| `SRAVA_SHOW` | put the windows up with sample content |
| `SRAVA_EXCLUDE_SELF` | Linux only: srava's own windows are hidden for the duration of a capture when set |
| `RUST_LOG` | the filter, never above `SILENCED` |

The chords are the effective settings'. Hyprland's own binds are
registered before each pair of chords is built, so a failed registration
ends start-up, or on a change is told to the page, rather than leave a
chord that can never fire.

- **The environment is read once, into `Overrides`, and nowhere
  else.** Pinned by `nothing_but_configuration_reads_the_environment`,
  which scans every source file for a read of the environment or of an
  operating-system directory and names the few it allows. `directory` never
  resolves to the root of the disk, pinned by
  `a_session_never_opens_in_the_root_of_the_disk`.
- **A chord Settings offers on Linux is one Hyprland binds, and no other.**
  Pinned by `hyprland_binds_exactly_the_chords_settings_offers_there`.
- **An agent name means to Settings what it means to Agent Link.** Pinned by
  `settings_and_agent_link_name_the_same_agents`.

### Test substitutes

`fakes` holds a substitute for each port Launcher connects — Agent
Link's `AgentLink`, Prompt Builder's `Prompts` and `Chord`, Turn View's
`Turns`, Session Manager's `ChosenSession`, and the screens and sounds
Launcher is given. It
answers, chooses and reports nothing on its own, makes no sound, draws
nothing and touches no device. It does not ship: every user is a
dev-dependency, and `srava` never depends on it, checked by the
manifest. It depends on the schema and the contracts it substitutes.

| port | substitute |
|---|---|
| Agent Link's `AgentLink` | `link::Link` |
| Prompt Builder's `Chord` | `chord::Chord` |
| Prompt Builder's `Prompts` | `prompts::Prompts` |
| Turn View's `Turns` | `turns::Turns` |
| Session Manager's `ChosenSession` | `chosen::Chosen` |
| `SessionsScreen`, `TurnScreen`, `QuestionScreen`, `SettingsScreen`, `Sounds` | `Recorder<Panel>`, `Recorder<Vec<Turn>>`, `Recorder<Vec<Question>>`, `Recorder<Page>`, `Recorder<Moment>` |

- **Nothing answers on its own.** A substitute that chose for a person
  would manufacture the approval Consent forbids
  ([system](../../docs/design.md) §3), and every consent test would
  pass for the wrong reason.
- **A report never deadlocks against its caller.** Pinned by
  `a_receiver_may_reach_back_into_the_line_it_was_called_from`.
- **`Turns` keeps each prompt with the session it was handed for.**
  Pinned by `a_prompt_is_kept_with_its_session`.
- **`Chosen`'s `watch` reports the current session at once, then each
  change.** Pinned by
  `watch_hears_the_current_session_at_once_then_each_change`.
- **A `Line` with nobody connected reports to nobody; with a second
  `connect`, to the last.** Pinned by
  `a_line_with_nobody_connected_reports_to_nobody` and
  `a_line_reports_to_whoever_connected_last`.
- **A `Recorder` needs nothing of what it records, and a clone records
  into the same place.** Pinned by
  `a_recorder_needs_nothing_of_what_it_records` and
  `a_clone_records_into_the_same_place`.

What no substitute can reach is checked by hand.

## 2. Guarantees

| guarantee | statement | guard |
|---|---|---|
| **Addressing** | A prompt `To::Current` — a gesture's — is handed to `Turns` with the session current when it was built, read then and never later. With none current, Launcher calls `ChosenSession.ensure` and hands the prompt on to the session it reports; when `ChosenSession.unopened` reports none can be, it hands the waiting prompt to `Turns.unsent` with why. A later prompt replaces one still waiting. A prompt `To::Session` — a message written in a conversation — is handed to that session, whichever is current, and changes nothing else. ([system](../../docs/design.md) §3) | `addressing` |
| **One srava** | A second srava started while one runs exits at once and changes nothing; the lock is released when its guard drops, even while a spawned child still holds a copy of its file. | `one_instance` |
| **Private words stay out of the log** | What a library logs of a person's words or the agent's messages never reaches the log, whatever logging is asked for; a waiting prompt's `Debug` names its size, never its words. | `silenced`, `a_prompts_debug_names_its_size_not_its_words` |
| **A panic ends srava** | A panic on any thread ends the process, so no window stays up over a system that stopped. | `panic` |
| **A setting applies while srava runs** | Each field of `Settings` that differs after a change is applied to the running parts, in `Field` order: only the fields that differ, and both chords, when both differ, built once. | `a_setting_unchanged_is_applied_to_nothing`, `two_chords_changed_together_are_built_once` |
| **A setting that cannot be applied is told to the page, and stays saved** | `Store.not_applied` is called with the field and why; the rest of the change still applies; a chord that cannot be watched leaves the old chord running. The value that failed is not applied again by choosing it again ([Settings](../../settings/docs/design.md) §4, `not_applied`): it waits for the next start, or for another value and then this one. | `a_setting_the_system_refuses_is_told_to_the_page`, `a_change_that_cannot_be_applied_is_told_to_the_page_and_the_rest_still_apply`, `a_chord_that_cannot_be_watched_leaves_the_old_one_running` |
| **A chord is swapped without a restart** | The chord replaced is stopped, one press from it arriving later reaches nobody, and one replaced twice leaves none running but the last, even when the second replace arrives while the first is stopping its chord. On Hyprland the chord is not swapped: a change only rebinds the keys, and the running chord and its portal session are neither stopped nor started. A chord swapped while it is held leaves that gesture open until the next press: the stopped chord reports nothing, not even `Lost` ([Prompt Builder](../../prompt-builder/docs/design.md) §4). | `a_new_chord_replaces_the_old_without_restart`, `a_second_replace_stops_the_first_replacement`, `a_chord_replaced_before_it_started_is_started_only_once_it_is`, `a_replace_made_while_another_is_stopping_its_chord_leaves_only_the_last_chord_running`, `a_chord_change_that_keeps_the_running_chord_does_not_stop_or_start_it` |
| **Nothing of the old agent outlives its replacement** | The old agent is stopped before the parts are connected to the new one, so its `Left` withdraws its questions while the components holding them exist; what the old link reports after `replace` reaches no component; its questions are withdrawn and none is answered on the new link; a session opens in the folder last chosen, on the new agent as on the old. | `replacing_the_agent_routes_events_only_from_the_new_link`, `replacing_the_agent_withdraws_the_old_agents_questions`, `a_new_session_after_a_folder_change_opens_there`, `a_replaced_agent_opens_sessions_in_the_folder_chosen_before_it`, `switching_stops_the_old_agent_before_the_new_one_is_connected` |
| **Sounds off means none plays** | A muted sound plays nothing, and unmuting restores it. | `a_muted_sound_plays_nothing_and_unmuting_restores_it` |
| **The count of sessions a change of agent ends is the panel last shown** | `Counted.open` is the last panel's open sessions. | `the_count_is_the_open_sessions_last_shown` |
| **The saved value is the truth about launch at login** | At start the login item is set once, and only when the system disagrees with a file that read and named it; a failure is logged and srava runs on. | `the_saved_login_choice_is_set_once_when_the_system_disagrees` |
| **Nothing but the person's word changes the login item at start** | When `Store.saved_login` is none (the file is missing, lacks the key, or does not read), the value is the default and not the person's word, and the login item is not touched. | `the_login_item_is_left_alone_unless_a_file_that_reads_names_it` |
| **Each environment override is read on its own** | A blank `SRAVA_AGENT` takes no `SRAVA_CWD` with it. | `a_blank_agent_does_not_discard_the_folder` |

## 3. Behaviour

**Imports.** `AgentLink`, and Agent Link's `Client` with its `stop`;
Settings' `Overrides`, `Effective`, `Store`, `World`, `Field`,
`Settings::changed`, `Chords`, `Microphone`, `LoginItem`, `Settings`,
`Platform` and `Folder`; `ChosenSession`, `SessionsScreen` and
`SessionManager::directory`; `Prompts` and Prompt Builder's ports, whose
`Chord` is stopped as well as started, Speech's `Cpal` with its `choose`
and `devices`, and each platform crate's adapters —
macOS's also give a system-sound player that plays any sound it is
named, Hyprland's only the gesture's own two, and its `chord::can_bind`, which tests read; `Turns`, `TurnScreen`,
`QuestionScreen`; Surface's `run`, `Surfaces`, `TurnCards`,
`SoundSurface`, `Moment`, `show_for_checking`, `Window` and, on Linux,
`WINDOW_CLASS`, and its files: the pages built into `app/dist` and
served on 5173, the generated `app/src/bindings.ts`, and the
`--wave-tick` token.

### Connecting

```
  Prompt Builder ── [ContentBlock] ──┐
                                     ▼
  Session Manager ── current ──▶ Launcher ── session × prompt ──▶ Turns
```

| from | to |
|---|---|
| `Prompts.start` | `Turns.prompt`, with the session `ChosenSession.watch` last reported; with none, `ChosenSession.ensure`, and the prompt waits for the session it opens; if `ChosenSession.unopened` reports none can be opened, `Turns.unsent` with the waiting prompt and why (Session Manager's `Unopened` read as Turn View's, variant for variant) |
| each component's `AgentLink` | the one Agent Link, shared |
| each screen port | Surface's (`Surfaces`); the sessions panel is counted on its way (`Counted`), and Settings' screen is Settings' `Store`'s, its edits queued to the `srava-settings` thread |
| the world ports | the platform's chord (swappable, `Rechord`), capture, pointer (swappable, `Repointer`), sounds (`Mute`), grants and speech, and a clock that waits on a thread of its own |
| `TurnCards.sounds` | the platform's chime for an answer, silent with the rest when sounds are off |
| `Store.watch` | each field of `Settings` that changed, applied as below |

A setting a person changes is applied to the running parts, one arm for
each field:

| field | applied by |
|---|---|
| `SpeakChord`, `TypeChord` | on macOS the platform spawns a helper for each chord, `Rechord.replace` stops the old chord and starts the new with the listener Prompt Builder gave, and `Repointer.replace` moves the pointer with it; on Hyprland only its binds are registered again, and the chord and portal session running stay; a pair that cannot be built or bound is told to the page and the old one keeps running; on macOS a chord whose helper fails to spawn fails the pair, which at start-up ends srava |
| `Agent` | the old agent is stopped, so its `Left` withdraws its questions; a new `Client` is run and `Live.replace` builds Session Manager and Turn View anew on it, and starts Prompt Builder again, whose second `start` replaces the listener ([Prompt Builder](../../prompt-builder/docs/design.md) §1); every open session ends |
| `Folder` | `Live.directory` hands Session Manager `directory`: new sessions open there, and open sessions keep theirs |
| `Microphone` | `Cpal.choose`, from the next recording |
| `Sounds` | `Mute.set`, for a gesture's two sounds and, on macOS, the answer's chime |
| `LaunchAtLogin` | `LoginItem.set`; a refusal is told to the page |

- **The wiring itself is guarded, not just the rule it carries.** Agent
  Link's one listener hands every event to Session Manager, then Turn
  View, pinned by `every_event_reaches_session_manager_and_turn_view`;
  the connections above are pinned by `addressing` throughout, edge
  cases (no agent to start, a prompt no session took, a message
  written in a conversation) included.
- **Surface's waveform ticks as often as Prompt Builder reports the
  room**, carried by the `--wave-tick` token. Pinned by
  `the_waveform_ticks_as_often_as_the_room_is_reported`.

### The Tauri app

`tauri.conf.json`, `build.rs` and `capabilities/` live in `srava`
because `generate_context!()` is expanded there: Tauri reads the app's
configuration in the crate that expands it, so it stays in the binary
while the pages it serves are Surface's. Built without the Tauri CLI,
pages come from `devUrl` and nothing is embedded, so `cargo test` and
the Rust gates need no Node; `tauri build` embeds `frontendDist`
(`../../surface/app/dist`, relative to `srava`), and runs the pages'
dev server and build in `../../surface/app`. Only CLI builds ship;
Surface's `run` refuses to start a release build made without the CLI
([Surface](../../surface/docs/design.md) §4).

- **Each window may call only its own granted command, and the bridge
  that delivers events listens for nothing, routing only its own
  window's `Told`.** Pinned by `mounted`.

### Threads

- **The main thread belongs to Surface's windowing system.** Launcher
  starts inside Surface's `run`, from its callback, and moves all other
  work off it.
- **Agent Link runs on a thread of its own**, on ACP's executor; what it
  reports arrives there, in order.
- **Settings edits run on the `srava-settings` thread, in the order they
  were queued.** The page, the tray and the folder picker only queue an
  edit; the thread saves it, lists the microphones when the page opens,
  and applies what changed to the running parts, so no wait a change
  causes (the file, the platform's helper or binds, a new agent) is the
  main thread's and two changes never overlap. Pinned by
  `an_edit_runs_on_the_settings_thread_not_the_one_that_made_it` and
  `edits_from_different_threads_run_in_the_order_they_were_queued`.
- **A component steps on the thread that reports to it**, under its own
  lock, and reports to another with no lock held. Nothing orders two
  components but what each reports.
- **Work that waits — capture, transcription, loading the speech model,
  the platform's helper — runs on a named thread of its own**, never on
  the main thread or Agent Link's. Every thread Launcher starts is
  named, pinned by `every_thread_launcher_starts_is_named`; every wait
  the clock is given fires once, and none replaces another, pinned by
  `every_wait_fires_once_and_none_replaces_another`.

### The chime

Surface decides when an answer sounds; Launcher gives which sound: on
macOS, `chime::Chime`, the `SoundSurface` handed to `TurnCards.sounds`
— the system's `Glass` at 0.55 volume, quieter than a gesture's two
sounds because it may arrive unannounced. Pinned, macOS only, by
`the_answer_sounds_unlike_either_edge_of_a_gesture`,
`the_sound_the_answer_names_exists_on_this_machine` and
`sounding_the_answer_neither_blocks_nor_panics`. On Linux there is
none: `TurnCards.sounds` is never called, which `SoundSurface`'s own
contract allows, so an answer lands silently (deferred, §4).

### Life

1. Logging starts, with private libraries silenced; a panic will end
   the process.
2. On a host with no platform crate — anything but macOS or Linux —
   srava says so and exits.
3. If another srava runs, this one exits.
4. Surface's windows are built, hidden.
5. Settings' `Store` reads the file; the other components are built and
   connected on the effective settings; the agent is started; the login
   item is made to agree with the saved value, when a file that reads names
   `launch_at_login`. Speech loads beside them, and until it has, speaking
   gives up.
6. srava runs until Surface's tray says `Quit`, applying each setting a
   person changes. If the agent cannot start, or leaves, srava stays up
   with no agent and does not start another until the person switches
   agent; a prompt made then is shown failed, since no session can be
   opened.

## 4. Open assumptions

- **A prompt waits unseen while the agent starts or opens its session.**
  An agent that never finishes starting — never `Ready`, never gone — or
  that never answers the `session/new` a prompt waits on and does not
  leave, keeps the prompt waiting, with nothing shown.
- **A chord Settings offers on macOS is taken by the macOS watcher.** No
  check holds it: the watcher's helper decides, in Swift, and nothing runs
  it against Settings' table.
- **A change of agent ends every open session, and they are not
  restored.** The person is asked first with the count
  (`Counted`), unless the environment holds the agent for the run.
- **The old agent's processes dying when it is replaced** rests on Agent
  Link killing the agent's process tree on `stop`, which it records as an
  open assumption of its own; no guard here pins that a replaced agent's
  processes are gone.
- **The old agent's answer cards stay shown as "agent gone" after a
  switch.** The agent did go; nothing removes the cards.
- **A lock that cannot be taken for a reason other than another srava lets
  two run.**
- **`start`'s two platform bodies, and the chord each builds, are each
  compiled and tested on one host only** — a change to either is checked
  by nothing on the other. What they hand to `assemble` and `apply` is
  compiled on both, and `apply` is tested on any host with stand-ins for
  the chord builder and the login item. What connects the components is
  `Live`'s and `wire`'s, tested on any host. The chime, and the
  `Muted` that silences it, are macOS-only; Linux's answer is silent
  (deferred). The whole assembly, and a chord actually swapped on a real
  machine, are otherwise checked by hand.
