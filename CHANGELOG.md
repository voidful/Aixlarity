# Changelog

All notable changes to Aixlarity are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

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
