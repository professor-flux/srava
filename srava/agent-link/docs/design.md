# Agent Link — Design

Agent Link carries ACP v1 between srava and one agent process. It starts
the agent, speaks the protocol, and passes every message both ways in
ACP's own types. It is the innermost component and uses no other
([system design](../../docs/design.md) §4).

It does not choose a session, know what a turn is, word anything for a
person, or decide how the agent's questions are answered. None of these
is part of its contract.

Recurring patterns of its code are in [`conventions.md`](conventions.md).

## 1. Contract

Agent Link owns `AgentLink`. What crosses it is ACP v1's own types, and
one addition, `Raw`, for a message this build's schema cannot read.

```
AgentLink {
  start   : (Event → ()) → ()
  request : ClientRequest × (Reply → ()) → ()
  notify  : ClientNotification → ()
  answer  : RequestId × RequestPermissionResponse → ()
}

Event = Ready(InitializeResponse)
      | Updated(SessionNotification)
      | Asked(RequestId, RequestPermissionRequest)
      | Unnamed(SessionId?, Raw)
      | Left

Reply = Answered(AgentResponse)
      | Refused(Error)
      | Unnamed(Raw)
      | Unanswered

Client {
  run          : AcpAgent → () | Unreachable
  stop         : () → ()
  not_launched : () → ()
}

agent : Text → AcpAgent | UnknownAgent
```

| term | definition |
|---|---|
| `Raw` | a message as it arrived: its method and parameters |
| `Ready` | the agent has answered `initialize`; its capabilities are in the answer |
| `Unnamed` | something the agent sent that this build cannot read, or a request srava does not support; the session it names, if it names one |
| `Unanswered` | the agent left before answering |
| `Left` | the connection closed, or never opened; nothing more will arrive |
| `Client` | the `AgentLink` that runs one agent: `run` connects, initialises and serves until the agent leaves; `stop` ends the agent; `not_launched` says no agent could be started, so `run` will never be called |
| `agent` | the agent a name means: `claude`, or an empty name, is Claude; `codex` is Codex; any other name is a command line of its own, or `UnknownAgent` if it cannot be run |

- **A message names its own session.** Every request and notification
  that concerns a session carries its id, so Agent Link holds none.
- **`answer` is the only reply srava gives to what the agent asks.** Any
  other request from the agent is one srava does not advertise; Agent
  Link answers it as unsupported and reports it as `Unnamed`.
- **A request made before `Ready` is `Refused`; one made after `Left` is
  `Unanswered`.**
- **A notification made before `Ready` or after `Left` is dropped.** It
  is not sent then or later, and nothing reports it; a log line says so.
- **`stop` ends the agent.** The `Client`, which is not part of `AgentLink`,
  can be stopped from any thread: its agent's process tree is killed, and
  `Left` is reported, once. A stop before the client runs makes the run
  return at once.

## 2. Guarantees

Each is Agent Link's share of a system rule, or its own.

| guarantee | statement | guard |
|---|---|---|
| **Nothing is dropped** | Everything the agent sends becomes an `Event`, and every answer a `Reply`. What does not parse is `Unnamed`, never an error, and never stops the rest of a message arriving. Serves `carried` ([system](../../docs/design.md) §2). | `carried` |
| **Every question answered, once** | Every request from the agent gets exactly one response. An `Asked` gets the one `answer` gives for its id; a second `answer` for the id is ignored. A permission request that cannot be read is answered `Cancelled`, and one never answered when the agent leaves gets none, since nobody is left to receive it. Serves Consent ([system](../../docs/design.md) §3). | `consent` |
| **In order** | Events are reported in the order they arrived, and a request's `Reply` after every event that arrived before its answer. Attribution and One turn per session ([system](../../docs/design.md) §3) rest on it: a turn's words come before the answer that ends it. | `in_order` |
| **Every request gets one reply** | A `request` gets exactly one `Reply`: before `Ready`, when it cannot be written, and when the agent leaves first (`Unanswered`, before `Left`). `Left` is the last event. `Left` is reported even when the agent never started, and when the client is stopped, once however often. | `one_reply` |
| **Nothing follows `Left`** | Once the agent has left, an event that arrives afterwards is dropped, so `Left` is the last thing reported by the agent's own thread and by any call after `stop` returns. An event already past that check on the agent's thread when another thread calls `stop` is not covered (§4). | `nothing_is_reported_after_left` |
| **A send never blocks a read** | A large prompt going out never stops what the agent sends from coming in. | none (§4) |

## 3. Behaviour

**Imports.** The ACP library and its schema, v1. No other component.

**Life.** Agent Link is built with the agent to run. It starts the
agent, initialises v1 with no client capabilities, reports `Ready`,
serves until the connection ends — the agent closing it, or the
transport failing — and then reports `Left`, once. An agent that never
starts — it cannot be spawned, the connection fails before `Ready`, or
Agent Link is told it could not be launched (`not_launched`) — is
reported `Left`, once, with no `Ready` before it.

**Stop.** `stop` drops the connection, which ends the agent's process and
every process it started; what was waiting on an answer is `Unanswered`,
then `Left` is reported. It is the same `Left` as the agent leaving, so
it is reported once however the two race.

**What arrives becomes:**

| arrives | becomes |
|---|---|
| a session update that reads | `Updated` |
| a permission request that reads | `Asked` |
| a permission request that does not read | answered `Cancelled`; `Unnamed` |
| a permission request as the agent leaves | answered `Cancelled` and not kept, so no question is left with a responder nobody clears |
| any other request | answered as unsupported; `Unnamed` |
| anything else | `Unnamed` |

## 4. Open assumptions

- **`stop` killing the agent's process tree** rests on the ACP library
  killing the process group when the connection future is dropped
  (`agent-client-protocol` 2.0.0, `acp_agent.rs`, `ChildGuard`). The tests stop an in-memory agent, which
  has no process; no test pins the kill.
- **The check and the emit are not one step**, so an event that has
  passed the check on the agent's thread when `stop` runs on another can
  still be reported just after `Left`; a consumer must tolerate one. The
  two are not made one step because the emit runs with no lock held (a
  listener may call back into this client). No test pins the race, nor
  that a permission request arriving as the agent leaves is answered
  `Cancelled`: a responder cannot be made without a live connection, and
  the race needs two threads to meet inside one call.
- **A send never blocks a read** rests on the ACP library keeping its
  reader and writer apart. No test pins it.
- **In order does not hold before `start` has delivered what it held.**
  A `Reply` goes straight to its request's caller, so one made while
  events are still held for `start` arrives ahead of them.
