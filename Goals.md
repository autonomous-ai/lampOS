# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Updated Tue 8 Dec 12:21.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls, on lamp-dbda | 78%, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697)); missed | Team Lead | Live run tonight with the new rule, about 88% expected; write-up Wed 9 Dec 12:00 |
| False wakes | ≤ 1 an hour, on lamp-dbda | 7.9 an hour, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697)); missed | Team Lead | Same run tonight; a real office day counted Wed 9 Dec |
| Time to start replying | ≤ 1.0 s typical, ≤ 1.6 s for 9 in 10 | 2.1 to 2.4 s, 7 Dec; not measured by sound yet; today's 1.5 s at risk ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7504377620)) | Builder #2 | Played-question baseline on lamp-dbda tonight; due Thu 10 Dec |
| Side talk ignored | ≥ 97%, wake calls no worse | not measured: no qualifying run yet; today's 90% checkpoint missed ([evidence](https://github.com/autonomous-ai/lampOS/issues/9660#issuecomment-7499643758)) | Builder #4 | Matched off and on replay counts by Wed 9 Dec 12:00; due Thu 10 Dec |
| Replies good: right, short, in character | ≥ 95% | not measured on a lamp; text-only 57% (17 of 30), 8 Dec; Thursday's 95% expected to miss ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7502322585)) | Builder #3 | [#9755](https://github.com/autonomous-ai/lampOS/pull/9755)'s test on lamp-dbda today 14:15; due Thu 10 Dec |
| Lamp's reply preferred in blind pairs | ≥ 50% | not measured: people's panel pending; agent judges 12% (24 of 200), 7 Dec ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7484517873)) | Builder #3 | Seven rater links today 18:00 for Wed 9 Dec's panel; due Thu 10 Dec |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Read ask to its read | ≤ 1 h | 18.7 h and still open: two re-reads owed by the writers of holds ([#9478](https://github.com/autonomous-ai/lampOS/pull/9478), [#9481](https://github.com/autonomous-ai/lampOS/pull/9481)); first reads 64 of 64 within 1 h, longest 54 min, 7 Dec to 8 Dec noon ([audit](https://github.com/autonomous-ai/lampOS/issues/9576#issuecomment-7506787763)) | Reviewer 1 | The two re-reads today 14:30 (Sixth, Fifth); a re-read ask gets the same hour, chased at 45 min; due Fri 11 Dec |
| Problems missed in a read | 0 | 3 in 26 verdicts on 17 PRs, 7 and 8 Dec: two found after merge, one by CI before it ([audit](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7506767613)) | Reviewer 3 | For each miss, the check that would have caught it, added to the read, today 17:00; due Fri 11 Dec |
| CI runs pass first time | ≥ 95% | 93.7% (1,270 of 1,355 runs), 7 Dec to 8 Dec noon ([#9748](https://github.com/autonomous-ai/lampOS/issues/9748#issuecomment-7506738362)) | Tests | The 85 first-time failures sorted by cause today 16:00; fix the largest causes; due Fri 11 Dec |
| Lamp and kit tests in CI | 100% | not measured: the list of tests against workflows is incomplete; [#9430](https://github.com/autonomous-ai/lampOS/pull/9430) closed unmerged | Tests | The gap list by Wed 9 Dec 06:45; due Fri 11 Dec |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 95% word-only, ≥ 90% strict, 0 leaks, replies no more than 0.3 s slower | 82% word-only (46 of 56), 7 Dec night; 79% on one lamp this morning, a small run; strict being rescored; leaks not measured in one-person runs | memory-builder | Rank, recall and meaning-search PRs on trains; a four-lamp run tonight with a two-person leak leg; due Fri 11 Dec |
| Fewer bad moments in the core loop | 100× fewer | not measured: paused until Fri 11 Dec, Sixth and Seventh are on the memory goal | Sixth, Seventh | Back to it after Friday; a number by Mon 14 Dec |
| Regressions reaching stable | 0 | not measured: no counting rule yet; none seen in the three builds promoted today (18397, 18407, 18426); three gate runs void, none failed | Fifth, Reviewer-lead, reviewer-two | Gate on the next train this afternoon; the counting rule by Wed 9 Dec |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | not on yet: 23 open memory PRs, 14 being rebased onto today's lamp-voice | memory-builder | First batch on today's 15:00 train; switch-on train Wed 9 Dec, gate Thu 10 Dec; due Fri 11 Dec |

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
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | 98.1% of seconds, one drop of 21 s, 7 Dec, lamp-6baf; today's switch-on test 540 of 540 s so far | Scholes | Switch-on [#9747](https://github.com/autonomous-ai/lampOS/pull/9747) on today's train after its test; then two lamps with the new scorer; due Thu 10 Dec |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | not on yet: in today's test 100% of looks on the NPU (2,099 of 2,099) but 46% of a core | Scholes | Switch-on [#9746](https://github.com/autonomous-ai/lampOS/pull/9746) on today's train; [#9750](https://github.com/autonomous-ai/lampOS/pull/9750) to reach 20% of a core; due Wed 9 Dec |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | 32.7%, 7 Dec; about 55% projected by replay with three open changes; room sound costs 22 points | Scholes | [#9684](https://github.com/autonomous-ai/lampOS/pull/9684) on a train, then switched on after its lamp test; due Fri 11 Dec |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 45% caught in today's product; 84% and 1.9% false with the lips change ([#9638](https://github.com/autonomous-ai/lampOS/pull/9638), a draft), 7 Dec | Scholes | [#9638](https://github.com/autonomous-ai/lampOS/pull/9638) out of draft; a 27-minute recording with two people; due Thu 10 Dec |

## Cloud backend · @bos-hieu

**The cloud is fast and always up**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Cloud uptime | ≥ 99.9% | not measured | backend, backend2 | The check starts today; first figure in Wed 9 Dec's 07:00 update |
| The cloud's part of a reply | ≤ 1 in 10,000 turns with no reply started by 4.5 s, over 7 days | 2.1 in 10,000 over 14 days (20 of about 95,000 turns), 8 Dec; they come in bad half hours at the model's service. The earlier mark is met: 0.48 s typical, 99.2% of turns start within 1.0 s ([#9764](https://github.com/autonomous-ai/lampOS/issues/9764#issuecomment-7502266666)) | backend, backend2 | The design for a bad half hour, on #9764 this week; the 7-day figure Fri 11 Dec. Set by the PM today; the cloud team offered 1 in 5,000, its answer is owed |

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
