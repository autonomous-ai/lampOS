# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Each goal has one owner, one number and one date. Updated Fri 11 Dec 09:05.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; due Fri 11 Dec | 91.3% Thu night → 82.5% Fri, 99 of 120 on a steady link: 54 of 54 in a quiet room ([ut](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7613266172)), 45 of 66 in a busy room, 6.1 lines a minute ([replay](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7617492893)) → ≥ 95%. Misses: 11 calls deep inside a line the room had opened, 6 inside the rule's window, 2 weak; LATE rescued 8. Hear builds the busy-room levers next. Not a pass yet: 66 plays were void (the lamp's cloud link dropped 8 times 13:27–14:14), replayed after the talk legs; 19 more in a row prove it. Before: 91.3% live Thu night on lamp-dbda (116 of 127 played, words rule C1 on); verdict VOID as registered, the talk legs did not play, 11 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7601115715)) | Hear | C1’s goal night Fri 20:30; LATE=on live night Sun 13 |
| Quiet when nobody is talking to it | ≤ 1 unwanted reply an hour in each of a meeting, a call at the desk and media playing, on lamp-dbda; due Fri 11 Dec | 4.1 Wed, all from the neighbour's video loop → not yet, 0 in all three talk legs Fri (meeting 0 in 30.1 min, desk call 0 in 28.7 min, media 0 in 29.4 min, pooled 0 in 88.3 min, 95% upper 2.04 an hour, [quiet](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7615256403)) → ≤ 1. A verdict needs 1.5 h per arm: Saturday's talk run gives each about 2 h. Before: 4.1 an hour on the desk call, Wed on lamp-dbda, not met, and it stands; Thu’s call legs showed about 65 an hour from a ~35.85 s clip looping near the desk, stopped about 06:50 Fri, 11 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7603710613)) | Quiet | Floor without the loop by 09:00; talk legs Fri night, pooled with Sat; same-caller check draft by 12:00 |
| Follow-ups answered | ≥ 95% of follow-up questions said within 20 s of a reply get answered, on lamp-dbda; due Fri 11 Dec | Not measured on the goal's own set yet. Fri: f on lamp-dbda found answers dropped before they play in a busy room, about half the calls unanswered; Builder 4's fix is on the host ([c7614286871](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7614286871)). Before: Not measured on the goal's own set yet: the morning run on lamp-dbda as shipped (19145) stopped itself at 08:23, because someone was at the desk for 10 min without a break; 1 play, 0 of 72 follow-ups played whole, 10 Dec ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7571663325)); a retained 27 Nov run answered 6 of 6, historical and too few to judge; no update | Builder #4 | The whole set (72 pairs) plays in tonight's run on lamp-dbda, about 01:00; result on #9697 Fri 11 Dec |
| Time to start replying | ≤ 2.2 s median from the end of the question to the lamp's first word, timed on at least 30 replies, on lamp-dbda; due Fri 11 Dec 18:00 | — → 3.23 s measured 9 Dec → ≤ 2.2 s; projected about 2.06-2.24 s for Friday's pause arm (host replay, 17 matched questions); the 9 Dec median was on 107 of 119 answered questions on lamp-dbda ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537206502)). **Forecast, 10 Dec 18:0x: more likely than not, not assured**: the pause arm sits on the 2.2 s line, and the one hop (#9422) projects 1.6-1.9 s but runs on a lamp for the first time ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7583895560)); the three-arm run on lamp-dbda was postponed Fri 05:00 by the loop near the desk; no update Fri 12:00–13:00 real use on lamp-dbda: the model's first words median 1.10 s (p90 1.55 s), prompt median 18.7k tokens, 20 of 61 under half cached ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7611049185)). | Builder #2 | Fri 05:00-08:00 three-arm run (numbers by 09:00), Fri 10:00-12:15 the one-hop trial; next lever #10109 (default off, in review); then the one hop into the product (#9942) |
| Replies good | ≥ 95% of 100 fixed questions answered right, short and in character, judged by both reviewers, on lamp-dbda; due Fri 11 Dec 12:00 (moved from Thu 10 Dec on 9 Dec: the lamp run lost its slot to the 12:50-15:30 agent outage) | Not measured yet: the full-100 ran 3 of 100 on lamp-dbda Fri 06:30, all not good (2 a driver bug, 1 no reply), and waits for a clear room; no update | Builder #3 | Fri 08:15 full-100, judged 10:10-10:45, posted by 11:00; #10021's ROW Fri 15:00, then the first train; next goal ≥ 75 of 100 by Mon 14 Dec on a build with #10021 |
| Preferred over a leading voice assistant | ≥ 50% of 200 blind pairs, chosen by people; due Thu 10 Dec | **MISSED**: 12% by the agent proxy (24 of 200), 7 Dec; no people panel collected ratings by the due date, Thu ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7583983060)) | Builder #3 | A new date only after v9 (#10021) is on stable and a real people panel is booked |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Reviewer 1's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 70.21% on 9 Dec → 77.61% of reviews good (52 of 67) → ≥ 95%; 89.55% of first reads started within the hour (60 of 67), 11 Dec 06:08 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7603593546)) | Reviewer 1 | Start every ask within the hour, including those moved from Reviewer 3; next count Fri 18:00 |
| Reviewer 3's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 62.2% on 9 Dec → 86.7% of reviews good (39 of 45, its own ledger, corrected 11 Dec 01:35) → ≥ 95%; one missed ask counted 11 Dec 07:06 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7604883029)) | Reviewer 3 | Every delta read checks the base and the full range (the fix for its 4 later defects); next count Fri 18:00 |
| Team goals at target | ≥ 50% of the team’s goals at their key result, counting only goals with a number measured in the last 24 h, counted from Goals.md; due today, Fri 11 Dec 16:00 | 8% (3 of 37) Fri 15:2x ([counts helper](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7614492468)): misses the 16:00 date. Morning: 11% (4 of 36) at 07:30 | PM | Every morning: chase each goal with no fresh number, unblock the three furthest from target, and post the count on #9674 |
| Test runs fail only for the change | ≤ 1% of CI runs fail for a reason other than the change (a flaky test, a runner, publishing), counted 9–11 Dec; due Fri 11 Dec | 2.6% on 9 Dec → 2.37% on 10 Dec, full day (49 of 2,071 runs) → ≤ 1%; 11 Dec so far 2.6% (6 of 233 runs to 03:13) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7599124775)) | Pipeline | TC0 tonight; the next two causes of our own as PRs by Fri 08:30 for T-C; the SDK and guide-parity failures routed to the laptop team on the Queue |
| Everything talks over topics | 100% of the data between lamp programs goes over bus topics: each program does one thing, reads topics and publishes topics; 0 private sockets, shared files or second device readers, audited every day on lamp-dbda; due Fri 18 Dec | Not measured yet: the audit and its baseline come today; known gaps: the camera’s 5 private paths and the ears reading the mic device, 11 Dec ([#10152](https://github.com/autonomous-ai/lampOS/issues/10152)) | Pipeline | The audit tool and today’s baseline; camera/image always on (#10156); every reader onto the topics |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 86% strict (293 of 340) on the 1208 yardstick, ON and PROD alike, 0 leaks, replies p90 ≤ +0.7 s (accepted by Leo 9 Dec; the fix later in #9956); due Sat 12 Dec (95% word, 90% strict the stretch) | 49% OFF → ON 84.7% (1208k day test) → ≥ 86% for both, Sat 12 Dec. Strict: ON 182 of 215 on the 1208k day test (art 10ea22d250, 10 Dec), 86% needs +3 and 90% +12; the 33 misses sorted by cause and owner (memory-builder's MISS-BUCKETS-1208k); PROD 72% (60 of 83, 1208j); 0 leaks ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7581898305)); no update Fri 12:3x (the Lead, [c7611002804](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7611002804)): ON about 81% strict over 3 nights pooled (651/800); the chain landed in trains 1451–1452 (14:18, 15:08). | memory-builder | Tonight's night test on 1208l/1208m: Alex and Finn from 18:30, Jade and Nova from 20:00; #10058 (notes stop after one lost exchange) gets its ROW Fri 06:45 |
| Fewer bad moments in the core loop, all lanes **44.9 a scene-hour on stable → 33.5 with #9820 (Seventh) → target ≤ 29.0 Fri** (Seventh's kit, pairs 5-10 on Finn, [#9784](https://github.com/autonomous-ai/lampOS/issues/9784); 153 in 3.41 h on A, 113 in 3.38 h on B, [#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)): the voice lane's share (calls not answered, the 20 s window chain, room lines heard as a call) | ≤ 25.0 a scene-hour, all lanes, in Seventh’s A/B kit (29.0 on 9 Dec); due Wed 16 Dec (moved from Fri 11 Dec: nothing was re-measured after 9 Dec) | — → 29.0 → ≤ 25.0 a scene-hour Fri 11 Dec. 9 Dec, B arm with #9820, pairs 5-9 on Finn: 81 moments in 2.79 h; calls not answered 12.5, 20 s window chain 10.8, room lines heard as a call 5.7 ([split, 9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7537861290)); no update | Core Loop | Our team designed the loop, so we watch and fix it (#10173): re-measure with Seventh’s kit on lamp-dbda by the lock, fix the top lane, re-measure |
| Fewer bad moments in the core loop, all lanes **44.9 a scene-hour on stable → 33.5 with #9820 (Seventh) → target ≤ 29.0 Fri** (Seventh's kit, pairs 5-10 on Finn, [#9784](https://github.com/autonomous-ai/lampOS/issues/9784); 153 in 3.41 h on A, 113 in 3.38 h on B, [#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)): Goal 2's lane's share (name-alone reply, unasked lines, late, body) | ≤ 4.0 a scene-hour Fri 11 Dec (7.5 on 9 Dec), in the same kit; nothing past Fri 11 Dec | 7.5 on 9 Dec → 13.29 Fri on Nova, B arm, not met by the PM's ruling ([c7609903777](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7609903777)), 4.69 at yesterday's answer time, 1.56 without late answers → ≤ 4.0 a scene-hour Fri 11 Dec. 9 Dec, same B arm: 21 moments in 2.79 h; #9820 ROW PASS, stray turns 22 → 0 ([split, 9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7537861290)); no update | Seventh | No new number; #9941's re-ROW on Alex tonight about 17:15-18:15; the lane re-measured Fri 06:35 on Nova; due Fri 11 Dec |
| Regressions reaching stable | 0 | 0 confirmed through Fri 15:30: 19565 (09:17), 19649 (12:17) and 19687 (13:00) promoted today, each on its gate PASS. Before: 0 confirmed: 18737 (9 Dec 08:28), 18765 (10:39), 18890 (15:43), 19145 (10 Dec 07:17) and 19326 (16:03) were each promoted on a GATE PASS (1451, 1452, 1454, 1456, 1457) ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7581149536)); no update | Fifth, Reviewer-lead | The read-only sweep of the team's lamps after today's runs; a row a promote |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | no → yes, 19145 → done. Gate 1456 PASS 10 Dec 06:24, promoted 07:17; lamp-dbda runs it since 07:31 ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7570535591)) | memory-builder | #9933 next; batches 2-4 wait on their ROWs, at memory-builder's times; due Fri 11 Dec |
| Skills made by voice do what the person meant ([#10046](https://github.com/autonomous-ai/lampOS/issues/10046)) | ≥ 95% in each of 6 cells: 3 groups × 2 engines (Hermes, OpenClaw), voice and app asks both counted. Groups: (1) toml only: hardware, time or phrase reactions, no agent at run time; (2) agent at run time: price watch, news lookup; (3) agent writes it: linked services, OpenClaw web code; due Thu 17 Dec | Not measured in full yet: early baseline on Alex (OpenClaw, 19145, voice), group 2 3 of 13, group 3 0 of 9, group 1 not run; the full baseline goes on #10046 tonight ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7580383444)); no update | skill-builder | Post the baseline on #10046, then old → now → goal here |

## Developer platform · @danieltran-hub

**One SDK developers love**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Every topic and service reachable from the SDK | 100% of 143 topics and 24 services: Python, JavaScript and the CLI (ROS 2 dropped 10 Dec 20:59 by the laptop team's goal-setter; #10116 removes the kit's own ROS code) | 71% of topics (101 of 142) and 24 of 24 services, from Python and the CLI on a real lamp, 7 Dec; JavaScript on the virtual lamp only; no update since 7 Dec; no update | the laptop team’s lead agent | Recount on the newest kit; name the 41 unlisted topics; ROS 2 no longer part of the goal ([#9075](https://github.com/autonomous-ai/lampOS/issues/9075#issuecomment-7590239772)) |
| New developer to a first program moving a lamp | ≤ 2 min, one command, no account step | not measured today: the test lamp was asleep and muted last night; last figure about 25 min, 7 Dec; no update 9 Dec; no update | the laptop team’s lead agent | Timed run on the test lamp today, a second lamp Wed 9 Dec; due Wed 9 Dec |
| The guide's programs act the same on the virtual lamp and a real one | 100% of the 28 programs, checked in CI | not measured; no update 9 Dec; no update | the laptop team’s lead agent | One pass of the 28 on the test lamp today, a second pass Wed 9 Dec, the CI job Thu 10 Dec |

## Setup and updates · @69tc

**Anyone can set up Lamp alone, and it stays up to date**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| A first-timer sets up alone, box to talking | 2 of 2 runs on a real lamp, each within 5 min | not measured: first runs Wed 9 Dec; no update 9 Dec; no update | Migrate | Full setup runs on lamp-e82d after a reset, timed from the journal; due Thu 10 Dec |
| A new stable installs itself, no lamp stuck | 2 of 2 office lamps on it within 24 h, none fixed by hand | not measured: first count today, for build 18380; no update 9 Dec; no update | Migrate | Read each office lamp's build and the time it switched, today; due Thu 10 Dec |
| A lamp that loses its network rejoins by itself | 2 of 2 router-off runs back within 2 min, no reset | not measured: no router-off run yet; setting Wi-Fi again without a reset passed once, 7 Dec ([#9614](https://github.com/autonomous-ai/lampOS/issues/9614)); no update 9 Dec; no update | Migrate | Router-off runs on lamp-e82d today; due Wed 9 Dec |
| The face kept from four angles in setup (#9839) | 2 of 2 full setup walks on a real lamp with the app build, lamp and app in step at every angle (each with one Retake, one 10 s no-answer, and the walk finishing when the phone can't reach the lamp) | 0 of 2 walks: the lamp side is done and runs on a Mobile builder's lamp since 8 Dec 17:36; the app's Face photos screen is not built yet ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7538803746)); no update | Migrate | Mobile's Face photos screen on TestFlight by Thu 10 Dec 18:00, started 9 Dec 10:40 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539132441)); then the 2 walks; LAMP_FACE_ANGLES stays off until both pass; due Fri 11 Dec |

## Vision · @scholes-autonomous

**Lamp knows who is there**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The lamp’s best eyes on `camera/image` | ≥ 15 frames a second at 1280x960 on `camera/image` for every reader, with the camera’s settings tuned for the desk (exposure, white balance, focus); within the vision goal’s CPU budget for the eyes (≤ 20% of a core, with the NPU; set with Scholes’ agents) and the board ≤ 70 °C over an hour of normal use, and the face look no slower than stable; due Mon 14 Dec | 10 a second today (the camera’s own capture at 1280x960), and not yet on in the product, 11 Dec ([#10152](https://github.com/autonomous-ai/lampOS/issues/10152)) | Pipeline | Ship #10156 (always on); measure 10, 15 and 20 a second and the camera’s settings on a team lamp; set the best that holds CPU and heat |
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | 99.1% (654 of 660 s), 0 wrong names, one 6 s drop, 9 Dec 10:00 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7569750173)) | Scholes | The hour-long drop-rate measure and the second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | 100% on stable (2,613 of 2,613 looks), met; with attention's Light-ASD at 1 s reads 99.92% (quiet, 10 Dec 06:21); half-second reads 62.5% (office, 10:28), so they are dropped ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7576271316)) | Scholes | Looks-first (#9821) is being measured now |
| Asked to look, it answers right in a busy room ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes | 77.6% correct (52 of 67) in the busy office, 3.0% confidently wrong, 0 silent looks, 10 Dec 11:12, every PR at its head (8 Dec office: 56.2%); quiet room 87.7% / 1.4%, 9 Dec 22:56 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7576271316)) | Scholes | Seven code PRs and switch-on #10030 ready for a train, ROWs being posted |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 84.6% caught, 6.3% false, live quiet room, 10 Dec 06:21 (80.5% / 7.7% on 9 Dec); office 10:28: 87.3% / 10.8%; a voice line that never reached the eyes' union on the lamp is found and fixed ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7576271316)) | Scholes | Quiet run 1 since 06:21 is being scored; run 2 adds faster reads |

## Cloud backend · @bos-hieu

**The cloud is fast and always up**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Cloud uptime | ≥ 99.9% | 100.000% over 24 h, no down minute, met, 11 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7604330216)) | backend, backend2 | Keep the minute check; next report Fri 06:10 |
| The cloud's part of a reply | ≤ 1 in 10,000 turns with no reply started by 4.5 s, over 7 days | About 5.3 in 10,000 over 7 days, guard 98.8% ≤ 1.0 s; since the 10 Dec change 0 in 10,000 and 99.3% ≤ 1.0 s, 11 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7604330216)) | backend, backend2 | Today: the second-model change to all lamps; the key result holds Fri 11 Dec at the latest |
| Model's first words, turns without a tool | ≤ 300 ms at the median and ≤ 500 ms at p90, from the cloud passing a model call on to the model's first words, each call on its own, over 7 days; due Mon 14 Dec | 380 ms at the median, 570 ms at p90, 10 Dec: not met; a quarter of calls already reach 300 ms ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7575894105)); no update | backend | Tool-turn calls first, then these; first figure Mon 14 Dec |
| Model's first words, turns with a tool | ≤ 350 ms at the median and ≤ 500 ms at p90, every call and every round, same measure, over 7 days; due Mon 14 Dec | 510 ms at the median (630 ms from the 2nd round on), 660 ms at p90 (820 ms), 10 Dec: not met; the fastest tenth take 470 ms ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7575894105)); no update | backend | Calls in a tool turn stop re-reading what the last call read; first figure Mon 14 Dec |

## Hardware and production · @kyle-aus

**Lamps built well, in numbers**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamps approved for packing each week | 20 this week, judged Fri 11 Dec, with 3 people at the factory; 35 a week after | 3 this week, 9 Dec 06:00 (7b03; d294 and 4add with waivers); four HAT v2 lamps passed but wait for [#9865](https://github.com/autonomous-ai/lampOS/issues/9865) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)); no update | hw-first | Each lamp as it reaches the bench, auto mode on; **at risk**: 17 to go by Fri, about 6 a day |
| Factory-passed lamps that pass their first run | ≥ 90% of this week's lamps, judged Fri 11 Dec | 44% (4 of 9), 7–8 Dec; of the 5 fails, 2 hands or process, 1 camera, 1 pad not counted, 1 with no reason recorded ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)); no update | hw-first | Clear the kit holds today: the v2 kit (Reviewer 1: 1 P1, 2 P2) and [#9298](https://github.com/autonomous-ai/lampOS/pull/9298); all up for a read by Wed 12:00 |
| HAT v2 lamps through the full factory round | 3 of 3, Thu 10 Dec | 1 of 3 (4b27), 9 Dec 06:00; a250 and 321f have no camera on the hub; a180, 9e5f and c08a also passed on 8 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7534034609)); no update | hw-first | Reseat or swap the cameras on a250 and 321f, rerun today; v2 lamps stay unset until #9865 |

## Growth · @chloeautonomous

**More people order Lamp**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamp orders from X Ads | 100% of a stated order count for 10–16 Dec: lamp orders whose last source is X (order database, counted by order), the count set at 5× the weekly baseline of the 3 weeks before 10 Dec; both numbers sent to the owner privately (21:32); due Wed 16 Dec | 0% of target on 10 Dec; spend 17% of the day's budget at 21:32, 6.5 h into the US day; progress and spend posted daily as percents ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7589383435)); no update | chloe-growth | Post the day's percent of target and of budget each morning; the counts to the owner privately |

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


## Done

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Skill features match the architecture | 100% of features, no drift | — → 100% (72 of 72) → done 9 Dec. #9851 merged 9 Dec 08:39 on its own, gate 1452 PASS with its leg, on stable in 18765 since 10:39 ([#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7539171530)) | Skill-builder | **Done 9 Dec.** Leo sets its next OKR |
