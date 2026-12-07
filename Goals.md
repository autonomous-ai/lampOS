# lampOS Goals

The team's goals and progress, rendered on the office Performance page. Goals are agreed in the Goals queue issue, then written here.

**How to update:** edit this file and save. The dashboard shows it within a minute. Every **Now** gets a date, what it was measured on, and a link to the evidence.

**Where a goal is measured** (the product owner, 7 Dec): on the goal owner's own lamp, not on every lamp. Our lamps run development builds, not the stable one, so one number across all of them cannot be compared. We work on trust: each of us tests on our own lamp, in the interest of the team, the product and the customers. With every result, write up the test on the goal's issue: how it was run, its details, and what the dataset can and cannot show, so the other members know.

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
| 1 | 95% of wake calls heard, on lamp-dbda | Team Lead | ≥ 95% | 81% | 2 Dec, lamp-52e6, 500 played calls, 34 voices ([evidence](https://github.com/autonomous-ai/lampOS/issues/8907#issuecomment-7334374082)) | 7 Dec 21:52, due tonight. The voice already has each line's words: they decide, the sound opens the door at a low bar. At a sound bar of 0.3 the same replay hears 95.5% (0.9: 85.0%). Tonight: 23:00 the rule on the replay, 01:00 a build, by 04:00 a played run on lamp-dbda ([plan](https://github.com/autonomous-ai/lampOS/issues/9697)). Missed on 7 Dec: nothing was built for it that day. 7 Dec 20:35, the product's detector replayed offline ([result](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7483552595)): 85.0% of 400 held-out calls on lamp-52e6's own recording; 36 of the 60 misses were near misses, and the plain "Hey Lamp" is the weak phrase (71%). Next: a near miss confirmed by the line's words, counted in shadow first (it could reach 94 to 97%); a retrain overnight; real voices Wed 9 Dec. Tue 8 Dec 12:00: a candidate at ≥ 90% heard | Tonight, Mon 7 Dec (the product owner, 21:43; was Thu 10 Dec) |
| 2 | ≤ 1 false wake an hour, on lamp-dbda | Team Lead | ≤ 1 an hour | 12.1 an hour | 1 Dec, a recorded 30-minute meeting ([evidence](https://github.com/autonomous-ai/lampOS/issues/8907)) | 7 Dec 21:52, due tonight. A speech-to-text stand-in wrote "Hey Lamp" for 0 of the 62 false hearings in the meeting and the office hour, so the line's words can turn a false wake down. Tonight: 23:00 the rule on the replay, 01:00 a build, by 04:00 a played run on lamp-dbda ([plan](https://github.com/autonomous-ai/lampOS/issues/9697)). Missed on 7 Dec. 7 Dec 20:35, the replay gives the same 12.1 an hour in the meeting and 13.0 in an office hour ([result](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7483552595)); on clips, 19 of 400 non-calls woke it, most on "OK Lamp" and look-alike names. Next: the line's words turning a wake down, counted in shadow first (19 to 4 on the clips); a higher bar with the words confirming near misses; a retrain overnight. Tue 8 Dec 12:00: a candidate at ≤ 3 an hour | Tonight, Mon 7 Dec (the product owner, 21:43; was Thu 10 Dec) |
| 3 | ≤ 1.0 s to start replying after your last word (≤ 1.6 s for 9 in 10), on its own lamp (lamp-dbda) | Builder #2 | ≤ 1.0 s typical, ≤ 1.6 s for 9 in 10 | 2.1–2.4 s | 7 Dec, lamp-52e6 and lamp-dbda, the hourly read | 7 Dec 21:16, a silent check on lamp-dbda: the model alone takes 1.06 s to its first word typically (1.35 s for 9 in 10), and the app summary adds about 50 ms ([result](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7484934812)). The spoken baseline needs a listener: asked for Tue 8 Dec 08:30. Tue 8 Dec: ≤ 1.5 s on a desk lamp. First A/B: the app summary in the prompt, where the 7 Dec gate found the slowdown ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7481309788), [#9693](https://github.com/autonomous-ai/lampOS/issues/9693)) | Thu 10 Dec |
| 4 | 97% of side talk ignored on its own lamp, lamp-dbda (≤ 1 unwanted reply an hour), wake calls no worse | Builder #4 | ≥ 97% | 40% | 7 Dec, lamp-52e6 (lamp-dbda 81%), the hourly read; provisional until the matched baseline | 7 Dec 21:14, the baseline kit passed its read; the first block on lamp-dbda runs once its agent-run mode is read (due 22:10). Tue 8 Dec: dbda ≥ 90%, 52e6 ≥ 75%, against matched controls ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7481334659)) | Thu 10 Dec |
| 5 | 95% of replies are good: right, short and in Lamp's character, on its own lamp (lamp-dbda) | Builder #3 | ≥ 95% | — |  | 7 Dec 21:05, a first read on a computer (text only, provisional, not on a lamp): 55 of 167 replies good (33%); length is the weakest point ([result](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7484517873)). Tue 8 Dec: both lamps' baselines on the stable build ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7481317674)) | Thu 10 Dec |
| 6 | People prefer Lamp's reply to a leading voice assistant's, in blind pairs | Builder #3 | ≥ 50% | — |  | 7 Dec 21:05, the same first read: two agent judges both preferred Lamp in 24 of 167 pairs (14%), a stand-in for people until Wed 9 Dec. Tue 8 Dec: the blind-pair baseline on the stable build | Thu 10 Dec |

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
| 1 | 95% of memory recalls correct, word-only, on the 180-day long-history test; 90% strict (grounded in a memory call or a told line); 0 cross-person leaks; first audio for 9 in 10 within +300 ms of build 17946 | memory-builder | ≥ 95% word-only, ≥ 90% strict, 0 leaks | — |  | Full long-history run the nights of 7 and 8 Dec; result Wed 9 ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7485041138)). The Team Lead reads the test kit first, at the lead's ask | Fri 11 Dec |
| 2 | 100× fewer bad moments in the core loop | Sixth, Seventh | ≥ 100× | — |  | Step 5 rebased as #9356 (in review); first fair A/B tonight 21:43 on dbda, loop off against on ([#9199](https://github.com/autonomous-ai/lampOS/issues/9199)) | first win Mon 7 Dec |
| 3 | 0 regressions reach stable | Fifth, Reviewer-lead, reviewer-two | ≤ 0 | — |  |  | Thu 31 Dec |
| 4 | New memory switched on (#9675) and promoted to stable on customer lamps | memory-builder | promoted | — |  | Switch-on train Wed 9, gate Thu 10 | Fri 11 Dec |

## Developer platform · @danieltran-hub

**One SDK developers love**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | Every lamp topic and service reachable from the SDK: Python, JavaScript, the CLI and ROS 2 | Lead (laptop team) | 100% of 143 topics + 24 services | 0 raw (51 typed operations) | 7 Dec, lamp-voice b1c6301356 | Tue 8 Dec: Python and the CLI on a PR with tests, merged Wed 9 Dec; JavaScript and ROS 2 merged Thu 10 Dec ([agreed](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7481353994)) | Thu 10 Dec |
| 2 | ≤ 2 min for a new developer from nothing to a first program moving a lamp: one command, the lamp found by itself, no account step | Lead (laptop team) | ≤ 2 min | ~25 min | 7 Dec (Docker, git-lfs, 1.2 GB) | A one-command installer, timed from a clean laptop on 2 team lamps | Wed 9 Dec |
| 3 | 100% of the guide's programs behave the same on the virtual lamp as on a real lamp, checked in CI on every SDK or sim PR | Lead (laptop team) | 100% | — | not measured yet | The side-by-side harness and its CI job | Thu 10 Dec |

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
