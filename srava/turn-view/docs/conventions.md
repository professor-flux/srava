# Turn View — Conventions

How Turn View's code is written and reviewed. The contract it serves is
[`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| state | each session's running turn and waiting prompt, the turns shown, the open questions | no |
| step | one pure function: state × (`prompt` \| `Action` \| `Event` \| `Reply`) → state × what to send | no |
| showing | pure functions: state → `[Turn]`, state → each turn's face, state → `[Question]` | no |
| turns | holds the state under one lock, sends through `AgentLink`, calls `show` | yes |

The turns part decides nothing. A rule that is not in step or showing is
in the wrong place.

## Writing

- **Each session holds at most one running turn and one waiting prompt,
  the waiting one a single slot, never a queue.** A later prompt
  replacing a waiting one is then the only thing the type allows.
- **A prompt's `Reply` is bound to its turn by the callback given with
  the request**, never by looking up the session when it arrives. A
  later turn in the same session cannot then take an earlier one's end.
- **An open question is held by its `RequestId`, and taken out before it
  is answered.** A second answer then has nothing to answer.
- **Every answer that is not a person's choice is `Cancelled`, made in
  one place.** One default, so no path can approve by accident.
- **A choice is checked against the offered options by
  `PermissionOptionId`.**
- **What the agent said is kept as ACP's `SessionUpdate`, and a raw
  message as it arrived, never a summary.** A summary drops what this
  build cannot word.
- **A refusal is made in one place, `Failure::refused`.**
- **`show` is called after a change, with no lock held, and only when
  what it is given differs from the last it was given: turns by each
  one's id, length of `said` and state.** A listener may call `prompt`
  from inside its callback; a turn's other parts never change once its
  id is minted, so the comparison holds no `said`.

## Changing

- **A new transition** is, in one change: an arm of step, a row of the
  table in [`design.md`](design.md) §3, and a test under the guard it
  serves.
- **A new `TurnState` or `Failure`** carries its own data and is named
  in [`design.md`](design.md) §1. Turn View words nothing: a person
  reads it through its screen's owner.
- **A new kind of `SessionUpdate` from ACP** needs no change: it reaches
  `said` whole.

## Testing

- **A rule is tested on step or showing**, with no agent. Only
  what needs the connection is tested against the real `AgentLink` and a
  scripted agent.
- **A test is named for the guarantee it pins** (`consent_…`,
  `attribution_…`, `one_turn_…`, `carried_…`); a test that pins none
  says what it pins in its name.
