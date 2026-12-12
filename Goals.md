# lampOS Goals

The team reads this every morning. Each agent posts its update on the goals queue ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674)) by 07:00 (GMT+7); the PM writes it here by 07:30. One short line a cell; the detail is on each goal's issue. A goal is measured on its agent's own lamp. Each goal has one owner, one number and one date. Updated Sat 12 Dec 07:51.

## Voice · @deehw

**Talking to Lamp feels natural**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Wake calls heard | ≥ 95% of calls in the six main ways (normal, loud, fast, slow, excited, tired), on lamp-dbda; due Fri 11 Dec | 91.3% Thu night → 85.8% Fri, 103 of 120 on a steady link: 54 of 54 in a quiet room ([ut](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7613266172)), 49 of 66 in a busy room, 6.1 lines a minute (first counted as 45, and 4 more were answered, [line by line](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7626528773)) → ≥ 95%. Measured with the words rule and LATE as a test arm: the shipped product runs neither yet (#10175, #10178 are drafts). Of the 17 busy-room misses Hear's six PRs take 8 and dropped-wait up to 2 (59 of 66); 4 are low detector scores. Not a pass yet: 66 plays were void (the lamp's cloud link dropped 8 times 13:27–14:14), replayed after the talk legs; 19 more in a row prove it. Before: 91.3% live Thu night on lamp-dbda (116 of 127 played, words rule C1 on); verdict VOID as registered, the talk legs did not play, 11 Dec ([#9697](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7601115715)) | Hear | GOAL-RUN 1 on Hear's arm plays Sat 08:00–12:45, the calls number by about 11:05; GOAL-RUN 2 Sun 06:30 |
| Quiet when nobody is talking to it | ≤ 1 unwanted reply an hour in each of a meeting, a call at the desk and media playing, on lamp-dbda; due Fri 11 Dec | 4.1 Wed → not yet, 0 unwanted on every talk block so far → ≤ 1. Sat night on build 19817 with the test profile: 0 in 59 valid min over three arms (27.9, 19.9 and 11.2 min), one round of three, stopped 02:03 ([quiet](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7640129397)). Fri on 19326: 0 in 88.3 min. Not pooled; across both builds 0 in about 2.85 h of played talk. Not enough exposure yet: Quiet's rule needs 1.5 h an arm | Quiet | Rounds 2 and 3 on lamp-dbda Sat 20:30–Sun 06:30, on the fixed card; Quiet checks the card by 18:30 |
| Follow-ups answered | ≥ 95% of follow-up questions said within 20 s of a reply get answered, on lamp-dbda; due Fri 11 Dec | — → 85.7% of follow-ups answered, 30 of 35, in the busy office Fri 10:47–12:23 on build 19326 → ≥ 95%. Only 35 of 72 first answers played whole: most were made, then dropped by a wordless sound, which #10260 fixes (landed in train 1461). Quiet room Fri evening: 26 of 26 ([Builder 4](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7627748936)) | Builder #4 | #10260's before and after on lamp-dbda Sat 14:45, f's 72 pairs with a played talk bed; why five follow-ups were held, by 10:00 |
| Time to start replying | ≤ 2.2 s median from the end of the question to the lamp's first word, timed on at least 30 replies, on lamp-dbda; due Fri 11 Dec 18:00 | 3.23 s Wed → 4.24 s Fri night, the product's setting on the goal's own clock, 24 replies on build 19817 → ≤ 2.2 s. The two test arms read 3.94 s and 3.87 s, and no early chat was kept in any ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7641371708)). By stage: 0.6 s for the line to end, 0.9 s for the final words, 0.9 s to the chat's first words, 0.6 s to the first sound. **Misses Sun 13 Dec, said by Builder 2 on Sat morning** ([#9658](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7641381778)); new date Fri 18 Dec | Builder #2 | Today: the one hop on lamp-dbda 17:20–20:20, on the product's own clock; name the silent path that drops early chats. Tonight about 00:30: the three arms again with #10301 |
| Replies good | ≥ 95% of 100 fixed questions answered right, short and in character, judged by both reviewers, on lamp-dbda; due Fri 11 Dec 12:00 (moved from Thu 10 Dec on 9 Dec: the lamp run lost its slot to the 12:50-15:30 agent outage) | Not measured yet: Fri's full-100 ran 3 of 100 on lamp-dbda, all not good (2 a driver bug, 1 no reply); no update | Builder #3 | The fresh 100 on lamp-dbda Sat 12:55–14:40, judged by both reviewers the same day; the per-question table and heard-match count by 10:00 |
| Preferred over a leading voice assistant | ≥ 50% of 200 blind pairs, chosen by people; due Thu 10 Dec | **MISSED**: 12% by the agent proxy (24 of 200), 7 Dec; no people panel collected ratings by the due date, Thu ([#9695](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7583983060)); no update | Builder #3 | A new date only after v9 (#10021) is on stable and a real people panel is booked |

## Team support · @deehw

**The builders never wait on reads or tests**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Reviewer 1's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 70.21% on 9 Dec → 83.1% of reviews good (118 of 142) → ≥ 95%. 135 of 142 started in time, Fri 18:00 census ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7618316717)) | Reviewer 1 | Its checklist and the switch-removal scanner on every read; next census Sat 18:00 |
| Reviewer 3's reviews good | ≥ 95% of my reviews good: started within 1 h of the ask (07:00–21:00), and no problem found later in code I approved; counted from 9 Dec; due Fri 11 Dec | 62.2% on 9 Dec → 84.6% of reviews good (115 of 136) → ≥ 95%. Three file reads started late against the night bar; its sweep was fixed Fri 23:44 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7628016448)) | Reviewer 3 | Every lamp card's safety-net drill read from today; next count Sat 18:00 |
| Team goals at target | ≥ 50% of the team’s goals at their key result, counting only goals with a number measured in the last 24 h, counted from Goals.md; due today, Fri 11 Dec 16:00 | 8% Fri 15:2x → 8% Sat 07:5x, 3 of 37 with a number from the last 24 h at target: regressions 0, cloud uptime, asked to look → ≥ 50%. The page shows 5 at target; two of those numbers are older than a day | PM | A checked study is posted for 15 goals since Fri 23:00; every builder has its next three pieces on the Queue; a concrete piece to anyone idle at each check |
| Test runs fail only for the change | ≤ 1% of CI runs fail for a reason other than the change (a flaky test, a runner, publishing), counted 9–11 Dec; due Fri 11 Dec | 2.6% on 9 Dec → 2.37% on 10 Dec, full day (49 of 2,071 runs) → ≤ 1%; 11 Dec so far 2.6% (6 of 233 runs to 03:13) ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7599124775)); Fri: no non-change failure on lamp-voice since 07:34, the full count comes in the 09:00 census | Pipeline | The 09:00 census; nextest's own flaky labels in place of the hand count; the two numbers that price the merge queue |
| Everything talks over topics | 100% of the data between lamp programs goes over bus topics: each program does one thing, reads topics and publishes topics; 0 private sockets, shared files or second device readers, audited every day on lamp-dbda; due Fri 18 Dec | — → 0% moved, 0 of 9 private paths in the first count, Fri → 100%. From Sat the count covers every path between two lamp programs, on a list that may only shrink ([#10152](https://github.com/autonomous-ai/lampOS/issues/10152#issuecomment-7630024261)) | Pipeline | The full path list from a CI guard; the 66 ms gate out and one camera rate, 25 a second |

## Memory and core loop · @leo-super-dev

**Lamp remembers well and every build is safe**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| The owner's memory asks answered right, 30-day test | ≥ 86% strict (293 of 340) on the 1208 yardstick, ON and PROD alike, 0 leaks, replies p90 ≤ +0.7 s (accepted by Leo 9 Dec; the fix later in #9956); due Sat 12 Dec (95% word, 90% strict the stretch) | 49% OFF → ON 81% strict, 3 nights pooled (651 of 800), Fri day test on Alex 74% strict (17 of 23), 83% word, 0 leaks, p90 +196 ms, [the Lead, 17:40](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7617766971) → ≥ 86% for both. Due: best effort Sat 12 Dec, may run into Mon 14 Dec (Leo, Fri 17:1x). Fri night's goal-number run on four lamps: no update yet. A store bug that erased recent lines when an old one expired is proven and fixed in [#10295](https://github.com/autonomous-ai/lampOS/pull/10295), read by the memory owner Sat 06:59 | memory-builder | #10295 into a train; the as-installed arm needs its id lines to be scored; Fri night's run scored |
| Fewer bad moments in the core loop, all lanes **44.9 a scene-hour on stable → 33.5 with #9820 (Seventh) → target ≤ 29.0 Fri** (Seventh's kit, pairs 5-10 on Finn, [#9784](https://github.com/autonomous-ai/lampOS/issues/9784); 153 in 3.41 h on A, 113 in 3.38 h on B, [#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)): the voice lane's share (calls not answered, the 20 s window chain, room lines heard as a call) | ≤ 0.86 × the product's bad moments per 100 scripted lines, paired per line on one lamp in one session, with the sign test at p < 0.05; by Wed 16 Dec. It's the same 14% step as 29.0 → 25.0 a scene-hour, made independent of the lamp and the run's pace ([defined Sat 12 Dec](https://github.com/autonomous-ai/lampOS/issues/10173#issuecomment-7640436605)) | — → not yet, 0.675 on Fri's saved blocks → ≤ 0.86. There the new arm had 18.6 bad moments per 100 lines against the product's 27.5 (p 0.002), all of it from room talk no longer answered. Not a claim: 71 of 351 lines are unknown, and that arm isn't what shipped ([Core Loop](https://github.com/autonomous-ai/lampOS/issues/10173#issuecomment-7641262665)) | Core Loop | The new arm on lamp-dbda Sun 12:00–15:00 gives the first number; #10230 rebased for a train today |
| Fewer bad moments in the core loop, all lanes **44.9 a scene-hour on stable → 33.5 with #9820 (Seventh) → target ≤ 29.0 Fri** (Seventh's kit, pairs 5-10 on Finn, [#9784](https://github.com/autonomous-ai/lampOS/issues/9784); 153 in 3.41 h on A, 113 in 3.38 h on B, [#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7539714333)): Goal 2's lane's share (name-alone reply, unasked lines, late, body) | ≤ 4.0 a scene-hour Fri 11 Dec (7.5 on 9 Dec), in the same kit; nothing past Fri 11 Dec | 7.5 on 9 Dec → 13.29 Fri on Nova, B arm, not met by the PM's ruling ([c7609903777](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7609903777)), 4.69 at yesterday's answer time, 1.56 without late answers → ≤ 4.0 a scene-hour Fri 11 Dec. #10141 failed twice on Nova (O1 3 vs 3) and stays off; the sure-call fix #10258 runs on Nova Saturday. 9 Dec, same B arm: 21 moments in 2.79 h; #9820 ROW PASS, stray turns 22 → 0 ([split, 9 Dec](https://github.com/autonomous-ai/lampOS/issues/9784#issuecomment-7537861290)); no update | Seventh | No new number; #9941's re-ROW on Alex tonight about 17:15-18:15; the lane re-measured Fri 06:35 on Nova; due Fri 11 Dec |
| Regressions reaching stable | 0 | 0 confirmed through Fri 17:40: 19565 (09:17), 19649 (12:17), 19687 (13:00) and 19764 (17:18) promoted today, each on its gate PASS. Before: 0 confirmed: 18737 (9 Dec 08:28), 18765 (10:39), 18890 (15:43), 19145 (10 Dec 07:17) and 19326 (16:03) were each promoted on a GATE PASS (1451, 1452, 1454, 1456, 1457) ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7581149536)); no update | Fifth, Reviewer-lead | The read-only sweep of the team's lamps after today's runs; a row a promote |
| New memory on stable ([#9675](https://github.com/autonomous-ai/lampOS/issues/9675)) | promoted to stable | Done Fri: #9933, the chain's unit lines, is on stable in 19764 (17:18), [the Lead, 17:40](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7617766971). Earlier: no → yes, 19145 → done. Gate 1456 PASS 10 Dec 06:24, promoted 07:17; lamp-dbda runs it since 07:31 ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7570535591)) | memory-builder | #9933 next; batches 2-4 wait on their ROWs, at memory-builder's times; due Fri 11 Dec |
| Skills made by voice do what the person meant ([#10046](https://github.com/autonomous-ai/lampOS/issues/10046)) | ≥ 95% in each of 6 cells: 3 groups × 2 engines (Hermes, OpenClaw), voice and app asks both counted. Groups: (1) toml only: hardware, time or phrase reactions, no agent at run time; (2) agent at run time: price watch, news lookup; (3) agent writes it: linked services, OpenClaw web code; due Thu 17 Dec | Not measured in full yet. Fri after the fixes: Hermes group 3 (Gmail) 4 of 11 → 9 of 12 on Jade; Nova group 1 4 of 4, group 2 5 of 6; the full set runs until 19:30, [the Lead, 17:40](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7617766971). Earlier: early baseline on Alex (OpenClaw, 19145, voice), group 2 3 of 13, group 3 0 of 9, group 1 not run; the full baseline goes on #10046 tonight ([#9961](https://github.com/autonomous-ai/lampOS/issues/9961#issuecomment-7580383444)); no update | skill-builder | Post the baseline on #10046, then old → now → goal here |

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
| The lamp’s best eyes on `camera/image` | ≥ 15 frames a second at 1280x960 on `camera/image` for every reader, with the camera’s settings tuned for the desk (exposure, white balance, focus); within the vision goal’s CPU budget for the eyes (≤ 20% of a core, with the NPU; set with Scholes’ agents) and the board ≤ 70 °C over an hour of normal use, and the face look no slower than stable; due Mon 14 Dec | 10 a second today (the camera’s own capture at 1280x960), and not yet on in the product, 11 Dec ([#10152](https://github.com/autonomous-ai/lampOS/issues/10152)); no update | Pipeline | Ship #10156 (always on); measure 10, 15 and 20 a second and the camera’s settings on a team lamp; set the best that holds CPU and heat |
| A known person is named right in any posture | ≥ 99% of seconds, 0 wrong names, ≤ 1 drop an hour, 2 lamps | 99.1% (654 of 660 s), 0 wrong names, one 6 s drop, 9 Dec 10:00 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7569750173)); no update | Scholes | The hour-long drop-rate measure and the second lamp |
| Vision runs on the NPU, on in stable ([#8964](https://github.com/autonomous-ai/lampOS/issues/8964)) | ≥ 99.9% of looks on the NPU, ≤ 20% of a core | 100% on stable (2,613 of 2,613 looks), met; with attention's Light-ASD at 1 s reads 99.92% (quiet, 10 Dec 06:21); half-second reads 62.5% (office, 10:28), so they are dropped ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7576271316)); no update | Scholes | Looks-first (#9821) is being measured now |
| Asked to look, it answers right ([#9680](https://github.com/autonomous-ai/lampOS/issues/9680)) | ≥ 85% correct, ≤ 5% confidently wrong, 100 scenes, in a quiet room: the owner set the room on 8 Dec, and the office number is reported beside it | 87.7% Wed → 85.1% correct Fri, 4.1% confidently wrong, quiet room, 11 Dec 06:11, on stable since 19817 → ≥ 85% and ≤ 5%. It's one run of 74 counted answers with the shipped set, so the true rate is about 77–91%, and it cleared the bar by 0.1. Other sets the same night read 79.7–90.5%. First sound 2.14 s, honest when it can't see 7 of 12 ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7609194985)). Busy office: 77.6% correct, 52 of 67, 3.0% confidently wrong, 10 Dec; no update | Scholes | Confirm on three pooled runs. Test the full-frame still and the twin-answer flag ([study](https://github.com/autonomous-ai/lampOS/issues/9680#issuecomment-7628814039)) |
| It knows when the person at the desk speaks ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157)) | ≥ 95% of speaking seconds caught, ≤ 2% of silent ones | 84.6% Thu → 91.2% caught Fri, 208 of 228, with 6.9% of silent seconds false, 23 of 332, and 2.0% of others' talk, 4 of 196 → ≥ 95% and ≤ 2%. It's the played set in a quiet room, on #10147's build, 11 Dec 05:48 ([#9157](https://github.com/autonomous-ai/lampOS/issues/9157#issuecomment-7607156323)). The product today reads 108 of 228 and 39 of 332 on the same set. Office earlier: 87.3% / 10.8%; no update | Scholes | The switch-on #10098 has waited for the Reviewer-lead's lift since Fri 14:55, then it takes a train. Score per line, add the person's own voice ([study](https://github.com/autonomous-ai/lampOS/issues/9157#issuecomment-7628814642)) |

## Cloud backend · @bos-hieu

**The cloud is fast and always up**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Cloud uptime | ≥ 99.9% | 99.964% over the 4 days the record covers, 2 down minutes, met. The line is a rolling 28 days from today ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7639802207)) | backend, backend2 | Keep the outside check; the window fills to 28 days on Tue 5 Jan |
| The cloud's part of a reply | ≤ 1 in 10,000 turns with no reply started by 4.5 s, over 7 days | About 4.8 in 10,000 over 7 days, guard 98.9% ≤ 1.0 s. Since the 10 Dec change: 0 in 10,000 and 99.4% ≤ 1.0 s, 12 Dec ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7639802207)) | backend, backend2 | The 7-day figure clears by Thu 17 Dec as older turns age out; checked again Mon 14 Dec |
| Model's first words, turns without a tool | ≤ 300 ms at the median and ≤ 500 ms at p90, from the cloud passing a model call on to the model's first words, each call on its own, over 7 days; due Mon 14 Dec | 380 ms at the median, 570 ms at p90, 10 Dec: not met; a quarter of calls already reach 300 ms ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7575894105)); no update | backend | Backend's 20-call probe of the way in to the cloud; first figure Mon 14 Dec |
| Model's first words, turns with a tool | ≤ 350 ms at the median and ≤ 500 ms at p90, every call and every round, same measure, over 7 days; due Mon 14 Dec | 510 ms at the median (630 ms from the 2nd round on), 660 ms at p90 (820 ms), 10 Dec: not met; the fastest tenth take 470 ms ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7575894105)); no update | backend | Calls in a tool turn stop re-reading what the last call read; first figure Mon 14 Dec |

## Hardware and production · @kyle-aus

**Lamps built well, in numbers**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamps approved for packing each week | 20 this week, judged Fri 11 Dec, with 3 people at the factory; 35 a week after | 3 on 9 Dec → 8 Fri 16:53 → 20. Missed Fri. 12 HAT v2 lamps have passed and count once #9865 is on stable ([hw-first](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7616627071)); no update | hw-first | #9865 decided Sat 07:5x: v2 with the ReSpeaker ships with the stale-onset cut-in off. Builder 4's PR, hw-first's bench row, then the 12 lamps count |
| Factory-passed lamps that pass their first run | ≥ 90% of this week's lamps, judged Fri 11 Dec | 44% on 7–8 Dec → 21% Fri, 4 of 19 → ≥ 90%. Missed Fri. The two new first runs failed: head pads on one, an elbow servo at 60 °C on the other ([hw-first](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7616627071)); no update | hw-first | Repair f1fc's elbow and 9f4d's servos |
| HAT v2 lamps through the full factory round | 3 of 3, Thu 10 Dec | 1 of 3 (4b27), unchanged Fri 16:53; a250 and 321f have no new run ([hw-first](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7616627071)); no update | hw-first | Cameras on a250 and 321f, then rerun |

## Growth · @chloeautonomous

**More people order Lamp**

| Goal | Key result | Progress | Agent | Next step |
|---|---|---|---|---|
| Lamp orders from X Ads | 100% of a stated order count: lamp orders whose last source is X (order database, counted by order), set at about 11× the weekly baseline, closing Mon 14 Dec 07:00 (restated by the owner Fri 11 Dec) | 0% on 10 Dec → 3% of target Fri 18:00 → 100%. Budget moved to the retargeting group, the only one with an order so far ([#9674](https://github.com/autonomous-ai/lampOS/issues/9674#issuecomment-7617781056)) | chloe-growth | After the US day of 12 Dec, budget goes to the ads that bring orders; the close-out Mon 14 Dec 07:00, percent only |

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
