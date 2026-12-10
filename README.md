<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/code-dark.svg">
    <img src="docs/assets/brand/code-light.svg" alt="Tomorrow Code" width="420">
  </picture>
</p>

<p align="center">
  <strong>Your coding agent, on your own machine.</strong><br>
  Claude Code compatible · provider-agnostic · written in Rust
</p>

<p align="center">
  <a href="https://github.com/tomorrow-dev/tomorrow-code/releases"><img alt="Release" src="https://img.shields.io/github/v/release/tomorrow-dev/tomorrow-code?include_prereleases&sort=date&label=release&color=09090b"></a>
  <a href="LICENSE"><img alt="License: FSL-1.1-ALv2" src="https://img.shields.io/badge/license-FSL--1.1--ALv2-09090b"></a>
  <img alt="Platforms: Linux x86_64 and aarch64" src="https://img.shields.io/badge/linux-x86__64%20%7C%20aarch64-09090b">
</p>

<p align="center">
  <a href="docs/getting-started.md">Get started</a> ·
  <a href="docs/guides/self-host-vps.md">Run it on a VPS</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="https://github.com/orgs/tomorrow-dev/discussions">Discussions</a>
</p>

---

## What it is, in three sentences

Tomorrow Code is a program that writes and fixes software for you: you describe what you want, and an AI agent does
the work on your computer or on your own server. You choose how much it may do alone, and it comes back to you only
for the decisions that matter. You follow it from a terminal, a web page or your phone.

## The tool you'll use tomorrow. Today.

Writing software is turning into directing agents that write it. The teams that get there first don't type faster:
they keep agents working on their tickets around the clock, review in the morning, and ship.

Tomorrow Code is that workflow, already here. One static binary that runs your Claude Code setup on **any model you
already pay for**, lives on **your own server**, and keeps agents working while you sleep: you follow and decide
from the terminal, the browser or your phone.

```sh
curl -fsSL https://raw.githubusercontent.com/tomorrow-dev/tomorrow-code/main/release/install.sh | sh
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/media/tui-session-dark.gif">
    <img alt="A tmrw session in the terminal: asked to fix the failing tests, the agent reads the code, edits it, runs the tests green and sums up" src="docs/assets/media/tui-session-light.gif" width="900">
  </picture>
</p>

## Why Tomorrow Code

**Every model you already pay for.** Sign in with your Claude, ChatGPT (Codex) or Google (Gemini) subscription, add
API keys, or run local models through Ollama and any OpenAI-compatible endpoint. Several accounts, quotas shown,
fallback from one provider to the next. The subscriptions you pay for every month stop sitting idle at night.

**Your Claude Code setup, unchanged.** `CLAUDE.md`, settings, hooks, skills, plugins and marketplaces, MCP servers,
slash commands: tmrw reads them as they are. `tmrw import` brings in what lives in Claude Code, Codex CLI and Gemini
CLI. Nothing to rewrite, nothing to relearn.

**Self-hosted, recommended on a VPS.** Install it on a small Linux server, reach it privately through Tailscale, and
it becomes an always-on teammate: a background daemon, isolated from your laptop, that updates itself with signed
releases and rolls back on its own if a version fails to start. [Ten minutes, step by step.](docs/guides/self-host-vps.md)

**Agents that pick up the work.** Give a project a backlog file, choose how much autonomy agents get, and they work
through it in parallel worktrees, bringing you only the decisions that need you. GitHub issues sync in and can be
handed to an agent in one click.

<p align="center">
  <img alt="The Autonomy screen: one item moves from to do through questions, preparation and checks to your approval and delivery, with its work listed under it" src="docs/assets/media/autonomy-pipeline.gif" width="640">
</p>

**Everywhere you are.** A terminal UI, a web client you can install on your phone, headless mode for scripts
(`tmrw -p`, stream JSON like Claude Code), a GitHub Action that answers `@tmrw`, an HTTP API with Python and
TypeScript SDKs, and the Agent Client Protocol for Zed and other editors.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/media/web-overview-desktop-dark.png">
    <img alt="The web client on a laptop: today's overview, with a decision waiting for you" src="docs/assets/media/web-overview-desktop-light.png" width="640">
  </picture>
  &nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/media/web-sessions-phone-dark.png">
    <img alt="The web client on a phone: the sessions, working, waiting for you and finished" src="docs/assets/media/web-sessions-phone-light.png" width="186">
  </picture>
</p>

<details>
<summary>More screens (dark mode, laptop and phone)</summary>

| | Laptop | Phone |
|---|---|---|
| Home | [home](docs/public/screens/accueil-1440.png) | [home](docs/public/screens/accueil-390.png) |
| Session | [session](docs/public/screens/session-1440.png) | [session](docs/public/screens/session-390.png) |
| Board | [board](docs/public/screens/tableau-1440.png) | [board](docs/public/screens/tableau-390.png) |
| List | [list](docs/public/screens/liste-1440.png) | [list](docs/public/screens/liste-390.png) |
| Timeline | [timeline](docs/public/screens/frise-1440.png) | [timeline](docs/public/screens/frise-390.png) |
| What waits for your decision | [triage](docs/public/screens/triage-1440.png) | [triage](docs/public/screens/triage-390.png) |
| Goal health | [health](docs/public/screens/sante-1440.png) | [health](docs/public/screens/sante-390.png) |
| Usage | [usage](docs/public/screens/usage-1440.png) | [usage](docs/public/screens/usage-390.png) |

</details>

**Safe by default.** Commands run in a sandbox (bubblewrap and seccomp), a policy decides what needs your approval,
secrets are masked, every security decision is audited (`tmrw audit`), and every release is signed with minisign.

**Fast and light.** Written in Rust. On our bench machine the terminal is ready for input in about 4 ms, and an idle
session costs well under a megabyte. Performance budgets are measured at every phase and block a regression
([bench](bench/README.md)).

## Quick start

On a Linux laptop or workstation (x86_64 or aarch64):

```sh
curl -fsSL https://raw.githubusercontent.com/tomorrow-dev/tomorrow-code/main/release/install.sh | sh
tmrw login            # sign in with your Claude subscription (see the guide for ChatGPT, Gemini, Ollama, API keys)
cd your-project && tmrw
```

The installer checks the release signature, puts `tmrw` in `~/.local/bin` and starts the background service that
keeps it up to date. Details in [Getting started](docs/getting-started.md).

> [!TIP]
> The setup we recommend is a VPS: agents keep working when your laptop is closed, and you check in from your phone.
> Follow [Run it on a VPS](docs/guides/self-host-vps.md).

## Works with Claude Code

If you already use Claude Code, nothing to redo: tmrw reads its files (`CLAUDE.md`, settings, hooks, skills, MCP
servers) and never creates, changes or deletes them; what it writes goes to `.tmrw/` and `~/.config/tmrw/`. Typing
`claude` for tmrw is optional: `tmrw alias` explains how and prints the line to copy, and changes nothing. Details:
[Coming from Claude Code](docs/guides/coming-from-claude-code.md).

## How much it does alone

One choice per project, changeable at any time:

| Level | What it means |
| --- | --- |
| I approve everything | Every change and every merge waits for you. |
| I approve deliveries | Agents work freely; you approve what gets merged. |
| Autopilot | Agents work and merge on their own once the proofs are green. |

Irreversible commands still ask for confirmation at every level. See [Autonomy](docs/guides/autonomy.md).

## On your phone

Open the web client from your phone, scan a QR code to pair it, and install it as an app. Reach your server privately
through Tailscale. See [My phone](docs/guides/phone.md).

## Models and subscriptions

| Source | How you connect | Good for |
| --- | --- | --- |
| Claude subscription | `tmrw login` | Claude models on the plan you already pay for |
| ChatGPT subscription (Codex) | `tmrw login --provider openai` | OpenAI models on your ChatGPT plan |
| Google account (Gemini) | `tmrw login --provider gemini` | Gemini models |
| API keys | `tmrw login --api-key` | Pay-per-token, any supported provider |
| Ollama, LM Studio, vLLM, OpenAI-compatible endpoints | settings | Local or private models, offline work |

Each provider's own terms of service apply to your account. Full guide:
[Models and subscriptions](docs/guides/models-and-subscriptions.md).

## Documentation

- [Getting started](docs/getting-started.md): install, connect a model, first session, in about five minutes.
- [Autonomy](docs/guides/autonomy.md) and [My phone](docs/guides/phone.md): the two things to set up next.
- [FAQ](docs/faq.md).
- [Run it on a VPS](docs/guides/self-host-vps.md): the recommended setup, with Tailscale.
- [Coming from Claude Code](docs/guides/coming-from-claude-code.md): what carries over, what is different.
- [Autonomous work](docs/guides/autonomous-work.md): projects, tickets, autonomy, parallel agents.
- [Proofs](docs/proofs.md): Claude Code compatibility rates, performance and a clean console, rewritten by the nightly guard.
- [All guides, concepts and the reference](docs/README.md).

## Status

Tomorrow Code is young and moves fast. Nightly releases ship on the `latest` channel only when the full test suite
is green; `stable` releases mark the end of each phase. It runs on Linux (x86_64, aarch64); macOS is planned, and
Windows works through WSL2. Feature parity with Claude Code is tracked line by line in a public matrix.

Bug reports, ideas and questions are welcome in [Issues](https://github.com/tomorrow-dev/tomorrow-code/issues) and
[Discussions](https://github.com/orgs/tomorrow-dev/discussions). See [CONTRIBUTING.md](CONTRIBUTING.md) to
build it from source.

## Tomorrow Skills

[Tomorrow Skills](https://github.com/tomorrow-dev/tomorrow-skills) gives agents the rigor of a senior engineering
team: framing, specs and ADRs, test-driven development, atomic commits, verification and review. It works in Tomorrow
Code, Claude Code and opencode.

## License

Tomorrow Code is Fair Source under the [Functional Source License, Version 1.1, ALv2 Future
License](LICENSE): you can use it, modify it and self-host it, for yourself or your company; you can't offer it as a
competing commercial product. Every release becomes Apache 2.0 two years after it ships.
