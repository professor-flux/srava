# Prompt Builder — Design

Prompt Builder builds a prompt from what a person does while holding a
chord: the words they say, or type after letting go; every screen as it
was when the chord went down; and what they pointed at. A person may also
write to the agent with no chord, in a conversation they are reading: that
prompt is the words alone. It uses no other
component ([system design](../../docs/design.md) §4); what it builds is in ACP's
own types.

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Prompt Builder provides `Prompts`. It owns the ports it is given: those
that meet the world, and those that meet a person.

### Provided

```
Prompts { start : (Prompt → ()) → () }

Prompt  { to : To, blocks : [ContentBlock] }
To      = Current | Session(SessionId)
```

| term | definition |
|---|---|
| `To` | the session a prompt is for: `Current`, whichever is current when it is handed on, for a gesture, made anywhere on the screen; `Session`, the one a message was written in |

- **A prompt is the words, every screen, and what was pointed at**: the
  words as text; each screen as an image; what was drawn over — one or
  several marks, each the region it covers and that region cut out — the
  pointer, the frontmost window and what was under the pointer as text.
  Several marks carry per-mark speech: what was said while drawing each.
- **Each region cut out says which mark it is**, as
  `_meta: { "srava": { "mark": n } }` on its image (from 1, in the order
  drawn), so a screen showing the prompt again can tell a mark from a
  screen; `mark_of` reads it back. `_meta` is where ACP lets a type
  carry custom information
  ([extensibility](https://agentclientprotocol.com/protocol/extensibility)),
  and its schema's `Meta` says an implementation must not make
  assumptions about the values there: an agent may ignore the mark.
- **A message written in a conversation is its words alone**, for the
  session it was written in: no screen is captured for it and nothing was
  pointed at.
- **A prompt built before `start` is held**, and handed on, in the order
  sealed, once `start` is called.
- **A second `start` replaces the listener**: a prompt sealed after it
  reaches only the new one.

### The world

```
Chord    { start : (Press → ()) → ()   stop : () → () }
Capture  { take  : (Taken → ()) → ()
           crop  : Image × Region × (Image? → ()) → () }
Speech   { start : (Heard → ()) → ()   stop : () → () }
Pointer  { watch : (Point → ()) → ()   stop : () → () }
Clock    { after : Duration × (() → ()) → () }
Grants   { open  : Permission → () }

Press      = Down(Source, Point) | Up | Cancel | Lost
Source     = Spoken | Written
Taken      = Ready(Snapshot) | Refused | Unavailable
Snapshot   { screens : [Screen]⁺, pointer : Point,
             window : Window?, under : Referent? }
Screen     { frame : Rect, image : Image }
Heard      = Words(Text) | Final(Text?) | GaveUp | Level(Loudness)
Permission = Capture | Chord
```

| term | definition |
|---|---|
| `Press` | the chord's edges; `Down` carries where the pointer was. `Cancel`: another key joined it. `Lost`: the chord can no longer be watched |
| `Source` | how the person asks, fixed when the chord goes down: aloud while holding it, or typed after letting go |
| `Snapshot` | every screen as it was when the chord went down, the pointer's screen first, with the frontmost window and what was under the pointer |
| `Words` | everything heard so far, whole; each replaces the last |
| `Final` | the last words: nothing more will be heard |
| `crop` | the part of a screen that one mark was drawn over, cut out; one crop per mark |
| `Permission` | what the system must grant for srava to see the screens, or the chord |

### A person

```
ListeningScreen  { show  : Listening → () }
TypingScreen     { start : (Typed → ()) → ()   show : Field → () }
ChatScreen       { start : (Chat → ()) → () }
PointingScreen   { show  : Drawing → () }
PermissionScreen { start : (Grant → ()) → ()   show : [Permission] → () }
Sounds           { play  : Moment → () }

Listening = Hidden
          | Open { words : Text?, level : Loudness, near : Point }
          | Ended { words : Text?, near : Point }
          | Heard { words : Text, near : Point }
          | NothingSaid { near : Point }
          | NotSent { near : Point }
          | Stopped { why : Stopped, near : Point }
Stopped   = Unavailable | GaveUp | Cancelled
Typed     = Changed(Text) | Sent(Text) | GaveUp
Field     = Closed | Open(Text)
Drawing   = Hidden | Over(Screen, [Stroke])
Grant     = OpenSettings(Permission)
Moment    = Armed | Sealed
Chat      { session : SessionId, text : Text }
```

| term | definition |
|---|---|
| `Listening` | what the person is told about being heard. `Open`: being heard now, with the words so far and how loud. `Ended`: the chord let go, or `Final` arrived early while still armed — the microphone has stopped, but nothing is decided yet. `Heard`: the words sent, for a moment. `NothingSaid`: nothing was heard, so nothing was sent. `NotSent`: the last words never came, so nothing was sent. `Stopped`: the gesture ended another way — the capture could not be made, speech gave up while the chord was held, or another chord took over — and nothing was sent |
| `near` | where the pointer was when the chord went down; the panel is drawn beside it |
| `Typed` | what the person did in the field: changed it, sent it, or gave up |
| `Field` | the typing field, and what is in it |
| `ChatScreen` | where a person writes to the agent with no chord; each `Chat` is one message sent, and the session whose conversation it was written in |
| `Drawing` | what the person has drawn by moving the pointer while holding the chord, over the screen it is drawn on |
| `Stroke` | one unbroken line of that drawing, in the capture's pixels |
| `[Permission]` | what srava lacks to build a prompt; empty is nothing lacking |
| `OpenSettings` | the person asks to be taken to where it is granted, in the operating system's settings (not srava's own) |
| `Moment` | a sound: the moment is taken (`Armed`), the prompt is sent (`Sealed`) |

- **`show` is given the whole value on every change**, so what is on the
  screen depends only on what has happened.
- **The pointing screen takes no click.** Every click passes through to
  what is under it, so pointing never acts on the screen pointed at.
- **The listening panel is shown only for a spoken gesture, the field
  only for a written one.**
- **A permission is lacking until it is seen working**: `Capture` from
  `Refused` until the next `Ready`, `Chord` from `Lost` until the next
  press. The screen may put the card away; the permission stays lacking
  until then.
- **`TypingScreen.start` is given a new listener on each written press**;
  what a field reports reaches only the gesture it was opened for.

## 2. Guarantees

| guarantee | statement | guard |
|---|---|---|
| **One moment** | Every screen in a prompt is as it was when its chord went down; nothing captured for one gesture reaches another. | `moment` |
| **The chord means now** | A press abandons any gesture in flight and starts another; `Cancel`, `GaveUp` and a spoken chord released before its capture lands abandon it. | `chord` |
| **Nothing empty is sent** | A prompt from the chord is built only with words and a capture; a message from the chat only with words. Silence, a refused capture and an abandoned gesture send nothing, and the person is told which. | `sealed` |
| **Told while heard** | `Listening` is `Open` while the microphone gathers; `Ended` from the release, or already from an early `Final` while still armed, until the last words are resolved — so a person always sees whether they are heard. | `heard` |
| **Only what the person gave** | A prompt carries the person's words, screens and pointing, and nothing that asks the agent to behave differently. Serves the governing rule ([system](../../docs/design.md) §2). | `nothing_added` |
| **Inside the capture** | A pointer or drawing outside the capture it belongs to is never sent; a drawing that leaves it keeps its last good shape. | `in_capture` |
| **Deterministic** | The same presses, captures, words and pointer moves build the same prompt. | `determinism` |
| **Addressed as written** | A message from the chat is `To` the session it was written in; a gesture's prompt is `To::Current`. Serves addressing ([system](../../docs/design.md) §2). | `addressing` |
| **One listener** | A second `start` replaces the listener, so a prompt sealed after it reaches only the new one; a prompt built before the first `start` is held and handed on in the order sealed. | `a_second_start_replaces_the_listener`, `sealed_prompts_held_before_start_leave_in_the_order_sealed` |
| **A mark says which it is** | Each region cut out carries its mark's number in `_meta`, from 1 in the order drawn, and no screen carries one; `mark_of` reads back exactly what the prompt wrote. | `marked` |

**Speech.** The cadence and the accumulation are `utterance`'s alone,
over a `Microphone` and a `Transcriber` it defines with no device
behind them ([conventions.md](conventions.md), Speech).

| property | guard |
|---|---|
| every `Words` is cumulative, and only words | `every_transcription_is_given_the_whole_buffer`, `a_pass_that_heard_nothing_reports_no_words` |
| `stop` reports, never discards | `sealed_stopping_reports_a_final_rather_than_discarding`, `sealed_silence_still_reports_a_final_with_no_words` |
| nothing gathered before `start` | `nothing_is_recorded_until_a_gesture_opens_one` |
| no audio crosses gestures; a new start ends the last | `moment_a_new_start_hears_nothing_the_last_one_heard`, `moment_a_new_start_ends_the_last_session` |
| the longest utterance ends itself | `heard_the_longest_utterance_ends_itself_with_a_final` |
| a stopped gesture never opens the device | `a_stopped_gesture_never_opens_the_microphone`, `a_gesture_stopped_before_the_device_ends_with_a_final_and_no_words` |
| a failure ends the gesture rather than hanging | `chord_a_refused_microphone_gives_up_rather_than_hanging`, `chord_a_missing_model_gives_up`, `chord_a_deferred_source_gives_up_until_its_model_arrives` |
| a failed last pass gives up | `chord_a_failed_last_pass_gives_up` |
| no lock is held while speech reports | `a_deferred_source_reports_with_no_lock_held` |
| peak-hold | `the_loudest_buffer_since_the_last_take_is_what_is_taken`, `the_rooms_loudness_is_reported_while_the_microphone_is_open`, `no_loudness_is_reported_once_the_source_stops` |
| words never in `Debug` | `debug_never_prints_what_was_said`; hand-written `Debug` on `Spoken`, `Deferred` |
| no native code | the manifest: `srava-prompt-builder`, `thiserror`, `tracing` only |

**The microphone and the model.** `speech` reaches `cpal` and
whisper.cpp behind `utterance`'s traits. Its model, `ggml-base.en.bin`
(141 MiB), is fetched on first use and verified by size and digest;
only its size is checked again on later launches.

| property | guard |
|---|---|
| a download is accepted only at the published size and digest | `a_truncated_download_is_refused`, `a_file_longer_than_the_model_is_refused`, `a_file_of_the_right_size_but_the_wrong_content_is_refused`, `a_file_matching_its_criteria_is_accepted` |
| the criteria applied are the model's own | `the_model_is_verified_against_its_own_published_size`, `the_model_is_verified_against_its_own_published_digest` |
| no partial or refused file is left where a run would load it | `a_matching_download_is_stored_and_leaves_nothing_beside_it`, `a_download_that_does_not_match_leaves_nothing_behind`, `an_abandoned_partial_download_is_cleared` |
| the model lives in srava's own cache directory | `the_model_lives_under_a_cache_directory_named_for_srava` |
| a missing or corrupt model is reported, not panicked on | `a_missing_model_is_reported_rather_than_panicking`, `a_file_that_is_not_a_model_is_corrupt_rather_than_missing` |
| asides are not words; words are untouched | `the_models_own_asides_are_not_a_persons_words`, `an_aside_goes_from_anywhere_in_the_line`, `what_was_said_is_left_alone`, `an_unbalanced_bracket_is_survivable` |
| whisper gets mono 16 kHz | `stereo_becomes_mono_by_averaging_the_channels`, `a_higher_rate_is_decimated_to_sixteen_kilohertz`, `sixteen_kilohertz_mono_is_left_alone` |
| the chosen microphone (`Cpal::choose`, by `cpal` device id) is kept for the next `open`; one that is gone falls back to the system default, said without its id or name; a device never shows its id or name in `Debug` | `a_choice_is_kept_for_the_next_open` (that `open` reads it rests on review), `a_missing_chosen_device_falls_back_to_the_default`, `a_device_debugs_without_its_name` |
| the offset a device settles onto never reaches whisper; the voice's formants lose under half a decibel | `the_offset_left_after_a_pinned_start_never_reaches_whisper`, `speech_passes_the_offset_filter_within_half_a_decibel` |
| an input turned up until it clips is told apart from a device settling in its first half second and from a loud syllable | `a_microphone_clipping_throughout_is_too_loud`, `the_start_pinned_at_full_scale_is_not_too_loud`, `a_settling_start_that_is_not_one_unbroken_run_is_not_too_loud`, `a_peak_touching_full_scale_now_and_then_is_not_too_loud` |
| the callback never waits | structural: `rtrb` and an atomic `Peak`, no lock in the callback |
| a microphone hears; transcription is right | by hand |

**The platform.** macOS reaches the chord, the pointer and the capture
through a Swift helper process, one exit code per outcome
([conventions.md](conventions.md), Platform); the sounds are played
directly, by `afplay`.

**Nested chords: the larger wins.** On macOS each chord has a helper that
reports `down` while the flags held include all of its modifiers, so `fn`
(speak) is also "held" while `shift+fn` (type) is. When one chord's modifiers
are all within another's, the smaller chord's `Down` is held back for a
settle window (80 ms: over the spread between two keys meant as one chord,
under the lag a person feels before the microphone opens). A `Down` of the
larger chord inside the window drops the held `Down` and the smaller chord's
later `Up`, so only the larger gesture happens; an `Up` inside the window
sends the `Down` and the `Up` together, so a short press is still a press;
otherwise the `Down` goes when the window ends. Once a chord's `Down` has
gone on, a `Down` of a chord it nests with, either way round, is ignored with
its `Up`: a gesture in flight is never abandoned for the other chord.
Chords that do not nest are never held back. The arbitration is a pure state
machine over edges and time, run on the thread that merges the chords.

| property | guard |
|---|---|
| one conversion, floored, inside the capture | `in_capture_a_fractional_pointer_is_floored_rather_than_rounded`, `in_capture_a_pointer_against_a_far_edge_stays_on_its_display`, `in_capture_a_display_left_of_the_origin_floors_downwards`, `in_capture_a_displays_far_edge_belongs_to_its_neighbour`, `in_capture_a_window_keeps_the_desktops_own_coordinates`, `in_capture_a_referent_stays_inside_the_capture`, `in_capture_a_pointer_on_the_far_edge_is_placed_on_the_last_pixel`; `Snapshot::new` refuses the rest |
| the pointer's screen first, every screen carried | `the_pointers_display_comes_first`, `every_display_is_carried_even_when_the_pointer_is_on_one` |
| momentary layouts are reported, not guessed | `a_pointer_on_no_display_is_reported_rather_than_guessed`, `no_displays_is_reported_rather_than_guessed` |
| 2 means a grant, and both languages agree | `refused_is_the_code_the_helper_exits_with`; on macOS `sealed_a_missing_display_is_unavailable_rather_than_refused`, `an_unknown_subcommand_fails_rather_than_exiting_cleanly` |
| exit 2 alone is `Refused` | `sealed_exit_two_is_refused_and_any_other_failure_unavailable` |
| printer and parser agree | `the_helpers_geometry_parses_as_it_is_printed`; on macOS `the_helpers_geometry_parses_into_the_type_that_reads_it`, `in_capture_a_real_capture_is_a_png_of_the_size_it_reports` |
| several chords reach Prompt Builder as one | `several_chords_reach_the_core_as_one`, `a_cancel_passes_only_from_the_chord_that_was_pressed`, `a_chord_lost_under_another_waits_for_its_release`, `several_chords_are_passed_on_in_the_order_they_arrive`, `a_chord_reported_from_inside_a_report_does_not_wait_on_the_gate` |
| the larger of two nested chords wins, and chords that do not nest never wait | `a_press_that_grows_into_the_larger_chord_fires_only_it`, `the_smaller_chord_alone_fires_after_the_settle_window`, `a_short_press_of_the_smaller_chord_still_counts`, `pressing_shift_before_fn_fires_only_the_larger_chord`, `a_committed_smaller_chord_ignores_the_larger_one_joining_it`, `chords_that_do_not_nest_fire_at_once`, `the_gate_thread_wakes_by_itself_to_release_a_held_press` |
| a chord nobody can read is lost | `a_chord_whose_reader_cannot_start_is_lost`, `an_abandoned_chord_leaves_no_helper_running` |
| a stopped pointer reports nothing | `stopping_the_pointer_stops_its_reports` |
| a stopped chord reports nothing more, not even `Lost` | `a_stopped_chord_reports_nothing_more_not_even_lost` |
| the wire: edges in order, nothing guessed | `edges_on_the_pipe_arrive_in_order`, `anything_else_is_ignored_rather_than_guessed`, `a_position_that_is_not_two_numbers_is_not_a_position` |
| no helper wait is unbounded | `a_wedged_helper_is_killed_rather_than_waited_on`, `a_capture_sized_payload_does_not_deadlock`, `a_large_payload_on_both_pipes_does_not_deadlock`, `a_helper_that_outlives_its_pipe_is_reaped`, `a_pipe_held_open_past_the_helpers_exit_is_not_waited_on`, `the_drain_after_exit_waits_once_for_both_pipes` |
| a crop is the PNG the helper wrote, or none | `a_crop_is_the_png_the_helper_wrote`, `an_answer_that_is_not_a_png_is_no_crop` |
| a gesture's two moments sound differently, and sounding never blocks | `each_moment_has_a_sound_of_its_own`, `sounding_a_moment_neither_blocks_nor_panics`; on macOS `the_sounds_the_moments_name_exist_on_this_machine` |
| a finished sound is reaped by the next | `a_finished_sound_is_reaped_when_the_next_starts`, `a_sound_that_cannot_start_leaves_the_rest_alone` |
| a window title never in `Debug` | `a_window_debugs_without_its_title` |
| where a person pointed never in `Debug` or a log | `a_point_debugs_without_where_it_is`, `a_snapshot_and_a_press_debug_without_where_the_pointer_was`, `a_pointer_debugs_without_where_it_was`, `a_helper_run_is_logged_by_its_subcommand_alone` |
| the capture's instant is its first act | structural: `now()` is the first statement of `snapshot`, which `take` moves to its own thread to run |
| srava's windows left out of the capture, the tap, the sounds | by hand |

**Hyprland.** Reaches the chord through the XDG `GlobalShortcuts`
portal, the pointer and the capture through `hyprctl`/`grim`, and the
sounds through `pw-play`; no chime, no grants pane, and no
`Refused` — capturing a Wayland output needs no grant a person can be
sent to give ([conventions.md](conventions.md), Platform).

| property | guard |
|---|---|
| no coordinate flip: Hyprland's convention is already `DisplayPoints`'s | `at_scale_one_a_pointer_lands_on_the_same_pixel_of_its_capture` |
| a scaled monitor is measured in logical pixels, as the pointer is | `a_scaled_monitor_holds_only_the_pointers_within_its_logical_extent`, `at_scale_two_a_pointer_lands_on_twice_its_logical_offset` |
| a monitor turned a quarter is measured turned | `a_monitor_turned_a_quarter_is_as_tall_as_it_is_wide_unturned` |
| the pointer's monitor first, reported not guessed when it is on none | `the_pointers_monitor_comes_first`, `a_pointer_on_neither_monitor_is_reported_not_guessed` |
| a referent stays inside the capture | `a_referent_near_an_edge_is_clamped_into_the_capture` |
| Hyprland's JSON parses even with fields this crate ignores | `monitors_json_parses`, `activewindow_json_with_extra_fields_still_parses` |
| every `hyprctl` call fails closed, never hangs, without a live Hyprland | `without_hyprland_signature_every_call_fails_closed_not_by_hanging`; that `run` asks it first rests on review |
| a request Hyprland refuses is a failure, though `hyprctl` exits successfully | `a_request_hyprland_refuses_is_a_failure_though_hyprctl_exits_ok`, `a_batch_fails_when_any_dispatch_is_refused` |
| nothing focused is no window, not an error | `activewindow_of_nothing_focused_parses_as_none` |
| srava's own windows are matched by class alone | `srava_windows_are_matched_by_class_alone`, `no_srava_windows_is_an_empty_list_not_an_error` |
| a real capture on a live Hyprland+`grim` host returns `Ready` | `a_real_capture_on_this_host_returns_ready` (`#[ignore]`d; run by hand on a machine with both) |
| the capture's instant is its first act | structural: `Instant::from_millis(now_ms())` is the first statement of `take`, before the thread is spawned |
| a pointer's own position, and a window's title, never in `Debug` | by hand: `CursorPos`, `ActiveWindow`'s manual `Debug` impls |
| `SRAVA_EXCLUDE_SELF` actually removes srava's windows from a live capture | none: an open assumption (§4) |
| the three shortcuts reach Prompt Builder as one, one held at a time | `a_press_and_release_of_the_same_chord_is_down_then_up`, `a_cancel_passes_only_from_the_chord_that_was_pressed`, `a_cancel_while_held_ends_it`, `pressing_a_second_chord_while_one_is_held_is_ignored` |
| a shortcut id round-trips through its bare string, never the `APP_ID`-prefixed form | `shortcut_ids_round_trip_through_their_bare_string` |
| any exit from the portal session — error or a clean end — emits `Press::Lost` exactly once, never leaving a hold waiting forever | `any_end_of_the_portal_session_is_lost` |
| a stopped portal session reports nothing more, not even `Lost` | `a_stopped_portal_session_reports_nothing_more`; the loop watching the portal ends on the stop flag even when the portal is silent: `stopping_the_chord_ends_the_loop_that_is_watching_the_portal` |
| a chord is two different modifiers of `ctrl alt shift super`, bound in both orders; `chord::can_bind` answers whether one is, with no compositor | `a_chord_pair_is_bound_in_both_orders`, `a_chord_that_is_not_two_modifiers_is_refused` |
| a changed chord leaves none of srava's old binds, and never one of a person's | `a_restart_with_new_chords_unbinds_every_old_bind_of_sravas`, `a_stale_bind_shared_with_a_person_is_left_alone` |
| a chord change that fails part-way binds the chords last registered again, so the old chord keeps firing (best effort: the put-back can fail too, and is logged) | `a_chord_change_that_fails_part_way_binds_the_previous_chords_again`, `a_chord_change_that_succeeds_is_the_one_put_back_next_time` |
| srava's binds are made non-consuming, the cancel ignoring modifiers, never stacked across starts | `a_first_start_binds_the_chord_non_consuming_and_a_cancel_that_ignores_modifiers`, `a_restart_replaces_sravas_own_binds_instead_of_stacking_them` |
| a combination carrying a person's own bind is never unbound | `a_persons_own_bind_is_never_unbound` |
| `srava-held` is entered on a press, left on a release or cancel, never switched on `Lost` | `the_held_submap_is_entered_on_a_press_and_left_when_it_ends`; that `tell` switches it before telling the press rests on review |
| a stop then a watch never leaves two threads polling | `a_watch_right_after_a_stop_never_leaves_the_old_thread_polling` |
| the portal binds and streams real edges on a live Hyprland+portal host; `bindn` passes a key through; a key pressed during a hold cancels it | checked by hand on Hyprland 0.56.2 (both chords, a cancel; ctrl+shift+C and ctrl+shift+T reach their apps); no automated guard |

## 3. Behaviour

**Imports.** ACP's schema, v1. No other component.

| when | Prompt Builder |
|---|---|
| `Down(Spoken)` | takes the moment; starts `Speech`; shows `Open`; plays `Armed` |
| `Down(Written)` | takes the moment; plays `Armed` |
| `Up`, spoken, before `Ready` | abandons; shows `NotSent` a moment if words were heard |
| `Ready` | watches `Pointer`, drawing over the pointer's screen; words heard before it are kept |
| `Ready` after an early `Final` | builds the prompt at once and hands it on, as `Final` with words while held does; the pointer is never watched |
| `Refused` | shows the permission lacking; nothing is sent |
| `Unavailable`, spoken | shows why (`Stopped`) a moment; nothing is sent |
| `Unavailable`, written | keeps the field open with the words typed so far, since they needed no screen |
| `Words`, `Level` | shows them in `Open` |
| a pointer move while held | adds to the drawing with a monotonic tick; a pause longer than `MARK_GAP` (400 ms) begins a new stroke — whether the pointer left the screen or stayed on it — and each group of strokes separated by a gap becomes its own mark; a drawing too small to be meant is none |
| `Up`, spoken | stops `Speech` and `Pointer`, hides the drawing, shows `Ended` with the words so far, and waits a bounded time (`FINAL_WAIT`, 5 s) for `Final` |
| `Up`, written | opens the field; stops `Pointer`, hides the drawing |
| `Final` or `Sent` with words | builds the prompt with one crop per mark (all crops must complete before the prompt is handed on), hands it to `start`'s listener; shows `Heard` a moment; plays `Sealed` |
| `Final` with words while held | stops `Pointer`, and builds the prompt as on `Final` |
| `Sent` with no words | abandons |
| `Final` with none | shows `NothingSaid` a moment; nothing is sent |
| the wait ends | shows `NotSent` a moment; nothing is sent |
| `GaveUp`, capture not yet landed | abandons; speech has already stopped itself |
| `GaveUp`, capture landed | stops `Pointer`, hides the drawing, shows why (`Stopped`) a moment; nothing is sent |
| `Cancel`, spoken | stops what runs, hides the drawing, shows why (`Stopped`) a moment; nothing is sent |
| `Cancel`, written | abandons: stops what runs, closes the field, hides the drawing |
| `GaveUp` after the release | shows `NotSent` a moment; nothing is sent |
| `Lost` | a spoken gesture still held is abandoned, a written one let go; shows the permission lacking |
| `OpenSettings` | opens `Grants` at it |
| a message from the chat, with words | builds the prompt of its words, `To` its session, and hands it on, behind any prompt still waiting on its crops; touches no gesture in flight; plays nothing |
| a message from the chat, whitespace alone | nothing is sent |
| `start` | hands on every prompt held, in the order sealed |

## 4. Open assumptions

- **A crop has no deadline.** A prompt with a drawing waits for its
  region to be cut out, and one that never answers holds every later
  prompt. The macOS capture answers every crop within its helper's
  bound; nothing holds another `Capture` to one.
- **Images are sent whatever the agent supports.** ACP lets an agent say
  it takes none; the prompt does not change for it.
- **The chord, capture, pointer, sounds and grants exist on macOS
  and Hyprland; nowhere else.** Elsewhere Prompt Builder builds but
  nothing presses the chord.
- **Input Monitoring revoked while the helper runs leaves the tap
  deaf.** Revocation is not one of the disabled states the callback
  sees, and `tapIsEnabled` is not polled, so no `Lost` is reported.
- **The platform helper is not relocatable.** `HELPER_PATH` is absolute
  into `target/`; its existence is checked once at start-up.
- **Pointer samples are rounded to whole points** in the helper, before
  the floor the Rust side applies.
- **Only a Hyprland configured in hyprlang is supported.** Under a Lua
  configuration Hyprland refuses `hyprctl keyword` ("keyword can't work
  with non-legacy parsers", v0.56.2 `HyprCtl.cpp`), so `register_binds`
  fails and srava does not start.
- **A chord changed while srava runs rebinds with no restart: unverified
  until checked by hand.** `register_binds` replaces srava's binds and the
  running portal session keeps its shortcut ids, which do not depend on the
  keys; the fresh keys reaching the same session on a live Hyprland has not
  been looked at.
- **A stale srava bind that shares its combination with a person's own
  bind is left in place.** It is kept on purpose, since a person's bind is
  never unbound, so after a chord change the old keys still fire
  `dev.srava.shell:spoken` (or `written`).
- **A `Chord` stopped while held leaves its gesture open.** `stop` reports
  nothing, not even `Lost` (§2), so the gesture gets neither `Up` nor `Lost`
  and ends at the next press.
- **Binds made by `hyprctl keyword` do not survive a config reload.**
  Hyprland clears its binds and re-reads its files (v0.56.2
  `ConfigManager::resetHLConfig`); nothing re-registers srava's, so
  after a reload no chord fires until srava restarts.
- **The `Down` edge's pointer position can be stale by a `hyprctl`
  round trip.** `ipc::cursorpos` is queried after the portal reports
  the press, not sampled by the same call that detected it (Hyprland
  has no combined primitive), so a very fast pointer move between the
  press and the query is a coordinate a pixel or two off. Unmeasured.
- **No `.desktop` file for `APP_ID` is made by anything — deferred.**
  Nothing in this repository installs one, so every machine needs it
  made by hand once; without it `register_host_app` fails, and so
  does start-up.
- **srava's own windows reach the agent by default on Linux.** With
  `SRAVA_EXCLUDE_SELF` unset, an answer card or the sessions panel that
  is up is in the capture, and so is whatever it shows — another
  session's conversation included. macOS leaves them out always.
- **`SRAVA_EXCLUDE_SELF` is unchecked live**: that a window set to
  opacity 0 is missing from `grim`'s picture follows Hyprland's
  renderer, and no capture has been looked at with it set.
- **Why speech gave up is not told.** `MicError` distinguishes refused,
  no device and failed; `Speech` does not, so all three are `GaveUp`.
- **A model that never loads is silent after the log.** `Deferred`
  stays unready and every gesture gives up; nothing names the cause to a
  person.
- **The longest utterance is noticed on a cadence pass.** What is said
  between the recording reaching it and that pass is dropped, since the
  microphone holds no more than the longest.
- **A cached model of the right length but wrong bytes is never
  replaced.** It fails to load as `Corrupt` on every launch until
  removed by hand.
- **The speech measurements are one voice on two machines.** On a
  Realtek front jack through PipeWire, decimation without a low-pass
  filter transcribed a take word for word as a filtered resample did,
  and the offset filter cut its word error rate from 34% to 22%. A
  MacBook Air's built-in mic has no offset and does not clip, and the
  filter leaves its transcript unchanged, in a Meet call and while
  sharing the screen too. Unmeasured: a Bluetooth headset in call mode,
  and a meeting with other people heard through the speakers.
- **An utterance longer than about 85 s is not sent.** The last pass
  re-transcribes everything said, at about 57 ms a second of speech on a
  desktop CPU, and `FINAL_WAIT` is 5 s; the longest utterance is 120 s.
- **Clipping is said only in the log, once per recording** — so once per
  gesture for as long as the input stays too loud. A person sees poor
  words and no reason for them. That it is said at most once per
  recording rests on review; no test holds it.
- **A reader more than 30 s behind loses audio silently** in the ring.
- **Transcription itself is untested** — every test runs without the
  model.
