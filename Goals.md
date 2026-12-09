# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Each goal has one owner, one number and one date. Updated Wed 9 Dec 16:55.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; due Fri 11 Dec | 82.3% as shipped, live on lamp-dbda 9 Dec (107 of 130 main-way calls); offline with Wednesday's setting (4a) 95.1% tune half, 94.9% reporting half; Thursday's 10 new voices, first stage alone 67.5% (81 of 120), a lower bound ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7536637003)) | Team Lead | Tonight 21:30–04:10: (4a) on 18890, the build on stable since 15:43, installed on lamp-dbda 15:59 ([receipt](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7545845610), Amendment 3); Thu night: the 10 new voices, met at 114 of 120 |
| Quiet when nobody is talking to it | ≤ 1 unwanted reply an hour in each of a meeting, a call at the desk and media playing, on lamp-dbda; due Fri 11 Dec | 80.5 an hour in the meeting as shipped (desk call 40.2, media 2.1), live on lamp-dbda 9 Dec; 82.5% of side talk held back ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7536376465)) | Team Lead | Tonight (4a) on 18890 per case, each answer's way in counted; the decline switch ([#9922](https://github.com/autonomous-ai/lampOS/pull/9922)) in the 11:00 cut, measured Thu night |
| Follow-ups answered | ≥ 95% of follow-up questions said within 20 s of a reply get answered, on lamp-dbda; due Fri 11 Dec | Not measured on the goal's own set yet; a retained 27 Nov played run on lamp-dbda answered 6 of 6 follow-up questions within 20 s, historical and too few to judge ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7537158873)); the goal's own set not run yet | Builder #4 | Predicted 9 Dec 19:54: about 70 of 72 (97%) on Thursday night with no admission change and no PR; the night measures decline on (the product plus #9922), harder than what ships; if arm B loses 2 or more follow-ups that arm A answers, a card amendment drops decline to the product's setting ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7551670170)). Reviewer 1 reads the set tonight by 23:30; Thu night the follow-up set (144 clips) on lamp-dbda |
| Time to start replying | ≤ 2.2 s median from the end of the question to the lamp's first word, timed on at least 30 replies, on lamp-dbda; due Fri 11 Dec 18:00 | 3.23 s median, 4.75 s p90, from the last voiced frame to the reply's first sound, on 107 of 119 answered questions (c, lamp-dbda, 9 Dec), 1 of 107 within 2.2 s ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537206502)); 3.03 s on s0's 26; projected as booked, noon 9 Dec: p50 2.48-2.52 s, p90 4.23-4.24 s on 17 matched questions (Builder #2's table, branch second/9658-reversible-flush at 2320eb6ac), so 2.2 s by Friday is a projected miss; 9 Dec 11:50: Reviewer 1 withdrew the shared scorer's word-onset clearance (a tone before the first word can move its mark early), so these marks are historical scorer outputs and no first-word row counts as qualified until the scorer is repaired ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540738222)) | Builder #2 | 9 Dec 15:3x host replays: connection reuse saves 112 ms at p50 with requests unchanged, and with pause-gated early chat 204-220 ms but chat requests nearly double (35 per 17 against 18-19) ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7545262523)); **projected to miss**: at Friday's 42 s pacing reuse saves about 0 (a fresh connection per line), so the end arm projects 2.48-2.52 s and the pause-gated arm 2.33-2.34 s, against 2.2 s ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658)); Backend's near-route A/B by Thu 16:00 is the one lever named that could close it; Fri 05:00-07:45 on lamp-dbda: three arms rotated case by case, at least 30 timed replies each; primary arm and decision rule by Thu 20:00; #9834's adapter v3 READ-OK, v4 adds a preflight refusal 9 Dec 18:3x: still a miss unless the near route lands, as a default-off kit option for Friday; Backend's Thu 16:00 A/B decides, and #9675's new memory changes nothing because semantic search stays off ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7549653191)). |
| Replies good | ≥ 95% of 100 fixed questions answered right, short and in character, judged by both reviewers, on lamp-dbda; due Fri 11 Dec 12:00 (moved from Thu 10 Dec on 9 Dec: the lamp run lost its slot to the 12:50-15:30 agent outage) | not measured on a lamp; on the host v9 got 12 of 30 ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7532914877)) | Builder #3 | The full-100 on lamp-dbda Fri 08:15-10:00 with an observer named by the Lead ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7545356529)); the #9844 ROW Thu 08:00-11:15 |
| Preferred over a leading voice assistant | ≥ 50% of 200 blind pairs, chosen by people; due Thu 10 Dec | not measured by people; agent judges 12% (24 of 200), 7 Dec ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7533772997)) | Builder #3 | Thu 16:00–16:20 a seven-person panel, if the Lead confirms the people |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Reviewer 1's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 70.45% of reviews good (31 of 44); 88.64% started on time (39 of 44: 4 late, 1 not started yet); 4 distinct later defects across 11 of 57 approval receipts, 9 Dec 18:00 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7548813424)). Will miss 95% by Friday: 13 of 44 are already not good | Reviewer 1 | Start every ask within the hour, including those moved from Reviewer 3; next count Thu 18:00 |
| Reviewer 3's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 60% of reviews good, a lower bound (21 of 35; 7 with unknown origin count against); 80% started on time (28 of 35); 6 distinct later defects across 12 of 65 approval receipts, including the scorer's withdrawn word-onset clearance, 9 Dec 12:00 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7541435387)) | Reviewer 3 | Write the ask and start time of every review so none is unknown; a second check before READ-OK on release notes and switch rows, where today's 4 problems were; next count 18:00 |
| Test runs fail only for the change | ≤ 1% of CI runs fail for a reason other than the change (a flaky test, a runner, publishing), counted 9–11 Dec; due Fri 11 Dec | 2.7% of CI runs failed for a reason other than the change: 24 of 895, 9 Dec 09:00–18:00; 0.9% (8 of 895) once Thu B's fixes are in; the simulator teardown fix (#9953) passed its first run ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7549086221)) | Pipeline | Thu B recomposed 9 Dec 20:0x at `b2382444e1` without #9966 (its own new timing assert failed 3 of 3 on Mac 2): 10 PRs including #9949 (the add-on judge's clock), #9950 (a stale publish ends cleanly) and #9969 (the virtual lamp's macOS job gets 60 min); its tests PASS or FAIL by 21:00, merge Thu after train 5. #9974's CDN check is PR #9977 (READ-OK). Next, after 04:15: the privacy-worker change, built and tested, then a PR ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7551874237)); the kit tutorial's move timeout (4) is its owner's; daily census 09:00 |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 95% word-only, ≥ 90% strict, 0 leaks, replies no more than 0.3 s slower | 88% word-only (50 of 57) and 84% strict today, partial: art 1208h, corpus4's first 5 owners (old memory 42 of 74 = 57%); the last full night 84% / 80% on corpus4 (197 asks) and 82% / 80% on corpus5 (147 asks); 0 leaks; replies as heard (end of speech to first audio, ON minus OFF, 1208h, p90): +333 ms over all turns pooled (+221 ms time-matched), +580 ms on no-tool turns, +820 ms on recall turns; the earlier +357 ms left out the hits search ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7548837539)); accepted by the lead at 18:10 on these numbers, the latency work moves to #9956 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7549079549)); Friday forecast: word 94-95% on corpus4 and 91-93% on corpus5 if the fixes land; strict 90% is carried into next week, as Leo agreed ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539504888)) | memory-builder | The 3-lamp night on 1208i/j, numbers Thu 06:30. The word and strict fixes and the T1-T3 trains; latency later in #9956 (recall reuses the hits' meaning ids, the question embed starts while the person speaks); the scorer moves to heard latency, read by Sixth before the Thu 07:00 ROW lines. Batch-2 ROWs: #9915 PASS, #9921 PASS but thin (restated tonight, n ≥ 10), #9923 FAIL on recall-turn latency (+393 ms; re-measured on 1208i), #9916 not covered. Forecast: word about 94-95%, strict 90% not by Friday ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7540105166)) |
| Fewer bad moments in the core loop: the voice lane (calls not answered, the 20 s window chain, room lines heard as a call) | ≤ 25.0 a scene-hour Fri 11 Dec, in Seventh's A/B kit on Finn; nothing past Fri 11 Dec | 29.0 a scene-hour (81 moments in 2.79 h, B arm with #9820, pairs 5-9 on Finn), 9 Dec: calls not answered 12.5, 20 s window chain 10.8, room lines heard as a call 5.7 ([split, 9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7537861290)) | Team Lead | The words rule (#9697) on lamp-dbda tonight 21:30-04:10 on 18890, numbers Thu 06:30, then a B arm on Finn Thu night; Builder #4's 14:00 OFF arm did not run (the privacy slide was closed); Builder #4 now runs on Claude Code and is working (9 Dec evening) |
| Fewer bad moments in the core loop: Goal 2's lane (name-alone reply, unasked lines, late, body) | ≤ 4.0 a scene-hour Fri 11 Dec, in the same kit; all lanes together ≤ 29.0 (43.4 on stable); nothing past Fri 11 Dec | 7.5 a scene-hour (21 moments in 2.79 h, same B arm), 9 Dec; #9820 ROW PASS, stray turns 22 → 0 ([split, 9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7537861290)); all lanes on pairs 5-10: 33.45 a scene-hour on the B arm with #9820 against 44.87 on A (113 in 3.38 h against 153 in 3.41 h) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)) | Seventh | B-9861 pairs on Finn to 14:30; the name-alone fix #9941 after RL's re-read; due Fri 11 Dec |
| Regressions reaching stable | 0 | 0 confirmed: 18737 (9 Dec 08:28) and 18765 (10:39) were each promoted on a GATE PASS (1451, 1452) ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7539648646)) | Fifth, Reviewer-lead | The read-only sweep of the team's lamps after today's runs; a row a promote |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | not on yet: batch 1 is #9675 (READ-OK, CI green) and #9933 (READ-OK; CI red on a stale test that holds Live's 1,024 bound, while the product's second route takes 16,384, #8785; the fix is on the same PR, then a delta read) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539504888)) | memory-builder | Batch 1 (#9675, #9926, #9337) merges by 19:30 today once the Reviewer-lead's HOLDs at head on #9675 (14:20) and #9926 (14:35) are lifted, then is promoted Thu 07:00 on Fifth's PASS; #9933 rides Thu ~09:00; batches 2-4 wait on their ROWs (1208h, 1208i), at memory-builder's times ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)); due Fri 11 Dec |
| Skill features match the architecture | 100% of features, no drift | 100%, 72 of 72 features match: #9851 merged 9 Dec 08:39 on its own, gate 1452 PASS with its leg, on stable in 18765 since 10:39 ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7539171530)) | Skill-builder | **Done 9 Dec.** Leo sets its next OKR |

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
| The face kept from four angles in setup (#9839) | 2 of 2 full setup walks on a real lamp with the app build, lamp and app in step at every angle (each with one Retake, one 10 s no-answer, and the walk finishing when the phone can't reach the lamp) | 0 of 2 walks: the lamp side is done and runs on a Mobile builder's lamp since 8 Dec 17:36; the app's Face photos screen is not built yet ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7538803746)) | Migrate | Mobile's Face photos screen on TestFlight by Thu 10 Dec 18:00, started 9 Dec 10:40 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539132441)); then the 2 walks; LAMP_FACE_ANGLES stays off until both pass; due Fri 11 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | not measured on two lamps: 99.1% (654 of 660 s) on lamp-6baf with build 18503, 8 Dec, one drop of 6 s, 0 wrong names; one lamp only ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | On stable 18572 since 20:21, 8 Dec, which carries 18503; [#9795](https://github.com/autonomous-ai/lampOS/pull/9795)'s "away" hold; the hour-long drop-rate measure; a second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | 100% of looks on the NPU (2,613 of 2,613) with build 18503, lamp-eyes at 17.5% of a core; on in stable 18572 since 20:21, 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7517976071)) | Scholes | The same two numbers measured on stable lamps |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | quiet room 70.8% (51 of 72), 1.4% confidently wrong, 9 Dec 07:31, with the fixes up to #9896 on; it looked when it should 78 of 83; no noisy run today (the relay allows one look set a UTC day) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539395812)) | Scholes | The quiet rerun on lamp-6baf, waiting on its chat (HTTP 429 on every turn since 22:55, 8 Dec); else tonight |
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
