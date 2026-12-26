# Aixlarity Architecture

## Design Goal

Aixlarity lets many AI agents work on one project at the same time, and it is a teaching project for the harness that this takes: how work is divided, judged, and put together, and how the agents' tool use is controlled. The harness is explicit, inspectable, and testable.

The current architecture has three surfaces on one runtime:

1. **`aixlarity ui`** — the main screen for many agents on one project: hand out work, steer it, and judge the result. The Rust binary serves it to a browser on the same computer. It does not use the VS Code fork. The same page also comes as an app with its own window, and as a web version in the user's own GitHub codespace, see [Ways to Open the Screen](#ways-to-open-the-screen).
2. **The editor** — the earlier VS Code fork for reviewing the work of one agent: Mission Control, Artifact Review, Browser Evidence, Terminal Replay, and Provider Control Center.
3. **Rust daemon / CLI** — the runtime that owns agent execution, goals, prompt assembly, provider adapters, tool permissions, sessions, local history, mission state, and evidence persistence.

`aixlarity ui` with its demo is the best place to begin. The Rust runtime is the source of truth.

## Core Product Bets

1. **Code decides, models work.** Scheduling, judging, budgets, and merging are ordinary code. Models plan, write, and repair.
2. **Evidence-first agent work.** Agent claims should become artifacts, transcripts, screenshots, browser recordings, test reports, and review events.
3. **Human-in-the-loop by design.** Tool approval, hunk review, artifact approval, and provider scope decisions are product surfaces, not afterthoughts.
4. **Provider neutrality.** Gemini, OpenAI, Anthropic, OpenRouter, external CLIs, and local models should share one provider model where possible.
5. **Trust and sandbox policy are engine concerns.** Prompt-only restrictions are educational but insufficient; permissions and tool availability must be enforced by the harness.
6. **Offline inspectability.** Core logic and state formats should remain readable and testable without API keys or network access.

## Control Plane Overview

```text
┌──────────────────────────────────────────────────────────────┐
│ Aixlarity IDE (TypeScript / VS Code fork / Electron)          │
│                                                              │
│ Chat / Provider / Persona / Approval                         │
│ Mission Control / Artifact Review / Visual Diff              │
│ Browser Control / Terminal Replay / Studio Policy            │
│ Editor actions: hover, Problems, selection, terminal output   │
└──────────────────────┬───────────────────────────────────────┘
                       │ JSON-RPC over Electron IPC
┌──────────────────────▼───────────────────────────────────────┐
│ aixlarity daemon / CLI (Rust)                                 │
│                                                              │
│ App facade / prompt assembly / provider adapters              │
│ Agent loop / tools / permission gates / sandbox policy        │
│ Sessions / Mission Control / Local History / Evidence export  │
└──────────────────────────────────────────────────────────────┘
```

Goals take a second path. There the agents are whole programs that the user installed, such as Claude Code, and not models called from our own loop:

```text
┌──────────────────────────────────────────────────────────────┐
│ Page of `aixlarity ui` (HTML, CSS, ES modules in the binary) │
│ Timeline and list / needs you / desk / evidence / result     │
└──────────────────────┬───────────────────────────────────────┘
                       │ HTTP on 127.0.0.1: commands, and a stream of changes
┌──────────────────────▼───────────────────────────────────────┐
│ Goals engine (Rust), also behind `aixlarity goal`            │
│ Planner / scheduler / gate / checks / integration            │
│ Forecast / layout of the picture / what changed since        │
└──────────────────────┬───────────────────────────────────────┘
                       │ one process and one small clone per agent
┌──────────────────────▼───────────────────────────────────────┐
│ `claude`, installed and signed in by the user                │
│ or pretend agents that follow a script (tests, lessons)      │
└──────────────────────────────────────────────────────────────┘
```

## Crates and Product Surfaces

### `aixlarity-core`

Owns the domain logic:

- workspace discovery and trust evaluation
- provider registry, scoped provider mutation, active-provider resolution
- prompt assembly with instructions, commands, skills, attachments, memory, and session context
- provider adapters and streaming normalization
- tool registry, tool permissions, sandbox policy, hooks, plugins, MCP tools
- dual-memory system: `MEMORY.md` + `USER.md`
- skill loading and progressive disclosure
- persona loading and engine-level tool filtering
- session persistence, checkpointing, resume, fork, replay
- Mission Control durable state: tasks, artifacts, audit log, workspace index, studio state
- evidence artifacts: code diff, terminal transcript, browser recording, screenshots, test reports
- goals: many agents on one project, see [Goal Pipeline](#goal-pipeline); `goals.rs` lists the modules
- projects that the user opened before (`projects.rs`), and GitHub through the user's own `gh` and `git` (`github.rs`)

### `aixlarity-cli`

Owns command-line interaction and JSON-RPC daemon routing:

- `exec`, REPL, JSON / JSONL output
- `providers`, `trust`, `sessions`, `checkpoints`, `history`
- IDE daemon methods such as `agent_chat`, `mission_control/load`, `artifacts/list`, `artifacts/review`, `studio/save`
- approval request / response routing for IDE-driven tool permissions
- `goal`: plan, run, steer, and accept goals from the terminal
- `ui`: the page in `crates/aixlarity-cli/ui/` and the local server for it; no build step and no dependencies
- `app`: the same page in a window of its own

### `packaging`

Owns what turns the binary into something to install or to open:

- `macos/`: a small Swift program that shows the page with the system's WebKit, and the script that builds the app and its disk image
- `linux/`: a desktop entry, and the script that builds a deb
- `codespaces/`: the dev container file and the install script of the web version

### `aixlarity-ide`

Owns the graphical harness workbench:

- Chat view with streaming Markdown, think folding, attachments, provider/persona controls
- Mission Control for task state, pending approvals, review queue, audit events, workspace index
- Artifact System with review comments, approval/rejection, evidence export
- Visual Diff Review with side-by-side/unified modes, hunk review, compare rounds, review gate
- Integrated Browser Agent evidence playback: DOM, console, network, screenshot, video
- Terminal Replay with command ownership, cwd, env summary, stdout/stderr, exit code, duration
- Provider Control Center with user/workspace scope, presets, import/export bundle, model validation
- Editor-native agent actions for diagnostics, Problems panel, selection, and terminal output
- Local History with `aixlarity-history://`, native diff editor, and one-click revert

## Configuration Model

`Aixlarity` uses a blended filesystem layout:

- global home: `~/.aixlarity/`
- workspace config: `<repo>/.aixlarity/`
- provider profiles: `providers.conf`
- active provider pins: `active-provider.txt`
- saved sessions: `~/.aixlarity/sessions/<session-id>/`
- Mission Control state: `<repo>/.aixlarity/state/mission_control.json`
- artifact mirrors and evidence bundles: `<repo>/.aixlarity/artifacts/`
- audit log: `<repo>/.aixlarity/state/audit.jsonl`
- dual memory: `<repo>/.aixlarity/MEMORY.md` + `<repo>/.aixlarity/USER.md`
- goals: `~/.aixlarity/workspaces/<name>-<hash>/goals/<goal-id>/`, outside the project so that agents cannot reach them
- user skills: `~/.aixlarity/skills/{name}/SKILL.md`
- repo instructions: `<repo>/AGENTS.md`
- optional persistent context: `<repo>/GEMINI.md`, `<repo>/CLAUDE.md`, `<repo>/AIXLARITY.md`
- agent personas: `<repo>/.aixlarity/personas/{name}.md`

## Execution Pipeline

1. IDE or CLI receives a task.
2. Workspace root is resolved; IDE additionally sends active editor context.
3. Trust state is evaluated before workspace instructions, commands, skills, and providers are loaded.
4. Provider profile is resolved from explicit request, conversation state, workspace pin, user pin, or default.
5. Prompt assembly combines task text, instructions, command expansion, skill context, attachments, memory, and session lineage.
6. Tool list is filtered by persona, sandbox, trust, and permission policy.
7. Agent loop calls the selected provider and executes tool calls through the registry.
8. Every tool call is classified by blast radius (`assess_tool_call()`: Low/Medium/High); approval is requested per the consequence-tiered gate — High impact (destructive, privileged, remote-state, network-install) pauses in every permission mode, the `approval_request` RPC carries the gate's `impact_level`/`impact_reasons`, denials may carry a human `reason` back to the model, and "always" grants are per-tool, impact-capped, and session-scoped.
9. Tool results return to the model and are also recorded as events.
10. Code diffs, browser evidence, terminal transcripts, screenshots, and reports are mirrored into artifacts.
11. Session turns, Mission Control state, audit events, and local history are persisted.
12. IDE refreshes Mission Control and Artifact Review so the user can approve, reject, continue, or export evidence.

## Goal Pipeline

A goal is a list of tickets with dependencies. One loop in `goals/engine.rs` changes its state; everything slow runs beside it.

1. A read-only planner turns the user's words into tickets: which files each may change, which tickets it waits for, and how the system checks it. In a project with more than 80 files, two to four cheap agents look around first, each with one question. A planner may divide a large goal into areas that share no files, each with a planner of its own. Code looks at the answer: a plan whose checks need a program that is not there goes back, and so does, once, a small change that was divided although its parts need one another. The user edits the plan before anything starts.
2. The project is copied as it is, including changes that are not committed. The user sees which files that includes.
3. The scheduler starts every ticket whose dependencies are integrated and whose files nobody else is changing. A ticket that only relies on what another one promises (`relies_on`, `promise`) starts at once and is judged when the promised part is integrated. A free place is filled at once. How many places there are follows from the results: four at first, more while results hold up, half when they do not (`goals/throttle.rs`).
4. Each agent works in its own small clone of the newest integrated state. Before every tool call a gate asks: is this file part of the ticket, is this host allowed, does this command have high impact?
5. "Done" is only a claim. The system applies the change to a clean copy, restores protected files, checks the scope, and runs the checks in a sandbox.
6. An agent may leave up to three findings for the others, each with a file that shows it. They are passed on until somebody else changes that file. If an agent cannot keep its promise it says what holds instead, and those who relied on it are told or reopened.
7. Changes that passed are integrated one at a time, each tested together with everything before it. If it fails, the ticket goes back with the reason.
8. The user accepts the whole result into the project, uncommitted, and can take it back.

Rules that hold everywhere:

- **The journal is the truth.** Every event is appended to `journal.jsonl`, and the state follows from it. After `kill -9` the next run continues from what is written there.
- **The system decides what is done, not the agent.** The screen keeps "says it is done", "checked", and "integrated" apart.
- **High impact asks every time.** Equal questions share one card, but an answer covers only the commands that the user saw.
- **The user can change everything while it runs.** Commands go through an inbox. An agent is stopped before its ticket changes.
- **Rust computes, the browser draws.** Layout, grouping, search, and forecast are Rust. The page gets only what changed and draws only what is visible.

Status:

| Part | Status |
|---|---|
| Planning, scheduling, checks, integration, recovery, `aixlarity ui` | Implemented |
| Claude Code as executor, up to 20 agents at once | Implemented; tried with 5 on macOS |
| Promises, early start, change notices, findings, exploration, areas, automatic number of agents | Implemented, tested with pretend agents. A real model used areas and promises; how much each of them helps was not measured |
| Pretend agents, up to 100 at once | Implemented |
| Sandbox for checks on Linux (`bwrap`) | Implemented, tried on GitHub's machines with Ubuntu 22.04 and 24.04, and in WSL2 |
| Windows | Planned. There is no sandbox to run agents and checks in, so `ui`, `app`, and `goal` say so and stop. `packaging/windows/install.ps1` installs into WSL2 instead, tried on Windows Server 2025 |
| Codex as executor, up to 20 agents at once | Implemented; tried with 16, an OpenAI API key, and `gpt-6-luna` |
| Parallel teams and peer review | Implemented. [macOS trials](../experiments/desktop/README.md) with signed-in Claude Code, Codex and Antigravity. Local agy sign-in runs in a private empty workspace. The referee checks tool requests and starts ticket commands separately under the usual sandbox. |
| Gemini CLI and Copilot CLI | Implemented, tested with stand-ins |
| Services for checks, such as a database | Implemented, tried with PostgreSQL on macOS |
| The page on other devices, links to look on | Implemented, tried through SSH, through a tunnel over the internet, and in Safari of the iOS Simulator |
| Messages to a phone or a team | Implemented, tested with stand-ins |

The reasons are in the [project definition](project-definition.md), the [report on scale](research/large-scale-agents.md), and the [report on the screen](research/multi-agent-interfaces.md) (all in Traditional Chinese).

## Ways to Open the Screen

There is one program and one page. Only the window and the way of a request differ:

| Way | Window | How a request arrives |
|---|---|---|
| `aixlarity ui` | the user's browser | from this computer; the server listens on `127.0.0.1` only |
| macOS app | a Swift window with the system's WebKit | it starts `aixlarity app --shell` and asks for links through a pipe |
| `aixlarity app` elsewhere | a Chromium window without tabs, or a browser tab | from this computer |
| Web version | the user's browser | through GitHub's forwarder, which lets in only the user who owns the codespace |

Whoever may talk to this server can start agents and approve their commands. So being on this computer is not enough, because agents are, too:

- **A link opens one window, once.** It carries a code that works for ten minutes. The page trades it for a key that is written nowhere.
- **Other names and other pages are refused.** The server checks `Host` and `Origin`. In a codespace it knows the one address that belongs to it, never a pattern: to a browser all codespaces are one site.
- **The API key stays in memory.** Anthropic is asked once whether it works, then `claude` gets it, and nobody else. The commands that agents run, and the checks, do not see it.
- **GitHub stays with GitHub's own program.** `gh` signs in and lends its login to `git` for one command. Aixlarity sees no password and no token.
- **We host nothing.** The web version runs on a computer that GitHub lends to the user. The project definition compares this with the other ways to build a web version.

| Part | Status |
|---|---|
| `aixlarity ui` and the macOS app | Implemented, tried on macOS with Chrome, Firefox, and WebKit |
| `aixlarity app` and the deb for Linux | Implemented, opened from the menu of a virtual desktop on GitHub's machines |
| Web version | Implemented; tried in a real codespace with pretend agents. It needs 0.2.1 or newer |
| API key | Implemented; a wrong key is refused, a real one has not been tried |
| Choosing a project from GitHub | Implemented; tried with a stand-in for `gh` |
| Sending the result back as a branch | Implemented; tried with the real GitHub, and with a GitLab and a Forgejo of our own |
| With a screen reader | Tried with VoiceOver on macOS: hear that an agent waits, find the question, answer it |

## Validation Model

The project keeps documentation promises tied to executable checks:

```bash
cargo test -p aixlarity-core
cargo test -p aixlarity
cargo test -p aixlarity --test goals -- --ignored   # 1,000 tickets, killed halfway; takes minutes

(cd crates/aixlarity-cli/ui && npm test)            # the page of `aixlarity ui`; needs only Node

cd aixlarity-ide
npm run test-aixlarity-quality
npm run test-aixlarity-contracts
npm run test-aixlarity-p1
npm run test-aixlarity-p2
npm run test-aixlarity-submission
npm run test-aixlarity-ui
npm run compile-check-ts-native
npm run compile
```

`test-aixlarity-quality` is the CI-safe product gate for IDE source readiness, P1/P2 capability coverage, and docs homepage quality. `test-aixlarity-submission` is the release gate: it runs the product gate and then checks generated Electron artifact identity, including macOS bundle ID, URL protocol, icon resources, compiled entrypoints, and release agent binary availability.

## Teaching Path

Use this order when teaching the architecture:

1. Run `aixlarity ui`, open the demo, and follow [exercise 01](../exercises/01-many-agents/README.md). It needs no account and costs nothing.
2. Run the goal of [exercise 02](../exercises/02-own-goal/README.md) and read its `journal.jsonl` line by line.
3. Read `goals.rs`, then `goals/spec.rs`, `goals/board.rs`, and `goals/scheduler.rs`: the format, the state, and who goes first.
4. Read `goals/engine.rs` to see the one loop that ties them together.
5. Read `goals/gate.rs`, `goals/sandbox.rs`, and `goals/claude.rs` to see how tool use is controlled.
6. Compare with `agent.rs` and `tools/coordinator.rs`, where a model hands out the work instead of code.

The chapters on the [website](https://aixlarity.com/harness/) follow the same order. Readers should leave understanding that many agents on one project are mostly a matter of ordinary code around the models.
