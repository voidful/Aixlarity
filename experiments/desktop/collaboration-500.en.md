# Team view across 25 sample products

[繁體中文](collaboration-500.md) · [Per-task results](collaboration-500.json) · [Replay script](collaboration_500.py)

All 500 product and task pairs passed on the local 0.5.0 build. This check exercises the local desktop service from Chrome with a disposable Git project for each product. Examples include recovering offline notes, publishing API changes, processing invoices and checking keyboard navigation. The role names describe fixtures. No one was surveyed by these tests.

## What we tested

Each product starts with two independent tickets and a third that depends on both. Each of 20 tasks gets its own browser context. The longer search task has 33 tickets, enough to test pagination. Five batches cover 25 products. A product and task pair counts once.

- **300 planning scenarios.** The desktop app imports a plan, shows its dependencies, and lets the operator inspect tickets, assign work, hold or prioritize tickets, adjust concurrency and spending, undo a removal, prevent self-review, or recover from a lost response. Claude, Codex and Antigravity availability is simulated. These plans never launch the vendor tools.
- **200 execution scenarios.** The built-in fake executor uses local worktrees and runs checks. Tasks include pausing and resuming, declining a request with guidance, answering grouped requests separately, rejecting an incorrect result, containing an out-of-scope edit, retracting a finding, checking file provenance, and applying and undoing changes without losing an unrelated edit.

## What the earlier build missed

On the [0.4.0 checkout fixture](collaboration-before.json), 17 of 20 tasks passed. Undoing a removal left some tickets missing from the list. A lost command response prevented further input. The header clipped the control to retract a finding. Each of these paths runs on all 25 products in the current suite. A separate check caught a delay in moving held tickets to the right group. Cases 2 and 11 now check the heading as well as the row.

The [Chinese test log](collaboration-500.md) includes the build fingerprints, a timing issue in the first candidate, and rerun instructions. These checks exercise the desktop interface, not live subscription balances or model quality. They do not measure how quickly a person notices a problem or which tool they prefer.

## Reproduce

From the repository root, use Python with Playwright and Chrome or Chromium installed. Point the script at the packaged helper.

```sh
python3 experiments/desktop/collaboration_500.py \
  --binary dist/app-v0.5.0/Aixlarity.app/Contents/Helpers/aixlarity \
  --output /tmp/collaboration-500.json
```

Use `--cases 8 11 17` to focus on the three original regressions. Use `--baseline` when replaying a version without Team view. A nonzero exit status indicates a failed check.

## Separate checks

- [Large drafts](large_team.py) with 1,000 and 5,000 tickets showed 999 and 4,999 downstream tickets for the root. Only 24 cards render initially. Search opened the last ticket in both drafts. These drafts never started agents.
- A [recovery test](../../crates/aixlarity-cli/tests/goals.rs) with a 100-agent ceiling and 1,000 tickets passed in 342.56 seconds locally. Every tenth simulated ticket hands in the wrong result on its first attempt. The test kills the engine after at least 40% have been integrated, restarts it, verifies dependency order and unique integration, then checks every applied file.
- The [macOS app trial](../../packaging/macos/Aixlarity.swift) passed in a hidden native WebKit window on Apple silicon. It opens the demo, switches to Team, expands a handoff, returns to the timeline and takes a snapshot.

These checks are outside the 500 scenarios. The [test log](collaboration-500.md) includes commands to reproduce them.

## Comparing your own workflow

Try the same change under comparable conditions with the tool you normally use. Keep the starting revision, budget and acceptance tests consistent. Include failures and manual fixes. You can [preview feedback privately](https://aixlarity.com/feedback/index.html?lang=en) and choose whether to share. The [analysis procedure](../feedback/README.md#english) counts reviewed participants separately and excludes simulations.
