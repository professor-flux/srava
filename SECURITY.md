# Security

## Reporting a vulnerability

Report vulnerabilities privately through
[GitHub private vulnerability reporting](https://github.com/professor-flux/srava/security/advisories/new).
Sign in to GitHub and use the reporting form; reports are shared privately
with the repository's maintainers.

Do not disclose vulnerabilities, credentials, private screen captures or
exploitable reproductions in public issues or pull requests. Include the
commit or version affected, reproduction steps and the impact, with any
sensitive data removed from examples.

## Project status and boundaries

srava is in development; there are no maintained packaged releases or
published security-support windows yet.

- Prompts can include captures of every display, not just a selected region.
- Speech is transcribed locally; words and images go to the selected agent,
  whose provider and tools determine further processing and access.
- srava does not sandbox the agent. bento's boxes separate configuration,
  not filesystem or process access.

Review the [README](README.md#privacy-and-access) and the selected agent's
policies before using sensitive data. This policy covers the project's own
code; report issues in independently maintained agents or dependencies to
their respective maintainers through their private reporting channels.
