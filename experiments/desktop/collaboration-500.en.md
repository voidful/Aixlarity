# Team view across 25 sample products

## Team reports, drafts and requests in 0.24.0

On December 29, 2026 we used a local macOS build to create 20 goals in each of 25 sample projects. All 500 [team reports](explain_500.py) matched the plan and the CLI. Of 1,350 tickets, 250 were integrated, including 50 that had failed a check before a successful retry. The reports withheld the contents of 100 blocked handoffs. All required checks passed for 100 goals. The other 400 returned exit code 3 with `--require-checks`. No results were accepted and the original projects stayed unchanged.

We opened 250 reports each in Traditional Chinese and English. From clicking Team report to seeing the correct journal revision, the median was 116 ms, the 95th percentile 171 ms and the maximum 374 ms. These timings include automation overhead and apply to this Chromium run only. The [record](explain-500-0.24.0.json) includes the browser version and binary digest.

Across Chromium, Firefox and WebKit, 24 [two-window report](explain.py) cases, 12 [concurrent edit](revisions.py) cases and 21 [request selection](pending_requests.py) cases passed. Each browser covered selecting exactly one of 100 requests. These tests are separate from the 500 journeys below. All used scripted agents and cannot establish user preference.

We also reran the [original 500 journeys](collaboration_500.py) in Chromium. Every product and case matched the [previous records](collaboration-500-recap.json). Another 200 [desktop cases](panel.py) and 200 [budget allocation cases](goal_mode.py) passed. Each suite covered 20 roles with 100 cases in each language.

## Reviewing the same result in two windows on 0.23.0

We reviewed one integrated ticket in a temporary project, let another ticket finish, then returned to the earlier view. On 0.22.1, both applying and pushing included the later work in separate trials. The same actions on a locally packaged 0.23.0 stopped for a fresh review. All pushes used local Git repositories. Switching between two destinations with the same display name also stopped a push from the earlier view. After reopening, only the intended branch changed.

The [two-window test](result_review.py) passed 18 combinations of Chromium, Firefox and WebKit, Traditional Chinese and English, and widths of 320, 390 and 1,280 pixels. Six more checks covered changes over 2 MB, including file names, line totals, binary labels and the complete text diff of an individual ticket. These tests used scripted agents and temporary projects. They cannot establish user satisfaction.

## Wait times and approval scope in 0.22.1

On 0.22.0 a browser clock 12 minutes ahead showed a 12-minute wait for a request only seconds old. A clock 12 minutes behind hid the wait entirely. Opening three browser windows in sequence on 0.22.1, with clocks on time, 12 minutes ahead and 12 minutes behind, showed 7, 7 and 8 seconds respectively for the first request. The second showed 6 seconds in all three. These times are specific to that run.

The locally packaged 0.22.1 passed [wait and priority checks](priority.py) and [24-hour supervision checks](oversight.py) in English and Traditional Chinese on Chromium, Firefox and WebKit. The public 0.20.0, 0.21.0 and 0.22.0 builds each created a partly read goal. After a search for blocked handoffs and an explicit read receipt on 0.22.1, an older receipt from the original version could not rewind the cursor. The pending approval and journal stayed unchanged in all six upgrades.

In the first run one instance of case 14 timed out waiting for Allow. Delaying one of the requests by about a second reproduced the problem. The test assumed both would be selected. A request arriving later stays unchecked, so clearing the earlier selection correctly disabled Allow. The test now clears both, checks that Allow is disabled, then explicitly allows one and denies the other. Reversing the arrival order gave the same result. Approval rules are unchanged.

The first run passed 499 of 500 checks. After the test fix, we reran case 14 on all 25 products and all 20 cases on the affected product. The final results for all 500 product and case combinations matched the [recorded outcomes](collaboration-500-recap.json). Reruns count once per combination. These checks use local fixtures and scripted agents and contribute no human trials.

We also downloaded the 0.22.1 app for Apple silicon from GitHub and ran all 20 scenarios on each of the 25 sample products from scratch with the bundled executable. All 500 outcomes matched the reference.

### Resuming unfinished goals after an upgrade

The [upgrade test](upgrade.py) created a temporary project with each of 11 public releases, starting with 0.12.1 and continuing with 0.13.0 through 0.22.0. Each ran in Traditional Chinese at a narrow width and English at a wider width on Chromium, Firefox and WebKit. All 66 runs preserved the read position between the original version and 0.22.1. Reading left the event journal unchanged.

Two tickets awaited approval in each run. After approving only “Export refund report” in 0.22.1 and resuming the goal, only that ticket joined the integrated result. “Sort support messages” still needed approval. The budget and agent limit stayed the same and the original project was untouched. The 54 runs starting with 0.14.0 or later also preserved two blocked handoffs each. These tests used scripted agents and count toward no human preference measure.

## Work and review activity in 0.22.0

The [activity test](activity.py) runs 100 independent tickets with 100 built-in scripted agents. Tickets 1 and 100 have the same title. Only ticket 100 goes over 3 minutes without an update. Starting on the timeline, the scripted route on 0.21.0 opened Team and expanded the list four times to list ticket 100. On 0.22.0 one click on the gap indicator put it first. These counts describe two specified paths. We did not measure human search time.

Chromium, Firefox and WebKit used a locally packaged macOS build of 0.22.0. All three opened the correct ticket by keyboard and showed its title on a narrow screen after a jump from another goal. The touch view ran with the browser clock 12 minutes ahead. New activity cleared the indicator while keyboard focus remained on the ticket. Sorting resumed after focus moved away. An unrelated approval remained pending. Physical phones and the frequency of reports from real models require separate testing.

A [Rust replay](../../crates/aixlarity-core/src/goals/engine/review_tests.rs) checks the start of a review. Activity in the current review sets its clock. Neither an older turn nor the author’s log counts. Raw review text stays out of the timeline and activity report.

The [cross-project test](unread_500.py) used 25 disposable projects with 20 goals each. All 500 were found, opened and marked as read with no journal changes. Opening a recap and checking filters took 197 ms at the 95th percentile. Marking it read and returning took 131 ms. [Measurements and binary hash](unread-500-0.22.0.json) include automation delays on an Apple silicon Mac running several tests at once. They cannot establish a speed difference between releases.

The same build ran 20 scenarios for each of 25 sample products. All 500 matched the [recorded results](collaboration-500-recap.json) across 300 drafts, 150 integrations, 25 recoveries and 25 expected blocks. A separate run of the [200 goal mode scenarios](goal-mode-200.json) also matched the recorded agent counts and budget allocations.

These automated checks contribute no human trials, ratings or preferences.

## Ticket search and blocked handoffs in 0.21.0

On 28 December 2026, the [cross-project test](unread_500.py) ran against a locally packaged Apple silicon build of 0.21.0 in Chromium 161.0.8219.4. Each of 25 disposable Git projects held 20 goals, using the built-in scripted executor. The test opened and marked all 500 goals read, half in Traditional Chinese at 390 px and half in English at 1,280 px. The CLI and UI agreed on categories. Event journals, permission requests and project files stayed unchanged.

Of 350 goals with setbacks, 100 had blocked handoffs and 50 had a ticket integrated after a setback. Each category counts a ticket once. At the 95th percentile, opening and checking a recap took 186 ms. Marking it read and returning to the updated list took 113 ms. [These measurements and executable digest](unread-500-0.21.0.json) cover one run, including browser test waits on a shared machine.

Two additional tests used Chromium, Firefox and WebKit.

- [Reconcile refunds](guard_recap.py) ran 15 tickets locally. Two had blocked handoffs, one integrated after a retry and another awaited permission. All 18 combinations of browser, language and width kept the blocked text out of the recap. Opening and searching preserved the read position. Explicitly marking one filtered view read covered the entire batch and left permission pending.
- [Find a ticket by ID](large_recap.py) supplied scripted recap entries. On 0.20.0 it took 49 expansions to see the end of a 1,000-ticket list. On 0.21.0 all 12 runs across 1,000 and 5,000 entries found the right same-titled ticket by ID and opened it with two presses of Enter. Only the navigation was under test. Thousands of agents did not run.

These checks add no human ratings or product preferences. Use the [matching test scripts](https://github.com/voidful/Aixlarity/tree/app-v0.20.0/experiments/desktop) to reproduce 0.20.0.

## Unread progress across projects in 0.20.0

On 28 December 2026, the [unread test](unread_500.py) ran with a locally packaged Apple silicon desktop helper and Chromium 161.0.8219.4. Each of 25 temporary Git projects had 20 goals. There were 100 goals apiece awaiting permission, failing a check, blocking a handoff, requiring both a permission decision and a fix, or ready for review. The built-in scripted executor ran against real local checks, event journals and read positions.

Of 350 goals with setbacks, 50 had a ticket that wrote the wrong value, failed a check and integrated on retry. **Integrated after a setback** found all 50. Unread counts, ticket filters and receipts matched the expected results on all 500 goals. Journal sequences, request order and project files were unchanged after acknowledgment.

| Operation | Count | Median | 95th percentile | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Press Enter until the recap and selected filter are verified | 500 | 82 ms | 86 ms | 189 ms |
| Mark read until the updated unread count for other goals is verified | 500 | 102 ms | 115 ms | 119 ms |

The test opened 250 goals in Traditional Chinese at 390 px and 250 in English at 1,280 px. The [measurements and binary digest](unread-500-0.20.0.json) describe one run on this machine and include browser test waits. A [second test](unread.py) exercised two windows and a CLI in 18 combinations of Chromium, Firefox and WebKit, two languages and three widths. These software tests do not measure human satisfaction or preference.

## Cross-project progress in 0.19.0

On 27 December 2026, [`active_500.py --open`](active_500.py) ran against the locally packaged Linux x64 Debian build in Chromium 161.0.8219.4. One overview held 20 goals from each of 25 temporary projects. It listed 400 needing attention and 100 awaiting acceptance. Traditional Chinese at 390 px and English at 1,280 px each covered half. **500 / 500** searches opened the right goal and decision. Event sequences and working directories stayed unchanged.

| Operation | Count | Median | 95th percentile | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Wait for the other-goal count and open the switcher | 498 | 98 ms | 276 ms | 915 ms |
| Enter project and ID until just the intended result remains | 500 | 42 ms | 57 ms | 81 ms |
| Press Enter until the goal and decision are verified | 500 | 95 ms | 129 ms | 309 ms |

First loads took 1,089 and 509 ms. The [measurement summary and executable digest](active-500-0.19.0.json) include browser test waits on a shared machine. The 500 goals covered the same five states as in 0.16.0 below. [Two projects in two windows](corrections.py) separately exercised progress by instruction. Both tests use scripted agents and contribute no participant responses.

## Desktop operations in 0.17.0 and 0.18.0

On 27 December 2026, Chromium 161.0.8219.4 on Linux x64 ran 20 actions for each of 25 sample products, at most two batches at once. All three runs matched the [recorded fields](collaboration-500-recap.json) for 300 drafts, 150 integrations, 25 recoveries and 25 intentionally blocked goals with a reason. Times run from choosing import to seeing the title. These automated checks tell us nothing about individual satisfaction.

| Linux x64 executable | Passed | Median | 95th percentile | Maximum |
| --- | ---: | ---: | ---: | ---: |
| [Published 0.17.0](https://github.com/voidful/Aixlarity/releases/tag/app-v0.17.0) | 500 / 500 | 186 ms | 273 ms | 935 ms |
| Local 0.18.0 | 500 / 500 | 190 ms | 293 ms | 941 ms |
| [Published 0.18.0](https://github.com/voidful/Aixlarity/releases/tag/app-v0.18.0) | 500 / 500 | 191 ms | 330 ms | 955 ms |

The respective executable SHA-256 digests were `c7b6c4920fc96fb4cc266bc8e712924a5e3fc5350e92ad42a361f02647f9e411`, `e0e470a2350c0c69c104893d790c6fc447c637c60261db147ada1c4e4769044b` and `4f0741c888b9a2512c8e71d9c949b30c5344f697fa8d11cd607135543756e641`. The published 0.17.0 package also passed all 12 Chromium flows for [follow-up tickets](follow_up.py) and [tracking instructions](deliveries.py) in both languages at three widths.

## Finding 500 goals in one list in 0.16.0

On December 27, 2026, the [cross-project test](active_500.py) used the local Linux x64 Debian package and Chromium 161.0.8219.4. Each of 25 temporary Git repositories ran 20 goals. All 500 remained in the same list. Every pair shared a title, so navigation had to identify the project and goal ID. The agents were scripted. This run measured the number of goals visible together. It did not run 500 agents at once or add any human participants.

Each project tested a single ticket, a chain, a fork and a join. Each shape had five cases covering a permission request, a failed check, a blocked handoff, a permission request alongside a failed check and a result awaiting acceptance. The list showed 400 goals needing attention and 100 ready to review. We opened 250 in Traditional Chinese at 390 pixels and 250 in English at 1,280 pixels. **All 500 opened the expected goal and decision.** Shared successors counted once. We also verified both CLI sort orders, the absence of test ticket titles and commands from the summaries, unchanged journal positions and clean working directories.

| Operation | Observations | Median | 95th percentile | Longest |
| --- | ---: | ---: | ---: | ---: |
| Wait for the other goals count and open the switcher | 498 | 84.5 ms | 168 ms | 284 ms |
| Fill in project and ID and check the single matching result | 500 | 44 ms | 58 ms | 69 ms |
| Press Enter and verify the goal and decision | 500 | 102 ms | 139 ms | 223 ms |

First loads took 1,043 and 400 ms in two browser contexts sharing one local service. An earlier run received a termination signal after goal 325. The table uses only the full run with freshly created projects. The [measurements and executable checksum](active-500.json) omit project contents. Times include browser test overhead and are affected by other work on the same machine.

```sh
python3 -B experiments/desktop/active_500.py --binary target/release/aixlarity --open
```

Firefox 162.0.1 and WebKit 27.2 each passed 40 additional goals in two projects. All three browsers passed the [priority](priority.py) and [navigation](overview.py) checks in both languages at 320, 390 and 1,280 pixels, including selecting just one of eight tickets and detecting a decision made elsewhere. These checks are listed separately.

### Cross-browser measurements of the published package

We downloaded [0.16.0 from GitHub](https://github.com/voidful/Aixlarity/releases/tag/app-v0.16.0) the same day and matched the executable inside the Linux x64 package with the standalone CLI. Each browser started with 25 new projects, opening 250 goals per language. The table shows 95th percentiles in milliseconds from complete runs of the same scenarios. Each run measured 500 searches, 500 opens and 498 switches. [Measurements and executable checksum](active-500-release.json)

| Browser | Correct goal and decision | Search | Open | Switcher |
| --- | ---: | ---: | ---: | ---: |
| Chromium 161.0.8219.4 | 500 / 500 | 59 | 119 | 166 |
| Firefox 162.0.1 | 500 / 500 | 84 | 177 | 255 |
| WebKit 27.2 | 500 / 500 | 113 | 134 | 179 |

A separate desktop suite covered 300 drafts, 150 integrated goals, 25 recoveries and 25 goals left blocked with an explanation. After an interruption we retained 16 completed batches and ran the remaining nine. All 500 matched the [original records](collaboration-500-recap.json) field by field. From import to title, the median was 183 ms, the 95th percentile 333 ms and the longest 482 ms.

## Checking instructions and repeating the desktop suite in 0.15.0

On December 27, 2026, we ran the same 25 sample products with 20 operations each on Linux x64 and Chromium 161.0.8219.4. We tested a local Debian package and the [published package](https://github.com/voidful/Aixlarity/releases/tag/app-v0.15.0) after verifying its checksum, running at most two products at a time. Both runs matched all 500 [recorded results](collaboration-500-recap.json) field by field. Each covered 300 drafts, 150 integrated goals, 25 recoveries and 25 goals left blocked with the reason visible.

| Executable | Passed | Median from import click to visible title | 95th percentile | Longest |
| --- | ---: | ---: | ---: | ---: |
| Local package | 500 / 500 | 187 ms | 270 ms | 432 ms |
| GitHub release | 500 / 500 | 181 ms | 278 ms | 915 ms |

The [instruction check](deliveries.py) used two windows and the CLI to inspect the same change in the public release. A stale window could not overwrite a newer assessment. These six additional cases covered English and Traditional Chinese at 320, 390 and 1,280 pixels. Other workloads ran on the same machine, so timings are for reproduction only. These automated checks add no human participants.

- Local executable SHA-256 was `55e5a0bcb6e5c4a3ecd3331f554dd9d01a62833f545a1b22a7803fa6927eed56`.
- Published executable SHA-256 was `76b17f3a395da6885f3a48bad1dbb919f9639977bf218087da557c555e6383ac`.

## Linux packages in 0.14.0

On December 27, 2026, Chromium 161.0.8219.4 ran the suite twice on Linux x64, first from a locally built Debian package and then from the [published package](https://github.com/voidful/Aixlarity/releases/tag/app-v0.14.0) after checksum verification. Both runs passed all 500 operations on the first attempt and matched every field of the [recorded cases](collaboration-500-recap.json). These are the same 500 automated cases. No human participants were added.

| Executable | Passed | Median | 95th percentile | Longest |
| --- | ---: | ---: | ---: | ---: |
| Local package | 500 / 500 | 193 ms | 259 ms | 358 ms |
| GitHub release | 500 / 500 | 180 ms | 279 ms | 938 ms |

Timing starts just before the import click and ends when the correct title appears. Other tests shared the machine, so these figures cannot establish a speed difference. Each run used two concurrent batches at most, with 20 operations for each of 25 products. The 300 draft cases and 200 scripted runs included 150 integrations, 25 recoveries and 25 deliberately blocked outcomes. The interface used English and Traditional Chinese. Browser preferences included Japanese to exercise the language fallback.

The [Chinese report](collaboration-500.md) gives both SHA-256 values. The published Debian executable matched the standalone Linux x64 CLI byte for byte. A separate [200-case desktop panel](panel.py) met its five criteria on every case. Its slowest interaction took 1,050 ms.


## Importing plans with the same title in 0.12.1

On December 27, 2026, the macOS release candidate passed 500 operations on an Apple silicon Mac. Chrome ran two batches at a time, with 20 cases per product. Each of the 25 batches passed on its first attempt. The combined results matched the [earlier records](collaboration-500-recap.json) byte for byte. Replaying these cases added no human participants.

- An earlier local build passed 499 cases on the first attempt. In the final case, the test waited five seconds for the “Browse oral histories” title after import. It timed out before it could exercise apply and undo. All 20 cases for that product passed on rerun. The cause of the timeout remains unknown.
- The separate [import checks](import_errors.py) ran in Chromium, WebKit and Firefox. Each engine covered Traditional Chinese at 320 pixels and English at 1280 pixels. Each combination compared 35 file and paste diagnostics and checked 21 line selections.
- In each engine, eight windows submitted identically titled plans to one project at the same time. After a server restart, each goal still opened its own collection ticket. A separate storage test forced an ID collision and checked that the old records survived. These checks are outside the 500.

## Collaboration and Wait overview in 0.12.0

On December 27, 2026, we exercised the locally packaged app and the [GitHub release](https://github.com/voidful/Aixlarity/releases/tag/app-v0.12.0) on an Apple silicon Mac. For each build Chrome opened 25 disposable projects and ran 20 tasks per project. All 500 passed on the first pass of each complete run. Both outputs matched the [recorded recap cases](collaboration-500-recap.json) byte for byte. Repeating the same cases adds no human participants.

- We checked 300 drafts and ran the other 200 cases with the fake executor. Catch up showed 150 integrated, 25 recovered and 25 blocked cases. Intentionally blocked cases must explain the wait to pass.
- Separate [Wait overview checks](waits.py) covered shared sources, following a prerequisite from search, declining an approval and read-only guest access. In the [large-project test](large_team.py), both the 1,000-ticket and 5,000-ticket chains could be followed to the last ticket. These checks are outside the 500.
- An earlier browser driver stalled on shutdown after writing results for three batches. We ran both complete builds again with Playwright 1.66.1, checking each process exit and every record. We discarded all results from stalled processes.

Run the complete suite with the command below. For this release we used 25 batches with one product each, up to three batches at a time, and merged them in product and case order. To try just one batch, add `--start 0 --end 1` and skip the final comparison.

```sh
helper=dist/app-v0.12.0/Aixlarity.app/Contents/Helpers/aixlarity
result="$(mktemp)"
python3 experiments/desktop/collaboration_500.py --binary "$helper" --recap --output "$result" &&
  cmp experiments/desktop/collaboration-500-recap.json "$result"
```

## Finding a goal and pausing a busy team in 0.9.0

On December 27, 2026, we checked concurrent operations on an Apple silicon Mac. These tests used simulated work and do not measure human preference.

Chrome ran 20 tasks per product on the locally packaged service. **499 of 500 passed on the first run**. Invoice reconciliation case 17 did not show the acceptance card within nine seconds. Two batches stalled during browser shutdown after writing their results. These included the invoice case. All 240 tasks across the 12 affected products passed in separate batches with the same binary and timeouts. All 12 batches exited normally. Counting the latest attempt once per product and task, all 500 records matched the [reference data](collaboration-500-recap.json) field for field. The cause of the initial delay remains uncertain.

- The [recovery test](../../crates/aixlarity-cli/tests/goals.rs) interrupted 100 simulated agents working on 1,000 tickets. After a restart, the ticket results and both recaps passed verification. The test took 212.43 seconds.
- The [search test](../../crates/aixlarity-cli/ui/tests/overview.test.js) created 20 goals in each of 25 folders with the same name. Titles repeated and IDs were reused across projects. All 500 searches and selections opened the expected path and ID. This component test is separate from the 500 product scenarios below. The [browser test](overview.py) used two disposable projects and four goals at 390 and 1280 pixels in Traditional Chinese and English. It checked keyboard search and navigation, draft protection and retention of the query through an interrupted connection.
- The [phone pause test](../../cloud/tests/bridge_smoke.py) started two simulated agents. One ticket integrated after the pause request and before the next sync. The GitHub build of 0.8.0 reported `stale` and the second agent kept working. The locally packaged 0.9.0 kept the integrated ticket, paused the other agent and reported `applied`. In a second run on 0.9.0, changing the budget locally before the next sync correctly invalidated the pending request. This test used a local Worker and temporary account without a physical phone. Update both the goal runner and `aixlarity mobile`.

## Across recent projects in 0.8.0

On December 26, 2026, Chrome connected to the packaged desktop service on an Apple silicon Mac. **496 of 500 scenarios passed on the first run**. During a concurrent 1,000-ticket stress test, case 16 on notes did not show the failure card within five seconds. Case 18 on notes, docs and issues did not show the acceptance card within nine seconds. The overlap alone cannot establish the cause.

After the stress test, all 60 scenarios on the three affected products passed with the same binary and timeouts. Counting the latest result per product and scenario once, all 500 records matched the [reference data](collaboration-500-recap.json) field for field. There were 300 drafts, 150 direct integrations, 25 recoveries and 25 correctly blocked writes. None measure human satisfaction.

- The [cross-project test](overview.py) used two disposable projects and four simulated goals at 390 and 1280 pixels in Traditional Chinese and English. It covered updates, filtering, keyboard navigation, draft protection and a simulated read outage. The CLI confirmed that goal states and journal positions were unchanged.
- [Large drafts](large_team.py) with 1,000 and 5,000 tickets showed the expected downstream counts and allowed navigation to the final ticket. The [recovery test](../../crates/aixlarity-cli/tests/goals.rs) interrupted 100 simulated agents working on 1,000 tickets, restarted the process and checked the tickets and both recaps. It passed in 272.69 seconds.
- Six [dispatch](dispatch.py) and two [multi-window recap](recap.py) runs also passed. No work was sent to model vendors. The results do not establish a latency bound under load.

See the [commands and local helper checksum](collaboration-500.md) for reproduction. Use SHASUMS256.txt on the release page for the separate GitHub builds.

## Catch up in 0.6.0

On December 26, 2026, all [500 product and task pairs](collaboration-500-recap.json) passed again on the packaged Apple silicon build. We ran the same matrix in five batches. This run provides no additional participants or satisfaction ratings.

- In 300 planning scenarios the recap stayed hidden until work started. Availability was simulated and vendor programs did not run.
- In 200 execution scenarios simulated agents used real Git worktrees and checks. In 175 completed scenarios a second recap did not repeat acknowledged integrations. In 25 of those, the operator could find a failed attempt even after successful recovery. In the other 25 execution scenarios an out-of-scope write still needed attention after the recap was marked as read.
- A pilot exposed a mistaken assumption in case 17. Withdrawing a finding can add an event after the snapshot. The assertion now checks that the read position matches the earlier snapshot exactly and a later record stays unread.

The separate [two-window test](recap.py) exercised interrupted receipts, keyboard navigation, text bounds, a server restart on a new port, and reconnecting in Chromium. We simulated the visibility signal. A separate WebKit 26.0 run covered filtering, retrying, reloading and jumping to pending permissions at 375 and 1280 pixels. No physical phones were involved.

A separate [Rust recovery test](../../crates/aixlarity-cli/tests/goals.rs) killed a 1,000-ticket run with a 100-agent limit after at least 400 integrations. We marked the first recap as read before restarting. Across the two recaps, each integration appeared exactly once and the failure count matched the journal. This run took 143.38 seconds locally and is outside the matrix.

```sh
helper=dist/app-v0.6.0/Aixlarity.app/Contents/Helpers/aixlarity
python3 experiments/desktop/collaboration_500.py --binary "$helper" --recap --output /tmp/recap-500.json
python3 experiments/desktop/recap.py --binary "$helper"
```

## Team in 0.5.0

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
