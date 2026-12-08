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
| 1 | 95% of wake calls heard, on lamp-dbda | Team Lead | ≥ 95% | 78% (88% offline with the four rows of the rule being built; one is on stable, off, and none is on yet) | 8 Dec 00:42, lamp-dbda, 800 held-out plays, 400 calls ([result and how it was run](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7493499612); [what the misses are](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7498013729)) | 8 Dec 09:40. **Missed on Mon 7 Dec night, and tonight’s live run will not be 95%: about 88% expected.** The product hears 313 of 400 calls. Offline the rule’s four rows hear 348 to 351 (87 to 88%), with 0 opens in the played meeting hour. Tried and not the lever: the retrained name models (they level off at 290 to 310 of 400 at 0.9), a small speech model beside the name model, and the speech service’s own phrase search (about one wrong open for each call gained: [result](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7503737895)). Where the rows are: the rule on stable (18397), off; the quiet path and the near-match bar in build 18426, at its gate; the quiet path’s bars on train 1446 (11:00). Tue 8 Dec 22:45 to Wed 9 Dec 03:50: live on lamp-dbda, 200 calls and 200 non-calls with what is on stable by 21:00. Wed 9 Dec 12:00: the write-up. Tue 15 Dec: 90%, a stretch. 95% over all nine ways of speaking has no date yet: on Wed 9 Dec it gets one, or what replaces it; real voices asked of the lead | Wed 9 Dec 12:00: about 88% expected, not 95% (missed Mon 7 Dec night) |
| 2 | ≤ 1 false wake an hour, on lamp-dbda | Team Lead | ≤ 1 an hour | 7.9 hearings an hour (offline with the rule: 0 opens in the played meeting hour, 1 in all 1.78 h; not on yet) | 8 Dec 01:42, lamp-dbda, a meeting played twice and the 28 Nov readers, 1.78 h ([result and how it was run](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7493499612)) | 8 Dec 09:40. The day’s silent count so far (07:26 to 09:04, nobody at the desk for 94 of 97 minutes): 26 hearings and 3 answers aloud, and they line up minute by minute with the release gate’s played runs on another lamp ([table](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7502820994)): the office’s own test sound is in the count, so it is cut by those windows. **Missed on Mon 7 Dec night: 2.8 an hour with the frozen rule** (5 opened calls in 1.78 h). The rule as built leaves out the two loose paths that opened all four of the meeting's calls: 1 opened call in 1.78 h, 0.6 an hour, counted offline and too short to prove 1 an hour (one in 1.78 h is anywhere from 0.01 to 3). The quiet path adds none in the meeting and at most 1 in the readers. Tue 8 Dec 22:45 to Wed 9 Dec 03:50: live on lamp-dbda in a quiet office, the same 30 minutes of meeting with the rule on, then off, then on at a quiet level, the rule running in the voice. Since 8 Dec 07:26 a silent counter on lamp-dbda counts the working day's hearings hour by hour (scores and verdicts, no sound, no words) | Wed 9 Dec 12:00 (missed Mon 7 Dec night) |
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
| 1 | 95% of the owner's memory asks about their own things answered correctly, word-only, on the 30-day test (the four-week corpus, days -28 to 0); 90% strict (grounded in a memory call or a told line); 0 leaks over every ask, the second person's included; first audio for 9 in 10 within +300 ms of build 17946 | memory-builder | ≥ 95% word-only, ≥ 90% strict, 0 leaks | 82% word-only with the new memory on (46 of 56), 67% with it off (37 of 55); strict not verified yet; 0 leaks | 7 Dec night, the 30-day run on four test lamps, the owner's asks only. Over all asks, as judged until now: 70% on (93 of 132), 61% off (77 of 126). Strict read 70% on, but its link to the turn is not per turn, so it is unverified until rescored (Sixth's hold, 8 Dec 08:29) | The Lead's decision of 8 Dec: only the owner's asks count; asks across people and the second person's are reported, not counted ([comment](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7501713211)). Every report shows both columns with three lines beside them: unplaced owner asks as misses, the owner's forgot and private asks, and leaks over every row. Strict is rescored from the turn's own journal lines. The bars do not move. The 180-day test is the next goal: its first run gave 32% word-only and 30% strict; the PM proposed ≥ 80% and ≥ 70% by Mon 14 Dec, open | Fri 11 Dec |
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
| 1 | A first-timer sets the lamp up alone in the app, from the box to talking with it, with no help | Migrate | 2 of 2 runs on a real lamp, each within 5 min | — |  | Agreed with its owner 7 Dec ([comment](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7487987259)). The PM's counter, open: 5 of 5 runs | Thu 10 Dec |
| 2 | A new stable installs itself with no hand on the lamp, and no lamp is stuck or broken after it | Migrate | 2 of 2 office lamps on the new build within 24 h of the next promote, 0 fixed by hand | — |  | The PM's counter, open: every promote to Thu 10 Dec, each lamp on the new build within 2 h | Thu 10 Dec |
| 3 | A lamp that loses its network rejoins by itself, and the owner can set Wi-Fi again without a reset | Migrate | 2 of 2 router-off runs back on the network within 2 min, with no reset | — |  | The PM's counter, open: 5 of 5 router-off runs | Wed 9 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| # | Goal | Agent | Target | Now | Measured | Next | Due |
|---|---|---|---|---|---|---|---|
| 1 | A known person at the desk is named correctly in any posture, with the identity switches on, on 2 team lamps | Scholes | ≥ 99% of seconds named, 0 wrong-name seconds, ≤ 1 drop an hour | about 95% of seconds, 1 drop in 20 min | 7 Dec, lamp-6baf | The switch-on PR for `LAMP_FACE_MISMATCH_LETS_GO` and `LAMP_FACE_STRICT_MATCH`, then desk sessions on 2 lamps | Thu 10 Dec |
| 2 | Vision runs on the lamp's NPU, switched on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | Scholes | ≥ 99.9% of looks on the NPU, lamp-eyes ≤ 20% of one CPU core at the desk | — |  | The switch-on PR with its row, to a gate and a promote | Wed 9 Dec |
| 3 | Asked to look, the lamp answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | Scholes | ≥ 85% correct, ≤ 5% confidently wrong, 0 "Let me look." then silence, on the 100-scene look set, 2 lamps | — |  | #9684's HOLD fixed, then the look set on 2 lamps | Fri 11 Dec |
| 4 | The lamp knows when the person at the desk is speaking ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | Scholes | ≥ 95% of speaking seconds caught, ≤ 2% of silent seconds called speaking, on a live desk recording | 84% caught, 1.9% of silent seconds | 7 Dec, the lips draft ([#9638](https://github.com/autonomous-ai/lampOS/pull/9638)) | #9638 out of draft for a read, and the two-person desk recording | Thu 10 Dec |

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
