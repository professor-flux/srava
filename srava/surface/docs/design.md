# Surface — Design

Surface is where srava meets a person. It draws the values the
components show — in every window, page and the tray — and reports what
a person does to the component whose screen it was. **It decides how
and whether a thing is shown; never what happened, and never what is
sent to the agent.** It uses Prompt Builder's, Session
Manager's, Settings' and Turn View's screen ports, and ACP's schema
([system design](../../docs/design.md) §4).

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Surface provides the screens the components meet a person through, each
already in its window, and the loop that runs them.

```
run          : Context × (Surfaces → ()) → ()   -- called before any
                                                   other thread starts
WINDOW_CLASS : Text   -- Linux: the class Hyprland reports for every window
Surfaces     { sessions  : SessionsScreen,
               turns     : TurnCards,       questions   : QuestionScreen,
               listening : ListeningScreen, typing      : TypingScreen,
               chat      : ChatScreen,
               pointing  : PointingScreen,  permissions : PermissionScreen,
               settings  : SettingsScreen,  login       : LoginItem }
TurnCards    { show : [Turn] → ()   sounds : SoundSurface → () }
SoundSurface { sound : Moment → () }
Moment       = Answered
Tray         = Sessions | Settings | Quit
show_for_checking : () → ()
Window       = Sessions | Answer | Consent | Listening | Overlay | Settings   (label : Window → Text)
```

Surface also provides, as files its user builds and checks against:

- **The pages**: `app/`, built by `npm run build` into `app/dist`, and
  served by `npm run dev` on `http://localhost:5173` (`strictPort`).
- **The host↔page bindings**: `app/src/bindings.ts`, generated, naming
  one command per window.
- **The design system**: `app/src/design/design-system.json`, the one
  source of every design value — colour, corner, shadow, spacing unit,
  type — as shadcn's theme re-valued. It is generated into
  `design-system.css`, which `theme.css` imports.
- **The page's tokens**: `app/src/design/tokens.css`, what is code's to
  choose — motion and line counts, among them `--wave-tick`, the
  listening panel's waveform tick — and `shared.css`, the lengths srava
  sizes its windows by, generated from Rust. Neither is a design value.

| term | definition |
|---|---|
| `run` | builds every window, hands `Surfaces` to its callback once the windows exist, and runs the windowing system's loop, which holds the main thread from then on. `Context` is the app's configuration, expanded where the app is built |
| `WINDOW_CLASS` | the class Hyprland reports for every srava window, matched by its startup window rule (Linux only) |
| `Surfaces` | each component's screen ports, one value per port; none of their users can tell which share a window |
| `TurnCards` | Turn View's `TurnScreen`, with the sound a finished turn makes |
| `SoundSurface` | how a moment sounds. Surface decides *when* an answer sounds; its user gives *which* sound |
| `Answered` | a turn ended, and there is an answer to read |
| `Sessions` | shows Session Manager's screen, or hides it if shown; on macOS the screen also comes down from under the notch |
| `Settings` | shows the settings window (§3) |
| `LoginItem` | Settings' port for launch at login, provided here through the operating system's login items |
| `Quit` | ends srava |
| `show_for_checking` | puts the windows up with sample content, for the by-hand check |
| `Window` | the window table's windows (§3), each known only by its label; each window's page calls only the command named by that label |

**Local properties.** Each is pinned by the test or check named beside it.

| property | guard |
|---|---|
| the conversation beside the sessions list reads `TurnScreen` is shown (`table::read_beside`), but takes no action from where it is read — nothing there reaches Turn View | `mounted_a_screen_read_beside_takes_no_action_from_where_it_is_read` |
| streaming never shows half a mark | `a_streaming_reply_never_shows_half_a_mark` |
| a click or Escape is honoured only against the exact send it names, never another card's or another send's | `armed_the_command_refuses_an_early_choice_or_grant` |
| a session is chosen only by a click, Enter or Space, never by focus alone | `choosing_focusing_a_row_sends_nothing` |
| the windows and cards are placed and sized by pure arithmetic, each in its own platform's screen convention, never by a window that is not yet at rest | `window::place` and `window::motion` tests (`the_listening_panel_sits_below_and_right_of_the_pointer`, `a_card_hangs_from_the_top_edge_of_the_pointers_screen_centred`, `a_lifted_card_is_wholly_above_the_screen`, `a_peek_hangs_whole_just_under_the_notch`, `the_notch_is_the_strip_between_the_top_areas_widened_to_the_panel`, `a_second_display_is_flipped_about_the_primarys_height`, `a_card_is_the_height_it_measured`, `a_card_keeps_its_own_width_whatever_the_page_measured`, `a_card_dropped_again_mid_lift_is_not_taken_down_by_the_old_lift`, `a_card_is_gone_the_moment_it_is_lifted_not_when_it_is_off_screen`, `a_frame_is_sized_by_hyprland_then_moved_to_its_top_left`) |
| a card too tall for the screen is held on it; one on a second screen is centred there, clamped to its own edges | `a_card_taller_than_the_screen_is_held_on_it`, `a_card_on_a_second_screen_is_centred_on_that_screen`, `a_second_screen_clamps_to_its_own_edges` |
| a card grows downward from where it appeared; a screen with no notch gets its strip at the top centre | `growth_goes_downward_from_where_the_panel_appeared`, `a_card_grows_downward_from_its_top_edge`, `a_screen_with_no_notch_has_a_strip_at_its_top_centre` |
| the listening panel stays wholly on the pointer's screen | `the_listening_panel_is_held_wholly_on_the_pointers_screen` |
| a peek holds against a wavering pointer, but withdraws once it truly departs | `a_peek_holds_against_a_wavering_pointer_but_not_a_departing_one` |
| a card outside its measured range is held to it; a non-number measurement moves nothing; a card rests only once every animation on it has ended | `a_card_outside_its_range_is_held_to_it`, `a_card_height_that_is_not_a_number_moves_nothing`, `a_card_rests_only_once_every_animation_begun_on_it_has_ended` |
| a window appears only once positioned, never on the draw that set its size | `window::presence` tests; `prompt_builders_panel_comes_down_and_goes_up_again` |
| delivery reaches one page, as one call to its own `receive` | `the_host_delivers_by_calling_the_pages_own_receive`; app `bridge.test.ts` |
| the handshake re-sends the latest of each kind, in the order sent, without a kind it was undone by | `a_withdrawal_takes_back_the_watching`, `a_closed_field_takes_back_its_opening` |
| a stale post is dropped; what a person did always counts | `bridge::newest` tests; `a_message_is_attributed_to_the_webview_it_came_from` |
| the newest answer screen wins, numbered as drawn under the lock they are sent under | `Answer.test.tsx` "an older screen arriving after a newer one changes nothing"; `Drawing::next` tests |
| a closed field's screen is drawn and numbered; an open field holds the screen without numbering it, and a redraw is held until it closes; each screen crosses with which draw it is | `a_closed_field_draws_and_numbers_the_screen`, `a_field_open_holds_the_screen_without_numbering_it`, `a_redraw_under_the_open_field_is_held_until_it_closes`, `a_screen_crosses_with_which_draw_it_is` |
| a page reaches the host only through its bindings; nothing listens | ESLint `no-restricted-imports` |
| bindings and shared values are what Rust generates | `bindings_ts_is_what_the_contract_generates`, `shared_css_is_what_the_constants_generate` |
| the room a window holds beside and below a painted panel is the reach of the panel's shadow, `shadow-xl`, which is the one shadow the panel writes | `tests/design_system.rs` `the_shadow_room_is_the_panel_shadows_reach`, `the_panel_draws_the_shadow_its_room_is_held_for` |
| no colour escapes the design system, no length or duration escapes the tokens, in a stylesheet or a page's script; every face the design system names is bundled | `tests/design.rs`: `no_colour_is_written_down_outside_the_design_system`, `no_length_or_duration_is_written_outside_the_tokens`, `no_length_or_duration_is_written_in_a_pages_script`, `every_design_system_typeface_is_bundled`, `a_shared_value_is_declared_only_where_it_is_generated`, `every_value_a_page_reads_is_declared` |
| `design-system.css` is what the JSON generates: shadcn's variables, in each mode, from the JSON's semantic colours, each naming a primitive whose value it carries; the JSON holds every variable shadcn reads; Tailwind's design namespaces — colour, corners, shadows, text sizes and text shadows, weights, faces, blur, spacing — are cleared and hold the JSON's values alone, with a spacing unit every out-of-scale step agrees on and every named length on its grid, beside the lengths Rust shares (`shared.css`), which are srava's own window lengths, not design values, each written in the one srava component that draws its part; each shadow's CSS is its layers; the body face is the sans face | `tests/design_system.rs`: `design_system_css_is_what_the_json_generates`, `every_semantic_colour_names_a_primitive_it_matches`, `the_json_holds_every_variable_shadcn_reads`, `the_design_namespaces_hold_the_jsons_values_alone`, `the_spacing_unit_is_what_every_out_of_scale_step_agrees_on`, `every_named_length_is_on_the_grid`, `every_shadows_css_is_its_layers`, `the_body_face_is_the_sans_face`; G1 "has none of Tailwind's own design values", against the theme pages are built with; G4 "writes a spacing Rust shares only in the one component that draws it" |
| every class a page or component writes is one Tailwind's theme defines, so a value the design system does not hold has no class; a class built from pieces, or reached through a name, member, call or prop other than `className` the reader cannot follow, is refused | `guards/design-system.test.ts` G1, G3 |
| outside `components/ui/`, no class fades a colour (`bg-secondary/50`) or sets line height or letter spacing by name (`leading-snug`, `tracking-tight`): Tailwind keeps those for stock shadcn alone | `guards/design-system.test.ts` G7 |
| nothing in Surface after the JSON names the tool the design is drawn in; the rail's app of that name, a place a person's conversations come from, is allowed by its line | `guards/design-system.test.ts` G6 |
| `components/srava/` and every page (`src/surfaces/`) are never on the ratchet | `guards/design-system.test.ts` "the ratchet" "never lists a folder held whole" |
| no hand-written value, and no look in a page (`src/surfaces/**`): a page's classes are layout only, and its stylesheet writes no length, time or colour; every component has a story; the files listed in `ratchet.json` are stock shadcn ones (their own values; no story), and the list only shrinks | `guards/design-system.test.ts` G2 (and "holds in every page's stylesheet"), G4, G5, "the ratchet" |
| the tray is `Sessions`, `Settings` and `Quit` alone; each showing of the sessions panel asks for the list | `the_tray_holds_sessions_settings_and_quit_and_nothing_else`, `each_showing_asks_for_the_list` |
| a settings page crosses to the window as Settings showed it, and each outcome in its own kind | `a_page_reaches_the_window_as_it_was_shown`, `each_outcome_reaches_the_window_in_its_own_kind` |
| a chord this platform cannot watch, or a relative folder, is never forwarded to Settings: the window's latest page is shown again with the refusal on it | `a_chord_this_platform_cannot_watch_is_refused_on_the_page`, `a_relative_folder_is_refused_on_the_page`, `a_chord_this_platform_cannot_watch_is_refused` |
| a folder path and a device name reach the page, and are in no `Debug` or log | `a_device_and_a_folder_are_in_no_debug` |
| the page offers only chords the platform can watch: a toggle that would add a modifier past the platform's most is disabled, and a chord below the least is held on the page with a hint and sent when whole | `Settings.test.tsx`: "on Linux a chord changes by dropping one modifier and picking another", "a toggle past the maximum is disabled", "a new page from the host replaces the draft", "on macOS a chord of four cannot gain another, and one of one can be dropped to pick again" |
| a chord toggle sends the whole new set; an agent change is confirmed before it is sent as `confirm` | `Settings.test.tsx`: "a chord toggle sends the whole new set", "an agent change is confirmed before it is sent as confirm" |
| Escape puts the settings window away, on every platform | `Settings.test.tsx`: "Escape puts the window away" |
| a blank custom agent command is not sent; the page says it is empty | `Settings.test.tsx`: "a blank custom command is not sent and is told to be empty" |
| an overridden field is shown locked, with the variable that set it | `Settings.test.tsx`: "an overridden field is shown locked" |
| a saved microphone that is not present is listed as missing | `a_saved_microphone_that_is_gone_is_listed_as_missing`; `Settings.test.tsx`: "a saved microphone that is gone is shown as not connected" |
| a conversation is its replay's questions with their answers, then its turns, one line per tool call, headed by what was first asked; every turn shown is kept, read only for what it said since, until its session is loaded again | `screens::sessions::conversation` tests (`a_kept_turn_is_read_for_what_it_said_since`); `Sessions.test.tsx` conversation tests |
| a conversation and its panel cross to the page in the shape it draws | `a_conversation_crosses_as_its_exchanges_and_where_its_session_stands`, `a_panel_crosses_in_the_shape_the_sessions_page_draws` |
| the agent's title stays drawn in the conversation heading and on its row | `carried_a_conversation_is_headed_by_what_was_first_asked_and_keeps_the_agents_title`, `carried_the_agents_title_heads_the_conversation_beneath_the_persons_words` |
| a session started or worked in this run leads the list; a row worked in reads when, and a reply still coming says so; a new panel tells a session started this run from one merely loaded | `a_session_worked_in_leads_the_list`, `a_row_worked_in_reads_when_and_a_reply_still_coming_says_so`, `every_turn_shown_is_kept_until_its_session_is_loaded_again`, `a_new_panel_tells_a_started_session_from_a_loaded_one` |
| what the agent said reaches a conversation — reasoning, tool lines, and as text what has no drawing — live or replayed; a reply read there raises nothing on the card, and its bookkeeping reaches the log instead | `carried_a_reply_in_its_conversation_keeps_all_the_agent_said`, `carried_a_reply_handed_to_the_card_over_an_open_panel_makes_way` |
| an exchange's reasoning and tool lines fold under one row, closed by default, the reply outside it; the row names the current call while its turn runs and counts the calls once over; opened, a failed call's line reads differently | `carried_the_closed_row_names_the_current_call_then_counts_the_steps`; `Sessions.test.tsx` `carried_an_exchanges_steps_fold_under_one_closed_row_and_the_reply_stays_out`, "a running exchanges closed row follows the current call", "an opened rows tool lines, by id, in order; failed reads differently" |
| a message written in a conversation is sent named for its session, and never follows into another | `addressing_words_written_in_one_conversation_do_not_follow_into_another` |
| a reply read in the open conversation of its own session never raises the card; any other reply makes the panel way | `a_reply_in_the_open_conversation_is_read_there_and_any_other_makes_way`, `a_reply_read_in_its_conversation_never_raises_the_card` |
| a conversation says whether its session is open, loading or neither, from that session alone, and is never left opening | `carried_a_conversation_says_whether_its_session_is_open_loading_or_neither` |
| a conversation opens and closes without the window changing size; closing keeps the pane drawn until the panel has closed over it, and one opened mid-close takes over at once | `Sessions.test.tsx` "a conversation opens and closes inside a window that keeps its width", "opening mid-close turns the panel back to the new conversation" |
| a peek settles by moving, never by growing; the wide sessions window and the answer card take the pointer over the panel's centred strip alone, never its shadow's room — by a pointer read on macOS, by the window's input region on Linux, set from the size each measurement gives it | `a_settling_peek_starts_whole_where_its_lip_was`, `a_wide_window_takes_the_pointer_over_its_centred_strip_alone`, `a_painted_panels_input_region_leaves_its_shadow_room_out` |
| a painted panel draws the design's shadow itself, on every host, in room its window holds beside and below it; the window server casts none over it | `a_painted_panels_window_holds_its_shadow_beside_and_below_it`; `Sessions.test.tsx` "the panel draws its own shadow…"; `Answer.test.tsx` "the card draws its own shadow…"; `Kind::has_shadow` by review |
| the sessions panel is drawn in the design's colours whatever the desktop's, on its own rounded ground, with its close button outside it and inside the window, and the window clear around it on every host | `Sessions.test.tsx` "the panel paints its own rounded ground…", "on Linux the window around the panel stays clear", "the list is drawn in the design system's dark mode…", "words that name no colour read against the list's ground on either desktop", "the close button stands outside the panel, inside the window", "an open conversation sits inside the panel, framed by the panel's own ground", "every row is the same rounded box…", "a hovered row fills its own rounded box, fainter than the current one", "the composer sends only once there are words…" |
| the answer card paints its own panel, in its light mode whatever the desktop's, shadcn's `dark:` variants included, and the window is clear around it on every host | `Answer.test.tsx` "on Linux the window around the card stays clear", "the open field is drawn in the card's light mode on a dark desktop" |
| the sessions panel, the answer card, the listening panel, the consent card and the settings window draw as their committed look: each part's computed style, in each state, on a light and a dark desktop | `sessions/looks.test.tsx`, `answer/looks.test.tsx`, `listening/looks.test.tsx`, `consent/looks.test.tsx`, `settings/looks.test.tsx` (Chromium; `__looks__/*.chromium.json`) |
| the answer card's expand opens the drawn reply's own conversation, from wherever the panel is, and does nothing for a reply no session took | `expanding_the_card_opens_the_drawn_replys_conversation`, `opening_for_a_conversation_opens_from_anywhere_and_never_closes`; `Answer.test.tsx` "expand is offered on a reply, and says so" |
| a row is named by the person's words, then the agent's title, then where it works, never its identifier | `carried_a_row_is_named_by_the_persons_words_then_the_agents_then_where_it_works` |
| on macOS the pointer at the notch peeks the panel and leaving withdraws it, a click there opens it, one away from it does not, and a click elsewhere puts an open panel down; the tray item does the same as a click, and closing puts the panel away from wherever it is | `the_pointer_at_the_notch_peeks_and_leaving_withdraws`, `a_click_at_the_peek_opens_it_and_the_pointer_leaving_then_changes_nothing`, `a_click_away_from_the_notch_opens_nothing`, `a_click_elsewhere_puts_an_open_panel_down`, `the_menu_bar_item_opens_from_a_peek_and_puts_an_open_panel_down`, `closing_puts_it_away_from_wherever_it_is` |
| a card is told each thing once, in order, under its own reply; a turn with a new id is a new reply whether or not it ran | `attribution_…`, `carried_…` |
| a prompt no session took is drawn as its own failed reply, worded, with no sound | `carried_a_prompt_no_session_took_is_drawn_as_a_failed_reply_that_says_why`, `attribution_two_prompts_no_session_took_are_two_replies` |
| the end of a reply a new one replaces goes where that reply went | `attribution_a_card_reply_replaced_by_one_read_in_its_conversation_is_abandoned_on_the_card` |
| a question is asked once and withdrawn when it leaves the list, naming the session that asks it | `consent_a_question_is_asked_once_and_withdrawn_when_it_leaves_the_list`, `consent_the_card_is_told_the_session_that_asks` |
| `Answered` sounds once, for an ended turn only | `a_turn_that_ends_sounds_answered_once`, `a_superseded_or_failed_turn_or_a_gone_agent_sounds_no_answer` |
| every failure is worded; an ordinary end and an extension's own message are logged only, by the edge, never by the pure core that decides so | `wording` tests, `carried_…` |
| bookkeeping never displaces a reply | `carried_a_mid_turn_housekeeping_event_does_not_poison_the_face` |
| a finished reply is parsed once, whole, and nothing is dropped | `carried_a_multi_block_reply_is_parsed_once_with_every_part_intact`, `nothing_is_ever_dropped`, `a_finished_turn_parses_the_buffer_not_the_face` |
| no reply bleeds into another prompt's: an abandoned turn is not parsed and leaves nothing behind; a superseded one keeps the buffer for the tail to join | `an_abandoned_reply_reaches_no_later_prompt`, `an_abandoned_turn_is_not_parsed_and_leaves_nothing_behind`, `a_superseded_turn_keeps_the_buffer_for_the_tail_to_join` |
| one line per tool call, and its updates share that one id, forgotten once the turn ends | `the_initial_call_and_its_updates_share_one_id`, `a_turn_ending_forgets_its_tool_lines` |
| the card shows no tool lines or reasoning; while the agent works, one word for the current call's kind, gone once the reply streams and with its turn; a card with only its word is not blank | `the_card_says_what_the_current_call_does`, `a_card_with_only_a_word_is_not_blank`, `the_word_follows_the_call_made_or_started_last`, `the_word_goes_when_the_reply_streams`, `a_turn_ending_takes_the_word_with_it`, `reasoning_is_a_word_on_the_card_never_its_text`; `a_screen_crosses_as_one_message_with_its_word_beside_its_face`; `Answer.test.tsx` "while the agent works, one line…" |
| a card closed mid-reply pops up only when the turn ends, never for a chunk in between; closed after the reply had already ended, it stays closed | `a_dismissed_answer_is_raised_only_by_the_end_of_its_reply`, `a_card_dismissed_after_its_reply_had_already_ended_stays_closed` |
| the field follows what Prompt Builder shows without moving the cursor under typing; a delayed echo of text it has since moved past is dropped | `the_field_only_takes_an_echo_that_matches_what_it_holds`, `a_late_echo_of_text_the_page_has_moved_past_does_not_rewrite_it` |
| navigation stays on the app's own pages | `only_the_apps_own_pages_can_be_navigated_to` |
| the overlay takes no pointer event, not even a drag over it, and reports no drawing; cards take the pointer instead | `the_overlay_window_lets_every_click_through`, `a_drag_over_the_sheet_is_neither_drawn_nor_reported`, `nothing_on_the_sheet_receives_the_pointer`, `the_cards_take_the_pointer`, `the_page_cannot_report_a_drawing` |
| a drawn point lands at its place on the sheet, once — only the points not yet drawn are sent — and each stroke is its own line | `a_drawn_pixel_is_drawn_at_its_place_on_the_sheet`, `only_the_points_not_yet_drawn_are_sent`, `a_new_stroke_lifts_the_pen_before_its_first_point` |
| reclassification into an `NSPanel` is sound | `same_layout` at run time; `nspanel_adds_no_storage_over_nswindow` (skips without a window server); `the_nonactivating_bit_is_refused_by_a_plain_window` (`#[ignore]`, main thread only) |
| `unsafe` is confined to five sites | `#![deny(unsafe_code)]`; four `#[expect(unsafe_code, reason)]` sites on macOS, one on Linux (`run`'s environment variable, sound only while no other thread runs: by review) |
| what the agent sent, a person's typed words, and where the pointer went never reach `Debug` | hand-written `Debug` on `Unrecognised`; `private_…` tests |
| `question_up` ⇔ the consent stack is non-empty | `the_stack_is_empty_exactly_when_no_question_is_up` |
| every `Told` produces something to draw | exhaustive match in `view_of`; `every_kind_produces_something_to_draw` |
| the listening panel never claims a closed microphone | `Ended` carries no listening line and `open: false`; `heard_is_the_words_with_the_bars_flat`, `nothing_said_says_so`, `not_sent_says_so`, `ended_with_no_words_never_claims_a_listening_microphone` |
| a lacking permission's grant card is raised each time it is found lacking, and taken down once | `a_lacking_permission_is_raised_each_time_it_is_shown_and_cleared_once` |
| a new reply is headed by what was asked, before anything the agent says | `a_new_turn_is_headed_by_the_words_it_asked` |
| traffic credited to no prompt stands under no heading | `traffic_credited_to_no_prompt_stands_under_no_question` |

## 2. Guarantees

| guarantee | statement | guard |
|---|---|---|
| **Each screen shown once** | Every screen port a component owns is shown in exactly one window, and a window reaches only its own component's actions. | `mounted` |
| **A reply is inert** | A reply can never carry markup: what the agent sent is drawn as text, and a link is shown, never followed. | `inert` |
| **Nothing is lost** | Every stop a person needs told and every failure reaches the answer card in words — or, for a reply read in its session's open conversation, that conversation, and the card whole if the conversation is put away while the reply is still being said; an ordinary end, and an implementation's own message, reach the log instead. A conversation draws all the agent said, live or replayed: its reasoning and its tool lines, folded under one row a person opens, and as text what has no drawing of its own. Serves `carried` ([system](../../docs/design.md) §2). | `carried` |
| **No answer nobody gave** | Surface's share of Consent ([system](../../docs/design.md) §3): it never makes up an answer — not for an id that is not standing, not with an option that was not offered, and a dismissal is reported as `Dismiss`, never as a choice. | `consent` |
| **Seen before answered** | A card cannot be answered before it could have been seen (`ARMING`, 400 ms). | `armed` |
| **The keyboard goes to the person's own field** | The person's open field outranks a question for the keyboard, and an answer never covers a standing question. Losing the keyboard to another of srava's windows never gives up the person's typing, and the sessions panel keeps the keyboard while it is up, unless the person's field is open or a question arrives. The chat field in the conversation beside the list is not the person's own field: a question arriving takes the keyboard from it. | `keyboard` |
| **Attribution** | Surface's share of Attribution ([system](../../docs/design.md) §3): a turn with a new `id` is a new reply, whether or not it ran; what came before it in the same list goes where the reply it replaces went. | `attribution` |
| **Addressing** | A message written in a session's conversation is sent named for that session, and words written in one conversation never follow into another. | `addressing` |
| **One source of design values** | Every design value a page draws is `design-system.json`'s, and enters only through the theme generated from it. Below the theme, `components/ui/` is stock shadcn; `components/srava/` composes those parts and writes only the theme's classes; a page composes both and writes layout only. A value the JSON does not hold has no class, so a part that needs one is changed to what the JSON has, or the JSON gains it. | `tests/design_system.rs`; G1, G2, G4, G6, G7; that `components/ui/` is stock is checked by review (§4) |

## 3. Behaviour

**Imports.** `SessionsScreen` and its values; Settings' `SettingsScreen`,
its values and `LoginItem`; `tauri-plugin-dialog` (the folder picker) and
`tauri-plugin-autostart` (launch at login), each called from Rust and
granted to no page; `TurnScreen`,
`QuestionScreen` and their values; Prompt Builder's `ListeningScreen`,
`TypingScreen`, `ChatScreen`, `PointingScreen`, `PermissionScreen` and
their values, and `mark_of`, which reads the mark a region cut out says
it is; ACP's schema. No other crate of srava's, in any kind of
dependency, except each platform's own native binding: `objc2`'s
crates on macOS, and, on Linux, `srava-hyprland` — `hyprctl` as a
subprocess, standing in for the FFI crate this platform has none of.
`tests/structure.rs` (`structure_…`) refuses any other edge, and any
edge to anything that depends on Surface.

**The window table.**

| window | shows |
|---|---|
| sessions | `SessionsScreen`, and `ChatScreen` in the conversation beside the list |
| answer | `TurnScreen`, with `TypingScreen` beneath |
| consent | `QuestionScreen`, and `PermissionScreen` |
| listening | `ListeningScreen` |
| overlay | `PointingScreen` |
| settings | `SettingsScreen` |

Which command each window may call is granted by the app that runs
Surface, against `table::Window`; that check is the app's, outside this
crate.

- **The keyboard rule** (§2, `keyboard`) is decided by
  `screens::keyboard`, which names which of the three windows — the
  answer card, the consent card and the sessions panel — the keyboard
  returns to once a question or an open field goes.
- **A screen is told by evaluating script in its own window, without
  waiting** ([conventions](conventions.md), The host↔page contract); a
  person's action reaches its component without waiting.

**The sessions panel** is the design's `Srava panel`, drawn in its
colours whatever the desktop's
appearance: a rail of app logos, the list under a header that names it
and holds search and a new conversation, a rule between each row and the
next, and a close button standing outside the panel at its top right. The
closed panel rests at the rail and the list's width
(`--sessions-panel-width`). The page paints the panel itself, and its
shadow, the design's `shadow-xl`, on every host, inside the room the
window holds for it; no material stands behind it. The window is as wide as the panel with a
conversation open, whenever it is up, and holds the shadow's room beside
and below it (`size::with_shadow`), clear around the panel: it takes the
pointer only over what the panel reaches now, and lets it through
elsewhere, where a click is a click elsewhere. Opened from a peek,
the window takes its resting size at once and slides down from under the
notch; it is never resized while it moves. The rail and the header's search are drawn, not
wired — deferred. Picking a session opens its conversation as a light
pane inside the panel, beside the list: the panel widens to hold it, its
own ground framing the pane, and the close button outside the panel is
not drawn while it is open: the pane's own close puts the conversation
away, and Escape or a click elsewhere puts the panel down. Opening, the panel
springs wider and the pane slides out from behind the list, then the
panel eases back to its centre; closing runs the same backwards, all
inside the page. Every row is
the same rounded box, set in from the list's edges; a row under the
pointer or the keyboard takes a faint ground, and the current session's a
raised one. The composer's attach is
drawn, not wired — deferred. Putting the conversation away, or the panel
away, closes it. The conversation says where its session stands — open,
loading, or neither (`CLOSED`) — from Session Manager's state for that session
alone, and is never left "opening". Its exchanges come from the
session's replay and then its turns as `TurnCards` shows them, kept per
session and forgotten once the session is loaded again, since its
replay then holds them; a new panel is read against the replays last
seen, under one lock, so no redraw reads a panel already made stale. A
message written there is Prompt Builder's `Chat`, named by the session
it was written in, and the field is that conversation's own, so
another session's opens empty. An exchange draws the reply, always in
view; its reasoning and tool lines sit under one row, closed until a
person opens it, which names the current call's title — or `THINKING` —
while the turn runs, and once it is over how many calls it made, or
`REASONED` for none (`conversation::steps`).

The sessions list orders the session a person started or began a turn
in this run first, newest first; the rest keep the order srava opened
them in, then the agent's listing, newest first. Each row reads when it
worked, then what was last asked (the agent's title only when nothing
has been asked there), then `IN_PROGRESS` with a loader while a reply is
coming; a row whose prompt marked something shows that mark, cut
out, from Prompt Builder's `mark_of` — never a screen. A row also
carries where its session works and how the newest reply began; the
page draws neither. A new conversation starts from the pen at the top; the list offers no refresh
(each showing asks for it again), no resume and no closing of a
session.

Off macOS, the panel is put down only from `Sessions…`, and the answer
card only by its own button, Escape or the next answer, never by a
click elsewhere: Hyprland reports no click in another application,
only that focus moved, and with focus following the pointer a mouse
move alone would trigger it.

**The typing field.** It follows Prompt Builder's `Field::Open(text)`;
an echo of what the page already holds is not sent, so a person's
cursor stays put, and other text (cleared, or filled) is sent as
`openField`.

**The tray** is `Sessions`, `Settings` and `Quit` alone (§1); `Sessions…`
opens the panel, or puts it down if open, and the sessions screen sends `List`
to Session Manager each time it comes out from away, peeking included.
`Settings…` shows the settings window.

**The settings window** is an ordinary titled window, not a card: a person
opens it, moves it and closes it, and closing hides it, as it does every
window. Each change a person makes is an `Edit` at once; there is no Save.
The page toggles modifiers rather than recording a key press, keeps each
row's modifiers as a draft (one too few to be a chord is held with a hint and
sent when whole; a new page from the host replaces the draft), sends words,
and Surface builds the value: modifiers that `Chord::new` refuses on this
platform, or a relative folder, are not forwarded, and the window's latest
page is shown again with `Refused` on it. `PickFolder` opens the dialog
plugin's folder picker from Rust; the folder chosen is set like any other
value. The window asks Settings for a page when its page loads and each time
it is shown, so the microphones listed are those present now. Escape puts
the window away, on every platform. On Linux the window rule that parks
every srava window applies to it too, so it is placed at the middle of the
pointer's screen each time it is shown.

**The answer card** is shadcn's `Card`, in the design system's light
mode whatever the desktop's appearance: the question — two lines at
most — and a close button over the answer. The page paints it,
and its shadow as the sessions panel's, in the window's room for it; no
material stands behind it. The window takes the pointer over the card
alone. It grows with the answer to `ANSWER_MAX_HEIGHT`
and then scrolls. On a reply to a prompt, the card's expand opens that
reply's conversation in the sessions panel — out from wherever it is,
never toggled down — and the card goes (`TurnCards::expand`); a reply no
session took stays on the card.

What the answer card is told is `Told`: what the agent sent for
a reply (`FromAgent`), a reply `Superseded`, `Abandoned` or
`TurnFinished`, or the agent gone. `AgentEvent = Named(SessionUpdate) |
Unnamed(Unrecognised) | Bookkeeping(Unrecognised)`: `Unnamed` is where
what fails to parse arrives, `Bookkeeping` — what the agent said about
the session rather than about what was asked — is decided by `turns`,
and `Unrecognised` is the text that arrived, never parsed, its `Debug`
never printing it.

- **The card draws the reply and, while the agent works, one word.**
  Neither reasoning nor tool lines are drawn on it. The word
  (`Screen::working`) is for what the agent is doing now (`Doing`):
  reasoning, or the call made or started last — a call finishing leaves
  it — worded by that call's kind (`wording::working`):

  | doing | word |
  |---|---|
  | reasoning, or a `think` call | `Thinking` |
  | `execute` | `Running` |
  | `read` | `Reading` |
  | `edit` | `Editing` |
  | `search` | `Searching` |
  | `fetch` | `Fetching` |
  | any other kind, or none | `Working` |

  A reply chunk takes the word away; a later call or thought brings it
  back beside what has streamed. The page draws it with a spinner.
- **A message is one id.** A reply chunk appends while its id matches
  and starts over when it changes. Reasoning never reaches the
  accumulator, so a thought streamed under the reply's id is not run
  into it.
- **Endings.** Every ending clears the tool lines and the word.
  `TurnFinished` parses the buffer once, whole. `Abandoned` and
  `AgentGone` discard the buffer, unparsed. `Superseded` keeps the
  buffer, since the agent streams the tail until `Abandoned`. No
  reply's text survives into the next.
- **One line per `tool_call_id`**, kept for the word and not drawn. A
  field an update leaves `None` keeps the line's value; an update for an
  unseen id with no title makes no line.
- **Session bookkeeping never reaches the face**: it goes to the log
  instead, since drawing it would displace the reply.
- **A card closed while its reply is still coming pops up again once
  the turn ends**, showing the whole reply gathered while it was
  closed; a streaming chunk in between never raises it. A card closed
  after its reply had already ended stays closed.
- **The way out.** A way out with the field open gives the utterance up;
  closing the field brings back only an answer that stood under it.
  While the field is open a redraw is held, not sent.
- **The card draws one reply: the latest turn on it.** A turn is a new
  reply when its `id` is not the one last seen for its session. What
  was said since is told in order, then how the turn's state moved on.
- **Where a new reply is read is decided once, as it begins**: with the
  conversation of its own session open, it is read there and the card
  is not raised; with the panel away or only peeking, the card. A reply
  read in its conversation that is put away while still being said is
  handed to the card whole, from its start, at its next change.
- **A turn becoming `Ended` sounds `Moment::Answered`, once**; no other
  ending does.

**Markdown.** `Block` (`Para`, `Heading`, `List`, `Code`, `Note`,
`Table`) and `Span` (strong, emphasis, code, link) are closed enums of
plain strings, with no slot for markup, so no reply can smuggle any
through.

- **Hand-written, not a CommonMark crate** — those drop a fence's info
  string and a link's URL.
- **Nothing is dropped.** An unrecognised line is `Para`; a bare marker
  is a `Para` of the line; an unclosed fence runs to the end; a ragged
  table row keeps its cells.
- **Agent links are inert.** A `Link` keeps both halves as text.
- **`parse` once, whole, when the turn finishes; `parse_partial` on
  each redraw while streaming**: an open mark is closed where the text
  stops, and inside an open fence nothing is read ahead.

**The consent card.** It shows the call's own words: the subject
(`rawInput.command`, or the title if that already contains it), the
explanation (`rawInput.description`, or none), and exactly the choices
the request offered, in order.

- **The primary button is the first `AllowOnce`/`AllowAlways`; Escape
  answers the first `RejectOnce`, else the first `RejectAlways`, else
  nothing.** A button labelled "reject" that is neither kind is not a
  way to decline (`a_label_that_says_reject_is_not_a_way_to_decline`). A
  stray Tab then Enter or Space meant for another app presses nothing
  (`Tab then Enter or Space meant for another app presses nothing`).
- **`ConsentAsk` refuses what would manufacture an answer**: an id not
  standing, an option not offered, a report with nobody listening.
- **A question is asked once, when it joins Turn View's list, and
  withdrawn when it leaves**, and its card names the session that asks
  it by the words its latest prompt asked there; srava's own grant
  cards name none.
- **`Stack`** holds what is on screen: newest drawn, withdrawal by
  identity, a redraw only when the top changed. Prompt Builder's grant
  cards stand in it beside Turn View's questions, told from a question
  by variant, never by a missing id (a JSON-RPC id may be `null`).
- **Nothing of a grant card reaches the agent.** "Open Settings" is
  reported to Prompt Builder, which opens the pane; "Not now" only puts
  the card away. A platform with no pane to open offers no "Open
  Settings" at all.

**The listening panel.** `Listened` keeps the bars the room has
scrolled through, and which kind of value it was last shown; bars
follow `level` only while `Open`, and are flat at once once it stops.
`Frame.line` — the words shown, or blank, or why a `Stopped` gesture
ended — is chosen here, since a page cannot know whether a microphone
is open.

## 4. Open assumptions

- **Line height and letter spacing by name are Tailwind's own**:
  stock shadcn writes `leading-snug`, `leading-normal` and
  `tracking-tight`, and the JSON holds none, so those namespaces are
  not cleared; G7 keeps them, and faded colours, inside
  `components/ui/`.
- **`components/ui/` being stock is checked by review**, against the
  `radix-vega` registry; no machine check compares them.
- **A hovered session row is drawn on `muted`, darker than the list**:
  the JSON has no colour between the list's ground and the current
  row's in the dark mode the list is drawn in, so the row a person
  points at cannot be a fainter current row until the JSON gains one.
- **A dark part inside a light one would draw its `dark:` variants
  light**: the variant gives way to any light ancestor, while the
  colours follow the nearest. Nothing nests dark in light today.
- **The JSON's paragraph styles alone are classes** (`text-xs` to
  `text-lg`); its headings, caption and monospace styles, and its
  out-of-scale corners (2, 4, 12, 24), have no class yet.
- **The JSON's shadows are one colour in both modes**, as it writes
  them.
- **The rail's tiles draw on `popover`**: the JSON has no colour for
  them, and `popover` is the nearest in the dark mode the rail is drawn
  in.
- **The overlay's trail is one grid step wide**: the JSON holds no stroke
  width, so the trail is the spacing unit (`var(--spacing)`) until the
  JSON gains one.
- **The settings window's placement is unverified live**: on Linux placed,
  focused and closed as §3 says; on macOS a plain Tauri window (not an
  `NSPanel`), activating srava while it is key.
- **Launch at login on Linux is unverified.** The login item is an XDG
  autostart entry (`tauri-plugin-autostart`); Hyprland runs it only if the
  session runs XDG autostart.
- **That line is held by review alone.** Surface chooses which turn the
  answer card draws (§3, The answer card), when the answer chime sounds
  and what counts as housekeeping: presentation choices that decide
  what a person sees, not only how.
- **The answer chime is decided in Surface; Turn View's
  contract has no sounds.** `TurnCards` sounds `Answered` when a turn
  ends, a rule about what Turn View's screen does that Turn View's
  contract does not state.
- **Streaming replies are drawn in their finished shapes**
  (`parse_partial`), before the reply is whole.
- **A refused microphone is indistinguishable from any other `GaveUp`,
  so no grant card can name it** — why is Prompt Builder's
  ([prompt-builder's design](../../prompt-builder/docs/design.md) §4).
- **Hyprland's window rules are lost on a config reload.** Hyprland
  clears every rule set by `hyprctl keyword` when it re-reads its
  files, and nothing sets `apply`'s or `never_focus`'s again: after a
  reload a window maps where Hyprland puts it, tiled, and the overlay
  and the listening panel take focus, until srava restarts.
- **Clicks passing through the overlay and the listening panel on
  Linux** (`click_through`, GTK3's `set_pass_through`) are unverified
  live; the check is a person's.
- **One window that never maps holds up every Linux window change by
  a second.** `later` runs its jobs one at a time, and a job waits up
  to `MAPPED_WAIT` for its window to map.
- **Hyprland's window rules are set from the main thread at start**,
  once each: a `hyprctl` that never answers holds start-up for up to
  its deadline (`srava_process::TIMEOUT`) per rule.
- **The windows' platform code is compiled only on its own platform**
  (`platform::appkit` and the click monitor on macOS,
  `platform::hyprland` on Linux), so a change to one is checked by
  nothing on the other host.
- **Whether each window became what it was asked** (panel class, bit,
  level, key, mouse, animation) is read back and only logged; the
  surfaces being placed, drawn and above what they cover is checked by
  a person.
- **Reduced motion is read, not tested**: the drop, the lift, a resize,
  the sessions panel opening onto a conversation and a conversation's
  tool line slide-in all honour it, but nothing flips the
  system setting under test, so the check is by a person only.
- **A card holding the keyboard does not take the chord's modifiers**:
  checked by hand, since the chord is an event tap in another process.
- **On macOS, the pointer at the notch peeks the panel, on a notched
  screen and at the top centre of one without; a click on the page
  under a peek presses nothing**: checked by hand.
- **On macOS, the sessions window and the answer card let the pointer
  through by a read**, every `NOTCH_POLL` and `POINTER_POLL`: a click
  within that long of the pointer crossing the panel's edge may land on
  the side it just left.
- **On Linux, a click on the clear ground or the shadow's room reaches
  what is behind, and pointing there moves no keyboard**: the window's
  GTK input region is the panel's strip, so Hyprland (and an X11 server)
  hands the pointer — and with it follow-mouse focus — to the window
  beneath. Not yet checked by hand, on Hyprland or on X11.
- **The shadow's room is its widest layer's reach**, not a measure of
  what it paints: `shadow-xl` above the panel is carried clear by its
  offset, left unroomed; whether the clip at the window's edges shows is
  checked by eye.
- **No peek at the top of the screen on Linux — deferred.**
  `Surface::read_notch` reads nothing off macOS, so on Linux the
  sessions panel never peeks and opens only from `Sessions…`, dropping
  as any card does.
- **Numbers cross as JS numbers** (`dangerously_cast_bigints_to_number`).
  Post counts and prompt numbers are assumed below 2^53; a JSON-RPC
  request id above it loses precision on the consent page.
- **A release build without the CLI refusing to start** has no test.
- **G4 reads only the classes written in `src/surfaces/**`.** A look a
  page reaches through another folder (`src/lib`) is not checked as a
  page's; inline `style` is held only by the
  literals `tests/design.rs` refuses.
- **G1 reads Tailwind's unstable design-system API**
  (`__unstable__loadDesignSystem`). A Tailwind upgrade that changes it
  fails G1 loudly, never silently.
- **A spacing step on the design system's grid but not the one the
  design chose for that spot passes every guard**: checked by review
  only.
- **Motion is code's**: durations and easings stay in `tokens.css`.
- **The pages' tests may run in Chromium locally** (`SRAVA_BROWSER`),
  which is not the engine that ships; CI runs WebKit.
- **The pinned looks are Chromium's.** CI's WebKit skips
  `looks.test.tsx`; how WebKit draws the same classes is checked by eye.
- **A debug build trusts whatever serves `devUrl`** with every window's
  grant.
- **A mark is read back from `_meta`, which ACP does not promise to
  keep.** A replayed question's thumbnail is the image whose `_meta`
  says it is a mark (`mark_of`); an agent that drops `_meta` from what
  it replays shows no thumbnail there.
- **A conversation's bookkeeping reaches only the log, and a replay's
  not even that**: the bookkeeping in a load's replay is drawn nowhere
  and logged by nobody, as Session Manager holds it.
- **Every exchange of the run is kept**, until the session is loaded
  again — its words, reasoning, tool lines and mark, never its screens.
- **A reply handed back to the card waits for its next change**: a
  conversation put away mid-reply hands the reply to the card when Turn
  View next shows the turns, not at once.
- **The panel is sent whole on each change while out**, a reply
  streaming in any session included, with every row's mark as a
  `data:` URL. Each session's exchanges are read again only when they
  change; the conversation's finished replies are parsed again with
  each send.
- **No page reports a consent dismissal.** The consent page's Escape
  presses the declining option; `ConsentAsk::dismissed` and its
  `Dismiss` report are reached only from tests.
