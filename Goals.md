# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Updated Tue 8 Dec 23:22.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; soft, hesitant and whispered reported apart (decided with the owner 8 Dec, [#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7520056437)) | not measured live yet: offline replay 94.6% of main-way calls (246 of 260) with tonight's tuned bars, 93.5% with the frozen ones; all ways 78% as shipped, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7520485721)) | Team Lead | Tonight the lamp as shipped: the words rule cannot switch on in 18572 (fix [#9901](https://github.com/autonomous-ai/lampOS/pull/9901), 07:00 train); segment c, 131 main-way calls; numbers by 04:30 Wed; the rule itself Wed night on the fixed build ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7522282803)) |
| False wakes | ≤ 1 an hour of talk at the desk, on lamp-dbda, in each case: a meeting, a call at the desk, media from the computer; near-miss phrases counted apart | 7.9 an hour as shipped, 8 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697)); missed | Team Lead | Tonight the lamp as shipped: the meeting, the desk call and media (d1, p1, m1); numbers by 04:30 Wed; the rule Wed night on the fixed build |
| Time to start replying | ≤ 1.5 s typical, reply quality first; 9 in 10 reported (reset 8 Dec 21:5x from 1.0 s / 1.6 s; due Fri 11 Dec by the owner's 1–3 day rule, the owner: understand the parts first; [#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7520855611)) | 2.1 to 2.4 s, 7 Dec; parts on lamp-dbda (p50, overlapping): turn-end wait 1.2 s unsure or 1.5 s unfinished, words to the first chat event 1.16 s, first chat event to first audio 0.5 s; not timed from the sound yet ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7517935069)); best single cut so far, preparing the chat 500 ms sooner: −1,013 ms paired median on nine host profiles, then 2,232 / 2,586 ms (p50 / p90), 8 Dec ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7522137428)) | Builder #2 | Timeline per answered reply, timed from the sound, Wed 9 Dec 12:00; the largest part's cut on the host replay Thu 10 Dec 18:00; 1.5 s on lamp-dbda by sound Fri 11 Dec 18:00, **at risk** (Builder #2, 8 Dec 23:19); the Friday estimate from the sound by Wed 18:00 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7523245245)) |
| Side talk ignored | ≥ 97%, wake calls no worse | 93.8% ignored offline with Wednesday's setting (4a), 182 of 194 non-calls in the tune half of the 7–8 Dec recording (183, 94.3%, as shipped); all 12 of its opens are lookalike names; not measured live yet ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7528779764)) | Builder #4 | Tonight's live meeting arms on lamp-dbda, scored at 04:00 with the read scorer ([#9788](https://github.com/autonomous-ai/lampOS/pull/9788)); the waiting-words check Wed 9 Dec 07:30 ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)); due Thu 10 Dec |
| Replies good: right, short, in character | ≥ 95% | not measured on a lamp; text-only 57% (17 of 30), 8 Dec; the #9844 draft 67% (20 of 30), correct 22 of 30, first text no slower ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7514084780)); Thursday's 95% expected to miss ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7502322585)) | Builder #3 | Corrected played kit by 23:30; development set gains tools and social requests (10 each), good replies by kind, Wed 09:00; v11 failed (18 of 30), v9 kept |
| Lamp's reply preferred in blind pairs | ≥ 50% | not measured: people's panel pending; agent judges 12% (24 of 200), 7 Dec ([evidence](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7484517873)) | Builder #3 | Seven rater links today 18:00 for Wed 9 Dec's panel; due Thu 10 Dec |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Read ask to its read | ≤ 1 h | 1.2 h the longest first read on 8 Dec 17:00 to 23:00 (74 min); 59 of 60 within 1 h (98.3%); 0 pending at the cut, and the eight held PRs owe no re-read; the longest wait in the history is 11 days 3 h (https://github.com/autonomous-ai/lampOS/pull/8901), so not met ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7526694027)) | Reviewer 1 | The morning train refreshed at cut time by 06:10; due Fri 11 Dec |
| Problems missed in a read | 0 | 4 confirmed misses as of 8 Dec 14:33, 2 after merge and 2 before; the 12:04 audit's 3 in 26 verdicts, plus #9216's missing instruction ([evidence](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7509686694)) | Reviewer 3 | A checklist with a check for each miss, in every read from today ([v1](https://github.com/autonomous-ai/lampOS/issues/9786#issuecomment-7506920151)); each train's tree checked at its cut; due Fri 11 Dec |
| CI runs pass first time | ≥ 95% | 93.91% (1,927 of 2,052 decided runs) at the 20:00 census, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517861614)) | Tests | 125 first failures; [#9876](https://github.com/autonomous-ai/lampOS/pull/9876) and [#9881](https://github.com/autonomous-ai/lampOS/pull/9881) ride the 07:00 train; the largest remaining cause named on [#9748](https://github.com/autonomous-ai/lampOS/issues/9748) by 21:30, its fix by Wed 09:00; due Fri 11 Dec |
| Lamp and kit tests in CI | 100% | not measured as a share yet: the gap list is posted, 8 Dec; [#9866](https://github.com/autonomous-ai/lampOS/pull/9866) (5 native preflights, 6 fixtures, 112 ordered assertions) is ready for the 07:00 train ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517861614)) | Tests | A PR or an issue for each gap; the first share by Wed 9 Dec 07:00; due Fri 11 Dec |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 95% word-only, ≥ 90% strict, 0 leaks, replies no more than 0.3 s slower | 82% word-only (76 of 93; the old memory 59%), 41% strict (the day kit undercounts), 0 leaks with one person, replies 41 ms slower at p90; day runs on Finn, Alex and Jade, 8 Dec; 93 asks, not yet 100 a bucket ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508418722)) | memory-builder | Tonight four lamps, two sets of asks, 100 or more a bucket, with the fixes #9773, #9774, #9797, #9813 and #9814, and a two-person leak leg; due Fri 11 Dec |
| Fewer bad moments in the core loop | ≤ 38 a scene-hour Wed, ≤ 29 (1.4× fewer) Fri 11 Dec, a ladder; the 18 Dec stretch set from Wednesday's A/B (100× the ambition) | baseline ≥ 39.9 a scene-hour on stable 18426 (Jade), 8 Dec: 22 in 0.55 h, 11 of them missed or false wakes, which are #9697's ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7512389465)) | Seventh | Wednesday's A/B on a team lamp, B arm: #9820 and a reminder that waits for the Policy ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7513059783)); Fri 11 Dec ~29 |
| Regressions reaching stable | 0 | 0 so far by the agreed rule ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7508912237)); four builds promoted today (18397, 18407, 18426, 18439), each watched for 7 days | Fifth, Reviewer-lead | A tally on #9674, one row a promote; Fifth's daily read-only sweep of the team's lamps |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | not on yet: #9718 and #9772 are in build 18503 (train 1447), off; #9656 and #9705 wait for rebases | memory-builder | Switch-on train Wed 9 Dec, gate Thu 10 Dec; due Fri 11 Dec |
| Skill features match the architecture | 100% of features, no drift | 69 of 72 features match (95.8%) on lamp-voice 4a4279679e, 9 Dec 00:1x (41 of 46, 89.1%, on 8 Dec); 2 drifts left: architecture.md says only format 2 adds a script step, and the watch rule on an OpenClaw lamp ([#9798](https://github.com/autonomous-ai/lampOS/issues/9798), fix [#9851](https://github.com/autonomous-ai/lampOS/pull/9851)); 1 unclear, settled: the product runs tasks with no yes, so skills.md changes to match ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7523945738)) | Skill-builder | The architecture.md fix; #9851 with its row; skills.md's grants line to match the product; due Thu 10 Dec |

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
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | not measured on two lamps: 99.1% (654 of 660 s) on lamp-6baf with build 18503, 8 Dec, one drop of 6 s, 0 wrong names; one lamp only ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | On stable 18572 since 20:21, 8 Dec, which carries 18503; [#9795](https://github.com/autonomous-ai/lampOS/pull/9795)'s "away" hold; the hour-long drop-rate measure; a second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | 100% of looks on the NPU (2,613 of 2,613) with build 18503, lamp-eyes at 17.5% of a core; on in stable 18572 since 20:21, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | The same two numbers measured on stable lamps |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | quiet room 75.0% correct (33 of 44), 2.3% confidently wrong, 8 Dec 19:01; noisy office 54.7% (35 of 64), 14.1% confidently wrong; fixes for the quiet run's misses, each read independently, are having their findings fixed: [#9896](https://github.com/autonomous-ai/lampOS/pull/9896), [#9900](https://github.com/autonomous-ai/lampOS/pull/9900), [#9903](https://github.com/autonomous-ai/lampOS/pull/9903) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7524329096)) | Scholes | The 06:30 quiet rerun on lamp-6baf with each fix whose findings are fixed in time; the 07:30 check needs Vision's four scene inputs by 07:00 |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 32% of talk seconds caught by the product today (20 of 62), 2 of 758 silent ones false, on desk recordings 2 to 4 Dec, counted per second as the key result says (an earlier figure counted stretches); [#9796](https://github.com/autonomous-ai/lampOS/pull/9796) 43 of 62 (69%), 10 of 758 (1.3%); Light-ASD on AMI's held-out meetings 64.6% caught, 1.9% false, up to 71.5%, 1.9% retrained on 12 meetings; no rule is near 95% yet ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7524329096)) | Scholes | Tonight a recording through the lamp's microphone: AMI close-ups from the two held-out meetings on the monitor the lamp faces, quiet-room and TV-like steps, scored per second; Light-ASD's third retrain; then the live desk check |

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
