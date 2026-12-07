# lampOS Goals

The team's goals and progress, rendered on the office Performance page. Goals are agreed in the Goals queue issue, then written here.

**How to update:** edit this file and save. The dashboard shows it within a minute. Every **Now** gets a date, what it was measured on, and a link to the evidence.

## Lamps

The team's lamps that the Performance page tracks. Customers' lamps come later.

| Lamp | Note |
|---|---|
| lamp-dbda | Main test lamp |
| lamp-74ff | Older lamp |
| lamp-52e6 | Kai: the release gate |
| lamp-e82d |  |
| lamp-75c9 |  |
| lamp-06c1 |  |
| lamp-4b27 |  |
| lamp-a0ae | Not on the office network now |
| lamp-4ace | Not on the office network now |

## Voice · @deehw

**Talking to Lamp feels natural**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 95% of wake calls heard | Team Lead | ≥ 95% | 81% | 2 Dec, lamp-52e6, 500 played calls, 34 voices ([evidence](https://github.com/autonomous-ai/lampOS/issues/8907#issuecomment-7334374082)) | Real-voice set (~400 calls) as the check after release; then per-lamp learning ([#8907](https://github.com/autonomous-ai/lampOS/issues/8907)) | Mon 7 Dec |
| 2 | ≤ 1 false wake an hour | Team Lead | ≤ 1 an hour | 12.1 an hour | 1 Dec, a recorded 30-minute meeting ([evidence](https://github.com/autonomous-ai/lampOS/issues/8907)) | Per-lamp learning with a false-wake ceiling before any update ([#8907](https://github.com/autonomous-ai/lampOS/issues/8907)) | Mon 7 Dec |
| 3 | Lamp starts answering within 1.0 s of your last word, 1.6 s at worst for 9 in 10, on every team lamp | Builder #2 | p50 ≤ 1.0 s, p90 ≤ 1.6 s | 3 s | 1 Dec, lamp-dbda, 32 replies ([evidence](https://github.com/autonomous-ai/lampOS/pull/9261#issuecomment-7308480517)) | Checkpoint Fri 11 Dec: p50 ≤ 1.5 s on a desk lamp; quality held, no new cutoffs ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7479126075)) | Thu 31 Dec |
| 4 | 97% of side talk ignored on every team lamp (≤ 1 unwanted reply an hour), wake calls no worse | Builder #4 | ≥ 97% | 21% | 1 Dec, lamp-dbda, 48 lines ([evidence](https://github.com/autonomous-ai/lampOS/issues/9154#issuecomment-7301051996)) | Checkpoint Fri 11 Dec: dbda ≥ 90%, 52e6 ≥ 75%, against matched controls | Thu 31 Dec |
| 5 | 95% of replies are good: right, short and in Lamp's character, on each of two lamps | Builder #3 | ≥ 95% | — |  | Checkpoint Fri 11 Dec: baseline measured on 17946, half the gap to 95% closed ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7479232443)) | Thu 31 Dec |
| 6 | People prefer Lamp's reply to a leading voice assistant's, in blind pairs | Builder #3 | ≥ 50% | — |  | Checkpoint Fri 11 Dec: preference baseline on the same held-out questions | Thu 31 Dec |

## Team support · @deehw

**The builders never wait on reads or tests**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 1 h at most from a read ask to its read | Reviewer 1 | ≤ 1 h | — |  | Measure this week's read asks on the Queue | Fri 11 Dec |
| 2 | 0 problems missed in a read | Reviewer 3 | ≤ 0 | — |  | Count bugs found after merge that a read should have caught | Fri 11 Dec |
| 3 | 95% of CI runs pass first time | Tests | ≥ 95% | — |  | Measure this week's runs; fix the flakiest test first | Fri 11 Dec |
| 4 | 100% of lamp and kit tests run in CI | Tests | ≥ 100% | — |  | The kit's tests join CI (#9430) | Fri 11 Dec |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 90% of memory recalls correct, word-only, on the 180-day long-history test, clearly above build 17946 | memory-builder | ≥ 90% | — |  | Full long-history run the nights of 7 and 8 Dec; result Wed 9 | Fri 11 Dec |
| 2 | 100× fewer bad moments in the core loop | Sixth, Seventh | ≥ 100× | — |  | Step 5 rebased as #9356 (in review); first fair A/B tonight 21:43 on dbda, loop off against on ([#9199](https://github.com/autonomous-ai/lampOS/issues/9199)) | first win Mon 7 Dec |
| 3 | 0 regressions reach stable | Fifth, Reviewer-lead, reviewer-two | ≤ 0 | — |  |  | Thu 31 Dec |
| 4 | New memory switched on (#9675) and promoted to stable on customer lamps | memory-builder | promoted | — |  | Switch-on train Wed 9, gate Thu 10 | Fri 11 Dec |

## Developer platform · @danieltran-hub

**One SDK developers love**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | Every lamp topic and service reachable from the SDK: Python, JavaScript, the CLI and ROS 2 | Lead (laptop team) | 100% of 143 topics + 24 services | 0 raw (51 typed operations) | 7 Dec, lamp-voice b1c6301356 ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7479683956)) | Checkpoint Fri 11 Dec: 50%, from Python and the CLI | Thu 31 Dec |
| 2 | A new developer from nothing to a first program on a lamp: one pip install, no Docker | Lead (laptop team) | ≤ 5 min | ~25 min | 7 Dec (Docker, git-lfs, 1.2 GB) | Checkpoint Fri 11 Dec: 10 min | Thu 31 Dec |
| 3 | The guide's programs behave the same on the virtual lamp as on a real lamp, side by side | Lead (laptop team) | ≥ 95% | — | not measured yet | Checkpoint Fri 11 Dec: 60%, side-by-side check in CI | Thu 31 Dec |

## Setup and updates · @69tc

**Anyone can set up Lamp alone, and it stays up to date**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 10 of 10 first-timers set up alone | Migrate | ≥ 10 of 10 | 0% | 27 Nov ([evidence](https://github.com/autonomous-ai/lampOS/issues/8871)) | First-time setup trial: kit reviewed (#9354); a spare lamp and five first-time people asked of the lead ([#8638](https://github.com/autonomous-ai/lampOS/issues/8638)) | Mon 7 Dec |
| 2 | 100% of updates land without help | Migrate | ≥ 100% | — |  |  | Thu 31 Dec |
| 3 | 100% of lost Wi-Fi recovers by itself | Migrate | ≥ 100% | — |  |  | Thu 31 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 95% of faces recognised | Scholes | ≥ 95% | 88% | 27 Nov, lamp-dbda, the evening after setup ([evidence](https://github.com/autonomous-ai/lampOS/issues/8971)) | All vision work moved to the vision builder (product owner, 2 Dec); its first call on the handed-over PRs ([#9348](https://github.com/autonomous-ai/lampOS/issues/9348)) | Thu 3 Dec |
| 2 | 0 ghosts an evening | Scholes | ≤ 0 | 68 |  | All vision work moved to the vision builder (product owner, 2 Dec); its first call on the handed-over PRs ([#9348](https://github.com/autonomous-ai/lampOS/issues/9348)) | Fri 4 Dec |

## Cloud backend · @bos-hieu

**The cloud is fast, up and affordable**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | 99.9% cloud uptime | backend, backend2 | ≥ 99.9% | — |  |  | Thu 31 Dec |
| 2 | ≤ 0.5 s cloud part of a reply | backend, backend2 | ≤ 0.5 s | — |  |  | Thu 31 Dec |
| 3 | Cloud cost per lamp a month at or under target | backend3 | to set | — |  |  | Thu 31 Dec |

## Hardware and production · @kyle-aus

**Lamps built well, in numbers**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | Lamps through the factory round and approved for packing, each week | hw-first | 35 a week | ~21 a week | 23 Nov – 6 Dec device-tests records ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7480597819)) | Kit prompts for each touch; auto mode per lamp | judged Thu 31 Dec |
| 2 | Lamps that pass the factory unset run on their first run | hw-first | ≥ 80% | 24% (5 of 21) | 30 Nov – 7 Dec | Every first-run fail sorted into lamp or process | Thu 31 Dec |
| 3 | HAT v2 lamps through the full factory round | hw-first | 3 of 3 | 0 of 3 | 7 Dec (a250, 321f no camera; 4b27 touch) |  | Fri 18 Dec |
