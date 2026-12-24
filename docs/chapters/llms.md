# Aixlarity

> Aixlarity is a free, open-source IDE (Apache-2.0, written in Rust) in which many AI coding agents work on one project at the same time. It cuts a goal into tickets, gives them to agents such as Claude Code, Codex, or Gemini CLI, checks every result in a clean copy, merges one ticket at a time, and changes the user's project only after they accept.

Facts, as of the date in the sitemap:

- Runs on the user's own computer or in their own GitHub Codespace. There is no server of the project and no telemetry.
- macOS has been tried completely. Linux passes the automatic tests. On Windows it runs in WSL2; its installer for Windows has not been tried yet.
- Claude Code is the only agent that has done real work so far. Codex, Gemini CLI, Google Antigravity, and Copilot CLI are connected and can work on one goal together, but were tried only with stand-ins. A demo with pretend agents is free and needs no account.
- Install on macOS and Linux: `curl -fsSL https://aixlarity.com/install.sh | sh`. On Windows, in PowerShell: `irm https://aixlarity.com/install.ps1 | iex`. The version for many agents is not released yet, so the installer builds it from source. Release v0.1.3 is an earlier editor for one agent.
- It is not proven that many agents are faster than one. In one small trial they took about the same time and twice the money.
- The interface is in English and Traditional Chinese. The course is in Traditional Chinese.
- Source code: https://github.com/voidful/Aixlarity
