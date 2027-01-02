<p align="center">
  <img src="docs/assets/aixlarity-icon.png" width="96" alt="Aixlarity icon">
</p>

<h1 align="center">Aixlarity</h1>

<p align="center">
  <strong>One project. One AI team.</strong>
</p>

<p align="center">
  <a href="README.md">繁體中文版 README</a>
  ·
  <a href="https://aixlarity.com/en/">Website</a>
  ·
  <a href="https://aixlarity.com/en/try/">Try in browser</a>
  ·
  <a href="https://aixlarity.com/en/android/">Android closed test</a>
  ·
  <a href="https://aixlarity.com/en/many-agents/">Guide</a>
  ·
  <a href="https://aixlarity.com/en/compare/">Compared with other tools</a>
  ·
  <a href="https://aixlarity.com/en/faq/">Questions and answers</a>
</p>

<p align="center">
  <a href="https://github.com/voidful/Aixlarity/releases/latest"><img src="https://img.shields.io/github/v/release/voidful/Aixlarity?label=Download&color=006e6b&style=for-the-badge" alt="Download"></a>
  <a href="https://aixlarity.com/en/"><img src="https://img.shields.io/badge/Website-aixlarity.com-0f766e?style=for-the-badge" alt="Website"></a>
  <a href="https://github.com/voidful/Aixlarity/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-2f855a?style=for-the-badge" alt="License"></a>
</p>

<p align="center">
  <img src="docs/assets/aixlarity-ui-timeline.webp" alt="30 tickets on one timeline: folders on the left, a line for now, and what needs you on the right">
</p>

Aixlarity is an open-source platform for teams of AI agents. Assign tickets to **Claude Code, Codex and Antigravity** on the same project. Each agent gets its own working copy. Enable **peer review** to let another model request corrections after tests pass. You decide when to apply the changes.

It is teaching material as well: the website explains [how to build a harness for many agents](https://aixlarity.com/en/harness/) and how to control their tool use. The [full course](https://aixlarity.com/learn/), with real output and source code, is in Traditional Chinese.

Open **Team** to trace dependent work across agents. Sort by impact or recent activity, inspect a handoff and see which reviews need attention. Filter **Dispatch preview** to find the next batch or follow a link to overlapping work. Open **Catch up** to find reassignments, setbacks and integrations since you last marked the goal as read. [Share your experience](https://aixlarity.com/feedback/index.html?lang=en) · [Join the study or copy an invitation](https://aixlarity.com/en/participate/)

Press **G** or choose **Other goals** to [check recent projects](https://aixlarity.com/en/many-agents/#overview). Choose **Needs you** to filter by reason and find the oldest request or the one holding up the most work. Open it to read the decision before you respond. In a terminal, `aixlarity goal list --needs-you --oldest-first` checks the current project.

Choose **Longest gap** in [**Team**](https://aixlarity.com/en/many-agents/#activity) to find active tickets and reviews with the oldest updates. After 3 minutes, a shortcut appears at the top. Check the ticket ID and turn limit before intervening. A build or review may still be running. In a terminal, use `aixlarity goal list --quiet-agents` and `aixlarity goal status GOAL_ID --activity`.

Returning to several projects? Choose [**Unread progress**](https://aixlarity.com/en/many-agents/#unread) and filter by **Integrated after a setback** to find tickets that recovered. In a terminal, run `aixlarity goal list --unread` and `aixlarity goal recap --goal GOAL_ID` in your project. Marking a recap as read never grants permission or applies changes.

Choose [**Had blocked handoffs**](https://aixlarity.com/en/many-agents/#recap-search) to see affected tickets and separate peer review blocks from other handoffs. Search a recap of more than 12 tickets by title, ID or current agent. Press Enter once to focus the result and again to open it.

Which fixes are ready to verify? Filter by **Changes requested** to [find them across projects](https://aixlarity.com/en/many-agents/#corrections). Check each instruction separately, even on the same ticket. In a terminal, run `aixlarity goal deliveries --issues --goal GOAL_ID`.

Already have a plan? Open **Paste tickets as JSON** and choose **Show the plan**. You can [select a reported line](https://aixlarity.com/en/many-agents/#import) and fix the draft in place. Review each ticket’s file access and check commands before starting.

When several tickets are waiting, open [Wait overview](https://aixlarity.com/en/many-agents/#wait-overview). Find work that depends on the same ticket and see what else it needs. Search by title or ID. In a terminal, run `aixlarity goal waits` and add `--source TICKET_ID` for the affected tickets. Try it in the [online shop exercise](https://aixlarity.com/en/try/#shop).

When a ticket stops moving, [Trace wait](https://aixlarity.com/en/many-agents/#trace) follows dependencies back to pending approvals, integration or overlapping files. The same paths appear in `aixlarity goal ticket`. Use `AIXLARITY_LANG=en aixlarity goal --help` to read terminal help in English.

[Preview integrated work](https://aixlarity.com/en/many-agents/#result-review) while other agents continue. Choose **Review new changes** to see which files changed since you opened the result and which tickets edited them. The app checks the displayed version before applying or sending it. In the CLI, get the revision with `aixlarity goal diff --json` and pass it to `accept` or `push` with `--revision`.

Who changed a file? Choose its path in the [**Team report**](https://aixlarity.com/en/many-agents/#team-report). Follow links to related tickets and check the author, earlier setbacks, peer review and integration. Run `aixlarity goal explain GOAL_ID` from a terminal. With `--require-checks --json` it exits with code 3 for unfinished work or missing evidence. See the [example skill](.aixlarity/skills/explain-team/SKILL.md).

Open Team report in the [tea order](https://aixlarity.com/en/try/#shop). Retry the subtotal first, then restart and answer the permission request first. Both paths finish the order, but different checks run again during integration. The browser replays recorded runs with scripted agents. No installation or model credits required.

[**Find a request**](https://aixlarity.com/en/many-agents/#requests) lets you select a single ticket inside a group. If another window changes the same ticket, compare the edits and resolve conflicts before saving your draft.

Where did you get stuck? [Desktop analytics](https://aixlarity.com/en/faq/#desktop-analytics) is off by default. If you opt in, choose **Share a problem or request**. Only **Confirm and send** shares your answers.

## Follow a goal on your phone

**Local preview** · [Send a new request from a phone](experiments/mobile/README.md#english). Try the offline draft on an iOS simulator or Android emulator. With test Pro access, turn on **Allow requests** and use **Link phone** on your Mac to authorize one project. Encrypted requests expire in transit and can use only signed-in clients or a configured local model. Acceptance and applying changes stay on the computer. Store build 7 uses the existing single-goal link below.

Open a goal on desktop 0.24.1 or later and choose **Share → Copy pairing command**. Run the command in a terminal in the project folder. Follow the [mobile pairing guide](https://aixlarity.com/en/many-agents/#mobile) to enter the code and compare the account IDs. In a browser, use a **Full control link** only on your own device because it can approve commands. Use a **Read-only link** to let a colleague see the goal and its code.

Try the [iOS and Android preview](mobile/README.md) offline. Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. With Pro and `aixlarity mobile` in CLI 0.7.0 or later, check ticket counts by scheduling reason, spending and pending requests, or ask agents to pause. Use 0.9.0 or later for both the runner and the mobile link so that a ticket finishing in the same run does not invalidate a pause. Reviews and approvals stay on the computer.

In supported builds, open Account to see [Aixlarity Pro](https://aixlarity.com/en/faq/#pro). Link up to five desktops, let agents finish their current tickets before stopping, or resume work with prior desktop authorization. Monthly and yearly plans renew automatically. Your store shows availability and local prices. AI plans and model usage are billed separately. [Store submission and testing status](mobile/store/README.md)

[Join the Android closed test](https://aixlarity.com/en/android/) · [Copy an invitation](https://aixlarity.com/en/android/#invite) · [Mobile support](https://mobile.aixlarity.com/) · [Cloudflare relay and tests](cloud/README.md)

## Quick Start

[Mac (Apple silicon)](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-arm64.dmg) · [Mac (Intel)](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-x64.dmg) · [GitHub Releases](https://github.com/voidful/Aixlarity/releases/latest) · [Parallel team and review tests](experiments/desktop/README.md)

On macOS and Linux:

```bash
curl -fsSL https://aixlarity.com/install.sh | sh
```

On Windows, in PowerShell. It installs into the Linux that comes with Windows (WSL2):

```powershell
irm https://aixlarity.com/install.ps1 | iex
```

It compares the program with the checksum of the release. If no release runs on your system, it builds the program from source, which takes some minutes. To see what it does, read [install.sh](packaging/install.sh).

Then, in the folder of your project:

```bash
aixlarity ui
```

A page opens in your browser that only this computer can reach. To look around first, press **Open the demo**: 30 tickets and 10 pretend agents, no account, no cost.

- **Send work** with the local preview. Write the goal, open a trusted project and select **Run goal**. The app checks tools, quota and hardware, selects one planner, then dispatches independent tickets. Choose **Plan first** or write “Wait until I say go” to pause before dispatch. You apply the result.
- **Client or local** uses a signed-in client or a configured local model. Select **API billing** to use a paid API. Open **Advanced settings** only to override limits, team members or reviewers. The v0.25.0 download still requires a budget and a plan review.
- **Peer review** is optional. A second model compares the changes with the request before integration and can send them back with a reason. Both agents see the project and share the ticket budget.
- **[Track instructions](https://aixlarity.com/en/many-agents/#deliveries)** shows which tickets received an instruction and which are still waiting. Search or withdraw a message. After integration, [check the work](https://aixlarity.com/en/many-agents/#check-instruction), [open a follow-up](https://aixlarity.com/en/many-agents/#follow-up) and compare both changes. Inspired by [DeskFleet’s shared backlog](https://github.com/yet-another-ai/deskfleet/blob/66f1273096b0497f27931e57eb2710ac537f9fb6/docs/content/guide/agents.md#share-a-session-with-your-team).
- **[Handoff guard](https://aixlarity.com/en/supervision/#handoff)** checks replies before another agent receives them. Try six examples under **Mutual supervision**. The rules work offline. You can add a local model for relevance checks.
- **[Mutual supervision](https://aixlarity.com/en/supervision/)** lets you investigate missing orders and a test that always passes. Choose **Simulate an incident** to try it offline without sending any project data.
- **See the progress**: every ticket is on one timeline, or in a list.
- **Decide**: what needs you is in the right column, with what holds up work first.
- **Steer**: add work, edit tickets, talk to agents, change the order, the number of agents, or the spending limit at any time.
- **Take the result**: look at the changes, then put them into your project or send them to GitHub as a new branch.

[The exercises](exercises/README.md) walk through it step by step (in Traditional Chinese).

### Where It Runs

| Where | How to open it | Status |
|-------|----------------|--------|
| macOS | The app in `~/Applications`, or `aixlarity ui` | Implemented and tried |
| Linux | `aixlarity ui`, or `aixlarity app` for a window of its own | Implemented. Installed and opened from the menu of a desktop on GitHub's Linux machines |
| [Web](https://aixlarity.com/web-version/) | In your own GitHub Codespace, with your API key | Implemented; tried in a real codespace with pretend agents. Needs 0.2.1 or newer |
| Windows | Aixlarity in the start menu. It runs in WSL2, because Windows has no sandbox that fits | Implemented. Installed on Windows Server 2025, where pretend agents worked in their sandbox |
| Phone, colleagues | The same screen by a link, through an encrypted way in such as Tailscale | Implemented. Tried over the internet through a tunnel, and in Safari of a simulated iPhone; not yet on a real phone |

### How Far It Is

The [500 desktop scenarios](experiments/desktop/collaboration-500.en.md) are scripted checks. The [study recruiting 500 developers](https://aixlarity.com/en/participate/) welcomes real tasks, including stalled attempts and confusing progress updates. Open **?** in a goal and choose **Share feedback about a task**, or run `aixlarity feedback` to get the link. You can also [compare two tools offline](https://aixlarity.com/en/participate/#compare).

| Part | Status |
|------|--------|
| Planning, scheduling, checks, integration, recovery after a crash | Implemented |
| Peer review | Implemented. Live cross-review included a negative-input bug missed by a weak check. The overall detection rate is unknown. |
| Handoff guard | Implemented. Tested with offline cases, scripted agents and a small local model. [Measurements and limits](experiments/desktop/README.md) include misses and false alarms. |
| Cross-provider supervision, project audits and model checks | Implemented. Verified with scripted agents, temporary Git repositories and loopback provider responses. The new checks and independent opinions have yet to be tested against paid services. |
| The Claude Code you signed in to, as the agent | Implemented, up to 20 at once; tried with 5 on macOS |
| An Anthropic API key instead | Implemented, not yet tried with a real key |
| Getting a project from GitHub and sending the result back as a new branch | Implemented. A result went to the real GitHub as a branch; choosing a project from GitHub was tried only with a stand-in |
| Codex as the agent | Implemented, up to 20 at once; tried with 16, an OpenAI API key, and `gpt-6-luna` |
| Parallel team on macOS | Implemented. Signed-in Claude Code, Codex and Antigravity ran three tickets together before a dependent fourth. [Trials and desktop simulation](experiments/desktop/README.md) |
| Gemini CLI and Copilot CLI | Implemented, tried with stand-ins only |
| Databases and servers that checks need | Implemented, tried with PostgreSQL |
| How much faster than one agent | [It depends on the work](https://aixlarity.com/en/faq/). For 40 unrelated small modules, 16 agents were 2.7 times as fast, at about 2.5 times the cost. For a small change through all files, teams were slower. Measured only with the cheapest model |

The reasons behind the design are in the [project definition](docs/project-definition.md), the [report on scale](docs/research/large-scale-agents.md), the [report on the screen](docs/research/multi-agent-interfaces.md), and [200 ways to use it](docs/research/user-scenarios.md) (all in Traditional Chinese).

## How the Harness for Many Agents Works

The program around the model is called the harness. With one agent it handles tools and permissions. With many it also has to divide the work, judge it, put it together, and remember how far everything is.

```text
You say what you want
   │
Planner (read-only) ─── tickets: instructions, files it may change, checks
   │  you read the plan and press start
Scheduler (code) ────── who goes first, who wants the same files, is there money left
   │
Many agents at once ─── a directory each; a gate before every tool call, commands in a sandbox
   │  the agent says "done"
Checks (code) ───────── run in a clean copy; what fails goes back with the reason
   │
Peer review (optional)  another model checks the diff against the request and can ask for changes or help
   │
Integration (code) ──── one ticket at a time, checked again after the merge
   │
You read the changes, then put them into your project or send them to GitHub
```

On macOS, sign in to Claude Code, Codex and Antigravity (`agy login`). Open the project and choose **Use Claude, Codex and Antigravity** under **Advanced settings → Parallel team**. Check **Plan first** and select **Plan it**. Under **Ticket assignments**, click an agent to select its tickets. Dependent tickets wait for their prerequisites. A small change can stay with one agent. The terminal equivalent is `aixlarity goal plan "Build three separate modules and an integration test" --executor claude --with codex --with antigravity --budget 5`.

**Goal mode** prioritizes programs with more budget remaining. It starts up to 12 agents in parallel by default. Set individual budgets and concurrency limits per program. Costs are estimated at API prices. The scheduler also takes remaining subscription usage into account when the tool reports it. Adjust limits in the sidebar while work runs. A budget of zero pauses new assignments. Explicit owners, models and peer review rules remain in effect.

Open **Adjust allocation** to see which tickets would start, wait or move. Click a ticket to inspect it before pressing **Apply limits**. If another window changes the limits, compare again while keeping your own edits. [Try the checkout example](https://aixlarity.com/en/try/#allocation) · [Guide](https://aixlarity.com/en/many-agents/#allocation)

In the terminal, `--preview` only compares. To replace the current limits, confirm your choices and run the command again without `--preview`.

```bash
aixlarity goal plan "Build search, add tests and update the guide" --executor claude --with codex --budget 20 --agents 10 --quota claude=12,6 --quota codex=8,4
aixlarity goal quotas --preview --goal GOAL_ID --quota claude=10,4 --quota codex=10,6
```


Choose **Peer review** when creating a goal, or run `aixlarity goal plan "Search recipes by ingredient" --executor claude --reviewer codex --budget 5`. Codex reviews Claude’s tickets, and Claude reviews tickets assigned to Codex. To use one executor with two different models, specify both `--model` and `--reviewer-model`.

For independent oversight, enable **Mutual supervision across providers** or append `--supervise` to the command above. A reported model mismatch pauses the ticket. If local checks flag a high-risk change such as data loss or disabled tests, even a favorable review requires your decision on that exact change. A new instruction or recheck invalidates the previous confirmation.

Run `aixlarity audit . --no-history` for a local project check or `aixlarity canary --profile demo` for a simulated model check. Both work offline. See the [workflow, data boundaries and report formats](https://aixlarity.com/en/supervision/).

Two principles guide collaboration.

- **What code can decide is not asked of a model.** Scheduling, judging, budgets, and merging are ordinary code: repeatable and covered by tests.
- **What an agent says is a claim, not a fact.** "Says it is done", "passed the checks", and "integrated" are recorded and shown apart.

| Question | Chapter (in Traditional Chinese) |
|----------|----------------------------------|
| What belongs in a ticket, and how to cut the work so that nobody waits | [Tickets](https://aixlarity.com/tickets/) |
| Who goes first, how many at once, how the money is shared | [Scheduling](https://aixlarity.com/scheduling/) |
| Is it really done, and does it still work together with the rest | [Judging and integrating](https://aixlarity.com/judging/) |
| How agents learn what others did and what you said | [Working together](https://aixlarity.com/teamwork/) |
| How to go on after a crash | [Recovery](https://aixlarity.com/recovery/) |
| How one person steers dozens of agents | [Steering](https://aixlarity.com/steering/) |
| Whether more agents are faster | [Scale](https://aixlarity.com/scale/) |

### People Need a Harness Too

Sending every action through an "Approve" button does not make anything safer. Wherever you decide something, four principles apply:

| Principle | How |
|-----------|-----|
| **Context** | A ticket shows what its agent was told, what it did, and which files it changed |
| **Contrast** | What the agent says and what the checks found are kept apart; what is not proven comes first |
| **Consequence** | A command that needs your approval says why it is dangerous, and high impact asks every time |
| **Reversibility** | The result waits outside your project, and can be taken out again after you accept it |

## Tool Use

Agents have `Read`, `Edit`, `Write`, and `Bash`. A gate looks at every call first and gives one of three answers:

| Answer | Examples | What the agent sees |
|--------|----------|---------------------|
| **Yes** | Changing a file of its ticket, running tests | It simply runs |
| **No** | Changing someone else's file, reading credentials, `git push` | Why, and what to do instead |
| **Ask you** | `rm -rf`, `sudo` | It waits for you; the other agents go on |

The gate sees only the text of a command. What the program can really reach is limited by the sandbox of the operating system. It takes both:

- [Tools and the gate](https://aixlarity.com/tools/): the rules, and real answers of the gate.
- [The sandbox](https://aixlarity.com/sandbox/): what commands can reach, and how an agent is asked to break out.
- [Connecting an agent](https://aixlarity.com/executors/): why Claude Code is an executor here and not a model.
- [Agents that call sub-agents](https://aixlarity.com/subagents/): the other way to divide work, with personas, hooks, and permission rules.

## Try It

Both exercises use pretend agents that follow a script, so they need no account and cost nothing (in Traditional Chinese):

1. [Direct many agents](exercises/01-many-agents/README.md): 10 agents, 30 tickets, and three situations that always come up.
2. [Write a goal of your own](exercises/02-own-goal/README.md): four tickets, an agent that lies, one that leaves its scope, and a system that notices.

## Where the Code Is

```
crates/aixlarity-core/src/
├── goals.rs            # Start here: the modules for many agents
├── goals/
│   ├── spec.rs         # Format of goals and tickets
│   ├── planner.rs      # Turns your words into tickets
│   ├── scheduler.rs    # Who goes first
│   ├── engine.rs       # The one loop that changes state
│   ├── journal.rs      # Everything that happened
│   ├── gate.rs         # The decision before every tool call
│   ├── sandbox.rs      # The cage that checks run in
│   ├── checks.rs       # Judging
│   ├── repo.rs         # Copies, changes, and merges
│   ├── executor.rs     # The interface for connecting an agent
│   ├── claude.rs       # Claude Code behind that interface
│   ├── vendors/        # Codex, Gemini CLI, Antigravity, and Copilot CLI
│   └── fake.rs         # Pretend agents that follow a script
├── agent.rs            # The built-in loop for a single agent
└── tools/              # Its tools, with sub-agents in coordinator.rs
crates/aixlarity-cli/
├── src/                # The aixlarity command and the local server
└── ui/                 # The page of aixlarity ui, no build step
packaging/              # Installers, macOS app, Linux package, Windows, GitHub Codespaces
```

[Architecture](docs/architecture.md) shows how the parts fit together. [CONTRIBUTING.md](CONTRIBUTING.md) is the place to start before changing something; contributions in Traditional Chinese and English are both welcome.

## Where to Start in the Code

- [Goal mode](crates/aixlarity-core/src/goals.rs) handles planning, dispatch and integration. The desktop app and browser share the [collaboration screen](crates/aixlarity-cli/ui/).
- [Supervision](crates/aixlarity-core/src/oversight/) checks what passes between agents. Follow the [built-in agent](crates/aixlarity-core/src/agent.rs) and [delegation code](crates/aixlarity-core/src/tools/coordinator.rs) to see how tool permissions reach child agents.
- The [mobile companion](mobile/README.md) shows progress on a paired goal and allows limited remote actions.

## Where the Design Comes From

Lauren Tan’s [Loops You Can Trust](https://x.com/poteto/status/2069824386283319343) inspired checks that can stop work at each stage. For example, if a request says “wait for my approval,” we check whether a worker actually started. See [the eight articles and our design choices](experiments/verification/methods.md), the [local verification guide](experiments/verification/README.md) and [screenshots and test limits](sims/report-2027-01-02.md) in Traditional Chinese.

[How](https://github.com/poteto/how) inspired the route from an outcome to the files behind it. [Noodle’s scheduler](https://github.com/poteto/noodle/blob/main/docs/concepts/scheduling.md) informed how we explain dependencies and integration order. [pstack](https://github.com/backnotprop/pstack/tree/main/skills/show-me-your-work) and [Superpowers](https://github.com/obra/superpowers/tree/main/skills/verification-before-completion) informed the distinction between an agent’s claim and the evidence. Our [local journal reader](crates/aixlarity-core/src/goals/explain.rs) works independently of these tools.

Keeping tickets, mandates, and dispatch apart comes from [DeepSeek's dsh-superagent](https://github.com/deepseek-ai/dsh-superagent-prototype); asking before a tool is used, from the hooks of [Claude Code](https://code.claude.com/docs/en/hooks); keeping sandbox and approval apart, from [OpenAI Codex](https://github.com/openai/codex); the format of skills, from [Hermes Agent](https://github.com/NousResearch/hermes-agent); and limiting personas by taking tools away, from [agent-skills](https://github.com/addyosmani/agent-skills). Papers and other sources are on the [reference page](https://aixlarity.com/refs/).

## License

Apache-2.0
