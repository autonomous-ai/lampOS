# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Updated Tue 8 Dec 14:45.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls, on lamp-dbda | 78%, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697)); missed | Team Lead | A person's spoken test at lamp-dbda 18:00 today; tonight's live run, about 86% expected; best offline 92% ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7511022326)), more gain gains no call ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7512681523)), so whispered and soft calls need a new head model; the reader test Wed 10:00; write-up Wed 12:00 |
| False wakes | ≤ 1 an hour, on lamp-dbda | 7.9 an hour, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697)); missed | Team Lead | Same run tonight; a real office day counted Wed 9 Dec |
| Time to start replying | ≤ 1.0 s typical, ≤ 1.6 s for 9 in 10 | 2.1 to 2.4 s, 7 Dec; not measured by sound yet; today's 1.5 s at risk ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7504377620)) | Builder #2 | Tonight's as-shipped baseline on lamp-dbda (22:15, 38 calls), scored at 04:00; prepared chat ([#9216](https://github.com/autonomous-ai/lampOS/pull/9216)) 2.45 to 1.75 s on a matched replay, under a fresh read; due Thu 10 Dec |
| Side talk ignored | ≥ 97%, wake calls no worse | not measured live: offline replay of the product's words rule ignores 376 of 387 non-call clips (97.2%; 368, 95.1%, as shipped) and opens no line in two played meetings, 8 Dec ([#9660](https://github.com/autonomous-ai/lampOS/issues/9660#issuecomment-7506941296)) | Builder #4 | Tonight's live meeting arms on lamp-dbda, scored at 04:00 with the read scorer ([#9788](https://github.com/autonomous-ai/lampOS/pull/9788)); the waiting-words check Wed 9 Dec 07:30 ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)); due Thu 10 Dec |
| Replies good: right, short, in character | ≥ 95% | not measured on a lamp; text-only 57% (17 of 30), 8 Dec; the #9844 draft 67% (20 of 30), correct 22 of 30, first text no slower ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7514084780)); Thursday's 95% expected to miss ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7502322585)) | Builder #3 | The 13 misses by cause: history lost 5, over-long 4, reference only 2, present context 1, broken opening 1; [#9755](https://github.com/autonomous-ai/lampOS/pull/9755)'s test on lamp-dbda moved to 20:45 tonight; 13 tool cases tonight 21:45, 7 visual Wed 9 Dec 09:00; due Thu 10 Dec |
| Lamp's reply preferred in blind pairs | ≥ 50% | not measured: people's panel pending; agent judges 12% (24 of 200), 7 Dec ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7484517873)) | Builder #3 | Seven rater links today 18:00 for Wed 9 Dec's panel; due Thu 10 Dec |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Read ask to its read | ≤ 1 h | 21 h and still open: re-reads owed by the writers of holds on 8 PRs, oldest [#9478](https://github.com/autonomous-ai/lampOS/pull/9478); first reads 64 of 64 within 1 h, longest 54 min, 7 Dec to 8 Dec noon ([audit](https://github.com/autonomous-ai/lampOS/issues/9576#issuecomment-7506787763)) | Reviewer 1 | The re-reads routed to Sixth, Fifth and the first reviewer today; open asks swept at 14:30, 16:30 and 18:30, chased at 40 min; due Fri 11 Dec |
| Problems missed in a read | 0 | 4 confirmed misses as of 8 Dec 14:33, 2 after merge and 2 before; the 12:04 audit's 3 in 26 verdicts, plus #9216's missing instruction ([evidence](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7509686694)) | Reviewer 3 | A checklist with a check for each miss, in every read from today ([v1](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7506920151)); each train's tree checked at its cut; due Fri 11 Dec |
| CI runs pass first time | ≥ 95% | 94.05% (1,643 of 1,747 runs) at the 17:00 census, 8 Dec ([#9748](https://github.com/autonomous-ai/lampOS/issues/9748#issuecomment-7513544891)) | Tests | The 85 failures sorted: 56 the same every time, 10 races in test fixtures, 16 not yet known, 3 the runners ([causes](https://github.com/autonomous-ai/lampOS/issues/9748#issuecomment-7507274101)); fixes for the first two as PRs; due Fri 11 Dec |
| Lamp and kit tests in CI | 100% | not measured as a share yet: the gap list is posted, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7507031688)): Mirror and the showcase run in no workflow, six example targets, guide parity has no real references | Tests | A PR or an issue for each gap; the first share by Wed 9 Dec 07:00; due Fri 11 Dec |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 95% word-only, ≥ 90% strict, 0 leaks, replies no more than 0.3 s slower | 82% word-only (76 of 93; the old memory 59%), 41% strict (the day kit undercounts), 0 leaks with one person, replies 41 ms slower at p90; day runs on Finn, Alex and Jade, 8 Dec; 93 asks, not yet 100 a bucket ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508418722)) | memory-builder | Tonight four lamps, two sets of asks, 100 or more a bucket, with the fixes #9773, #9774, #9797, #9813 and #9814, and a two-person leak leg; due Fri 11 Dec |
| Fewer bad moments in the core loop | a ladder: ~38 Wed, ~29 (1.4×) Fri 11 Dec, the 18 Dec stretch set from Wednesday's A/B (100× the ambition) | baseline ≥ 39.9 a scene-hour on stable 18426 (Jade), 8 Dec: 22 in 0.55 h, 11 of them missed or false wakes, which are #9697's ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7512389465)) | Seventh | Wednesday's A/B on a team lamp, B arm: #9820 and a reminder that waits for the Policy ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7513059783)); Fri 11 Dec ~29 |
| Regressions reaching stable | 0 | 0 so far by the agreed rule ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508912237)); four builds promoted today (18397, 18407, 18426, 18439), each watched for 7 days | Fifth, Reviewer-lead | A tally on #9674, one row a promote; Fifth's daily read-only sweep of the team's lamps |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | not on yet: #9718 and #9772 are in build 18503 (train 1447), off; #9656 and #9705 wait for rebases | memory-builder | Switch-on train Wed 9 Dec, gate Thu 10 Dec; due Fri 11 Dec |
| Skill features match the architecture | 100% of features, no drift | not measured: the full list comes Wed 9 Dec; 3 drifts known today, each with its fix ([#9760](https://github.com/autonomous-ai/lampOS/pull/9760), [#9766](https://github.com/autonomous-ai/lampOS/pull/9766), [#9798](https://github.com/autonomous-ai/lampOS/issues/9798)) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508942842)) | Skill-builder | The list of every skill feature and the first count Wed 9 Dec; due Thu 10 Dec |

## Developer platform · @danieltran-hub

**One SDK developers love**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Every topic and service reachable from the SDK | 100% of 143 topics and 24 services: Python, JavaScript, CLI, ROS 2 | 71% of topics (101 of 142) and 24 of 24 services, from Python and the CLI on a real lamp, 7 Dec; JavaScript on the virtual lamp only; ROS 2 not measured | Lead (laptop team) | Recount on kit 0.1.56 today; name the 41 unlisted topics Wed 9 Dec; ROS 2 Thu 10 Dec |
| New developer to a first program moving a lamp | ≤ 2 min, one command, no account step | not measured today: the test lamp was asleep and muted last night; last figure about 25 min, 7 Dec | Lead (laptop team) | Timed run on the test lamp today, a second lamp Wed 9 Dec; due Wed 9 Dec |
| The guide's programs act the same on the virtual lamp and a real one | 100% of the 28 programs, checked in CI | not measured | Lead (laptop team) | One pass of the 28 on the test lamp today, a second pass Wed 9 Dec, the CI job Thu 10 Dec |

## Setup and updates · @69tc

**Anyone can set up Lamp alone, and it stays up to date**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A first-timer sets up alone, box to talking | 2 of 2 runs on a real lamp, each within 5 min | not measured: first runs Wed 9 Dec | Migrate | Full setup runs on lamp-e82d after a reset, timed from the journal; due Thu 10 Dec |
| A new stable installs itself, no lamp stuck | 2 of 2 office lamps on it within 24 h, none fixed by hand | not measured: first count today, for build 18380 | Migrate | Read each office lamp's build and the time it switched, today; due Thu 10 Dec |
| A lamp that loses its network rejoins by itself | 2 of 2 router-off runs back within 2 min, no reset | not measured: no router-off run yet; setting Wi-Fi again without a reset passed once, 7 Dec ([#9614](https://github.com/autonomous-ai/lampOS/issues/9614)) | Migrate | Router-off runs on lamp-e82d today; due Wed 9 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | not measured on two lamps: 100% of seconds on lamp-6baf in a quiet room, 8 Dec, the owner side-on, 604 of 604 s with the switches on, 607 of 607 off, 0 drops; a new face named 28 of 28 at its next sitting; one lamp only ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7509807711)) | Scholes | Switch-on [#9747](https://github.com/autonomous-ai/lampOS/pull/9747) on train 1447 today; the stranger-in-the-owner's-seat fix [#9795](https://github.com/autonomous-ai/lampOS/pull/9795) (17 of 42 to 1 of 42 on replays) on a lamp; a second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | not on yet: 100% of looks on the NPU in every run today (about 11,000, 0 fallbacks), 17.0% of a core side-on with [#9750](https://github.com/autonomous-ai/lampOS/pull/9750) (47.2% without) | Scholes | [#9746](https://github.com/autonomous-ai/lampOS/pull/9746) and [#9750](https://github.com/autonomous-ai/lampOS/pull/9750) on train 1447 today, then the gate and a promote |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | 51% (42 of 83) in the noisy office with all look fixes on, 8 Dec, about 12% confidently wrong; 24% on 7 Dec; the misses are the model naming clear pictures wrongly | Scholes | The quiet-room run tonight about 19:00 (the owner's framing: a person's own room); the lamp's 62 stills through 4 or 5 vision models |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 52% caught, 1% false in today's product on quiet-desk recordings; 90% and 0% with [#9796](https://github.com/autonomous-ai/lampOS/pull/9796); one face plus speech heard 31 of 31, 0 of 377 | Scholes | The one-face rule as a switch on #9796; the audio-visual model on the NPU, feasibility; then a live desk check in a quiet room |

## Cloud backend · @bos-hieu

**The cloud is fast and always up**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Cloud uptime | ≥ 99.9% | not measured | backend, backend2 | The check starts today; first figure in Wed 9 Dec's 07:00 update |
| The cloud's part of a reply | ≤ 1 in 10,000 turns with no reply started by 4.5 s, over 7 days | 2.1 in 10,000 over 14 days (20 of about 95,000 turns), 8 Dec; the cloud team took the key result, 8 Dec 13:46 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508651183)) | backend, backend2 | The design (a second model answers a late turn) Wed 9 Dec on [#9764](https://github.com/autonomous-ai/lampOS/issues/9764), tried on test lamps Thu 10 Dec, the 7-day figure Fri 11 Dec; holds by Mon 14 Dec |

## Hardware and production · @kyle-aus

**Lamps built well, in numbers**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamps approved for packing each week | 20 this week, with 3 people at the factory (6 last week); 35 a week after | 0 this week, 8 Dec noon; 3 lamps passed the round on 7 Dec, none of them for shipping; about 21 a week before | hw-first | Each lamp run as it reaches the bench, auto mode on; first count in Wed 9 Dec's 07:00 update; judged Mon 14 Dec |
| Factory-passed lamps that pass their first run | ≥ 90% of this week's lamps | 0% (0 of 3), 7 Dec: all three fails were hands or process, none the lamp; 24% the week before | hw-first | The kit that prompts each press and touch and waits for it ([#9272](https://github.com/autonomous-ai/lampOS/pull/9272), [#9298](https://github.com/autonomous-ai/lampOS/pull/9298), the v2 kit) up for a read by Wed 9 Dec 12:00; judged Mon 14 Dec |
| HAT v2 lamps through the full factory round | 3 of 3 | 1 of 3, 7 Dec: one passed with its stress run; two have no camera on the hub; the first one's camera drops off USB with the head ring lit ([#9690](https://github.com/autonomous-ai/lampOS/issues/9690)) | hw-first | Reseat or swap the two cameras, rerun Wed 9 Dec; due Thu 10 Dec |

## Lamps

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
