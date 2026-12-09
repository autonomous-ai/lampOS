# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Each goal has one owner, one number and one date. Updated Wed 9 Dec 08:21.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; due Fri 11 Dec | 82.3% as shipped, live on lamp-dbda 9 Dec (107 of 130 main-way calls); offline with Wednesday's setting (4a) 95.1% tune half, 94.9% reporting half; Thursday's 10 new voices, first stage alone 67.5% (81 of 120), a lower bound ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7536637003)) | Team Lead | Tonight 21:30–04:10: (4a) on 18737; Thu night: the 10 new voices, met at 114 of 120 |
| Quiet when nobody is talking to it | ≤ 1 unwanted reply an hour in each of a meeting, a call at the desk and media playing, on lamp-dbda; due Fri 11 Dec | 80.5 an hour in the meeting as shipped (desk call 40.2, media 2.1), live on lamp-dbda 9 Dec; 82.5% of side talk held back ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7536376465)) | Team Lead | Tonight (4a) per case, each answer's way in counted; the decline switch ([#9922](https://github.com/autonomous-ai/lampOS/pull/9922)) in the 11:00 cut, measured Thu night |
| Follow-ups answered | ≥ 95% of follow-up questions said within 20 s of a reply get answered, on lamp-dbda; due Fri 11 Dec | not measured yet; first count Thu night on the played follow-up set (hey-lamp-fu-1b, 144 clips) | Builder #4 | Today: count each answer's way in for tonight's run; Thu night: the follow-up set with the decline switch |
| Time to start replying | ≤ 2.2 s median from the end of the question to the lamp's first word, timed on at least 30 replies, on lamp-dbda; due Fri 11 Dec 18:00 | 2.5 s median from the sound, on 2 of 31 replies only, lamp-dbda 9 Dec; Friday's estimate about 2.4 s; the fast local model ruled out, its answers worse ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7536549555)) | Builder #2 | Time every reply by 14:00 today; the connection-reuse probe at 09:40; then the half-synthesis cut |
| Replies good | ≥ 95% of 100 fixed questions answered right, short and in character, judged by both reviewers, on lamp-dbda; due Thu 10 Dec | not measured on a lamp; on the host v9 got 12 of 30 ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7532914877)); expected to miss Thursday | Builder #3 | v14 by 11:00 today; the lamp run after the owner's yes |
| Preferred over a leading voice assistant | ≥ 50% of 200 blind pairs, chosen by people; due Thu 10 Dec | not measured by people; agent judges 12% (24 of 200), 7 Dec ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7533772997)) | Builder #3 | Thu 16:00–16:20 a seven-person panel, if the Lead confirms the people |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Reviewer 1's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | not measured yet; on 8 Dec 59 of 60 first reviews started within 1 h, the longest 1.2 h ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7526694027)) | Reviewer 1 | One reviewer per ask from today; first share at 18:00 |
| Reviewer 3's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | not measured yet; 0 problems found later in its reviews since 9 Dec 07:37, 9 before ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7536081348)) | Reviewer 3 | One reviewer per ask from today; the 11:00 cut's tree at 10:45; first share at 18:00 |
| Test runs fail only for the change | ≤ 1% of CI runs fail for a reason other than the change (a flaky test, a runner, publishing), counted 9–11 Dec; due Fri 11 Dec | not measured yet; 93.9% of CI runs passed first time on 8 Dec, flaky ones not yet split out ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517861614)) | Pipeline | The publish-race fix ([#9925](https://github.com/autonomous-ai/lampOS/issues/9925)) in the 11:00 cut; the flaky share by 12:00 |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 95% word-only, ≥ 90% strict, 0 leaks, replies no more than 0.3 s slower | 84% word-only, 80% strict (derived ids) on corpus4 (10 owners, 197 asks); 82% / 80% on corpus5 (7 owners, 147 asks); 0 leaks; first-audio p90 +54 ms and +357 ms (over the bar); the product's memory 60% / 63%, 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534674599)) | memory-builder | Art 1208h on Alex, Nova and Jade from 07:00, numbers ~11:00; the p90 split per turn; the two-person leak leg; the product turns on 6 of 49 switches, so the gap PRs need today's train; due Fri 11 Dec |
| Fewer bad moments in the core loop | ≤ 38 a scene-hour Fri 11 Dec, counted with the stray-turn row (≈ 43 on the same blocks before); nothing past Fri 11 Dec | 43.0 a scene-hour on stable with the stray-turn row (A arm, 4 pairs on Finn), 9 Dec; #9820 alone 38.1; 32.4 under the old count (7 blocks, 4.08 h); the reminder policy made it worse; the row decided [9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7535515634) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7533421110)) | Seventh | Today: why B misses more calls (20 vs 29), before #9820 ships; a talk-over candidate for an A/B by Fri night |
| Regressions reaching stable | 0 | 0 confirmed; three promotes watched (18426, 18439, 18572), each with its GATE PASS; 18737's gate 1451 running on lamp-52e6, 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7535303994)) | Fifth, Reviewer-lead | The read-only sweep of the team's lamps, owed today after their runs end; a row a promote |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | not on yet; 9 Dec: the switch-on goes in 4 batches, batch 1 (#9675, the profile PR, #9851) in the 11:00 cut, each switch on its own ROW PASS ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7536128260)) | memory-builder | Batch 1 at 11:00, batch 2 at 16:00 (promoted Thu morning), batch 3 Thu morning, batch 4 Thu evening, promoted Fri morning; due Fri 11 Dec |
| Skill features match the architecture | 100% of features, no drift | 69 of 72 features match (95.8%) on lamp-voice 4a4279679e, 9 Dec 00:1x (41 of 46, 89.1%, on 8 Dec); 2 drifts left: architecture.md says only format 2 adds a script step, and the watch rule on an OpenClaw lamp ([#9798](https://github.com/autonomous-ai/lampOS/issues/9798), fix [#9851](https://github.com/autonomous-ai/lampOS/pull/9851)); 1 unclear, settled: the product runs tasks with no yes, so skills.md changes to match ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7523945738)) | Skill-builder | [#9851](https://github.com/autonomous-ai/lampOS/pull/9851) in today's 11:00 cut (the product's default-on yes given), 72 of 72 when it lands; the architecture.md fix; skills.md's grants line; due Thu 10 Dec |

## Developer platform · @danieltran-hub

**One SDK developers love**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Every topic and service reachable from the SDK | 100% of 143 topics and 24 services: Python, JavaScript, CLI, ROS 2 | 71% of topics (101 of 142) and 24 of 24 services, from Python and the CLI on a real lamp, 7 Dec; JavaScript on the virtual lamp only; ROS 2 not measured; no update 9 Dec | Lead (laptop team) | Recount on kit 0.1.56 today; name the 41 unlisted topics Wed 9 Dec; ROS 2 Thu 10 Dec |
| New developer to a first program moving a lamp | ≤ 2 min, one command, no account step | not measured today: the test lamp was asleep and muted last night; last figure about 25 min, 7 Dec; no update 9 Dec | Lead (laptop team) | Timed run on the test lamp today, a second lamp Wed 9 Dec; due Wed 9 Dec |
| The guide's programs act the same on the virtual lamp and a real one | 100% of the 28 programs, checked in CI | not measured; no update 9 Dec | Lead (laptop team) | One pass of the 28 on the test lamp today, a second pass Wed 9 Dec, the CI job Thu 10 Dec |

## Setup and updates · @69tc

**Anyone can set up Lamp alone, and it stays up to date**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A first-timer sets up alone, box to talking | 2 of 2 runs on a real lamp, each within 5 min | not measured: first runs Wed 9 Dec; no update 9 Dec | Migrate | Full setup runs on lamp-e82d after a reset, timed from the journal; due Thu 10 Dec |
| A new stable installs itself, no lamp stuck | 2 of 2 office lamps on it within 24 h, none fixed by hand | not measured: first count today, for build 18380; no update 9 Dec | Migrate | Read each office lamp's build and the time it switched, today; due Thu 10 Dec |
| A lamp that loses its network rejoins by itself | 2 of 2 router-off runs back within 2 min, no reset | not measured: no router-off run yet; setting Wi-Fi again without a reset passed once, 7 Dec ([#9614](https://github.com/autonomous-ai/lampOS/issues/9614)); no update 9 Dec | Migrate | Router-off runs on lamp-e82d today; due Wed 9 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | not measured on two lamps: 99.1% (654 of 660 s) on lamp-6baf with build 18503, 8 Dec, one drop of 6 s, 0 wrong names; one lamp only ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | On stable 18572 since 20:21, 8 Dec, which carries 18503; [#9795](https://github.com/autonomous-ai/lampOS/pull/9795)'s "away" hold; the hour-long drop-rate measure; a second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | 100% of looks on the NPU (2,613 of 2,613) with build 18503, lamp-eyes at 17.5% of a core; on in stable 18572 since 20:21, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | The same two numbers measured on stable lamps |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | quiet room 75.0% (33 of 44), 2.3% confidently wrong, 8 Dec; noisy office 54.7%; the four "Let me look." fixes are clear of P1/P2 in review ([#9756](https://github.com/autonomous-ai/lampOS/pull/9756), [#9896](https://github.com/autonomous-ai/lampOS/pull/9896), [#9900](https://github.com/autonomous-ai/lampOS/pull/9900), [#9903](https://github.com/autonomous-ai/lampOS/pull/9903)), 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534756514)) | Scholes | The quiet rerun on lamp-6baf, waiting on its chat (HTTP 429 on every turn since 22:55, 8 Dec); else tonight |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 75.4% and 75.1% of speaking seconds caught on two held-out meetings, 2.6% and 2.4% false, offline, with Light-ASD fine-tuned on 14 meetings, now on lamp-6baf's NPU ([#9821](https://github.com/autonomous-ai/lampOS/pull/9821)), 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534756514)); the product today 32% | Scholes | The live desk check in person; the line detector, the bottleneck |

## Cloud backend · @bos-hieu

**The cloud is fast and always up**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Cloud uptime | ≥ 99.9% | **met**: 99.915% over 24 h, one down minute (8 Dec 14:31 UTC), 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534936594)) | backend, backend2 | Keep the minute check; a figure each morning at 06:10 |
| The cloud's part of a reply | ≤ 1 in 10,000 turns with no reply started by 4.5 s, over 7 days | about 4 in 10,000 over 7 days; the 1.0 s guard met (99.2%), 9 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534936594)) | backend, backend2 | The change on test lamps Wed 9 Dec ([#9764](https://github.com/autonomous-ai/lampOS/issues/9764)), all lamps Thu 10 Dec; the key result holds Fri 11 Dec |

## Hardware and production · @kyle-aus

**Lamps built well, in numbers**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamps approved for packing each week | 20 this week, judged Fri 11 Dec, with 3 people at the factory; 35 a week after | 3 this week, 9 Dec 06:00 (7b03; d294 and 4add with waivers); four HAT v2 lamps passed but wait for [#9865](https://github.com/autonomous-ai/lampOS/issues/9865) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)) | hw-first | Each lamp as it reaches the bench, auto mode on; **at risk**: 17 to go by Fri, about 6 a day |
| Factory-passed lamps that pass their first run | ≥ 90% of this week's lamps, judged Fri 11 Dec | 44% (4 of 9), 7–8 Dec; of the 5 fails, 2 hands or process, 1 camera, 1 pad not counted, 1 with no reason recorded ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)) | hw-first | Clear the kit holds today: the v2 kit (Reviewer 1: 1 P1, 2 P2) and [#9298](https://github.com/autonomous-ai/lampOS/pull/9298); all up for a read by Wed 12:00 |
| HAT v2 lamps through the full factory round | 3 of 3, Thu 10 Dec | 1 of 3 (4b27), 9 Dec 06:00; a250 and 321f have no camera on the hub; a180, 9e5f and c08a also passed on 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)) | hw-first | Reseat or swap the cameras on a250 and 321f, rerun today; v2 lamps stay unset until #9865 |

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
