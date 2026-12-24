# Changelog

All notable changes to Aixlarity are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## [0.2.0] — 2026-12-24

Many agents on one project: a screen of its own for sending, managing, and
steering their work, in the browser, as an app, or in your own GitHub codespace.

### Added
- **`aixlarity ui`**: one timeline for all agents. Write what should be done and a
  spending limit, change the plan before it starts, answer what needs you, talk to
  agents, and edit, hold, or reorder tickets while they work. A free demo with 30
  tickets and 10 pretend agents needs no account.
- **`aixlarity goal`**: the same from the terminal.
- **Goals engine** (`goals/` in `aixlarity-core`): splits a goal into tickets, gives
  each agent a clone of its own, checks every result in a clean copy, and integrates
  one ticket at a time. Your project changes only when you accept, and
  you can take the result out again. A goal goes on where it was after a crash.
- **Working together** (phase 2; tried with pretend agents and in small runs with four real
  ones, and not yet shown to be faster than one agent):
  - A ticket can promise something, such as an interface. Tickets that rely on it begin at
    once instead of waiting until it is integrated.
  - Agents are told when something they build on has changed.
  - What an agent found out the hard way goes to the others, marked as unchecked.
    `aixlarity goal findings` lists it, and you can remove an entry.
  - The number of agents adjusts itself: it grows while results are good and shrinks when
    checks fail, the service refuses, or too much waits for you. `--exactly` turns that off.
  - In larger projects a few agents look around before the plan is made, and a large wish is
    divided into areas first.
  - Up to 20 Claude agents at a time.
- **Less money for nothing**: no agent starts on a ticket whose check needs a program that is
  not installed. A check that fails is also run without the change; if it says the same twice,
  it probably cannot work here, and the ticket comes to you instead of using up its tries.
  Once you have fixed the cause, **Check again** (`aixlarity goal recheck`) judges the same
  files without an agent.
- **Agents of other makers**: Codex, Gemini CLI, Antigravity, and Copilot CLI, next to Claude Code.
  Every ticket can name its agent, so one goal can mix them, and each kind has its own number
  of agents and its own usage limits. Tried only with stand-ins, not yet with a real account.
- **One line to install**: `install.sh` for macOS and Linux, `install.ps1` for Windows, where it
  installs into WSL2. Both compare checksums and ask before they change the system. A workflow
  of its own releases the app without building the older editor.
- **On other devices**: a link for your own phone, and one for colleagues that shows a goal and
  can change nothing, through an encrypted way in that you bring, such as Tailscale. Messages
  to ntfy, Slack, Teams, Mattermost, or Discord when something waits for you.
- **`aixlarity ui --background`** goes on when the terminal is closed. On a remote machine it
  prints the SSH command for your own computer.
- **Databases and servers for checks**: `.aixlarity/services.json` says how they start, every check
  gets fresh ones, and `aixlarity goal try` runs a command the way checks run.
- **Large projects**: give agents only some folders (`goal plan --only`). Git submodules are part
  of the copies, and changes in them go back into them.
- **Rules of a team**: every agent gets `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, and `AIXLARITY.md`, whether
  it knows such files or not.
- **Pictures** can be pasted into a request, or given with `--picture`.
- **What it will cost**: an estimate from your own tickets in this project. The list of goals
  shows how much disk space each takes.
- **`aixlarity goal open`** shows the result in your editor, and **`aixlarity goal issue`** reads an
  issue of GitHub or GitLab by its address.
- Goals of earlier versions can be opened and finished; a test keeps the journal of one.
- **`aixlarity goal measure`**: compares one agent with teams of several sizes, for the same
  money, and judges them by tests that no agent has seen. `experiments/` has the tasks. The
  full comparison with real agents has not been run yet.
- **App**: `packaging/macos/build.sh` builds `Aixlarity.app` with its own window and a
  disk image; `packaging/linux/build.sh` builds a deb. `aixlarity app` opens the
  screen without a terminal.
- **Web version**: runs in your own GitHub codespace (`packaging/codespaces`). There is
  no server of ours, so your key and your code never pass through us.
- **API key on the page**: checked with Anthropic at once and kept in memory only.
- **GitHub**: bring a project from GitHub, and send the result back as a new branch.
- Website: a page about the product, with the guide and the course in tabs of their own. The
  course has eight chapters on building a harness for many agents, and four on tool use, with
  output of real runs. Two research reports.
- **`aixlarity ui` in Traditional Chinese**, demo included. It follows the browser, and `?`
  switches the language and lists all keys.
- **Called when needed**: a notification in the browser if you ask for it, a bell in the
  terminal. The computer does not fall asleep while agents work.
- **Start from a GitHub issue**: read it first, then plan it. Needs `gh` with a login.
- **Install it** and **Sign in** on the page, for Claude Code. They run the commands of its maker,
  which the page shows, and the login stays with that program.
- What to do next when an agent is missing or not signed in, examples of what to write,
  and what a real goal has cost, beside the spending limit.
- A link to open a merge request when the result goes to GitLab and others like it.
- Repositories that use SHA-256 work.
- Website: every page has an address, a title, and a description of its own and can be read
  without JavaScript, also by search engines and AI assistants (`sitemap.xml`, `llms.txt`).
  New pages compare similar tools and answer common questions, and the product page and the
  guide are in English, too. Old `/#chapter` links lead to the new addresses.
- `LICENSE`: the text of Apache-2.0, which the packages already named.
- `experiments/scenarios`: 200 scenarios of 20 kinds of users, and what stands in their way.
- Exercises 01 and 02 with pretend agents. A test runs the goal of the second one.
- `node docs/validate.mjs` follows every link to a chapter, an exercise, a source file, or
  a picture.

### Changed
- `claude`, `codex`, and `gemini` in the chat keep their own permission checks in
  every mode. With `suggest` they can only read, and with `full-auto` Claude runs
  only the commands that you allowed in its own settings.
- Chats with Claude go on by a recorded session ID instead of "the latest one".
- The generic "External CLI" provider says that it needs a program instead of
  answering with made-up text.
- The website, both READMEs, and the exercises are about two subjects only: the harness
  for many agents, and tool use. The VS Code based app is now called the editor.

### Fixed
- The Codex settings template used two settings that Codex does not know.
- With git 2.56, sending a result to GitHub left a remote-tracking branch in your project.
- On Linux, installed packages were often copied again for the next check although
  nobody had changed them.
- On the website, first visitors saw a blue frame around every chapter.
- The website has the look of the product now. Its text no longer waits for an animation,
  which on a busy computer could leave a page blurred for seconds. The up and down keys
  scroll instead of changing the chapter, and the back button of the browser goes back.
- In small windows, the timeline of `aixlarity ui` cut off the lower end of letters.

### Removed
- Website: thirty chapter files that the list of chapters no longer named (`ch1`–`ch25`,
  `u1`–`u4`, `prompt`) and the old prompt `docs/ANALYSIS_PROMPT.md`. No page led to
  them. A check now fails when a chapter file is not in the list.
- Website: thirty-three chapters about a single agent, the editor, model providers, and
  comparisons with other products, the pictures of the editor, and its download panel. The
  editor stays on GitHub Releases.
- Exercises 01 to 05 about a single agent. They named chapters and answer files that did
  not exist.
- Roadmap chapter: the old order, which put many agents last, is replaced by the five
  phases of `docs/project-definition.md`.

### Not Tried Yet
- A real codespace, a real API key, and more than 5 real agents at once.
- Real accounts of Codex, Gemini CLI, Antigravity, and Copilot CLI, and a real phone.
- Tried only on GitHub's machines, by `.github/workflows/outside.yml`: Linux, Windows with
  WSL2, SSH, a tunnel over the internet, GitHub, GitLab, Forgejo, and VoiceOver.
- Whether many agents are faster than one at equal cost.

## [0.1.3] — 2026-06-11

The dual-sided harness release: the runtime now enforces consequence-tiered
approvals, and the IDE puts context, contrast, consequence, and reversibility
one click from every decision.

### Added
- **Consequence-tiered permission gate** (`assess_tool_call()` in
  `aixlarity-core`): every tool call is classified Low / Medium / High by
  blast radius. High-impact actions (destructive commands, privilege
  escalation, remote-state changes, package installs) pause for approval in
  **every** permission mode, including `full-auto`.
- **Deny with reason**: rejecting a tool call can carry a one-line note that
  is forwarded to the model as `user_reason`, so it changes course instead of
  retrying blind. The note is preserved in the approval artifact and audit log.
- **Runtime verdict on approval cards**: `approval_request` now carries
  `impact_level` / `impact_reasons` from the Rust gate; the IDE renders that
  verdict (badged "runtime verdict") instead of re-deriving its own.
- **Safety presets**: a single beginner-facing Safety control with three
  plain-language postures (Review Everything / Edit Freely, Ask to Run /
  Work Independently) that write through to the exact sandbox + permission
  values; advanced dropdowns stay one click away and both stay in sync.
- **Beginner welcome card** with starter prompts (fill the input, never
  auto-send) and a "connect a model" hint when no provider is configured.
- **Plan-mode quick actions**: when a Planning turn finishes, one-click
  "Approve Plan & Execute" / "Ask for Changes".
- **Turn-budget Continue chip** when a run stops at max turns.
- **One-click reversibility**: "Open Local History" on approval cards and a
  "Review" pill on the changed-files bar.
- **`Cmd/Ctrl+L`** opens the agent chat and focuses the input (skipped while
  the terminal has focus).
- **Friendly missing-API-key card** with an "Open Model Settings" button
  replacing the raw daemon error on first run.
- New teaching-site chapter **"雙面 Harness：人也需要框架"** plus a
  human-factors reference table in the sources chapter.

### Changed
- **"Always allow" semantics**: now per-tool, capped at the impact level the
  user actually reviewed, and session-scoped. Previously a single "always"
  silently upgraded the whole run to full-auto.
- `suggest` mode now also gates memory writes, skill mutations, network
  fetches, and unknown plugin/MCP tools (previously these bypassed approval).
- High-impact approval cards render with a red frame; medium stays yellow.
- Conversation close is now a two-step confirm (it also deletes the backend
  session, which cannot be undone from the UI).
- Permission, sandbox, and approval copy rewritten in plain language across
  the IDE and the docs site.

### Fixed
- UI smoke test no longer triggers a blocking macOS "Keychain Not Found"
  dialog on the host (launches Electron with in-memory secret storage and a
  mock keychain).
- Docs gate simulator no longer claims full-auto "never asks".

## [0.1.2] — 2026-06-08

- Slim release packages; daemon binary embedded in IDE packages.
- macOS release signing and DMG validation fixes.
- Docs site SEO and performance pass.

## [0.1.1] — 2026-06-05

- Cross-platform release downloads (macOS / Windows / Linux, x64 + arm64)
  with SHA-256 checksums.
- Release artifact packaging fixes.

## [0.1.0] — 2026-05-28

- Initial public preview: Rust agent runtime (multi-provider, tools, trust,
  sessions, skills, MCP, hooks), VS Code-fork IDE with Mission Control,
  Visual Diff Review, Terminal Replay, Browser Evidence, Provider Control,
  and Knowledge Ledger, plus the bilingual teaching site.
