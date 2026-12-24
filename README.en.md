<p align="center">
  <img src="docs/assets/aixlarity-icon.png" width="96" alt="Aixlarity icon">
</p>

<h1 align="center">Aixlarity IDE</h1>

<p align="center">
  <strong>One project, many agents at work.</strong>
</p>

<p align="center">
  <a href="README.md">繁體中文版 README</a>
  ·
  <a href="https://aixlarity.com">Website</a>
  ·
  <a href="https://aixlarity.com/#many-agents">Guide (Chinese)</a>
  ·
  <a href="https://aixlarity.com/#web-version">Web version (Chinese)</a>
  ·
  <a href="https://github.com/voidful/Aixlarity/releases/latest">Download the editor</a>
</p>

<p align="center">
  <a href="https://aixlarity.com"><img src="https://img.shields.io/badge/Website-aixlarity.com-0f766e?style=for-the-badge" alt="Website"></a>
  <a href="https://github.com/voidful/Aixlarity/releases/latest"><img src="https://img.shields.io/badge/Download-macOS%20%7C%20Windows%20%7C%20Linux-334155?style=for-the-badge" alt="Download"></a>
  <a href="https://github.com/voidful/Aixlarity/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-2f855a?style=for-the-badge" alt="License"></a>
</p>

<p align="center">
  <img src="docs/assets/aixlarity-ui-timeline.webp" alt="30 tickets on one timeline: folders on the left, a line for now, and what needs you on the right">
</p>

You write what should be done. Aixlarity splits it into tickets and gives them to many AI agents at the same time. Each agent has a directory of its own, and only what passes the checks is integrated. Your project does not change until you accept the result.

## Quick Start

You need `git`, a C compiler, and [Rust](https://rustup.rs). The next release will bring installers; until then, build it yourself:

```bash
git clone https://github.com/voidful/Aixlarity.git && cd Aixlarity
cargo install --locked --path crates/aixlarity-cli
```

Then, in the folder of your project:

```bash
aixlarity ui
```

A page opens in your browser that only this computer can reach. To look around first, press **Open the demo**: 30 tickets and 10 pretend agents, no account, no cost.

- **Send work**: write what should be done and a spending limit. A planning agent reads the project and cuts the work into tickets.
- **See the progress**: every ticket is on one timeline, or in a list.
- **Decide**: what needs you is in the right column, with what holds up work first.
- **Steer**: add work, edit tickets, talk to agents, change the order, the number of agents, or the spending limit at any time.
- **Take the result**: look at the changes, then put them into your project or send them to GitHub as a new branch.

[Exercise 06](exercises/06-many-agents/README.md) walks through the demo step by step (in Traditional Chinese).

### Where It Runs

| Where | How to open it | Status |
|-------|----------------|--------|
| macOS | `aixlarity ui`, or an app with its own window, built with `packaging/macos/build.sh` | Implemented and tried |
| Linux | `aixlarity ui`, `aixlarity app`, or a deb built with `packaging/linux/build.sh` | Implemented, not yet tried on a real machine |
| [Web](https://aixlarity.com/#web-version) | In your own GitHub Codespace, with your API key | Implemented, not yet tried in a real codespace |
| Windows | Use WSL2 or the web version. Started directly, it says why it cannot run and stops, because there is no sandbox | Planned. WSL2 has not been tried either |

### How Far It Is

| Part | Status |
|------|--------|
| Planning, scheduling, checks, integration, recovery after a crash | Implemented |
| The Claude Code you signed in to, as the agent | Implemented, up to 8 at once; tried with 5 on macOS |
| An Anthropic API key instead | Implemented, not yet tried with a real key |
| Getting a project from GitHub and sending the result back as a new branch | Implemented, not yet tried with the real GitHub |
| Codex and Antigravity as agents | Planned |
| How much faster than one agent | Not measured yet; phase 2 compares it with a single agent at equal cost |

The reasons behind the design are in the [project definition](docs/project-definition.md), the [report on scale](docs/research/large-scale-agents.md), and the [report on the screen](docs/research/multi-agent-interfaces.md) (all in Traditional Chinese).

## The Editor: Every Step Leaves a Record

<p align="center">
  <img src="docs/assets/aixlarity-ide-mission-control.png" alt="Aixlarity IDE Mission Control screenshot">
</p>

What you can [download](#download-the-editor) today is the editor. It is based on VS Code and suits work with one agent whose changes you review piece by piece. The screen for many agents is not part of it yet.

The editor is open source, runs locally, and puts review first. It is not another chat panel inside an editor. It is an **Antigravity-style agent workbench** where tasks, approvals, diffs, terminals, browsers, providers, and learning rules all have state, evidence, and review points.

If AI agents are going to participate in real engineering workflows, they cannot simply say "done." Aixlarity makes the work inspectable:

| Product Pillar | What users get |
|----------------|----------------|
| **Mission Control** | Multi-workspace, multi-task, multi-agent orchestration with pause / resume / cancel / retry |
| **Artifact Review** | Plans, task lists, diffs, test reports, screenshots, and browser recordings become approvable artifacts |
| **Visual Diff Review** | JuxtaCode / Meld-style review across files, hunks, and AI edit rounds |
| **Evidence-first Automation** | Terminal Replay and Browser Evidence preserve command, cwd, stdout/stderr, exit code, DOM, console, network, and video |
| **Provider Freedom** | OpenAI, Anthropic, Gemini, OpenRouter, and local models can be scoped to user or workspace settings |
| **Knowledge Ledger** | Continuous learning is reviewable, exportable, and disableable instead of hidden memory |

## Our Core Idea: the Dual-Sided Harness

Most tools build half a harness: the execution framework wrapped around the model. Aixlarity's thesis is that **the human needs a harness too**. Routing every action through an "Approve" button does not make a system safe — human-factors research shows undifferentiated confirmation dialogs train mechanical clicking. What actually helps is delivering, at each decision point, exactly what the human needs:

| Principle | Meaning | In Aixlarity |
|-----------|---------|--------------|
| **Context** | See the goal, scope, and boundary before approving | Plan mode researches before executing; context evidence is captured on submit; finished plans get a one-click approve |
| **Contrast** | Never just one path; denials carry a why | Visual Diff Review per hunk; denying a tool call can attach a reason that is forwarded to the model so it changes course |
| **Consequence** | Approval friction scales with blast radius | The runtime classifies every tool call (Low/Medium/High); destructive, privileged, remote-state, and network-install actions pause for a human in **every** mode, including full-auto |
| **Reversibility** | The rollback path is one click from the decision | Approval cards and the changed-files bar open Local History directly; every file transaction can be reverted individually |

Two easy-to-get-wrong details are part of the runtime contract: "Always allow" is **per-tool, impact-capped, and session-scoped** — a single consent never escalates globally; and the risk verdict shown on an approval card comes from **the same Rust classifier that actually paused the call** (`impact_level` travels with `approval_request`), not a separate front-end guess. Beginner-mode simplification follows the same line: it collapses presentation, never the contract — the three plain-language safety presets write back the exact same runtime values.

Read the full philosophy mapped to verifiable behavior: **[the Dual-Sided Harness chapter](https://aixlarity.com/#dual-harness)**.

## Why It Matters

Aixlarity is both a product and an open engineering book. The IDE is the product surface; the Rust runtime, provider layer, tool system, trust model, and artifact system are readable implementations. You can use it directly, or use it to learn how to build your own AI agent harness.

| Differentiator | Description |
|----------------|-------------|
| **Open-source Antigravity-style IDE** | Core AI IDE workflows made inspectable, modifiable, and verifiable |
| **Apple-like product discipline** | A calm, compact interface focused on tasks, evidence, review, models, and permissions |
| **Submission-ready gates** | `quality`, `contracts`, `ui`, and `submission` tests make product readiness enforceable |
| **Teaching by product** | The docs start from the real IDE surface, then trace behavior back into runtime code |
| **No vendor lock-in** | Providers, models, scopes, and secret hygiene have explicit UI and behavior contracts |

## Product Website

🌐 **[aixlarity.com](https://aixlarity.com)**

The homepage shows the screen for many agents and three ways to open it, then the editor. The chapters map Mission Control, Artifact Review, Browser Evidence, Terminal Replay, Provider Control, and Knowledge Ledger back to harness engineering concepts.

### Entry Paths

| Time | Path | For |
|------|------|-----|
| 5 min | Home → IDE Demo Workshop | Quickly understand what the editor does |
| 10 min | IDE Harness Lab → Aixlarity IDE | Learn the core UX of an agent workbench |
| 25 min | Guide → [Exercise 06](exercises/06-many-agents/README.md) | Direct 10 pretend agents and see what changes when one becomes many |
| 30 min | Evidence → Provider → Trust → Knowledge Ledger | Evaluate reliability, reviewability, and control |
| 1 hour | Comparison → Source code | Fork, modify, or build your own agent IDE |

## Download the Editor

The release workflow builds native macOS, Windows, and Linux x64/arm64 artifacts and publishes SHA-256 checksums. The latest builds are always available from **[GitHub Releases](https://github.com/voidful/Aixlarity/releases/latest)**.

| System | Download |
|--------|----------|
| macOS Apple silicon | [Aixlarity-darwin-arm64.dmg](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-darwin-arm64.dmg) |
| macOS Intel | [Aixlarity-darwin-x64.dmg](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-darwin-x64.dmg) |
| Windows x64 | [Aixlarity-win32-x64-user-setup.exe](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-win32-x64-user-setup.exe) |
| Windows arm64 | [Aixlarity-win32-arm64-user-setup.exe](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-win32-arm64-user-setup.exe) |
| Linux x64 | [deb](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.deb) · [rpm](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.rpm) · [tar.gz](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.tar.gz) |
| Linux arm64 | [deb](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.deb) · [rpm](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.rpm) · [tar.gz](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.tar.gz) |

Unsigned preview builds may require manual trust on first launch. Verify downloaded files with [SHASUMS256.txt](https://github.com/voidful/Aixlarity/releases/latest/download/SHASUMS256.txt).

## What Aixlarity Learned From Each Source

| Source | Design Patterns | Source Code |
|--------|----------------|-------------|
| **Claude Code** | Prompt assembly, Tool trait, Trust boundaries, Skill system | `prompt.rs`, `tools.rs`, `trust.rs`, `skills.rs` |
| **Gemini CLI** | Terminal-first REPL, MCP client, Token caching, Streaming | `main.rs`, `mcp.rs`, `cache.rs`, `output.rs` |
| **OpenAI Codex** | Sandbox levels, Permission model, apply-patch | `tools/container.rs`, `agent/permissions.rs`, `tools/apply_patch.rs` |
| **Hermes Agent** | Skill learning loop, Dual memory, Memory safety scan, Session search | `skills.rs`, `tools/memory_tool.rs`, `tools/skill_manager.rs` |

## Command Line: Talk to One Agent

```bash
git clone https://github.com/voidful/Aixlarity.git && cd Aixlarity
cargo build --release

# Set at least one API key
export GEMINI_API_KEY="AIza..."      # Highest free quota

# Start interactive REPL
./target/release/aixlarity

# Or run a single task
./target/release/aixlarity exec "Explain the architecture of this codebase"
```

## Built-in Skills (10)

Aixlarity's `.aixlarity/skills/` directory contains reusable agent skills in YAML frontmatter format (compatible with [Hermes Agent](https://github.com/NousResearch/hermes-agent)):

code-review, systematic-debugging, tdd, writing-plans, security-audit, refactoring, documentation-review, git-workflow, performance-analysis, architecture-review

## Architecture

```
crates/
├── aixlarity-core/          # Core logic library (~12,000 lines)
│   ├── agent.rs       # Agent execution loop + Permission + Streaming + Memory
│   ├── tools/         # 11 built-in tools + coordinator (930-line DAG scheduler)
│   ├── providers.rs   # Multi-provider management (Gemini / OpenAI / Anthropic)
│   ├── prompt.rs      # Prompt assembly engine
│   ├── session.rs     # Session persistence
│   ├── trust.rs       # Three-level trust model
│   ├── skills.rs      # Skill system + YAML frontmatter + Progressive Disclosure
│   ├── mcp.rs         # MCP client
│   ├── hooks.rs       # PreToolUse / PostToolUse lifecycle hooks
│   └── goals/         # Many agents: planning, scheduling, checks, integration, timeline layout (modules: see goals.rs)
├── aixlarity-cli/           # CLI entry point
│   ├── main.rs        # clap 4 + rustyline REPL
│   ├── goal.rs        # aixlarity goal
│   ├── ui.rs          # local server of aixlarity ui
│   ├── desktop.rs     # aixlarity app: the same screen in its own window
│   └── ui/            # page of aixlarity ui, no build step
packaging/                   # macOS app, Linux package, GitHub Codespaces
aixlarity-ide/               # The editor (VS Code fork)
└── src/vs/workbench/contrib/aixlarity/browser/
    ├── aixlarity.contribution.ts
    ├── aixlarityView.ts
    └── aixlarity*View.ts          # Artifact / Diff / Provider / Knowledge / Mission modules
```

## What the Editor Does

The editor is a product surface for the harness:

| Capability | Product behavior |
|------------|------------------|
| Mission Control | Multi-workspace / task / artifact / approval control with pause / resume / cancel / retry |
| Artifact Review | Implementation Plan, Task List, Diff, Test Report, Screenshot, Browser Recording, and Terminal Transcript review |
| Visual Diff Review | Side-by-side / unified diffs, compare rounds, hunk review, review gates, and anchored comments |
| Integrated Browser Agent | DOM, console, network, screenshot, video, and action timeline become evidence |
| Terminal Replay | Command ownership, cwd, env summary, stdout/stderr, exit code, duration, and dangerous command approvals |
| Provider Control Center | User/workspace scope, presets, import/export bundles, required model fields, and secret hygiene |
| Knowledge Ledger | Rules / memory / workflow / MCP activation are reviewable, exportable, and disableable |
| Editor-native Actions | Diagnostics, Problems, selections, and terminal output can be sent to the agent without leaving the editor |

IDE validation:

```bash
cd aixlarity-ide
npm run test-aixlarity-quality
npm run test-aixlarity-contracts
npm run test-aixlarity-submission
npm run test-aixlarity-ui
npm run compile-check-ts-native
npm run compile
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Contributions in both Traditional Chinese and English are welcome.

## License

Apache-2.0
