<p align="center">
  <img src="srava/surface/app/src/design/logos/srava.svg"
       width="64" height="64" alt="srava">
</p>

<h1 align="center">srava</h1>

<p align="center">
  Ask your coding agent about what you see.
</p>

Hold a shortcut and speak, or press a shortcut and type. srava captures
your screens when you begin, adds what you point at, and sends the question
and context to your coding agent. Read its answer and respond to its
permission requests from a menu bar app.

<p align="center">
  <img src=".github/media/sessions.png" width="720"
       alt="The sessions panel: a list of conversations beside an open one, with the agent's steps and answer">
</p>

<p align="center">
  <img src=".github/media/answer.png" width="300"
       alt="An answer card with a formatted reply and a code block">
  &nbsp;
  <img src=".github/media/permission.png" width="360"
       alt="A permission card: the agent asks to run a git command, with Allow once, Allow always and Reject">
</p>

```text
Shortcut + spoken or typed question
                 │
                 ▼
Screens + regions you point at
                 │
                 ▼
Your coding agent
                 │
                 ▼
Answer + permission requests
```

## Status

srava is in active development. There are no downloadable app builds yet;
run it from source on the machine where you build it. The first packaged
release is planned for macOS.

- **macOS 14+:** screen capture, global shortcuts, speech and typed input.
- **Linux / Hyprland:** a source-build implementation; see the platform
  requirements in the [development guide](srava/README.md#platforms).
- **Windows:** not supported yet.

## What you can do

- Ask aloud or type, with screen context attached to the prompt.
- Point at regions of your screen to add visual context.
- Keep multiple agent sessions and choose which receives your question.
- Read streamed responses and answer agent permission requests.
- Choose your agent, working folder, shortcuts and microphone in Settings.

srava is a client for the
[Agent Client Protocol](https://agentclientprotocol.com/). It connects to
an agent running as a separate process. It is not itself a coding agent
or a model provider.

## Try it from source

Start with the [build and run guide](srava/README.md#building). You will need
Rust, the platform build tools, and Node.js 22+ for the interface.

Install and authenticate your agent separately. srava offers Claude and
Codex selections, or a custom ACP command; agent accounts, usage and
provider terms are separate from srava.

On macOS, the default shortcuts are **fn** to speak and **fn+shift** to
type. Grant Screen Recording, Input Monitoring and microphone access as
needed. The menu bar contains the sessions panel and Settings.

The first run downloads an English speech model, about 141 MiB. Speech is
unavailable until it finishes loading; failures currently have limited
on-screen diagnostics. Typed input does not need the speech model.

## Privacy and access

Screen context is part of a gesture's prompt: it includes captures of
every display when the shortcut is pressed, as well as selected regions.
Be mindful of private information visible on other screens.

Speech is transcribed locally using Whisper. The resulting words and
screen context are passed to your selected agent, which may send them to
its model provider. Agent tools operate with the access that agent has;
srava does not sandbox them. Review the agent's permissions and provider
policies before using sensitive workspaces.

## Inside this repository

| Part | Purpose |
|---|---|
| [`srava/`](srava/) | The gesture, speech and screen-context ACP client. |
| [`bento/`](bento/) | Agent installation and setup infrastructure. |

The two parts have separate Rust workspaces. srava's integration with
bento is deferred, as is a combined installer; installing bento is not a
prerequisite for the current srava source build.

See the [repository design](docs/design.md),
[srava architecture](srava/docs/design.md) and
[bento architecture](bento/docs/design.md) for the contracts and known gaps.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, checks and contribution
guidance. For security concerns, see [SECURITY.md](SECURITY.md).

## License

Original project code is licensed under [Apache-2.0](LICENSE).
Included third-party material retains its own terms; see
[third-party attribution](THIRD_PARTY.md).
