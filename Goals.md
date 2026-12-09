# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Updated Wed 9 Dec 07:55.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; soft, hesitant and whispered reported apart (decided with the owner 8 Dec, [#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7520056437)) | 82.3% as shipped, measured live on lamp-dbda 9 Dec: 107 of 130 main-way calls, 79.3% all ways ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7530252428)); missed. Offline, Wednesday's setting (4a): 95.1% tune half, 94.9% reporting half | Team Lead | Tonight 21:30–04:10: the same clips with (4a) on build 18737 (has [#9901](https://github.com/autonomous-ai/lampOS/pull/9901)), pre-registered; may miss by a call or two; Thu 10 Dec: voices no step has seen, if Backend's renders get the owner's go-ahead; numbers by 04:30 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7535447167)) |
| False wakes | ≤ 1 an hour of talk at the desk, on lamp-dbda, in each case: a meeting, a call at the desk, media from the computer; near-miss phrases counted apart | 80.5 an hour in the meeting as shipped (desk call 40.2, media 2.1), measured live on lamp-dbda 9 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7530252428)); missed | Team Lead | Tonight: the three talk cases with (4a), expected to miss (the misses are follow-on answers); the decline rule ([#9922](https://github.com/autonomous-ai/lampOS/pull/9922), off by default) in today's 11:00 cut, measured Thu night with played follow-ups; numbers by 04:30 |
| Time to start replying | ≤ 1.5 s typical, reply quality first; 9 in 10 reported (reset 8 Dec 21:5x from 1.0 s / 1.6 s; due Fri 11 Dec by the owner's 1–3 day rule, the owner: understand the parts first; [#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7520855611)) | 2.5 s p50 timed from the sound, but only 2 of 31 answered replies (p90 5.7 s), lamp-dbda 9 Dec; last night's c: 2 of 127 timed, 84 capture gaps; End-only saves 320–329 ms paired p50 on the host ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534853200)) | Builder #2 | Friday's estimate 2.35–2.42 s p50 to the first answer packet, so 1.5 s by sound on lamp-dbda Fri 11 Dec 18:00 is **expected to miss** (Builder #2, 9 Dec 06:39); Friday's measured run on lamp-dbda |
| Side talk ignored | ≥ 97%, wake calls no worse; due Thu 10 Dec | 82.5% ignored live as shipped (283 of 343 non-call verdicts held back, 18572, night of 8 Dec): meeting 73.7% with a face in play, phone 83.2%, media 98.7% ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7536376465)); 93.8% offline with (4a), 182 of 194 in the tune half | Builder #4 | Tonight (4a) on lamp-dbda, read the same way per arm, with its unknowns |
| Replies good: right, short, in character | ≥ 95% on lamp-dbda, Thu 10 Dec | not measured on a lamp, 9 Dec; host comparison: v9 kept, 12 of 30 primary, 19 of 30 audited text; v11 rejected; the development set grows to 50, 10 a kind ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7532914877)); Thursday's 95% expected to miss ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7535551660)) | Builder #3 | Wed 19:00–20:15 played slot on lamp-dbda after 18737's promote; the fresh 50-request comparison waits on the owner's yes; good replies by kind |
| Lamp's reply preferred in blind pairs | ≥ 50% by people, Thu 10 Dec | not measured: people's panel pending; agent judges 12% (24 of 200), 7 Dec; the v13 shorter-reply candidate sealed, not run ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7533772997)) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7535551660)) | Builder #3 | Thu 10 Dec 16:00–16:20 a seven-person panel, if the Lead confirms the people; all 200 pairs kept, gaps disclosed |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Read ask to its read | ≤ 1 h | 1.2 h the longest first read on 8 Dec 17:00 to 23:00 (74 min); 59 of 60 within 1 h (98.3%); 0 pending at the cut, and the eight held PRs owe no re-read; the longest wait in the history is 11 days 3 h (https://github.com/autonomous-ai/lampOS/pull/8901), so not met ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7526694027)) | Reviewer 1 | The morning train refreshed at cut time by 06:10; due Fri 11 Dec |
| Problems missed in a read | 0 | 9 confirmed misses to date, 6 before merge and 3 after; 0 new in checklist reads since 9 Dec 07:37 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7536081348)) | Reviewer 3 | A checklist with a check for each miss, in every read from today ([v1](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7506920151)); each train's tree checked at its cut; due Fri 11 Dec |
| CI runs pass first time | ≥ 95% | 93.91% (1,927 of 2,052 decided runs) at the 20:00 census, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517861614)) | Tests | 125 first failures; [#9876](https://github.com/autonomous-ai/lampOS/pull/9876) and [#9881](https://github.com/autonomous-ai/lampOS/pull/9881) ride the 07:00 train; the largest remaining cause named on [#9748](https://github.com/autonomous-ai/lampOS/issues/9748) by 21:30, its fix by Wed 09:00; due Fri 11 Dec |
| Lamp and kit tests in CI | 100% | not measured as a share yet: the gap list is posted, 8 Dec; [#9866](https://github.com/autonomous-ai/lampOS/pull/9866) (5 native preflights, 6 fixtures, 112 ordered assertions) is ready for the 07:00 train ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517861614)); no share posted by 07:00 9 Dec | Tests | A PR or an issue for each gap; the first share by Wed 9 Dec 07:00; due Fri 11 Dec |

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
