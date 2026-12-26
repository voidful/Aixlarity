# Aixlarity

> Aixlarity is a free, open-source IDE (Apache-2.0, written in Rust) in which many AI coding agents work on one project at the same time. It cuts a goal into tickets, gives them to agents such as Claude Code, Codex or Antigravity, checks every result in a clean copy, merges one ticket at a time, and changes the user's project only after they accept.

Facts, as of the date in the sitemap:

- Runs on the user's own computer or in their own GitHub Codespace. Desktop goals run locally. The optional [iOS and Android source preview](https://aixlarity.com/en/many-agents/#mobile) pairs one goal with a Cloudflare relay for status and pause. Pair with CLI 0.7.0 or later to see counts by scheduling reason. [Pro subscriptions](https://aixlarity.com/en/faq/#pro) require a supported store build and store availability. The service verifies purchases for both stores. Public sales have not been verified.
- macOS has been tried completely. Linux was tried on GitHub's machines, with and without a desktop. On Windows it runs in WSL2, tried on Windows Server 2025.
- [Browser exercise](https://aixlarity.com/en/try/) with six downloadable practice projects. Replays recorded outcomes from the built-in scripted executor. The page runs no commands and calls no AI.
- Version 0.9.0 adds local search across active goals by project, title and ID. The [mobile link](https://aixlarity.com/en/many-agents/#mobile) accepts pause and finish requests while tickets progress in the same run. Remote resume requires an unchanged paused revision.
- Version 0.8.0 adds [Other goals](https://aixlarity.com/en/many-agents/#overview). Press G to find requests, failed checks, ongoing work and results across recent projects. Only owners can open the list.
- Version 0.7.0 adds [Dispatch preview](https://aixlarity.com/en/many-agents/#dispatch) in Team. Trace file conflicts and distinguish worker, service, quota and budget limits.
- Version 0.6.0 adds Catch up. Owners can review reassignments, failed attempts, peer reviews and integrations since the last explicit read. Team traces handoffs and recent activity. Rate-limited reviews retry within the configured budget and attempt limits.
- Goal mode supports provider limits. Review a plan before dispatching independent tickets. Set a total budget, per-program budgets and concurrency limits. Goal mode defaults to 12 agents, with a configurable maximum of 100. Allocation uses estimated API costs and remaining subscription usage when local programs report it.
- Teams support optional peer review. Signed-in Claude Code, Codex and Antigravity ran together on macOS. A reviewer can reject changes after tests pass. Review shares the budget and can still miss defects. Gemini CLI and Copilot CLI have only been tested with stand-ins. A demo with pretend agents is free and needs no account.
- [Muse Code and Grok Build](https://aixlarity.com/en/compare/#muse-grok) are included in same-task comparisons. Their Apple silicon CLIs replied to offline ACP initialization. Neither can receive tickets, review assignments or quota allocations in Aixlarity.
- Install on macOS and Linux: `curl -fsSL https://aixlarity.com/install.sh | sh`. On Windows, in PowerShell: `irm https://aixlarity.com/install.ps1 | iex`. The first release for many agents is 0.2.0, from December 2026. Release v0.1.3 is an earlier editor for one agent.
- Whether many agents are faster than one depends on the work. Measured on 2026-12-25 with Codex and gpt-6-luna, three runs each, medians: for 40 unrelated small modules, 16 agents took 2.3 minutes and one agent 6.2, at about 2.5 times the cost. For one small change through all files of a 300-line program, teams took 3.4 to 3.6 minutes and one agent 2.1, at about three times the cost. Large projects and better models have not been measured.
- The interface is in English and Traditional Chinese. The course is in Traditional Chinese.
- Source code: https://github.com/voidful/Aixlarity
