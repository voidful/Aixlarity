# Aixlarity — Development Instructions

Instructions for AI coding agents working on this codebase.

## Project Purpose

Aixlarity is a **multi-agent collaboration platform**. People set a goal, review the plan, allocate budgets, direct agents and decide which results to accept. The desktop app and browser share a screen served by the Rust runtime. The CLI, paired mobile app and optional feedback form have their own permission boundaries.

This is also a teaching project for the harness behind the platform. Make scheduling, tool permissions, isolation, handoff checks, evidence and recovery easy to inspect. The design draws on Claude Code, Gemini CLI, OpenAI Codex and Hermes Agent.

## Project Structure

```
Aixlarity/
├── crates/
│   ├── aixlarity-core/          # Domain logic library
│   │   ├── src/
│   │   │   ├── agent.rs           # Agent execution loop (main orchestrator)
│   │   │   ├── agent/             # Adapters, memory, permissions, runtime support
│   │   │   ├── tools.rs           # Tool trait definition
│   │   │   ├── tools/             # Built-in tools and coordinator for delegated tasks
│   │   │   ├── providers.rs       # Multi-provider management
│   │   │   ├── providers/         # Config loader, profiles, types
│   │   │   ├── prompt.rs          # Prompt assembly engine
│   │   │   ├── prompt/            # Command invocation, expansion
│   │   │   ├── session.rs         # Session persistence
│   │   │   ├── session/           # Model, render, storage
│   │   │   ├── trust.rs           # Three-level trust model
│   │   │   ├── skills.rs          # Skill system (YAML frontmatter + progressive disclosure)
│   │   │   ├── hooks.rs           # PreToolUse / PostToolUse lifecycle hooks
│   │   │   ├── plugins.rs         # Plugin JSON tool extension
│   │   │   ├── mcp.rs             # MCP (Model Context Protocol) client
│   │   │   ├── cache.rs           # Token cache (hash-based, TTL expiry)
│   │   │   ├── worktree.rs        # Git worktree execution isolation
│   │   │   ├── instructions.rs    # AGENTS.md / GEMINI.md / CLAUDE.md / AIXLARITY.md + persona loader
│   │   │   ├── config.rs          # Path detection and preferences
│   │   │   ├── commands.rs        # Custom command loading
│   │   │   ├── workspace.rs       # Workspace detection
│   │   │   ├── projects.rs        # Projects opened before, folders of this computer
│   │   │   ├── github.rs          # GitHub through the user's own `gh` and `git`
│   │   │   ├── gitlab.rs          # Issues of GitLab, and which forge an address belongs to
│   │   │   ├── programs.rs        # Finds the programs that the user installed
│   │   │   ├── lines.rs           # What such programs say while they work
│   │   │   ├── editors.rs         # Opens a result in the user's own editor
│   │   │   ├── notify.rs          # Messages to a phone or a team, without saying what for
│   │   │   ├── oversight/        # Model checks, integrity audits, and handoff guard in context.rs
│   │   │   ├── goals.rs           # Many agents on one project; its header lists the modules
│   │   │   ├── goals/             # Planner, scheduler, gate, checks and their services, integration, timeline layout, measuring
│   │   │   │   ├── readiness.rs  # No-generation preflight and phone requests using client quota
│   │   │   │   ├── allocation.rs # Per-program budgets, usage windows and dispatch
│   │   │   │   ├── view/deliveries.rs # User instructions across tickets
│   │   │   │   ├── engine/        # Handoff and peer review before integration
│   │   │   │   └── vendors/       # Codex, and all agents that speak ACP: Gemini CLI, Antigravity, Copilot CLI
│   │   │   ├── output.rs          # Output rendering
│   │   │   └── app.rs             # Command routing facade
│   │   └── Cargo.toml
│   └── aixlarity-cli/           # CLI entry point → binary name: aixlarity
│       ├── src/main.rs     # clap 4 + rustyline REPL + colored output
│       ├── src/goal.rs     # `aixlarity goal`: plan, run, steer, accept
│       ├── src/ui.rs       # `aixlarity ui`: local server for the page in ui/
│       ├── src/oversight.rs # audit, canary, handoff, and the supervision panel
│       ├── src/mobile.rs   # Link one goal to a phone with limited controls
│       ├── src/mobile/     # Local project preview, desktop approval, envelopes and relay
│       ├── src/desktop.rs  # `aixlarity app`: the same page in a window of its own
│       ├── src/door.rs     # One program behind all pages; a second start asks the first for a link
│       ├── src/share.rs    # The page on another device, and links that only show a goal
│       ├── src/codespace.rs # The web version: which addresses a GitHub codespace has
│       ├── ui/             # That page: plain HTML, CSS, ES modules; no build step
│       └── Cargo.toml
├── packaging/              # install.sh for all systems, macOS app, Linux package, Windows, and the web version (GitHub Codespaces)
├── mobile/                 # Flutter companion for iOS and Android, pairing and subscriptions
├── cloud/                  # Mobile relay and a separate opt-in feedback Worker
├── docs/                   # Website: the product, the guide, and the course
│   ├── chapters/           # What the pages say; manifest.json lists them, en/ has the English ones
│   ├── build.mjs           # Makes every page, sitemap.xml, and llms.txt from chapters/
│   ├── style.css           # Full CSS; its header explains the look
│   ├── script.js           # Search, copy buttons, keys; every page can be read without it
│   └── score.js            # The moving timeline on the product page
├── .aixlarity/                   # Aixlarity's own harness configuration (self-referential example)
│   ├── skills/             # Reusable agent skills
│   ├── commands/           # Custom slash commands (/review, /ship, /spec, /audit)
│   ├── personas/           # Agent persona definitions (Markdown + YAML frontmatter)
│   ├── providers.conf      # Provider configuration
│   └── active-provider.txt # Current active provider
├── exercises/              # Two exercises with pretend agents; a test runs the goal of the second
├── experiments/            # Is a team faster than one agent, for the same money? And 200 scenarios of users
├── AGENTS.md               # This file
└── README.md
```

## Execution paths

- `app` and `ui` use `ui.rs` and their goal and project services. The `goal` CLI reaches the same Rust domain layer. Read `goals.rs` before changing scheduling or acceptance.
- `exec` and the REPL use `app.rs`, `prompt.rs` and `agent.rs`. Built-in delegation lives in `tools/coordinator.rs`.
- Check untrusted returns in `oversight/context.rs` before reuse. A refusal stops the handoff. Keep the local semantic check opt-in. Distinguish queued instructions, delivery and actual compliance.
- Desktop, web and the offline site exercise share `ui/planning.js`. A new request uses client quota or a configured local endpoint. Paid API use is explicit. Preserve one planner, execution in a copy, tool approvals and manual acceptance. Unknown quota stays unknown. See the shared fixtures in `goals/readiness/` before changing either language's plan-only rules.
- Keep project requests in the isolated mobile preview (`experiments/mobile/README.md`). The public pairing for one goal cannot authorize a project. The native helper asks on the computer, never through a page. Test with a loopback relay and synthetic store access.
- Opening a result in an installed editor through `editors.rs` is optional. Packaging, tests and normal collaboration must work without an editor.

## Coding Conventions

1. **Keep aixlarity-core free of unnecessary dependencies.** Every new dependency must justify its inclusion. Prefer standard library solutions.
2. **Prefer plain-text, testable domain logic over framework-heavy abstractions.** Keep the main execution paths readable in plain text.
3. **Make trust and sandbox decisions explicit in the output.** When an operation is denied or requires approval, the user must see why.
4. **Treat command loading, skill loading, and prompt assembly as separate layers.** These three concerns must not be entangled.
5. **Preserve offline testability.** Core logic must be testable without network access or API keys.
6. **Document the "why", not just the "what".** Since this is a teaching project, code comments should explain design rationale, not just behavior.
7. **Reference the source product.** When a design pattern comes from Claude Code, Gemini CLI, Codex, or Hermes, note it in a comment.

## Taiwan Traditional Chinese

Write Chinese copy in natural Taiwanese Traditional Chinese (zh-TW) for the site, desktop and browser UI, terminal, mobile app, installers, release notes and examples. Use the same terms for the same states in every view. Follow the wording guide in `CONTRIBUTING.md`. Keep commands, file names, user text, raw tool output, stored records and machine-readable keys intact. Retain the English locale. Review full sentences and their context even when the vocabulary check passes.

## Key Design Decisions

- **Why Rust?** Single binary, memory safety, fast startup. Not because Rust is better than Python for agents, but because rebuilding in a different language forces you to understand every design choice instead of copying code.
- **Why multi-provider?** Teaching project must not be locked to one vendor. Students should compare how Gemini, OpenAI, and Anthropic handle tool calling differently.
- **Why YAML frontmatter for skills?** Compatibility with Hermes Agent's skill format. Progressive disclosure (metadata → full body → linked files) saves tokens.
- **Why separate MEMORY.md and USER.md?** MEMORY.md is environment knowledge (project facts). USER.md is personal preferences. Different update frequencies, different security concerns.
- **Why engine-level tool restrictions for personas?** Prompt-only restrictions ("you are a reviewer, don't write files") can be ignored by the model. Engine-level filtering removes tools from the list before the model sees them — physical isolation, not semantic suggestion. Inspired by [agent-skills](https://github.com/addyosmani/agent-skills).
- **Why `.aixlarity/personas/` as Markdown files?** Same format as skills (YAML frontmatter + Markdown body). Adding a new persona requires zero Rust code changes — just drop a file.
- **Why a consequence-tiered permission gate?** A tool-name-only gate makes `full-auto` approve `rm -rf` while `suggest` interrupts for reads. `assess_tool_call()` (agent/permissions.rs) classifies each call by blast radius (Low/Medium/High); every mode keeps the High rail (destructive, privileged, remote-state, network-install always ask), and "always" grants are per-tool, impact-capped, and session-scoped — a single consent must not become a global escalation. The terminal shows the impact and reasons before asking. Delegated agents inherit the parent’s approval handler and permission rules. Mirrors Codex's sandbox-vs-approvals split and Claude Code's deny → ask → allow precedence.
- **Why are external agents executors and not model providers in goals?** Claude Code brings its own loop, tools and sandbox. Wrapping it as a model hides all of them from our gate. As an executor it gets a ticket, a directory and a mandate, and is asked before every tool call (Claude Code's `PreToolUse` hook). Its word counts as a claim; the system checks the result in a clean copy. Codex (app-server) and the agents that speak ACP follow the same interface, and one goal can mix them: each ticket names its executor, and each kind has its own limits.
- **Why is the web version the user's own codespace?** Agents need a computer with the project, its tools, and hours of time. A page has none of that, and a server of ours would hold other people's keys and code. So the page runs where the user's agents run, and we host nothing.
- **Why does nothing but this computer reach the page?** Whoever can use it can run commands. For other devices the user brings an encrypted way in (Tailscale, a tunnel) and names its address; a guest's link shows one goal, and what it may ask is a list in `share.rs`, not a button that the page hides.
- **Why does every check start its own database?** With one for all, a test passes because of what another ticket left behind. `.aixlarity/services.json` says how services start; they live in the cage of the check and end with it.
- **Why does the installer come with `curl`?** The app has no paid signature, and macOS refuses such apps when a browser brought them. The script compares checksums, asks before it uses `sudo`, and builds from source if no release fits. It is served from `packaging/install.sh` by way of `docs/build.mjs`.
- **Why is there no "always allow" in goals?** Every command that reaches the user there has high impact, and high impact asks every time. With many agents, equal questions share one card and are answered together, but an answer covers only what was on the screen.

## What NOT to Do

- Do not add features just because they are "cool." Every feature must either (a) teach a harness engineering concept or (b) make the agent more reliable.
- Do not introduce breaking changes to the skill format without checking Hermes compatibility.
- Do not bypass the trust system. If a test needs trusted mode, mark it explicitly.
- Do not write documentation that claims a feature is "fully implemented" when it is a stub or partial implementation. Use honest status labels: Implemented, Partially Wired, Stub, Planned.

## Testing

```bash
cargo test                    # Run all tests
cargo test -p aixlarity-core        # Core library only
cargo test -p aixlarity             # CLI only (the package is named after the binary)
cargo test -p aixlarity --test goals -- --ignored   # 1,000 tickets, killed halfway; takes minutes
(cd crates/aixlarity-cli/ui && npm test)            # Page of `aixlarity ui`; needs only Node
packaging/macos/build.sh <aixlarity> <folder>       # App and disk image; packaging/linux/build.sh builds a deb
packaging/try-install.sh <aixlarity> <folder>       # Installs them into a home folder that is thrown away
node experiments/locale/taiwan.mjs  # Taiwan vocabulary in first-party source files
cargo build -p aixlarity
python3 -B experiments/desktop/supervision_checks.py --binary target/debug/aixlarity
python3 -B experiments/desktop/handoff_checks.py --binary target/debug/aixlarity --suite controls
(cd mobile && flutter analyze && flutter test)
(cd cloud && npm run check && npm test)
(cd cloud && node tests/mobile.mjs)  # After cargo build and mobile/flutter pub get
python3 -B experiments/desktop/automatic.py --binary target/debug/aixlarity
node docs/build.mjs           # Makes the website after a change in docs/chapters
node docs/validate.mjs        # Website; also compares it with its sources and with packaging/codespaces
node experiments/scenarios/count.mjs --open         # What still stands in the way of 200 scenarios
cargo clippy                  # Lint
cargo fmt --check             # Format check
```

## Documentation Website

The `docs/` directory has three tabs: the product (產品), the guide (使用說明), and the course (教學). The product comes first; teaching and instructions stay in their tabs. Every page is a file of its own that can be read without JavaScript, because search engines and AI assistants read it that way. To preview locally:

```bash
node docs/build.mjs
python3 -m http.server 8000 --directory docs
# Then open http://localhost:8000
```

The course covers two subjects: how to build a harness for many agents that work together, and tool use. Leave other subjects out. Examples show output of real runs, not made-up output.

The look comes from the icon: midnight, white, and a teal ring that a line goes through. A bar on a line is always a ticket, and orange always means "this waits for the user". The product page names what has been tried and what has not; keep both lists true.

Change the files in `docs/chapters/`, never the pages that `docs/build.mjs` makes from them, and commit both. Tabs, order, titles, and descriptions are in `docs/chapters/manifest.json`; a new chapter always needs an entry there. The product page, the guide, the comparison, and the questions exist in Chinese and in English: change both. Links inside the site begin with `/`. `node docs/validate.mjs` follows every link to a page, an exercise, a source file, or a picture.

Names of buttons in the guide are those of the page in that language (`crates/aixlarity-cli/ui/zh.js`). Every sentence of that page needs a Chinese translation there; `npm test` finds the missing ones.
