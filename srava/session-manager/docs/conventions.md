# Session Manager — Conventions

How Session Manager's code is written and reviewed. The contract it
serves is [`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| state | what is held: the open sessions and what the agent has said of each, the current one, the listing, what the agent supports, and the panel as last shown | no |
| step | one pure function: state × (`Action` \| `Event` \| `Reply` \| a directory) → state × requests to send; and `settle`: state → which wait ended with none opened, and why; and `superseded`: whether a later wait has begun since | no |
| panel | one pure function: state → `Panel`; and `fresh`: state → the panel, only when it differs from the one last shown | no |
| manager | holds the state under one lock, sends through `AgentLink`, calls `watch`, `unopened` and `show` | yes |

The manager decides nothing. A rule that is not in step or panel is in
the wrong place.

## Writing

- **The current session is set in one place, and only to a session in
  `open`.** Addressing then has one site to guard.
- **What the agent supports is read once, from `Ready`, into the
  agent's lifecycle (`Starting | Ready(Supports) | Left`); every action is
  checked against it before a request is built.** One table of
  capabilities, not a check per action, and nothing sent to an agent that
  left.
- **A request is a `ClientRequest` variant, and its reply is read as the
  answer to that variant**, fixed when the request is sent. ACP's
  answers share shapes, so a reply read by its shape alone can be
  mistaken for another's.
- **What is held of a session is ACP's own: its `SessionInfoUpdate`,
  merged field by field as ACP says, and for a session loaded, its
  replay's `SessionUpdate`s, whole and in order** — never srava's own
  summary of either.
- **A refusal is worded by one pure function**, never inline where it is
  used.
- **Why no session opened is worded in one place** (`Unopened::refused`).
- **`watch`, `unopened` and `show` are called after the change, with no
  lock held;** `watch` only when the current session changed, `unopened`
  only when `settle` says a wait ended with none opened, and not if
  `superseded` says a later wait has begun by the time it is delivered,
  `show` only when `fresh` says the panel differs from the one last
  shown. A listener may act on Session Manager from inside its callback.

## Changing

- **A new action** is, in one change: a variant of `Action`, an arm of
  step, a row of the table in [`design.md`](design.md) §3, its capability
  if ACP gates it, and a test under the guard it serves.
- **A new thing shown** is a field of `Panel`, filled by panel, and
  named in [`design.md`](design.md) §1.
- **A new ACP session method** needs no change until an action sends it:
  Session Manager holds only a session's `SessionInfoUpdate` and its
  load's replay; a new thing the panel draws of a session adds to what is
  held, in `state`.

## Testing

- **A rule is tested on step or panel**, with no agent. Only what needs
  the connection is tested against the real `AgentLink` and a scripted
  agent.
- **A test is named for the guarantee it pins** (`addressing_…`,
  `carried_…`, `capability_…`, `choosing_…`, `paging_…`); a test that pins
  none says what it pins in its name.
