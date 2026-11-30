# srava — Design

srava is a client for the Agent Client Protocol (ACP) in which a prompt begins
with a chord. A person holds it and asks — aloud while holding it, or typed
after letting go — and may point by moving the pointer. The agent receives the
words, every screen as it was when the chord went down, and what was pointed
at. Everything after the prompt is ACP v1, spoken to an agent running as its
own process; srava is not an agent and extends no part of the protocol.

Recurring patterns of the code are in [`conventions.md`](conventions.md).

## 1. Overview

```
                              person
                         sees ▲   │ acts
                              │   ▼
  ─────────────────────── Surface ─────────────────────────────────
    chooses   │           asks,   │     reads  ▲     │ answers   │ changes
    session   │           points  │            │     │           │ settings
              ▼                   ▼            │     ▼           ▼
        Session Manager     Prompt Builder ──▶ Turn View     Settings
              │                        prompt  ▲     │
              │ instructions                   │     │ prompts,
              │                                │     │ answers
              ▼                                │     ▼
  ────────────────────── Agent Link ──────────────────────────
                              ▲ │
                              │ ▼ ACP
                              agent

  Launcher builds the six, connects them, and hands each prompt,
  with the session it is for, to Turn View.
```

| term | definition |
|---|---|
| prompt | what a person asks, with every screen as it was when they began and what they pointed at; sent as one ACP prompt |
| session | one conversation with the agent, named by the agent. srava may hold several |
| turn | a prompt sent in a session, and everything the agent sends for it until it reports the turn over |
| instruction | a request to the agent about sessions: to list, open, load, resume or close one |

## 2. The governing rule

> **srava may transform what ACP carries. It may not be the reason anything
> ACP carries is unavailable.**

- Contracts use ACP's own types wherever ACP defines the thing, so an addition
  to the protocol reaches a person with no change to srava. Guard:
  structural.
- What srava cannot name still reaches a person, as an unnamed thing; the
  agent's housekeeping reaches the log. Guard: `carried`.

## 3. System invariants

Each holds across components; what holds inside one is in that component's
doc.

| invariant | statement | guard |
|---|---|---|
| **Consent** | Every permission request gets exactly one answer while the agent is there: the person's choice, a refusal, or `Cancelled`. An unreadable request, a dismissed question or an option never offered never approves; when in doubt, refuse. One never answered when the agent leaves gets none, since nobody is left to receive it. | `consent` |
| **Attribution** | What the agent sends is shown with the turn it belongs to, never with a later turn's or as an instruction's answer. | `attribution`; a gap (§5) |
| **Addressing** | A prompt from the chord goes only to the chosen session; with none chosen, a new session is opened and chosen, and the prompt goes to it; when none can be opened, the prompt is shown failed, with why. A message written in a session's conversation goes to that session, whichever is chosen. | `addressing` |
| **One turn per session** | A prompt for a session with a turn running cancels that turn and is sent once the agent reports it over. | `one_turn` |

## 4. Components

```
  Launcher ──▶ each of the six below
    │
    ▼
  Surface
    ├──▶ Prompt Builder
    ├──▶ Settings
    ├──▶ Session Manager ──┐
    └──▶ Turn View ────────┴──▶ Agent Link
```

An arrow means "depends on, and uses the contract of". The component depended
on owns the contract, and states it in its own doc; no arrow points back.

| component | its step | owns | uses |
|---|---|---|---|
| [**Agent Link**](../agent-link/docs/design.md) | carries ACP between srava and one agent process | `AgentLink` | — |
| [**Session Manager**](../session-manager/docs/design.md) | holds the open sessions and which is current; lets a person list, open, load, resume, close and choose sessions | `ChosenSession`, `SessionsScreen` | `AgentLink` |
| [**Prompt Builder**](../prompt-builder/docs/design.md) | builds a prompt from what a person asks, their screens and what they pointed at | `Prompts`, and the ports it meets the world and a person through | — |
| [**Turn View**](../turn-view/docs/design.md) | runs each turn in its session and shows it, and puts the agent's questions to the person | `Turns`, `TurnScreen`, `QuestionScreen` | `AgentLink` |
| [**Settings**](../settings/docs/design.md) | holds what a person chooses about how srava behaves, checks each value once when it is built, keeps them in a file, and changes them through one screen | `Store`, `SettingsScreen`, `LoginItem` | — |
| [**Surface**](../surface/docs/design.md) | draws every screen the components show and reports what a person does; decides how and whether a thing is shown; never what happened, and never what is sent to the agent, so a rule never hides in a page and a look never needs a component's change | `Surfaces`, the window table, the tray | `SessionsScreen`, `TurnScreen`, `QuestionScreen`, `SettingsScreen`, `LoginItem`, and Prompt Builder's ports that meet a person |
| [**Launcher**](../launcher/docs/design.md) | builds the six, connects them (Session Manager and Turn View are built again for each agent), and hands each prompt, with the session it is for, to Turn View; applies each setting a person changes to the parts it builds; decides only what lies between them | — | all |

Every screen — Session Manager's, Settings', Turn View's and Prompt
Builder's — is drawn in Surface's one Tauri app, with one page bundle; the
typed field is drawn on Turn View's answer card, and the chat field in the
conversation beside the sessions list.

## 5. Open assumptions

- **Only the latest turn is drawn on the answer card.** A turn from
  before srava started, in a session not loaded since, is shown nowhere:
  srava making what ACP carries unavailable (§2). How each screen draws
  what it is given is [Surface's](../surface/docs/design.md) own.
- **What the agent sends for a session with no turn running is held by no
  one**, but for a `session_info_update`'s fields, which Session Manager's
  panel holds, and a load's replay, which it keeps whole; and what names
  no running turn and no readable update reaches no one either. An
  `Unnamed` event naming no session, or a session with no turn running,
  is in no turn's `said` and in no session's info, which holds only a
  `SessionInfoUpdate`; `carried` (§2) does not hold for the rest.
- **Attribution has a gap.** ACP does not say which request a session
  update belongs to; how each component resolves it is
  [Turn View's](../turn-view/docs/design.md) §4 and
  [Surface's](../surface/docs/design.md) own.
- **Several sessions on one connection** is implied by ACP — every message
  names its session — but not stated by it.
- **A turn's end rests on ACP v1.** An agent that answers a prompt on
  acceptance would end every turn at once.
- **The dependency rule is machine-checked for Surface alone.** Surface's
  `structure_…` tests refuse any edge from it but to the four components
  whose screens it draws and to each platform's native binding —
  `srava-hyprland`, Prompt Builder's platform crate, on Linux, which
  Surface places its windows through — and any edge up into Launcher,
  dev-only ones included; every other component's arrows rest on review.
