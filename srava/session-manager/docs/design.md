# Session Manager — Design

Session Manager holds the sessions srava has open with the agent, and
which of them is current. A person lists the agent's sessions; opens,
loads, resumes or closes one; and chooses among those open. It uses Agent
Link ([system design](../../docs/design.md) §4).

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Session Manager owns two contracts: `ChosenSession`, which it provides,
and `SessionsScreen`, the port it is given to meet a person through.

```
SessionManager {
  directory : Path → ()
}

ChosenSession {
  watch    : (SessionId? → ()) → ()
  ensure   : () → ()
  unopened : (Unopened → ()) → ()
}

Unopened = Refused(ErrorCode, Text) | Unreadable | AgentGone

SessionsScreen {
  start : (Action → ()) → ()
  show  : Panel → ()
}

Action  = List | More | New | Load(SessionId) | Resume(SessionId)
        | Close(SessionId) | Choose(SessionId)

Panel   { listing : Listing, open : [Open], current : SessionId?,
          loading : [SessionId], asking : Bool, refused : Text? }
Listing = Unasked | Listed([SessionInfo], more : Bool) | Failed(Text)
Open    { id : SessionId, info : SessionInfoUpdate, replay : [SessionUpdate] }
```

| term | definition |
|---|---|
| `Action` | what a person did on the screen |
| `More` | asks for the next page of the listing, appended to what is held |
| `Panel` | everything the screen shows, whole |
| `Listing` | the agent's sessions as last asked for: not yet asked, listed, or why they could not be |
| `more` | the agent listed more sessions than are shown |
| `Open` | a session the agent holds open, and what it has said of it: each field of its `session_info_update`s as last set, the replay's included |
| `replay` | every update the agent sent for a session while its `session/load` was out, in order: the conversation as the agent tells it. Empty for a session opened new or resumed |
| `loading` | the sessions whose `session/load` is out, in the order sent: each leaves it for `open`, or for a refusal |
| `asking` | a request is out and its answer has not come |
| `refused` | why the last thing a person asked for was refused |
| `Unopened` | why no session could be opened for an `ensure`: the agent refused `session/new`, its answer named no session, or the agent has left or never started |

- **`watch` reports the current session at once, then every change.**
  `None` is no session current.
- **`directory` sets where new sessions open.** It is on `SessionManager`
  itself, not on `ChosenSession`, whose contract is only the current
  session. The next `session/new`, and a `Load` or `Resume` of a session
  this run never listed, use it.
- **`ensure` opens a new session when none is current**, in the
  directory last given to Session Manager, and it becomes current; with
  one current, it does nothing. It is `New` without a person asking:
  sent only after `Ready` — before it, `ensure` waits for the session
  `Ready` opens — and, like `New`'s, its refusal changes `refused`.
- **An `ensure` made with none current ends in one report**, shared by
  every `ensure` made while it waits: `watch` reporting a session current,
  or `unopened` with why none could be opened. A wait's report is not
  told if a later wait has begun by the time it is delivered: the later
  one's report answers both.
- **`show` is given the whole panel on every change**, so what is on the
  screen depends only on what has happened.
- **The screen sends `List` each time it is shown**, so the listing is
  never older than the last look.
- **`More` asks for the next page of the listing on the panel**, revealing
  sessions already held before it asks the agent for more, and appending
  what the agent answers, newest first. `List` starts a new listing: a page
  `More` fetches for one is not appended once a fresher `List` has begun.

## 2. Guarantees

| guarantee | statement | guard |
|---|---|---|
| **Current is open** | `watch` reports only a session the agent holds open. Closing the current session, or the agent leaving, reports `None`. Serves Addressing ([system](../../docs/design.md) §3). | `addressing` |
| **Nothing the agent answers is lost** | A list, what the agent says of an open session, a loaded session's replay, whole and in order, and a refusal each reach the `Panel`; a list that failed and a list that is empty are different `Listing`s. A refusal stays on the panel until the person's next action — the screen's own `List` on open does not clear it. Serves `carried` ([system](../../docs/design.md) §2). | `carried` |
| **Only what the agent supports** | `Load`, `Resume`, `Close`, `List` and `More` are sent only when the agent's capabilities in `Ready` include them, as ACP requires; otherwise they are refused on the panel. Nothing is sent after `Left`. | `capability` |
| **Choosing sends nothing** | `Choose` sends nothing, and changes only the current session, clearing `refused` — or, for a session not open or after `Left`, only `refused`. | `choosing` |
| **A wait ends** | An `ensure` made with none current is answered exactly once, the way §1 describes. Serves Addressing ([system](../../docs/design.md) §3). | `addressing` |
| **The folder follows the last one given** | A `session/new` carries the directory last given, from the built one until `directory` is called; a session already open keeps the one it opened in; a `Load` or `Resume` of a session this run never listed uses it; no `Debug` shows the directory. | `a_new_session_opens_in_the_folder_last_given`, `a_load_of_a_session_never_listed_uses_the_folder_last_given`, `a_folder_given_never_appears_in_debug` |
| **Paging** | The panel's listing is paged as §1 describes, and stays consistent across a refresh. | `paging` |

## 3. Behaviour

**Imports.** `AgentLink`. No other component.

**Life.** Session Manager is built with the directory a new session
works in: `session/new` always sends it, and `ensure`'s. `directory`
changes it for every request sent after. `Load` and `Resume` name a session that already has one, so each sends the
`cwd` the agent's last `session/list` named for it, falling back to the
directory last given only when this run never listed that session. On `Ready` it
opens a session there, and that session becomes current. On `Left`,
nothing is open and nothing more is sent: an action is refused on the
panel, and a waiting `ensure` is told `unopened(AgentGone)`.

| action | sends | then |
|---|---|---|
| `List` | `session/list` | `Listed`, or `Failed` with why |
| `More`, more of what is held than shown | nothing | more shown, from what is already held |
| `More`, needing a further page | `session/list`, with the last cursor | appended, newest first |
| `More`, nothing more held or offered | nothing | nothing changes |
| `New` | `session/new` | open, and current |
| `Load` | `session/load` | open, with the replay kept whole and as its info, and current |
| `Load`, of a session loading | nothing | refused |
| `Resume` | `session/resume` | open, and current |
| `Close` | `session/close` | no longer open; if it was current, none is |
| `Choose` | nothing | current |
| `Choose`, of a session not open | nothing | refused |
| `Choose`, after `Left` | nothing | refused |
| `ensure`, with none current | `session/new` | open, and current |
| `ensure`, after `Left` | nothing | `unopened(AgentGone)` |

A request the agent refuses changes nothing but `refused`; a refused
`session/new` an `ensure` waits on is also told to `unopened`.

## 4. Open assumptions

- **A malformed list reads as an empty one.** The schema reads a
  `session/list` answer with no readable `sessions` as an empty list, so
  such an answer is `Listed([], …)`, not `Failed`.
- **A report can still reach a later wait begun on another thread.**
  Whether a later wait has begun is checked when a report is delivered,
  before `unopened` is called; a wait begun on another thread between
  that check and the call still sees the earlier report. Closing it
  needs the listener to know which wait a report ends.
- **A replay is held whole, however long.** A loaded session's replay is
  kept in memory for as long as the session is open, with no bound; a
  very long conversation costs its whole length. Each `Panel` shares it
  rather than copying it.
