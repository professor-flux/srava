# Turn View — Design

Turn View runs each turn and shows it. It sends a prompt to the session
it is for, shows what the agent sends for it, and puts the agent's
questions to a person. It uses Agent Link
([system design](../../docs/design.md) §4).

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Turn View owns three contracts: `Turns`, which it provides, and
`TurnScreen` and `QuestionScreen`, the ports it is given to meet a
person through.

```
Turns {
  prompt : SessionId × [ContentBlock] → ()
  unsent : [ContentBlock] × Unopened → ()
}

TurnScreen {
  show  : [Turn] → ()
}

QuestionScreen {
  start : (Action → ()) → ()
  show  : [Question] → ()
}

Action   = Choose(RequestId, PermissionOptionId) | Dismiss(RequestId)

Turn     { id : TurnId, session : SessionId?, asked : [ContentBlock],
           said : [Said], state : TurnState }
Said     = Update(SessionUpdate) | Unnamed(Raw) | Failed(Failure)
TurnState = Running | Superseded
          | Ended(StopReason) | Failed(Failure) | AgentGone
Failure  = Refused(ErrorCode, Text) | Unreadable | Unopened(Unopened)
         | AgentStopped
Unopened = Refused(ErrorCode, Text) | Unreadable | AgentGone
Question { id : RequestId, session : SessionId,
           request : RequestPermissionRequest }
```

| term | definition |
|---|---|
| `id` | names the turn: minted when Turn View is given its prompt, never reused |
| `asked` | the prompt the turn answers |
| `said` | what the agent sent for the turn, in order; its own reply, when it ends the turn some way other than `Ended`, reaches `said` too, as `Failed` |
| `Superseded` | a later prompt for the same session cancelled this turn |
| `Ended` | the agent answered the prompt, saying how it stopped |
| `Failed` | the prompt was refused, its answer could not be read, or it was never sent: why, as `Failure` |
| `Refused` | the agent's refusal of the prompt: its code and message, never its data |
| `Unreadable` | the agent answered, but not in a way this build can read |
| `AgentStopped` | the agent stopped while the prompt waited behind a cancelled one; it was never sent |
| `session` | of a turn: the session it was sent in; none for a prompt no session could be opened for |
| `session` | of a question: the session that asks it |
| `Unopened` | why no session could be opened for the prompt: the agent refused `session/new` (its code and message, never its data), its answer named no session, or the agent is gone |
| `Dismiss` | a person put a question away without choosing; it is answered `Cancelled` |

- **`show` is given the whole list on every change**, so what is on the
  screen depends only on what has happened. Pinned by
  `a_step_that_changes_no_turn_does_not_show_the_turns_again`.
- **`show`'s list is in the order its turns began, the most recently
  begun last**, so a screen that draws one turn draws the latest. Pinned
  by `the_list_is_in_the_order_turns_began_the_latest_last`.
- **A question is shown with the session that asks it**, so a person
  never answers for a session they did not mean. Pinned by
  `consent_a_question_names_the_session_that_asks_it`.
- **A turn keeps the session it was sent in** for as long as it runs.
  Pinned by
  `attribution_a_turn_keeps_its_session_while_another_session_is_prompted`.
- **A turn's `id` is its own**, so a screen tells a later turn in a
  session from an earlier one. Pinned by
  `one_turn_a_waiting_prompt_the_agent_never_took_is_shown_failed`.

## 2. Guarantees

| guarantee | statement | guard |
|---|---|---|
| **Consent** | Every `Asked` gets exactly one answer while the agent is there: a person's `Choose` of an offered option, or `Cancelled`. A question whose turn is not running, one with no option to decline, a dismissed one, and a choice never offered are answered `Cancelled`. One still standing when the agent leaves gets none, since nobody is left to receive it. ([system](../../docs/design.md) §3) | `consent` |
| **Attribution** | What the agent sends for a session is added to that session's running turn, never to a later turn. What it sends for a session with no turn running is not Turn View's to show. ([system](../../docs/design.md) §3) | `attribution` |
| **One turn per session** | A prompt for a session with a turn running cancels that turn, and is sent once the agent answers the cancelled prompt; if the agent stops first, it is shown as a turn `Failed(AgentStopped)`, never sent. A later prompt replaces one still waiting. ([system](../../docs/design.md) §3) | `one_turn` |
| **Nothing is lost** | Everything the agent sends for a turn reaches its `said`. Serves `carried` ([system](../../docs/design.md) §2). | `carried` |
| **A prompt no session took is shown** | A prompt given through `unsent` is never sent, and is shown as a turn in no session, `Failed(Unopened(why))`; it is kept until a later turn begins, as an ended turn in a session is. Serves Addressing ([system](../../docs/design.md) §3). | `addressing` |

## 3. Behaviour

**Imports.** `AgentLink`. No other component.

| when | Turn View |
|---|---|
| `prompt` for a session with no turn running | sends `session/prompt`; the turn is `Running` |
| `prompt` for a session with a turn running | sends `session/cancel`; answers its questions `Cancelled`; the turn is `Superseded`; the new prompt waits |
| `unsent` | shows the prompt as a turn in no session, `Failed(Unopened(why))`; sends nothing |
| `Updated` or `Unnamed` naming a running turn's session | adds it to that turn's `said` |
| `Asked` for a running turn | shows the question |
| `Choose` | answers the question with that option |
| `Dismiss` | answers the question `Cancelled` |
| the prompt's `Reply` | ends the turn: `Ended`, or `Failed` with why; a waiting prompt is sent |
| the prompt's `Reply` never comes (`Unanswered`: the agent left) | the turn is `AgentGone`; a waiting prompt is not sent, and is shown as a turn `Failed(AgentStopped)` |
| `Left` | every turn not already failed is `AgentGone`; a waiting prompt is shown as a turn `Failed(AgentStopped)`; every question is withdrawn |

## 4. Open assumptions

- **Every turn in flight is shown, the turn most recently begun, and any
  that ended since it began.** A turn that has ended leaves what `show`
  is given, and what Turn View holds, once a later turn begins in any
  session: a screen is assumed to draw the latest turn, and what Turn
  View holds then does not grow with every session a person prompts.
  Pinned by `a_turn_that_ended_before_the_latest_began_is_not_kept` and
  `a_turn_that_ends_after_a_later_one_began_is_kept_until_the_next_begins`.
- **A waiting prompt replaced by a later one is never shown.** The person
  gave the later prompt for the same session while the first still
  waited; only the later is sent or shown failed. Pinned by
  `one_turn_a_later_prompt_replaces_the_waiting_one`.
- **`Cancelled` answers two different things**: a question whose turn
  went away, and one offering no way to decline. An agent cannot tell
  them apart; ACP offers no refusal that names no option.
- **Attribution has a gap.** ACP does not say which request an update
  belongs to, so an update for a session with a turn running is added to
  that turn even when it answers something else.
- **What names no session is no turn's.** An `Unnamed` event that names
  no session reaches no turn's `said`.
