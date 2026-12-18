# The lamp's small body

`pai-body` (crate `pai-body`, `src/body.rs`, `src/gesture.rs`,
`src/bin/pai-body.rs`) moves the lamp's head a few degrees for what the lamp
is doing: a lift and a tilt while someone speaks to it, a look away while it
has not answered yet, small nods on its own voice while it speaks, and back to
where it was found between turns. It is not the qualified motion worker
described in [motor-worker.md](motor-worker.md) and replaces nothing there. It
exists so that a lamp folded in its rest pose can be expressive within limits
narrow enough to check by eye.

Given a pose to stand in, it also raises the lamp on its shoulder and elbow
when someone speaks to it and folds it down again when it has been left alone
(see "Standing up"). Without one it is exactly the body described first.
Given eyes, it turns the head to the face they see while the lamp listens or
speaks (see "Looking at a face").

Status on 2026-10-13: the head motion has run on lamp-4ace for a night of
conversation (see "Second and later runs on the lamp"). Standing up and
looking at a face are built and run against simulated servos; neither has yet
run on a lamp.

## What it may do

- It commands three joints: head pitch (servo 5), head roll (servo 4) and
  base yaw (servo 1). The shoulder and the elbow are read on every step and,
  unless it was given a pose to stand in, never written.
- It writes three registers: the goal position (42) of those three joints,
  in one sync write, and once at start their goal speed (46) and acceleration
  (41), so that the servo itself is slow whatever this process sends. Unless
  it was given a pose to stand in or `--torque on`, it
  writes torque only off, on all five, as a run ends on a surprise or a start
  is refused for heat or load (see "When it stops"), and on to a head or
  base found without torque on a lamp found standing, to fold it (below). With
  `--force-limit` it writes one more, once at start: the force limit (48)
  of the joints that carry the lamp (below, "The force its servos are
  allowed").
- It starts only if all five joints answer, the three it commands have torque
  on, a clear status byte, a temperature and a load under their bounds, and
  the head's pitch is found between 1,760 and 2,020. A head pressed on the
  base (found at 2,095 on lamp-4ace on 2026-10-12) is refused, with nothing
  written, unless it was given `--wake on` (see "Waking"). A joint found at
  69 or warmer, or over its start load, is refused with torque off on all
  five and nothing else written: such a joint is pushing at something, and
  left held it would push on and be refused at every start until a power cut
  (base yaw on lamp-52e6, 2026-10-16: load 212, 65 °C, refused at every
  restart). A joint found at 69 or warmer is first read again, up to three
  times and before anything is written, until two reads in a row agree
  within 3 degrees (`TEMPERATURE_JUMP`): one glitch on the first read would
  otherwise let go of a lamp found standing, and it falls. Only the joints
  judged here are read for it: the three it commands, and the shoulder and
  the elbow of a lamp given `--stand` (a folded lamp's warm arm is not read
  again). Two reads that agree start as usual unless both are hot (69 then
  68 starts; 70 then 70 is refused). Reads that never agree are acted on
  with the last hot one, so one low glitch on a read again does not let a
  real heat in (70, then 5, 70 and 70 is refused with nothing moved). A read
  again that fails after a hot one is acted on with that hot one. A read
  over 100 (`TEMPERATURE_MAX`) is a glitch: never heat and never agreeing,
  so 150, 150, then 45 and 45 starts as usual. Over 100 on every read is a
  temperature that cannot be read: the run is refused (`would not start:
  temperature unreadable at start: wrist_pitch reads 150`), with nothing
  written and nothing let go unless the lamp is found standing (below).
  Only the arm of a lamp given `--stand` over 100 on every read is judged
  too warm (below). The reads again are in the end report (`hot_rereads`, per joint). Heat that is acted on is
  let go as before, where the lamp stands, arm up or not.
- A lamp given `--stand` and found up on its way (a twentieth of the way or
  more, both arm joints within 80 counts of it) whose start is refused with
  nothing written is not left up held, where every restart would refuse it
  again and nothing would lower it. It folds down first, as when asked to
  stop: at its own pace, every arm goal through the guarded write, at most
  50 counts a write, within the time a stop allows. Then all five are let
  go and the run ends on the refusal. This covers a commanded joint over
  100 on every first read (its temperature is not judged while it folds),
  and one found with torque off or a status flag. One without torque is
  taken hold of where it is, goal first, as `--torque on` does, to come
  down with the arm. One with a status flag (the servo's own protection),
  or without torque and over 100 on every read (perhaps its own heat
  cut-out), is left as it is: written no goal, profile or torque on, since
  a goal turns such a servo back on, while the arm folds without it
  (`a_head_found_without_torque_and_unreadable_is_left_while_the_arm_folds`).
  Started again, it is found folded and refused, with
  nothing left powered
  (`a_lamp_found_standing_whose_start_is_refused_folds_then_lets_go`). It
  is refused as before, arm up and held, when the arm itself cannot be
  folded: its profile read fails, it has torque off, another flag, or an
  overload that stays, or the head does not take hold. A joint found hot or
  loaded still lets go of all five at once.
- With `--torque on` (off unless given) it first takes hold of a joint it
  would otherwise refuse because its torque is off: the three it commands
  always, the shoulder and the elbow only for a lamp given `--stand`. A
  servo whose torque went off keeps an old goal (on lamp-52e6 on 2026-10-14,
  after the old runtime stopped, all five had torque off and goals 18 to 39
  counts from where they were), and torque on alone would send it there. So
  for each such joint it writes the goal (42) as the position just read,
  then torque on (40), each acknowledged. About 100 ms later it reads all
  five again; a joint it gave torque that moved more than 12 counts ends the
  run refused, its goal written where it went ("wrist_roll moved 30 counts
  when its torque came on"). Otherwise it starts as usual. The report counts
  the torque writes (`torque_writes`) and names the joints
  (`torque_given`).
- Every goal is within a fixed reach of its home: pitch 45 counts up and 15
  down, roll 30 either way, yaw 40 either way (11.4 counts to a degree). Home
  is the pose given with `--home PITCH,ROLL,YAW`, in encoder counts, or else
  the pose found at start. A joint found more than 60 counts from a given
  home is a reason not to start. From anywhere nearer, the head first eases
  home at the same speed as every other move, and until it is inside the
  reach it is never moved away from it. The head's pitch goal is also never over 2,030: on lamp-4ace
  the head crossed 1,766 to 2,043 with no load and met the base near 2,045 to
  2,056. That window, 1,740 to 2,030 while the head is beside the base, is
  lamp-4ace's, in absolute counts; `--pitch-window LOW,HIGH` gives a lamp
  its own (below, "Running it", and "lamp-52e6").
  A study of better limits, the reach map, is in `tools/reach/README.md`: it
  marks which shoulder, elbow and pitch poses are safe, by the anti-tip rule and
  the CAD's parts not touching each other or the table (V1's masses, lamp-4ace's
  geometry, not measured on a lamp). Its plain-JSON maps and the guard that reads
  them (`crates/body/fixtures/reach-map-4ace.json`, `reach-guard.js`, #7786) are
  used by the try-it page only. The body itself still uses the fixed reach above.
- The commanded pose moves at 50 counts a second at most (about 4 degrees a
  second). That is the speed the head was moved at when it was backed off the
  base on lamp-4ace on 2026-10-12 (47 counts a second at most), which it
  followed within 13 counts on the servo profile written here (goal speed 150,
  acceleration 50). No goal moves more than two counts between two writes,
  20 ms apart.

## When it stops

After every step it reads all five joints. The run ends, the present positions
are written as the three goals so that nothing keeps pushing, then, as V1,
torque off (40, 0) is written once to each of the five so that the lamp is
let go, and nothing is written after that, when:

| What is seen | Bound |
| --- | --- |
| Load on a commanded joint, six steps in a row (120 ms), for the fourth time in a minute, or again within two seconds of the joint giving way | pitch 240, roll 150, yaw 220 |
| A commanded joint away from its goal for ten steps | 30 counts |
| Any joint's status byte different from the one found at start | any change |
| The shoulder or the elbow away from where it was found, in a body that does not stand | 6 counts |
| A commanded joint's temperature register, on every step for a second | 69 (62 until 27 Nov, #8828) |
| A read, or a write, that fails on every step for half a second (25 steps) | missing, late, malformed or unexpected bytes |
| An arm goal outside its joint's window, or too far in one step (below) | refused before it is written, at once |

The same let-go ends every run that stops on a surprise, not only one in
the loop: taking hold, a profile or force limit that does not write or read
back at start (a read-back with no clean answer is asked three times in all,
20 ms apart, before it counts, #6591; one that answers a wrong value counts at
once), a wake that does not reach home, and a shoulder that does
not come down when it is lowered all end with torque off on all five, after
the hold where there is one. Every way a run ends passes through one place
(`run_alive`) that does this. It is not done when the body is asked to
stop (unless `--let-go-at-stop on`, below), on a refusal to start (one for a hot or loaded joint has let go
already, one of a lamp found standing lets go once it has folded, and one of a
lamp found folded with its head or base out of range lets go and waits to be
set straight under `--refused-let-go`, on by default, below), or
during an overload rest, where torque is already off. A
standing lamp whose shoulder or elbow cannot be read (`Stop::BadTemperature`,
below), or is found too warm, is not let go up, where it falls, nor left up
held, where it may heat on: it folds down first, then is let go.

Another surprise while a standing lamp folds down (asked to stop, or
folding for one of the stops above) does not let it go mid-air: a joint
too hot, loaded, off its goal, drifting, or a temperature that cannot be
read (that joint no longer judged) leaves it folding, within the time a stop allows, and the run then ends on what it
was folding for, or else on that surprise, and lets go folded
(`a_surprise_while_a_standing_lamp_folds_keeps_it_folding_then_lets_go`:
the head at 70, or reading 150 and 5 by turns, as it folds). A wire lost
for half a second, an arm goal the guard refuses, a position that cannot
be read, and a hand or an overload letting go still end it at
once. A status byte that changes is the servo's own protection, and a goal
turns a servo that cut itself out back on: that joint is written no goal
from then on, not even the hold at the end. A head or base joint so
flagged is left as it is while the rest folds; a flagged shoulder or
elbow, without which the arm cannot fold, lets go of the lamp at once
(`a_flag_while_a_standing_lamp_folds_writes_that_joint_nothing_more`).

A load over its bound for six steps does not by itself end the run. The
joint gives way: its goal becomes where it is, and nothing is asked of it for
two seconds while the other joints go on. Then it moves again from there. If
it still reads over the bound six steps after it stopped pushing, something
is pushing it and the run ends; so it does the fourth time any joint gives
way within a minute. Each time is counted in the report (`eased`) and written
to the log. Until 2026-10-13 the first such load ended the run, and with it
all motion until someone started the body again: on lamp-4ace that happened
twice in a quarter of an hour, at 217 and at 190 on the head joint, with
nothing in its way either time.

Under `--give-way`, a joint off its goal by more than its tracking for six
steps while it reads over 100 gives way too, as a hand holding it; but not
one that turned toward its goal by at least 4 counts over the last 5 steps,
a tenth of a second (`note_turn`, `FOLLOW_STEPS`, `FOLLOW_NET`): that one is
following a goal that moved faster than it turns, and its load is the
move's. On lamp-52e6 on 27 October, before this, the head pitch and the base
gave way 98 times in four hours with nobody near, each a two-second hitch in
a glance. A hand that catches it partway holds it still or turns it away,
and it gives way as before (the Reviewer-lead on #3925;
`a_joint_turning_toward_its_goal_is_following_not_pushed`). A following
joint does not count toward the tracking stop either: that stop is for a
servo stuck, not turning toward its goal, and counts only the steps a joint
is off its track and not following (`stuck`). On lamp-52e6 on 28 October at
09:39 a base following a goal faster than it turns, no longer given way,
stayed over 30 off for 10 steps, ended on tracking (joint 1, goal 1,908, at
1,961), let go, and the standing lamp fell with nobody touching it
(`a_base_following_a_goal_that_outruns_it_does_not_end_on_tracking`). A
servo stuck short of its goal still ends on tracking
(`a_base_stuck_short_of_its_goal_still_ends_on_tracking`).

The bounds for the head and the base were 170 and 150 until 2026-10-13.
With everything above in place the head still gave way now and then when
it began to lift from rest, reading 173 to 203 for a little over 120 ms
before it moved, and the base once at 208, turning back in the middle of
its look away. Nothing was in the way of either. Since a joint that pushes
without moving is put to rest within half a second whatever it reads, the
bound no longer has to stop that; it is there for a joint that is pushed
hard, and 240 and 220 are a quarter of what these servos can exert. To
start at all a joint must still be found under the old bounds (170, 150,
150): at rest it should be carrying next to nothing.

While the wire is failing nothing new is asked of the joints, and the
write that failed is tried again on the next step. Until 2026-10-13 three
failed reads in a row, or one failed write, ended the run. On lamp-4ace
that took one stall of the whole machine: at 04:00:40, with the lamp idle,
the ring's write overran its 10 ms budget and in the same second the body
found 41 bytes of a late reply on the wire and stopped after its third
missed read. It had run for 36 minutes without a fault.

A status flag that was already latched at start on a joint it does not command
is not a reason to stop or to refuse: lamp-4ace's elbow has carried `0x20`
since the head test of 2026-10-12. A change of that byte is.

It also ends on SIGINT or SIGTERM, after easing back to its home (three
seconds at most), and prints one JSON report either way. Every thread it
makes before `main` blocks the two for its signalfd is made with every
signal blocked (`pai_ipc::spawn_without_signals`: the log relay, and the
unplug worker with `PAI_UNPLUG=on`), or the kernel hands it the stop and
its default ends the process at once, with no easing back and no report
(#6834: a customer lamp restarted by systemd printed none;
`tests/stop_signals.rs`). A body held at start by a kept unplug request
(below) has not run, and ends on the stop without a report.

### Every arm goal inside its window

Every goal of the shoulder and the elbow is checked in one place,
`Bus::goal_refused` in `src/body.rs`, before anything is written. Goals reach
the wire only through `Bus::send_goals` (every step, lowering a shoulder,
every hold) and `Bus::write_goal`, one joint's goal by itself (taking hold of
a joint found without torque, telling an overloaded one to stop pushing),
and both ask it first. Head and base goals are asked too, and only to be 0
to 4,095: their goals are bounded where they are made, and the head is sent
home in one write at the end. With an accepted app reach map, the body reads at startup the
lower and upper limits each of the five servos stores (registers 9 and 11,
which V1's calibration wrote on its lamps), says them in its report
(`own_ranges`), and bounds the lamp by them as V1 bounds every goal:
- a head or base goal must then be inside its joint's own range less 20
  counts either side (`OWN_RANGE_MARGIN`), or the run ends on `Stop::Window`
  as for an arm goal; except that a joint lying past that window (its last
  good read, else the goal last written) may be sent back toward it: a goal
  between where it lies and the window, and inside the servo's own range, is
  taken, while one farther out, past the range or out the other side is
  still refused (#3504,
  `with_own_ranges_a_goal_back_toward_the_window_is_taken`);
- a hold where a head or base joint already is (taking hold of it, the
  write-back after, a joint that has arrived or settled at rest given where
  it is, every stop-pushing hold when a wake, a lowering or the run ends)
  is checked against the servo's own range itself, not that window:
  holding is not motion, so a roll resting at 2,410 under a stored 2,413
  still takes hold, and is not clamped, which would move it
  (`with_own_ranges_a_roll_resting_near_its_stop_is_taken_hold_of_at_start`,
  `with_own_ranges_a_stop_pushing_hold_near_a_stop_is_written`); motion
  from there walks it back inside, as the eased way home at the end does
  (`with_own_ranges_a_joint_arrived_near_a_stop_rests_there`);
- a `--home`, a pitch window or a `--stand` pitch, roll or yaw outside that
  same window, or a `--folded-arm` or `--stand` shoulder or elbow outside
  the servo's own range, is refused at start, writing nothing (a folded arm
  rests on its mechanical stop, which may lie past the servo's stored
  limit: lamp-52e6's factory fold put the shoulder at 2,038, under its limit
  2,047, so a folded arm may be up to `Standing::FOUND_SLACK` (80) outside
  the range, a standing arm is checked against the range itself, and the
  arm's goals keep their own window);
- a joint that stores the whole turn, 0 to 4,095 (lamp-52e6's elbow), was
  never calibrated by V1 and keeps today's guard; its range can only be
  swept by hand (`pai-body-measure sweep`, below), which nothing reads yet;
- a stored limit past 4,095, or a lower limit above the upper, is a failed
  read: the lamp does not start (`first read: <joint> stores position
  limits …`), writing nothing, rather than run on a range clamped wider
  (#3504). With a pitch window of its own, the head pitch servo's limits
  are read once and serve both that window's check and its own range.

It is a bound, never a remap: poses and clips stay shared. Off, the limits
are not read and the body runs exactly as before
(`without_own_ranges_the_servos_limits_change_nothing`). `pai-body-measure`
writes every servo's limits into `lamp.env` as a comment, so factory step 1
shows them. An arm goal must be inside its joint's
window: the joint's way between `--folded-arm` and `--stand`,
with 420 counts either side (the most a gesture adds to it, 360, and 60 to
spare). On lamp-4ace that is shoulder 1,628 to 3,077 and elbow 1,627 to
3,022. A pose whose window would reach past 0 or 4,095 (an arm count of
`--folded-arm` or `--stand` under 420 or over 3,675) is refused, so no
window is cut at the seam
(`an_arm_pose_whose_window_would_reach_the_seam_is_refused`). It must also be within 50 counts of the arm goal last written (a rise
moves it a few counts a step, a gesture 21, and an arm let go by a hand
goes back down to its resting goal at 50 a step), or lie between that goal
and where the joint was last read, if that reading was within 50 of the one
before it: a hold where it is, as when it gives way to a hand, is taken hold
of or stops pushing, never asks it past either. A goal that is neither is
not written. The guard only stops: what makes the arm's goals never asks
it. Each step, after the rise or fold, a gesture, a hold or its release,
the rest and a shift have made them, `Bus::eased` moves each arm goal at
most 50 counts from the one last written unless the guard takes it as it
is. A goal outside the joint's window, or more than 400 counts away
(`ARM_EASE_REACH`: what a hold let go needs, a gesture's 360 at most; the
largest over 378 simulated runs of every clip after a held arm on both
lamps' flags was 318), is not eased toward: the guard refuses it at once
(`an_arm_goal_outside_its_window_is_not_eased_toward`,
`an_arm_goal_farther_than_a_hold_release_is_refused_not_eased_toward`).
Nor is any goal of a folded arm at rest: it has no hold to let go, and its
way back from a hand is ramped already
(`a_resting_arm_goal_more_than_a_step_away_is_refused_not_eased_toward`). On lamp-52e6 on 2026-10-17 a standing shoulder held at 2,609, short of
its pose, was asked 2,683 at once by a nod, and the lamp was let go
(`a_standing_session_never_moves_an_arm_goal_more_than_a_step_a_write`, with
lamp-4ace's and lamp-52e6's flags, and
`a_nod_right_after_a_hand_lets_go_of_the_arm_does_not_stop_the_lamp`). A
goal the guard refuses is not written. The run ends on `Stop::Window` at that step, never retried as
a failed write nor reported as `Stop::Bus`, and lets go as any surprise
does, after the hold, which writes the arm where it was last read and is
checked the same way. A hold refused is not written, and the run ends on
what ended it; at the end of a run asked to stop, a refused write ends it
on `Stop::Window` instead of `Cancelled`. That last write keeps torque on,
so when it is made (not for a lamp that did not get down in time, which is
left as it is) the arm may only be left within 50 counts of its last goal: a
reading farther off, even a steady one under 300, is not written, and the
run ends on `Stop::Window` and lets go
(`a_steady_wrong_elbow_reading_before_cancelled_is_not_written_at_the_exit`). The same holds when the folded arm comes
to rest: its resting goal, which keeps torque on, is where it reads only
within 50 counts of the goal it had, or farther while it pushes there (load
over 100, an arm resting short of its fold) and came there without a jump
over 50 from one read to the next since it last stood or rose (a misread
jumps:
`a_steady_wrong_elbow_reading_under_load_as_the_arm_comes_to_rest_is_not_its_resting_goal`),
and otherwise that goal
(`an_arm_resting_short_of_its_fold_and_pushing_is_left_where_it_lies`,
`a_steady_wrong_elbow_reading_as_the_arm_comes_to_rest_is_not_its_resting_goal`). The end report names the joint,
the goal, the window and the goal it came from:

```text
"stop":{"kind":"window","joint":3,"goal":4095,"window":[1627,3022],"from":2047}
```

Why, lamp-4ace on 2026-10-17 at 01:58. A body that may stand took the arm's
goals at start from the servos' goal registers (40 to 47, read with the
profile), raw. The elbow's register held 37,639 (0x9307). Folded at rest the
body sends the arm's goals back every step, the anti-tip cut clamped the
37,639 to 4,095 inside its model and wrote 4,095, and the elbow, found at
2,049, was driven to the seam and ended at 4 (`stop: tracking, joint 3, goal
4095, position 4`). Since then a register is taken only if it is 0 to 4,095
and within 80 counts (`Standing::FOUND_SLACK`) of where the joint is found;
otherwise the arm's goal is where it is. The anti-tip model refuses a count
outside 0 to 4,095 instead of clamping it (below). What wrote 37,639 into
that register is not known: the body is the only thing in lampOS that writes
goals. The tests are `a_goal_register_far_from_the_arm_is_not_taken_as_its_goal`,
`an_elbow_goal_register_past_its_range_is_never_written_as_a_goal`,
`an_arm_goal_outside_its_window_never_reaches_the_wire`,
`an_arm_joint_taken_hold_of_outside_its_window_is_not_given_that_goal`,
`an_arm_goal_is_never_more_than_a_step_from_the_last_unless_it_holds_where_the_arm_is`,
`a_head_goal_past_the_servos_range_never_reaches_the_wire` and
`the_hold_after_a_surprise_writes_the_arm_where_it_was_last_read`.

### Every position read checked before it is used

Every position the body reads passes one place, `Bus::judge_positions` in
`src/body.rs`, before anything uses it. A position is a bad read if it is
outside 0 to 4,095, or more than 300 counts (`READ_JUMP`) per 20 ms step
since the last read from the joint's last good reading, and as far from the
goal last written to it. The steps are counted since the last read, not the
last good one, so a bad value that stays does not become good by staying. An STS3215 turns at most about 3,000 counts a second unloaded; at 4,096
a step is 82 counts, and 300 is near four times that. A bad read is counted
in the end report (`bad_reads`, yaw, shoulder, elbow, roll, pitch) and
replaced by the joint's last good reading, so it never becomes a goal, a
hold, a resting goal or where the arm slumped. With no good reading yet (the
first read) the read fails. Three bad reads of one joint in a row end the
run on `Stop::BadRead`, which lets go as any surprise does and names the
joint in the end report and the journal (`stopped: elbow read 37639 three
times in a row, not where it can be (last good 2049)`):

```text
"stop":{"kind":"bad_read","joint":3,"position":37639,"from":2049}
```

Why, lamp-4ace on 2026-10-17 at 01:58:39. The body ended on `Cancelled`, and
its exit sent the arm's last positions back as goals, raw. One elbow reading
of 37,639 went out as the elbow's goal. The tests are
`an_elbow_read_past_its_range_just_before_cancelled_is_never_written_as_a_goal`,
`one_bad_read_of_a_joint_is_counted_and_skipped`,
`three_bad_reads_of_a_joint_in_a_row_stop_the_body_naming_it` and
`an_elbow_read_far_off_in_the_last_step_is_not_written_back_at_the_exit`
(2,049 read as 2,949 from the last step on).

### Every temperature read checked before it is used

Temperatures pass one place too, `Bus::judge_temperatures` in
`src/body.rs`, right after the positions of the same read and before a
peak (`peak_temperature`, `arm_peak_temperature`) or the hot-servo stop uses
them. A temperature is a bad read if it is over 100 (`TEMPERATURE_MAX`), or
farther from the joint's last good one than 3 (`TEMPERATURE_JUMP`). A real
rise moves the good one with it a read at a time: on lamp-52e6 on
2026-10-17, over 632 pairs of the arm's logged standing steps 20 to 30 s
apart (readings under 58), none rose more than a degree, 3 degrees a minute
at most. A bad one is counted in the end report as `bad_temperatures` (per
joint, in the order of `bad_reads`) and replaced by the joint's last good
one, so it is never a peak, and the heat streak holds on it for that step,
neither adding nor resetting (`Bus::temperature_held`). Before this hold, a
replaced read carried the last good value into the streak: one read of 63
let in at a true 60, then the register at 59, made 50 hot steps of one hot
read and let the whole lamp go (the seventh's re-check of #1236, 2026-10-17
08:37). The 25-read settle below now covers that case by itself, but the
hold still matters when real hot reads lead into a glitch: 30 hot reads at
a true 62, a 65 let in, then 24 replaced reads at a true 61 would reach 55
hot steps without it, on the head as on a standing arm. A bad value settles, and becomes the good one, once half of
`temperature_steps` (25) reads each agree within 2 degrees
(`TEMPERATURE_SETTLE`) with the last that agreed, skipping up to 5 outliers
among them (`TEMPERATURE_SETTLE_SKIPS`: 25 of 30): a glitch is skipped, not
a reason to start again, since lamp-52e6's elbow glitches on one read in 27,
close to a window of 25. So a servo really at 70 after a low first read,
one rising 5 degrees a second after it (with a 150 every 20 reads), a jump
to 70 that stays, or a steady 150 still stops on heat, about half a second
later than without the check; one 150 is still dropped. Each settle is in
the end report, `temperature_settles` (joint, last good, settled; the first
16), so a stop on a steady 150 says it settled there rather than looking
like heat that was read. A good read no longer ends a settle in progress: it counts as one of
the settle's skipped outliers, so a value read on 25 of 30 reads, the good
one on the rest, still settles; half and half never does. A bad read within 10 degrees of the last good one, both
under 100 (`TEMPERATURE_FLAP`), is a flap: a register reading two
plausible values by turns. lamp-4ace's shoulder on 2026-10-17 read about 55
and 59 to 61 by turns (its settles 4 to 6 apart) and ended at 15:25:38 on
`BadTemperature` (`temperature 55, from 60`) after 618,587 steps, every
read under 62: each good read cleared the settle, so the other value never
settled while the bad reads in a row climbed to 50. A flap is counted in
`bad_temperatures` and still feeds a settle. Only a flap that repeats, the
third in a row each within 2 degrees of the last (`TEMPERATURE_FLAP_AGREE`,
`TEMPERATURE_SETTLE`) and within 10 reads of it (`TEMPERATURE_FLAP_READS`),
is kept out of `BadTemperature`, and counted per joint in the end report's
`temperature_flaps` (a part of `bad_temperatures`); it holds the heat streak, as a replaced
read does, and is heat evidence: it is judged on the higher of it and the good one (the
cautious side for heat), and the good reads in the 10 after it on it too.
A lone flap, a glitch or noise inside the window, is a bad read as on
pai-voice: a joint near 70 read as 64 to 70 at random, its last good 60
coming back one read in 8, still ends on `BadTemperature` within about 3 s
(`lone_flaps_around_a_good_value_that_returns_still_stop`, the reviewer's
probes on #1347), while lone glitches between good reads never add up. A flap holds only next to its good value: a read with no
good read in the last 10 is a bad read as before, toward
`BadTemperature`, so a sensor whose reads all sit 4 to 10 from a stale good
one (last good 60, then 64 and 70 by turns) still ends within about a
second (`reads_within_the_flap_window_of_a_stale_good_one_still_stop`, the
reviewer's case on #1347). So lamp-52e6's glitches, one read in 27 at random, never chain
into heat: a cool head at 56 whose glitches read 57 to 66 runs ten
minutes (`a_cool_joint_glitching_within_the_flap_window_runs_ten_minutes`,
the eighth's probe on #1347, which judging on the highest flap ever seen
stopped on `Temperature` 65). A real flap over the limit, 67 and 71 by
turns, is judged 71 and stops on `Temperature`, but its streak runs at
half rate (the flap reads hold), so the stop comes at about 100 reads
rather than 50
(`a_shoulder_flapping_between_55_and_61_runs_20_minutes_judged_at_61`,
`a_joint_flapping_between_67_and_71_stops_on_heat`). A read over 100 or
more than 10 from the good one is judged as before. With no good one yet (the first read) a reading is
taken as it is: one over 100 is counted, and a hot one is read again before
it is acted on (above). A glitch, or glitches between good reads however
many, never stop the run: the hot-servo stop needs 50 hot steps in a row,
and letting go of a lamp for a sensor glitch is worse than the glitch. But
bad reads of one joint in a row, less one for each good read, end the run
at 50 (`temperature_steps`) on `Stop::BadTemperature`, as three bad
positions do, naming the joint (`stopped: head_pitch temperature unreadable
(it reads 5, last good 41)`). A good read takes one off rather than
starting the count again, so 49 bad and one good, again and again, still
ends it within about a second more, where starting again took 44.7 s, and
one bad read in 27 never adds up (ten simulated minutes at that rate, at
random, run on). For the head or the base the run ends there and the
whole lamp is let go, as for any surprise (one folding down while it
stands keeps folding first, see "When it stops"). For the shoulder or
the elbow of a lamp that may stand, it first folds down as when asked to
stop, at its own pace and its arm goals at most 50 counts a write,
that joint's temperature no longer judged; once folded (or after the time
a stop allows) the run ends on `BadTemperature` and the whole lamp is let go,
folded. Started again with the elbow still unreadable, the arm is down and
let go, never left up with torque on
(`a_standing_lamp_whose_elbow_temperature_is_unreadable_folds_then_lets_go`;
folded, it is let go at once,
`a_folded_lamp_whose_elbow_temperature_is_unreadable_lets_go`). The stop
in the report:

```text
"stop":{"kind":"bad_temperature","joint":5,"temperature":5,"from":41}
```

A temperature that cannot be read that long is not known to be cool: a
joint can warm behind it while its last good reading is cool (the seventh's
10:12 re-check of #1270: the last good 40, the servo warming at 5 degrees a
second behind 60 reads of 150 and 5 by turns, then a glitch on one read in
27, ran on at a true 80). How often, on lamp-52e6 on
2026-10-17 from 02:42 to 07:35: of 1,839 logged standing steps (one every
30 s, and each change of mood), the shoulder read 60 or over on 23 (about 5
an hour) and the elbow on 19 (about 4 an hour), about one logged step in
a hundred; the head's temperatures are not logged.

It is a count apart from `bad_reads` because it is not the same fault: the
position in the same reply was good, so a position-misread count stays
what it was and the two can be told apart in a report.

Why, lamp-52e6 on 2026-10-17: every run that stood ended on
`arm_peak_temperature [150,150]` (and lamp-4ace's 01:58 report on
`peak_temperature [150,55,150]`), while most logged steps read 43 to 54. A
few logged steps read 60 to 150 on one joint, the step before and after
back near 47, never over 150. It is not a misframed reply: a reply is taken
only with its checksum, its ID asked once, exactly 15 bytes of telemetry
and nothing else on the wire before the request or after the last reply
(`protocol.rs` `StatusParser::drain` and `ReplyTracker::match_reply`,
`Bus::expect_quiet` and `Bus::read`), and the positions and loads in those
same replies were where the joint was. It is what the servo's temperature
register (63) said. The tests are
`a_shoulder_reading_150_degrees_once_is_counted_and_never_a_peak`,
`bad_temperatures_in_a_row_do_not_stop_the_run`,
`a_joint_that_really_warms_still_stops_after_its_hot_steps`,
`a_joint_really_at_70_after_a_first_read_of_40_still_stops_on_heat`,
`a_jump_that_stays_becomes_the_reading_and_stops_on_heat`,
`a_glitch_of_32_between_47_and_48_is_dropped`,
`a_small_glitch_near_the_limit_then_a_flicker_down_is_not_heat`,
`a_fast_rise_after_a_low_first_read_still_stops_near_the_limit`,
`a_joint_warming_behind_bad_reads_stops_as_unreadable_within_a_second`,
`a_hot_joint_whose_reads_never_settle_stops_as_unreadable`,
`a_cool_joint_glitching_one_read_in_27_runs_on_for_a_minute`,
`a_cool_joint_glitching_at_random_one_read_in_27_runs_ten_minutes`,
`garbage_with_one_good_read_in_50_still_stops_within_seconds`,
`a_true_value_settles_through_glitches_after_a_low_first_read`,
`a_hot_first_read_that_does_not_repeat_starts_as_usual`,
`a_hot_first_read_that_repeats_is_refused_as_before` and
`one_hot_reading_while_it_moves_is_not_heat` (lamp-4ace's yaw reading 72
for one step, now a bad read).

## What moves it

The voice service names a mood and a voice level; the body decides the rest.
`pai-voice serve` sends one datagram to the path in `PAI_BODY_MOOD_SOCKET`,
when that is set, on every change of mood and otherwise every 40 ms:

```json
{"mood":"resting|listening|thinking|speaking|reading","level":0}
```

`level` is the voice in play on the scale of the ring's face (see
[ring-choreography.md](ring-choreography.md)): the person's while listening,
the lamp's own while speaking. While the lamp has stopped speaking for someone
who spoke over it (a duplex yield in force) the mood sent is `listening` with
that person's level, so the head turns its attention to them at once and goes
back to `speaking` if the reply resumes. And `speaking` is sent from the
moment the answer's first audio arrives, a few hundred milliseconds before
it is played, so that the head is back on the person when the first word
comes and is not making its largest move while the lamp speaks.

The head also settles when the talk around the lamp is not for it. After
two turns in a row that the lamp did not answer, `listening` and `thinking`
are no longer sent and the head stays at rest: a lamp beside two people
talking to each other looks up at the first sentences and then leaves them
to it. The ring still shows that it hears. The first answer the lamp does
give brings the head back, from the moment that answer arrives, and so
does half a minute without a turn. Nothing comes back, and a body that is absent,
slow or stopped changes nothing in the voice service. A mood older than 1.5 s
is rest. Anything that is not exactly that object is ignored.

| Mood | Wanted pose, as offsets from where the head was found |
| --- | --- |
| resting | none |
| listening | pitch 18 up, roll 26 to one side; the side alternates between exchanges |
| thinking | pitch 30 up, yaw 36 to the side it was tilted from, roll 12 the other way. With a wider reach this is where it ends, not where it begins: see "A glance first" |
| speaking | pitch 8 up, and a nod of up to 7 either way when its voice is louder or quieter than its last second |

The commanded pose follows the wanted one with no overshoot, inside the speed
and reach above.

### A glance first

The look away while the lamp thinks begins as a glance and deepens only if
the thinking goes on. A person asked something easy flicks their eyes
aside and is back as they begin to answer; asked something hard, they
look away for as long as it takes.

- At once: the base turns 36 counts, a little over three degrees, and
  the lift and the tilt go the same share of their way.
- For the first 0.8 s it stays there.
- If the lamp is still thinking, the head goes the rest of the way (the
  lift and the tilt) over the next 4 s, eased at both ends. **The base
  holds the glance:** it turns no further while the lamp thinks.

Within the folded reach (yaw 40) the glance is the whole look away, so a
lamp started without `--reach` moves exactly as it did. With lamp-4ace's
yaw reach of 250 the base stops at the glance's 36 counts; until 20 Oct it
went on to the whole look away, 225 counts, near 20 degrees.

**Why the base holds** (#1722, 20 Oct): on lamp-4ace a slow first answer
(3.5 s, a cold connection) let the base turn 82 counts more from about 2 s
into the wait, and the microphone took the servo for someone speaking: a
line of 0 words held the answer 1.9 s, and once 6 words were answered in
place of the request. A person thinking a while looks away with the eyes
and the head, not the whole body, and the base is the lamp's loud joint
(Thirteen and Fourth; the first builder's yes, 05:21). Tests:
`gesture.rs`'s `the_look_away_is_a_glance_that_deepens_only_while_the_thinking_goes_on`
(the base's yaw stays the glance through 4.8 s, the head goes on) and
`body/tests.rs`'s `a_wider_reach_and_speed_can_be_chosen_only_inside_their_caps`
(six seconds of thinking at a reach of 200: the base 30 to 50 counts, the
head 90 or more).

It was changed on what the joints showed. On lamp-4ace on 2026-10-14,
with `body/joint_states` recorded through three short played exchanges
and nobody in the office, the lamp had thought for 1.16 to 1.39 s when
its voice began. Its base was by then 94 to 133 counts round (8 to 12
degrees), and it was back and still 0.68 to 1.24 s after the first sound.
The three answers lasted 0.78 to 1.68 s: the lamp spent most of each
turning back to the person it was answering, and one had ended before it
was back.

The same three exchanges played again the same night with the glance,
measured the same way (the base's angle from where it was when the lamp
stopped listening, at moments counted from `voice/state` turning to
speaking):

| How far the base was from where it listened | Before | With the glance |
| --- | --- | --- |
| As its voice began | 8.3 to 11.7 degrees | 1.4 to 3.2 degrees |
| 0.6 s into the answer | 3.9 to 9.2 degrees | 0.4 to 2.2 degrees |
| The farthest at any moment of the answer | 8.3 to 11.9 degrees | 1.4 to 3.2 degrees |

Three answers each way, a played voice, joints sampled every 80 ms. What
it does not show: how the glance looks. Nobody has watched it, and a turn
of three degrees may be too small to read as looking away at all. The
base also does not come all the way back: it rests where it is once it is
within 20 counts of where it is wanted, as every joint does, so after an
exchange it can sit up to two degrees from where it began.

**The pose's speed is what lets a nod show** (24 Oct): the offsets Expression asks of the head, the mood
poses and gaze moves go through the pose filter at `--speed`, with a software acceleration of six times it (720 counts
a second squared at 120, 1,800 at 300). Leans keep their 1.5 s and the arm's stand and fold `--stand-seconds`.
lamp-4ace's joints, read off `body/joint_states` ten times a second through one spoken answer each: at `--speed 120`,
two head swings of 2 degrees or more, its posture moving and nothing else; at 300, six, of 3 to 7 degrees, the nods. No
false cut-in was heard in either. Body's exit reports over 17.6 minutes at 300 and 43 at 120 that evening: the head
pitch's highest single 20 ms step read 328 and 281, roll 32 at both, the base 196 and 200, and the arm's shoulder and
elbow 376 and 488 against 396 and 488. Single steps over the pitch's 240 come at both speeds; the strain bounds act on
six steps in a row (pitch, roll and yaw 240, 150 and 220; the arm 560 under `--force-limit 600`), and at 300 nothing
was eased and nothing retreated. The product runs 300, `Tuning::SPEED_CAP`; only the energy level goes past it, to `Tuning::ENERGY_SPEED_CAP`, 800, level 5's (below). Folded, the head reaches 15 counts below
home (`--reach`); stood up, its downward reach grows toward the upward one (`bounds()`), so a nod dips from wherever the
speaking posture holds the head.

A joint that has arrived rests, in any mood: once the commanded pose has
been within 6 counts of the wanted one and slower than 15 counts a second
for 0.3 s, the joint's goal becomes its own position, and it is asked
nothing more until the wanted pose is 20 counts or more from where it is. A
servo asked for less than it can move pushes and stays where it is. So a nod
smaller than 20 counts does not happen, and at the reach lamp-4ace runs
with that is all of them: the head comes back to the person as the answer
arrives and then keeps still while the lamp talks. That is also when its
microphone needs it still ([duplex-listening.md](duplex-listening.md),
"Seven blocks"). Nodding as it speaks is still in the gestures and comes
back with a head joint that starts for a small move, or a reach wide enough
to make every nod a large one. At the reach used without `--reach` the
lift for listening is 18 counts and does not happen either; the tilt, the
look away and the way back do.

### A long thinking wanders

A thinking that goes on past its deep pose (0.8 s of glance and 4 s of
deepening) wanders slowly around it, in `gesture.rs`'s `Gestures::wander`
(#7418, rule 8; the first builder's yes on #8432, 24 Nov). On lamp-06c1 a
make thought on with no turn held one pose for 119 s, every joint still to
a tenth of a degree: two minutes of that read as a machine stuck. A person
thinking a while drifts and settles.

The first wander (#8432: three slow sines an axis and a settle every
12.7 s) was too small on the lamp. In #8432's row on lamp-06c1 (25 Nov,
115 s) the head's pitch moved 1.14°, its roll 0.00°, only the base moved
(about 0.5° a second), and the lamp was still for 13.1 s once. A drift
that slow put each joint to rest at every step (under `ARRIVED_SPEED`, 15
counts a second), and it woke only once it was `WAKE_COUNTS` (20) behind.
The first builder asked for a few degrees of head pitch and roll and no
stillness past about 6 s (17:35). The wander is now a chain of eased
steps:

| Value | Now | Why |
|---|---|---|
| Start | once the deep pose is reached, the first move eased from it | the glance and the deepening stay as they were; a short thinking never wanders, and the head never jumps |
| Amplitude | pitch ±3.5°, roll ±2.5°, the base's yaw ±4° (`WANDER_DEGREES`; pitch and roll were 3 and 2) | big enough to see across a room, small enough to stay thinking |
| Steps | each an eased move (smootherstep) to a new point, then a hold; 2 to 6 s each (`WANDER_STEP_S`), the length drawn anew each step | slow, with no beat to it |
| Hold | a quarter of the step, 0.5 to 1.5 s (`WANDER_HOLD_SHARE`) | the look drifts and rests, as a person's does |
| Longest still | 6 s (`WANDER_STILL_MOST_S`), at every energy level | the first builder's "no stillness past about 6 s", kept at every energy level by their answer on #8678 (1 Dec); the holds and the moves' eased ends stay under it |
| Lead | one axis leads each step, drawn anew among the axes the bounds leave room to move (`Gestures::wander_with_room`), and crosses to the other side of the deep pose, to at least 0.8 of its degrees (`WANDER_LEAD_SHARE`); the others go anywhere inside theirs | every step is a move the eye can see, and the joint starts for (2° or more, over 20 counts) |
| Least move | an axis that would move under 2° in a step stays where it is (`WANDER_LEAST_MOVE_DEGREES`; 23 counts) | every move is one its joint starts for, over `WAKE_COUNTS`, never one it rests behind |
| Speed | at most 3° a second at a move's middle (`WANDER_PEAK_DEGREES_S`): a move that would go faster takes longer | drifts, never jerks; inside the body's own speed bounds (`FOLDED`'s 50 counts, 4.4°, a second), which still apply |
| Variety | the lead, the points and the lengths are drawn from the exchange count and the step (splitmix64), no chance | no two long thinkings drift alike, and the same time gives the same pose |
| Awake | a joint whose step moves it 20 counts or more is woken once the move is 6 counts (`ARRIVED_COUNTS`) on and isn't put to rest until the move ends; in a hold it rests as before | the row's head that all but kept still; in the body test the head is then never 14 counts behind what the pose wants (612 steps were, without it) |

The wander is an offset in degrees laid on the thinking pose's counts. A
person's voice ends it at the next step (listening wins, as before), and
while the lamp keeps still for someone (`{"quiet":true}`, the voice's care
hold, #7689) there is none. Nor is there while the lamp is kept down
(`kept_down`: tired after a load, a heat or tracking rest, unable to lift,
seated, or a rest that ends folded; the Reviewer-lead's HOLD on #8678): a
lamp resting from load or heat drives no joint for it and keeps none
awake. Every bound the pose has holds it too: the
reach, the speed and acceleration, a hand's hold, a glance. A joint at its
bound isn't kept awake. At the product unit's `--reach 150,15,1,250` the
head's roll reach is 1 count at levels 1 and 2 (`stand_roll` 0), so the
roll wander shows only at levels 3 to 5 (106 to 200 counts). Giving the
wander a roll of its own at levels 1 and 2 is the owner's call, and it
isn't made here.

An axis has room to move when its bounds leave its wander, around the pose
it is laid on, at least its least move (2°); no step leads on one that
hasn't (the first builder's answer on #8678, 1 Dec: never still past 6 s,
at every energy level). On lamp-06c1 at level 1 (1 Dec, 28.8 s of a make's
wander) the head's pitch moved 0.18°, its roll 0.00° and the base 7.82°,
and the lamp was still for 8.6 s once: a step the roll or the pitch (at its
bound) led was a hold. The body finds the room as the wander begins and
keeps it for that wander, so that a step never changes under the head;
with room everywhere the wander is as before. With room on the base alone,
every step leads on the base's yaw, a slow turn of up to 8° (at most 3° a
second) to the other side and a hold, which the camera leg judges by rule
8. Tests: `gesture.rs`'s
`a_long_thinking_wanders_around_its_deep_pose_and_a_short_one_never`,
`a_long_thinking_moves_the_heads_pitch_and_roll_and_is_never_still_for_long`
and `a_long_thinking_leads_on_the_axes_with_room_and_is_never_still_for_long`,
and `body/tests.rs`'s `a_long_thinkings_joints_are_kept_awake_through_its_wander`,
`a_long_thinking_whose_base_alone_can_wander_is_never_still_for_long` and
`a_kept_down_lamps_long_thinking_moves_nothing`.
The numbers wait on a camera rerun of the long thinking, judged by a
person: if it reads as fidgeting, the amplitudes are halved first.

## Waking

No power cut has been tried. On lamp-52e6 on 2026-10-14, folded, with its
voice stopped, the body was started twice with `--wake on` and a home it was
not found at: once with the base's home 300 counts round (found at 2,024,
home 2,335), once back again (found at 2,318, home 2,035). It woke the base
311 counts in 24.3 s and 283 counts in 22.2 s, the head's roll the 8 counts
it was off with it, with no missed read, no joint giving way, and loads of
at most 127, 52 and 112 (pitch, roll, yaw). Each run then went on until it
was stopped. That the joints never moved away from home on the way is shown
by the tests below, not by these runs, whose reports give where each began
and ended. Every other sentence of this section is what the code does
against simulated servos.

On lamp-4ace on the same day, 15:16 to 15:20 (first builder, build
`dd336aef…` of `001bf889f`), folded, its voice running, the same test
with lamp-4ace's unit options less its standing ones: **the wake ended
itself both ways before reaching home.** Toward a base home 286 counts
round (found at 2,029, home 2,315), the base turned 72 counts and stuck at
2,101 while its goal went on to 2,135: off its goal by more than 30 for
ten steps, so the run held and ended (`"stop": {"kind": "tracking",
"joint": 1}`), at a load of 148. The other way (home 1,729, 300 counts),
the base turned 189 counts and the shoulder moved from 2,050 to 2,057 as
it went, one more than the 6 a bystander may drift (`"kind": "drift",
"joint": 2`). No read was missed and the peak loads were 130, 56 and 148.
In between, the ordinary start (a joint found within the 250 counts it
may start from) brought the base 177 counts home and the head's pitch 87
counts, at the body's own speed, with no check tripping. Not tried on
lamp-4ace: its own case, the head found pressed on the base at 2,095,
which needs the head's torque let go. The service runs with `--wake on`
since 15:21: a wake that ends early ends no worse than the refusal
before it, and each of systemd's three restarts begins from where the
last one held.

Again on lamp-4ace that evening, 19:47 to 19:49 (first builder), with the
body then running there (`638cb63c…`, built from `fc22bb107`, which has
the fifth builder's wake mends), folded, its voice running: **the wake
reached home both ways.** Run by hand with the unit's options less its
standing, gaze and idle ones and a base home 292 counts round (found at
2,023, home 2,315): it said it woke the base, the head's pitch and its roll
"in 22.9 s", and held the base at 2,289, 26 short of its goal, at a load
of 116 (a read the report of that run would have had more of was lost: the
second run's folder replaced it). Then the service itself, started at its
own home (base 2,015) with the base found at 2,289, brought it to 2,027,
262 counts, and was running as usual 21.6 s after it started. A second
hand run toward a home 300 counts the other way (1,715) was refused, as it
should be, because the base was then 574 counts from it, past the 400 a
wake brings back: the test's own mistake, not the body's.

After a real unplug on lamp-52e6 on 2026-10-14, every servo read torque 0
and a goal register of 0, all five, when power came back. The head had
drooped in the cut, its pitch from 1,771 to 2,022 to 2,034 (toward the
base, some 250 counts), and the yaw and the roll had moved 10 to 80. Lifting
it from there, the head did not follow a goal a little ahead: a goal 40
counts up moved it 7 counts and it stuck at a load of 144; on a ramp of 260
counts in 3 s it lagged its goal by 40 to 80 counts at loads of 200 to 320
and stopped 37 short of the end (pitch gain P 32). The first wake, found at
yaw 1,958, shoulder 2,045, elbow 2,083, roll 2,100, pitch 2,034, ended after
a few seconds on the 30-count tracking bound (goal 2,000, head 2,032), and
its report said `"woke":null`, since only a finished wake was reported.
That is why a lifting head is led and given room, below. The fix has run
only against simulated servos, including that found pose with lamp-52e6's
options.

A lamp whose power comes back is found wherever it fell or was pushed: on
lamp-4ace the head rests pressed on the base (2,095 on 2026-10-12, above
the start window), and a lamp may also be found turned, or with its arm
somewhere a hand left it. Without `--wake on` the body refuses such a lamp
as before. With it, and with a `--home` given (without one, where the lamp
is found is its home and there is nothing to wake to):

- It reads every servo before moving any, takes hold of joints without
  torque if told to (`--torque on`), and checks torque, status, warmth and
  load exactly as before. Waking changes only the two checks of where the
  joints are.
- A head found outside its start window, or a commanded joint found farther
  from its home than it may start (60 counts folded, or the widest of
  `--reach`) is not refused: within 400 counts on a lamp found folded (a head roll under
  `--limp on` from up to half a turn, below), from
  anywhere in its range after a power-up fold (`RECOVER_REACH`, #5693). Before
  the body runs, the three joints are brought to their home the way
  something alive wakes, not the way a machine homes (the repository's
  rule 8): first a stir of up to 24 counts toward home (80 for a head that
  lifts and for the base either way: their goals must lead them by about
  that much before they move at all; on lamp-4ace the base, gain P 16,
  stuck at 2,101, 34 behind a goal moving at the wake's speed, after 72
  counts of a 286-count wake),
  a second's pause,
  then the rest of the way, each eased at both ends and timed so that the
  joint with the farthest to go moves at 20 counts a second at most (`--recover-speed` when given), two
  fifths of the body's own speed. Every goal starts where the joint is, so
  nothing jumps; each joint only ever moves from where it was found toward
  its home, so the head found on the base only ever rises away from it.
  The head's pitch and roll go first; the base turns only once they have
  arrived or settled (below), with its own stir and pause. On lamp-52e6 on
  2026-10-16, slumped with its head resting on its own base, the three
  woke together and the base, dragging the head across the base's top,
  read a load of 224 over its 220 and the run ended; by hand the base
  turns freely. The head pressed on the base at 2,095 on lamp-4ace's home
  of 1,950 takes about 12 s; lamp-52e6's head drooped to 2,034 with its
  base 77 off, about 28 s; a base turned 300 counts, about 24 s. A head
  and a base each 400 off take about a minute.
- On the way it reads all five joints every step. A changed status byte, a
  shoulder or an elbow that moves more than 15 counts (on lamp-4ace the
  shoulder swayed 7 as the base turned 189 counts of its wake, one over the
  run's 6, which ended that wake on `drift`), a commanded joint over
  its load bound for six steps (400 for a head that lifts, which read up to
  320 doing it, otherwise the run's own), off its goal by more than 100 for
  ten steps while the goal is on its way, or a wire that fails for half a
  second ends the run, holding each joint where it is. Once every goal is
  home the wake waits for the joints: it is over when each is within the
  run's own 30 counts of its goal or has settled. A joint farther than 30
  that has not come 3 counts nearer in half a second has settled if it is
  within 50 counts of home, and otherwise ends the run. The run then takes
  over the goals the wake left, except that a joint settled more than 30
  short runs from where it is: its goal is written as its position, so that
  nothing keeps pushing, and its home moves there by as much, so that moods
  are laid on the pose it has and the gap is not tried again. The 50 is
  from lamp-52e6 (below): from below, these servos do not close the last
  30 to 40 counts. A step whose write or read failed
  does not advance the wake, so the next goal cannot jump. Asked to stop
  while waking, it holds where it is and ends.
- A lamp found folded with a joint farther than 400 counts from its home
  still refuses, saying why
  ("base_yaw is 450 counts from its home, more than waking brings back
  (400)"). 400 is about 35 degrees: a head on the base was 145 from
  lamp-4ace's home, and lamp-52e6's home pitch of 1,771 would put its head
  on the base some 300 away. Farther than that, a joint is somewhere no lamp
  has been seen. The whole 400 at the wake's speed takes 31 s for a
  joint, the head's and then the base's about a minute, inside the
  90 s systemd gives a service to say it is ready; the body says it is ready
  only once it has woken and its loop runs.
- On a lamp given `--stand`, an arm found with its elbow folded (within 80
  counts) and its shoulder up is lowered first, before the head and the
  base wake: the shoulder alone, eased down onto its folded count at 40
  counts a second at most, the elbow, the head and the base held where
  they are. That is how a power cut leaves a standing lamp: on lamp-52e6 on
  2026-10-14 the shoulder stayed up at 2,633 on its gears and the elbow
  fell to 2,074, folded; eased down by hand from there over 15 s (39 a
  second on average, 58 at its fastest) the shoulder reached 2,059 at a load
  of 172 at most. 40 is a little under that at its fastest: 580 counts take
  about 22 s, so with the head's wake after it the lamp is up inside 90 s.
  Every step all five are read: a changed status byte, another joint moving
  more than 30 counts for ten reads in a row (one read off is not taken
  as a move, and a hold never asks for it), the held head, base or elbow
  over its own load bound (the run's, `load`: 240, 150, 220 for the head's
  pitch, roll and the base; the elbow's `--arm-load`) for six steps, the
  shoulder over its `--arm-load` for six steps,
  more than 160 from its goal for half a second, or stopping farther than
  80 from folded once its goal is there, or a wire failing for half a
  second ends the run, holding all five where they are. The report says
  what it did (`lowered`, as `woke`). Then the lamp may stand as it would
  have.
- Any other arm off its way is folded the same way before it wakes (#5693):
  the shoulder and the elbow together along one eased line onto their
  folded counts, at `--recover-speed` counts a second (40 unless given; the
  product unit gives 100) for the one that travels farther, with the head
  and the base held, under the same reads and stops as above; the elbow
  first or the shoulder first only where together would tip the lamp
  (below), and then a pause of 0.3 s between one move and the next (a
  breath, not the wake's second, so it reads less like a machine homing
  each axis). Each arm joint
  farther than 80 counts from its folded count folds; when folding only
  those would still leave the arm off its way, every arm joint not at its
  folded count folds, so a fold that is needed is never empty. A lamp nudged
  at rest, shoulder 60 up and elbow 45 under folded, is 98 counts off its
  way with each joint within 80 of folded: both fold, and it stands. The
  elbow and the shoulder move together (#5693, V1's shape: the elbow's
  lever shortens from the first tick), the anti-tip check run on the
  combined path and both joints tracked at once; one after the other only
  where together would tip. By V1's
  body model ("Not tipping over"), the other order takes the centre of
  gravity 46 mm off the base's axis from shoulder 2,657 and elbow 2,900 on
  lamp-52e6's poses, past V1's 22 mm, where elbow first never passes the
  20 mm it has folded. So the whole fold is checked by that model before it
  starts: at no step is the centre of gravity farther off the axis than
  where it was found or where it rests folded, or it is not folded, and
  nothing moves along that path. With `--refused-let-go` (the product's) such
  a lamp, its shoulder and elbow both found without torque (as at power-up,
  the arm already resting on its own weight), is not left stuck: the arm
  alone is let go, to rest by its own weight, the head held where it is,
  and it asks for its arm to be folded
  (the same wait as a move that stops short, below), saying in the journal
  "pai-body: found shoulder 3000 elbow 3000 head pitch 1771: folding it
  from here takes its centre of gravity 28 mm off its base's axis, farther
  than found or folded (20 mm): it lets its arm go and waits for a hand to
  fold it". Once a hand has folded it, it starts again and stands as from
  folded (a head still drooped past what waking brings back is then asked
  for, #2602). An arm found held under torque (a body restart mid-fold) is
  never let go so, since it would fall along the path that tips: only what
  gravity already holds is let go (#2938), and it is refused and kept held
  as before #5693 (`a_held_arm_whose_fold_would_tip_keeps_holding_and_is_not_let_go`).
  So the lamp stands by itself from most found poses; one whose fold path
  would tip waits for a hand, or, held, keeps holding. On a product lamp the
  voice reads the body’s diagnostic aloud once through the say service and
  repeats it only when called by name, at most once in two minutes. A head
  pitched past its folded window's edge (`pitch_window`, 2,030: where the
  head meets the base) is first lifted to that edge as the wake lifts a
  head, from anywhere below it (`RECOVER_REACH`), before the arm brings it down beside the base;
  from there it wakes home as any head found there does. A lamp found up
  on its way, its head pitched farther from its pitch there than waking
  brings back, is folded so too, and its head judged from folded: woken
  if within 400, otherwise refused, or let go and waited for, as for any
  lamp found folded so. The journal says what it does, in one line
  ("pai-body: found shoulder 2657 elbow 2602 head pitch 2250: it folds
  first: its head lifted to 2030, then its elbow, then its shoulder,
  before it wakes"), and the report's `lowered` lists each move (the
  head's lift, `wrist_pitch`, first). A move that stops short of folded is
  let go and waited for with `--refused-let-go`, as the shoulder's lowering
  is, the wait needing both arm joints within 80 counts of folded; anything
  else ends the run held where it is. An arm is not folded, and the lamp
  runs folded, when either joint has torque off, any flag, is at 62 or
  warmer or is outside its window (`arm_windows`), when the head is more
  than 400 past its folded window, or, without `--refused-let-go`, when the
  fold would lean it farther than that; it says why (`standing_refused`: "... off the way between
  folded and stood up; it is not folded: ..."), and the journal has that
  line too ("pai-body: it will not stand this run: ..."). The head still
  wakes.
- A fold and a wake at power-up come before READY=1, so voice and gaze
  cannot cut in, and together they can take longer than the 90 s systemd
  gives a service by default: El measured 108.7 s for shoulder 2,593, elbow
  2,899 and head pitch 2,420 on lamp-52e6's poses. So before each move
  (the head's lift, each arm joint's fold, the wake) the body tells systemd
  how long it takes, `EXTEND_TIMEOUT_USEC` sized from that move's distance
  at its speed (`--recover-speed` for the arm and the head's lift, 20 for
  a wake outside the recovery, eased) and the 0.3 s pause, plus 15 s; systemd then waits at
  least that long from that moment. The product unit also sets
  `TimeoutStartSec=180` as a backstop under that. After a wait for a hand
  READY=1 has gone out and each step is watched instead, so nothing is
  sent.
- In the run itself, with `--wake on` only: a commanded joint farther than
  30 counts from its goal but no farther than 50, under its load bound,
  whose goal has not changed and which has not moved 3 counts in half a
  second rests where it is, instead of the run ending on tracking: its goal
  becomes its position and later moods are laid from there, as for a joint
  a hand left (`rested_short` counts the times). It is the same weight as
  above: on lamp-52e6, woken with its shoulder up, the head held 30 to 37
  counts short of goals of 1,759 and 1,775 and the run ended on tracking
  three times in a row. Without `--wake on` such a joint ends the run as
  before.
- The report says what the wake did (`woke`: the joints it moved, where
  each was found, where their goals had got to, where they were when it
  ended (`settled`) and the seconds it took),
  whether it finished or not, and the journal has a line with the same when
  the body ends.

A lamp found where it may start writes exactly what it wrote without
`--wake on`.

The led wake was then run on lamp-52e6 from a real droop (found yaw 1,979,
roll 2,101, pitch 2,029): it woke for 20.8 s at peak loads of 232, 140 and
76, the head lifted 226 counts and stayed 32 short of home (the yaw 11, the
roll 17), and that build ended there on the stopped-short rule ("tracking",
goal 1,771, head 1,803). Settling within 50 of home, above, is the answer
to that; it has run only against simulated servos. Not shown: that the
head stays where it settled once its goal is its position, nor whether a head pressed on the base reads
under the start load bound (170), which waking does not relax; nor how the
wake looks to somebody beside the lamp. Folded with its torque switched off
by hand, lamp-52e6's head did not droop in 10 s; it drooped in the cut.

### Power-up recovery from any pose (#5693)

A person unplugs the lamp, moves it by hand into any shape its servos allow,
and plugs it in. With `--wake on` and `--stand`, the body brings it back to
rest by itself and then stands as ever:

1. **Force first.** Before anything is taken hold of or moved, the force limit
   (register 48) is written to the base and the arm: `--recover-force` while it
   recovers (the run's `--force-limit` unless given), the run's own once the
   lamp is folded. Register 48 is RAM: after a power cut the servo starts from
   its EEPROM limit (1,000 on the lamps), and the recovery once ran at that.
   The journal says `recovering from yaw S shoulder S elbow S roll S pitch S at
   force N load N speed N`.
2. **Hold where found.** Each joint found without torque gets its goal where it
   is, then torque on (`--torque on`).
3. **The arm folds, together.** A drooped head (pitch past its folded window's
   edge) is lifted to the edge first. Then the shoulder and the elbow fold
   together along one eased line, at `--recover-speed` counts a second for the
   one that travels farther (40 unless given; the product unit gives 100, the
   stand's own pace of 600 counts in 6 s, the hardware lead's choice after four
   bench power-ups on 13 Nov), each goal a count or two from the last: V1's
   shape, which shortens the elbow's lever from the first tick. Where that
   would take the centre of gravity farther off the base's axis than where it
   was found or rests folded ([`cog::off_axis_mm`]), the elbow folds first, or
   the shoulder first, whichever keeps the balance; where none does, the lamp
   holds its arm and asks for a hand (`ARM_FOLD`). The arm's window reaches to
   where each joint was found for this fold only, and the run's own windows
   come back once the lamp is folded.
4. **Then the head and the base wake home** from anywhere in their range
   (`RECOVER_REACH`), as [Waking](#waking) says: 20 counts a second, or
   `--recover-speed` when given, so a bench may double the whole recovery. A lamp found folded
   keeps the hand's help for a head or base far off (`WAKE_REACH`, #2602).
5. **A stop holds; nothing falls.** A load, tracking, status or drift stop
   inside the recovery holds all five where they are, torque kept on
   (`kept_holding` in the report). With the arm raised the run stays up: it
   says `ARM_HELD`, gives way to a hand on the arm and follows it, and starts
   again once the arm is folded and still. The head is watched meanwhile: a
   head joint pushed over its load bound stops pushing, held where it is; a
   hot one is let go (it falls at most onto the arm); the arm is kept. A held
   arm that reaches 69 degrees, or that nobody has folded by `WAIT_ASKING`
   (10 min), is let down slowly: its force drops to `GIVE_WAY_FORCE` (12%)
   and stays there, so it sinks under its own weight. With the arm already
   resting the run ends held, as before, and systemd's start limit bounds
   the retries, with one exception: a fold that stops on the load of an arm
   joint it is folding, with the arm within `ARM_LET_GO_NEAR` of folded, has
   met its rest (a factory lamp, 23 Nov: the elbow lay 61 counts above
   folded, its head askew under it, at a load of 252 against `--recover-load
   250`). The arm is folded there: its goals are walked to where it lies, a
   goal step a write, so it stops pushing, and the lamp wakes and may
   stand. Before, the hold was refused (61 counts from the last goal), the
   elbow went on pushing and heating, and each restart ended on `Window`
   until the unit failed. Likewise an arm joint found held with torque on,
   pushing (over `STALL_LOAD`) at a goal more than a goal step from where it
   reads, is held where it lies rather than at that goal. The fold's order is:
   the head's pitch lifted clear of the base if it droops, then the head's
   roll and the base's yaw brought home with the arm held where it was
   found (so the head lies straight under the arm as it comes down, and the
   lamp is seen to face front first; a joint more than half a turn from
   home is left), then the arm. The base and the roll keep inside one turn by their own
   stored limits; a head or base joint found more than half a turn from
   home is refused rather than woken across the seam. The arm is let go for a hand only within
   `ARM_LET_GO_NEAR` (150) of folded; raised, let go, it would fall. The load
   stop while folding is `--recover-load` (the standing load unless given).
6. **A joint round past the end of its range.** An arm joint read more than
   `WRAP_UNDER_FOLD` (300) under its folded count is round past 4,095 and
   counting on from 0 (lamp-dbda, 13 Nov: the elbow read 196–668 with the
   shoulder pushed far back; the shoulder 167 with the arm back past its
   stand). A position-mode goal across that seam would drive it the long way
   round, through the arm, so it is never given one. The lamp holds the arm
   where it lies, says `ARM_WRAPPED`, and waits for a hand: a joint carried
   off its goal is held again where it is (`WRAP_FOLLOW`, a goal step at a
   time); one pushed over `GIVE_WAY_LOAD` for two reads without moving has its
   force lowered to `GIVE_WAY_FORCE` so the hand can move it, put back once the
   load eases. A read that jumps the short way round the seam, within the
   same reach a read is judged by, is the seam crossed, not a bad read; it
   is taken once a second read agrees. On the first read across, the
   joint's force drops to `GIVE_WAY_FORCE` at once and stays there while
   the goal in the register is across the seam from the read, and for
   `GIVE_WAY_EASED_READS` reads after; on the read that confirms the
   crossing the joint is held where it reads, and that hold is trusted at
   once (`crossed`): a goal left across the seam would drive the joint the
   long way the moment the hand let go. A head joint let go for heat while
   the arm is held is let go once. Folded and still for a second, it takes hold and starts; the
   head and the base then wake home from anywhere, as after a fold.
   Multi-turn self-recovery (angle limits 0/0) is not done: a later
   `--recover-wrap` may add it after a bench proof.

On the bench (the hardware lead's rules): `--force-limit 300 --recover-force
300 --recover-load 250 --recover-speed 100` through a drop-in that replaces `ExecStart`,
hands off confirmed before any start, and pai-body masked while a person
handles the lamp.

## Standing up

Not yet run on a lamp. Everything in this section is what the code does
against simulated servos.

With `--stand PITCH,ROLL,YAW,SHOULDER,ELBOW` (which needs `--home` and
`--folded-arm SHOULDER,ELBOW`, all in encoder counts) the body also commands
the shoulder (servo 2) and the elbow (servo 3):

- A mood other than rest raises the lamp from its folded pose to the one
  given. It stays up while such moods keep arriving and for `--awake-seconds`
  (90 without it) after the last, then folds down again. Asked to stop, it
  folds down first; that may take 3 s and twice the way.
- A lamp with eyes (see "Looking at a face") also rises for somebody who
  comes to sit in front of it, without a word: a face in six looks running,
  about a second and a half at the eyes' four looks a second, counts as company, and company keeps it awake exactly as
  being spoken to does. So it does not fold away from a person who is still
  there, and folds once they have been gone for `--awake-seconds`. A face
  for less than that, somebody walking past, wakes nothing. Not yet seen on
  a lamp: whether a folded lamp-4ace's camera sees a person at the desk at
  all.
- With presence (#7301, "Someone at the lamp" below) a
  standing lamp also stays up while `room/presence` says someone is there,
  for at most 15 quiet minutes. It never stands a folded lamp for them.
- The way is one number from 0, folded, to 1, stood up. It moves at most the
  whole way in `--stand-seconds` (5 without it; 2 to 20), reaching that speed
  in half a second, and the two joints follow it eased at both ends, so
  neither starts or stops with a jerk. `--stand-share PERCENT` ends the way
  early: at 10 the shoulder moves about a degree and a half. It is there to
  bring a lamp up in steps the first time.
- The head keeps its folded pose until the arm has made a quarter of its way
  and is back at it before the arm comes down that far. Then its home moves
  to the standing pose's head pitch, roll and yaw, every gesture stays an
  offset from that home, and the head is carried along with it. The window
  that keeps the head off the base applies only while the head is beside the
  base, that is in that first quarter.
- Stood up, the head has room it does not have beside the base: it may look
  down as far as it may look up, and with `--stand-roll N` it may tilt N
  counts either way, both growing with how clear of the base it is. That
  is what gives a standing lamp the tilt it listens with (85% of that
  reach, to alternate sides), which a folded lamp-4ace cannot make. On
  lamp-4ace itself it is left off: tried on 2026-10-13 with 110 counts,
  the roll servo moved freely once the lamp stood, but its axis is the
  round head's own, so nothing is seen from outside and only the camera's
  picture rolls, by about nine degrees. The
  head's pitch is never asked for less than 1,670, just above that servo's
  own limit, whatever a mood, the eyes and a gesture add up to. A `--stand`
  whose own pitch is under 1,670 brings that floor down with it, to the
  head's reach up from the stand and never nearer the pitch servo's own
  stored limit than 20 counts (`stand_floor`). That servo's limits are then
  read at start, and the run is refused, with nothing written, if it stores
  none (0 to 4,095) or the stand is not inside them. Before, the floor stayed
  above such a stand, the head's bounds crossed partway up and the body
  panicked.
- On such a low stand nothing the arm makes (a gesture, a lean) asks the
  shoulder or the elbow under its fold, where it lies on its stops, since it
  leaves the elbow on its fold: on lamp-f76a (14 Dec 2026) the greeting asked
  the elbow under its stop, it pushed to load 600 and the lamp sat down for a
  strain.
- The goals of all five joints go out in one sync write.
- An overload flag (`0x20`) latched on the shoulder or the elbow before the
  run leaves that servo holding with a fraction of its torque. Such a joint
  cannot carry the lamp, so at start the body writes torque on (register 40)
  to it once, and if the flag is still there, off and on. If it stays, the
  body does not stand and runs as a folded lamp; the report says why
  (`standing_refused`) and counts the writes (`torque_writes`). Besides
  `--torque on` (in "What it may do"), this is the only write of torque
  there is.
- It also does not stand, and says why in its report (`standing_refused`)
  and in one journal line ("pai-body: it will not stand this run: ..."),
  when it was given no home, when
  either joint has torque off, another flag, or is at 69 or warmer, or when
  the two are not found within 80 counts of one point on the way between
  folded and stood up. Each of these also asks its owner, once, in words
  the voice can say (#6834; before, the only why was in the exit report,
  and a customer's lamp that never stood said nothing): every report of
  the run carries the same `asks` fact, so the voice
  says it once and again only when called by name, as a let-go body's ask
  ([speaking-first.md](speaking-first.md)), and the journal's "it will not
  stand this run" line says it too:
  an arm off that way, "My arm isn't folded all the way down, so I won't
  stand up. Please fold it down gently, then unplug me and plug me back
  in."; torque off or a flag, "Something in my arm isn't right, so I won't
  stand up. Please unplug me and plug me back in."; 69 or warmer, "My arm
  is too warm to stand up. Once it has cooled, please unplug me and plug me
  back in."; no home, "I don't know where my resting place is, so I won't
  stand up. I need someone to set me up again."
  (`a_run_that_will_not_stand_asks_the_owner_once_why`). The report's
  `stand_ask` holds it. Found part of the way up, on that way, it takes the
  lamp as it is and stays up as if it had just been spoken to; but found
  up with only an arm at 69 or warmer (or over 100 on every first read),
  it folds down first, as when asked to stop, and is let go folded, on
  `Stop::Temperature`
  (`a_lamp_found_standing_with_a_warm_or_unreadable_elbow_folds_then_lets_go`).

A shoulder or an elbow that reads over its load bound (`--arm-load`, 950
and 950 without it) for six steps, is more than 160 counts from its goal for
half a second, or reads 69 or warmer for a second sends the lamp back down
the way it came. It rests there for a minute whatever it is told, and after
the third time inside half an hour (`Standing::RETREAT_WINDOW`) for half an
hour (`Standing::LONG_REST`), and then it may rise again (on a window still
open from talk, a face or a lease; with the rest's cooling
only when a person asks it up, "The strain guard"); the report lists
each time (`retreats`). While it rests so, its health is a warning, "its arm
sat down for a strain three times in half an hour: it rests folded and may
rise again in N min" (`Glimpse::resting_s`), never an error, so the lamp
does not droop as unwell. Until 24 Oct the third time was for the rest of the
run: lamp-4ace sat down for three strains of the elbow (loads 572, 573 and
586 against 560) in half an hour on 20 Oct and never stood again in a
five-day run, its gestures all dropped as "not standing". Only an arm still over its load or off its goal two seconds
later ends the run, held where it is. The load bound is high on purpose:
the old runtime's notes say these two joints read 830 to 1,000 in free
motion on another lamp, so following and warmth are the real guards.

A stand that never lifted is told apart (#4390): a sit-down for its load
bound whose joint is within 3 counts (`Standing::UNLIFTED_SLACK`) of where
it was when the stand left its fold. On lamp-4ace on 29 Oct the elbow
pushed to its 600 cap at 2048 while its goal rose to 2120, and stayed
pressed into its stop at 464 to 557 for hours once folded. After such a
sit-down, once the arm has been down a second, the shoulder and the elbow
are let go for 100 ms (`Standing::RELEASE`, torque off) and taken back
where they then lie (goal to position, torque on); folded, the arm is at
its lowest and stays where it is let go. A failed write never leaves a
joint limp: a torque-off that fails puts torque back on both arm joints
(one whose torque-off landed but whose answer was lost is limp too), and
torque comes back on each joint whatever its
goal write did (a refused or unacknowledged goal keeps the goal it had);
the first failure is logged and the release not counted. The report counts each
(`arm_releases`). After two long rests begun by such sit-downs
(`Standing::UNLIFTED_LONG_RESTS`) it stops trying until it is started
again, and does not strain every half hour for days: one journal line
names the joint ("pushed at its load bound without lifting, in 2 long
rests' tries"), the report's `cannot_lift` names it, and its health is a
warning for as long as it runs, "its elbow pushed as hard as it may and did
not move, in two long rests' tries: the lamp stays folded until it is
started again, and the arm may need looking at" (`Glimpse::cannot_lift`).
The voice doesn't say this line; it shows on the lamp's health. A sit-down
of an arm that did lift is as before: nothing let go, no count.

### The low stand (lamp body v2)

Lamp body v2 stands lower than lamp-4ace: from this lamp's own rest, the
shoulder 431 counts up, the elbow 1 and the head's pitch 994 under home, with
its own roll and yaw. The hardware lead posed it on lamp-f76a on 14 Dec 2026.
`pai-body-measure --low-stand` writes it into this lamp's `lamp.env` with
`--body v2`, what this lamp's body is, and the factory does it with
`steps.sh --low-stand`, which keeps these numbers once it saw the arm reach
them. That record is the one thing that tells a v2 lamp from any other: the
product unit and the body are the same, so it takes every update from a
build that has lamp body v2. A body from before this option says it does not
read `--body` and stays still, so until the stable build has lamp body v2 a
v2 lamp stays off updates ([install.md](install.md), "At the factory, once per lamp"). A lamp with
no such record is v1 and behaves as before. `--body` is a fact about the
hardware, written once with its calibration, not a setting to turn on or
off. The pitch servo must store limits of its own with the stand inside
them, less 20 counts (the V1 calibration writes them), or the measure
refuses it, as the body would.

### Let go at rest (lamp body v2)

A v2 body (`--body v2`, only with a `--stand`) lets go at rest; no product
unit passes it, a v2 lamp's `lamp.env` does. A lamp folded for two
seconds (`REST_LET_GO_STEPS`) with nothing asked of it has torque off on all
five servos, so that they cool (the hardware lead, 15 Dec 2026: "rest mode
always release servo to reduce heat"). From a second on Expression's breath
and glances are not followed, so the head is home and still first, and it
does not breathe while let go. Only a lamp that lies on its stops is let go:
the arm within `LET_GO_NEAR` (20) of folded and the head's pitch of its home;
else it holds, and the journal says so once. Not while a program holds it
(pai-control's lease), while it prepares to be unplugged or while it talks.

Let go, every joint is one left as it is (`Bus::left`): read and watched
every step, its heat and the seat's cooling counted as before, and written
nothing, since a goal would turn its torque back on. A mood, its name,
somebody in front of it, a tap, a gesture or a lease takes it up again
(`take_hold`: each goal where the joint lies, then torque on, read back after
100 ms), and it goes on from there; the ask is not lost. Moved by a hand
meanwhile (the arm more than 20 from folded, the base or the head more than
`REST_MOVED`, 60, from where it lay), it starts again from where it lies, as
after a power cut: it folds first, wakes, and stands if it was asked up. A
stop leaves it let go. The report counts each (`rest_releases`).

### A stand the arm can't reach is eased (#7289)

Always on. Fully stood up (`stand` 1.0) and asked its stand goal and nothing
else, a shoulder or elbow held more than 20 counts short of that goal
(`STAND_EASE_SHORT`) at a load over 150 (`STAND_EASE_LOAD`) for 60 s of
strain (`STAND_EASE_STEPS`, 3,000 steps, counted leakily as below) has its
stand goal eased to where it
holds plus 5 counts toward the goal (`STAND_EASE_MARGIN`), for the rest of
the run. The servo stops pushing at a goal it can't reach. On lamp-74ff
(13373) the elbow held 41 to 47 short of its measured 2,562 at loads of
176 to 200, reached 62 °C in about 40 min and sat down hot (the stop was
62 then; it is 69 since #8828); lamp-52e6's
elbow holds 3 short at 24 and is left as it is.

- The count is leaky (#7281). At its stand goal, a step short and loaded
  adds one; every 3 steps that are not (at its goal, or load 150 or under)
  take one off (`STAND_EASE_DECAY`), down to 0. A minute settled undoes
  20 s of strain, and no single settle zeroes it. A gesture, a lean, a
  hold, a cut by the anti-tip rule or a sit-down writes another goal;
  while it does, the count pauses.
  - lamp-52e6's 15:06 ROW: the shoulder spent 20 to 40 s at 38 short and
    load 164 between landings at its stand (load 20) and heated to 52-53
    °C. A count that each landing zeroed never reached 60 s; the leaky
    count gains about 20 s a minute on 30 s spells and eases it within
    3 min.
  - The other bound: 5 s spells among 25 s settled stay at 0 and are
    never eased, nor is a joint short but settled.
  - The same rule counts the 60 s after an ease below: spells of load
    still undo an ease that leaves it loaded, and a load that settles
    keeps the ease. The rate 3 is tuned on one lamp's day (`ponytail:`).
- Never above the measured stand (the eased goal lies between where the
  joint holds and the goal), and never more than 80 counts under it
  (`STAND_EASE_FLOOR`): a joint held farther short is a hand pushing it
  down, not the arm's reach. It is not eased, and the journal says so once
  per joint: `elbow_pitch held 120 short of its stand goal 2600, load 190:
  past 80, not eased`.
- An ease is one journal line: `elbow_pitch held short of its stand: goal
  2600 eased to 2560, held at 2555, load 190`. A start begins from the
  measured stand again.
- An ease is kept only if the load comes under 150 (`STAND_EASE_LOAD`).
  Over it for another 60 s of strain at the eased goal (leaky, as above), the joint goes back to
  its measured stand and is not eased again that run, said once: `elbow_pitch
  eased stand did not lower its load: goal 2565, held at 2525, load 172
  (over 150); back to its stand goal 2600, not eased again this run`.
  lamp-74ff on 13508 (19:57 to 20:05) eased 2,562 to 2,527 to 2,494 and
  drooped ~40 under each at the same load of 164 to 172: an ease that
  doesn't lower the load only lowers the lamp. The strain guard and the
  cool-down seat bound the heat instead.
- The strain guard, the load bound and the heat bound below judge every
  step as before: a real strain still sits it down.

The numbers are from two lamps (`ponytail:` in the code); retune them from
more arms' journals. Shown by tests only
(`a_standing_elbow_held_45_short_at_load_190_has_its_stand_goal_eased`,
`a_standing_elbow_3_short_at_load_24_keeps_its_stand_goal`,
`a_standing_elbow_pushed_120_down_by_a_hand_is_not_eased`,
`a_standing_elbow_still_loaded_after_its_ease_goes_back_to_its_stand_and_eases_no_more`,
`a_standing_elbow_whose_load_drops_after_its_ease_keeps_it`,
`a_standing_elbow_whose_load_dips_once_every_30_s_between_leans_is_still_eased`,
`a_standing_elbow_loaded_in_30_s_spells_between_landings_is_eased_within_3_min`,
`a_standing_elbow_held_short_at_a_steady_220_is_eased_at_60_s`,
`a_standing_elbow_short_but_settled_for_10_min_is_never_eased`,
`a_standing_elbow_loaded_in_5_s_spells_among_25_s_settled_is_never_eased`,
`a_standing_elbow_loaded_in_spells_after_its_ease_has_the_ease_undone`); not yet on a lamp.

### The strain guard (#4390, #4501)

Always on in the product's body (#4899, after lamp-52e6's runs on #4501;
`Limits::strain_guard`):

- **A long strain sits it down.** A standing shoulder or elbow over
  `--arm-strain-load` (450) for `--arm-strain-seconds` (30) in a row sends
  the lamp back down as the load bound does, its retreat
  `elbow_pitch strained: load 500 too long`. Healthy servos stand at 100 to
  220 (lamp-4ace's new elbow, lamp-cb94); the faulty one sat at 557 to 586,
  under the 600 cap that the load bound sits just below. While it rests from
  it, its health says `the elbow strained: it read a load of 500 too long
  while standing, and the lamp sat down to rest` (`Glimpse::strained`).
- **A stand that never lifted is said at once.** The first sit-down of the
  kind above (#4390) is said in the journal once and on its health, `the
  elbow pushed as hard as it may and didn't move` (`Glimpse::unlifted`),
  without waiting for two long rests. Its folded arm is let go as above.
- **Heat caught early.** A joint 8 °C warmer within 5 min
  (`StrainGuard::CLIMB`, `CLIMB_WINDOW`; looked at every 10 s), while
  still under 55, is a warning, `elbow is warming fast: from 42 to 50
  within 5 min, and it is said warm at 55` (`Glimpse::warming`). It moves
  nothing; at 55 the warm warning takes over.
- **Seated, not looping.** A second hot or strained sit-down within an hour
  (`StrainGuard::SEAT_WINDOW`; a strained one is a long strain or one that
  never lifted, not the load bound's quick one) seats the lamp: it stands
  for nothing, its folded arm is let go once down, the journal says so once,
  and its health holds one warning, `seated: the elbow retreated twice in an
  hour (strained); hold its head a second, or run a health check, to let it
  stand again` (`Glimpse::seated`). A head pad or the primary button held
  a second (`first_stand::Touches`, read from `controls/touch_state`'s head
  and primary sources: the product's head pads are never in
  `controls/state`, whose `head_active` needs the pins' `legacy_head`), a
  self-test started since it was seated
  (`robot/selftest`'s `started`), or a restart lets it stand again
  (`src/unseat_in.rs`). This takes the place of the three-in-half-an-hour
  long rest and of the two long rests' give-up, which do not happen with
  the guard on. A seated lamp is said seated on its health before any warm
  joint (#7281).
- **A hot seat stands again once cool** (the seat's cooling, #7281;
  `StrainGuard::cools`). A seat for heat ends by
  itself once the joint that seated it has read under 50 °C
  (`StrainGuard::COOL`, `bus_out::WARM` less 5: 19 under the 69 it sits
  down at, over a healthy standing elbow's 46 to 49 on lamp-4ace and
  lamp-52e6) for 5 min back to back (`StrainGuard::COOL_FOR`, the
  `CLIMB_WINDOW`); a held or missing read starts the count again. The
  journal says `elbow_pitch read under 50 for 5 min: stands again by
  itself`, and the hour's sit-downs are kept. Only once an hour: a hot seat
  within `SEAT_WINDOW` of standing by itself, and any strained seat, wait
  for a person or a health check as above, so a servo is never cycled hot.
  A touch still lifts any seat at once. While a seat will end by itself its
  health says `seated: the elbow sat down hot twice in an hour; it stands
  again by itself once it reads under 50 for 5 min, or when its head is
  held a second` (`Glimpse::seat_rests`).
- **A seat says one line** (the seat's cooling, `src/seat_say.rs`).
  As a seat begins, pai-body asks the voice's say service
  (`/run/pai-say/say.sock`, `"exact": true`, the first stand's way) for
  one fixed line, said in the owner's language (`language::FIXED_LINES`):
  "I'm a bit warm, so I'll rest a little while." only when it will stand by
  itself, and "I need a rest. Hold my head a second when you'd like me
  up." otherwise. Never in the quiet hours (`pai_local_time::quiet_hours`),
  where the seated pose says it; the say service refuses it while muted or
  paused. Asked on a thread of its own, so the body's step never waits;
  the outcome goes to the journal. Nothing more is said until it stands.
- **Each sit-down says why** (#7281). The journal says `sat down: {why}`
  (e.g. `elbow_pitch at 69 degrees`) as it happens, not only in the exit
  report, and the fold line says `it sat down hot` when one was for heat.
- **A rest ends folded (the rest's cooling, #7344;
  `StrainGuard::rest_cools`).** Without it a lamp sat down for
  any reason above stands again once its minute is over if a window is
  still open: the talk's `--awake-seconds`, a face in front of it, or
  pai-control's lease renewing it (Sixth's trace: talk at 0 s, a shoulder
  load at 30 s, up again at about 91 s with nobody asking). On, every
  sit-down that does not seat it rests folded until a person asks it up
  once its minute is over (`Glimpse::rest_waits`): a new line (the voice
  listening again after it was not, or its name heard), a tap's wake, a
  head pad or the button held a second or a self-test started (as for a
  seat, `src/unseat_in.rs`), or a gesture asked under pai-control's lease.
  A window still open, someone in front of it and a lease only held are
  never an ask, and an ask inside the minute is spent. One that sat down
  hot first cools: the joint that sat it down reads under 50
  (`StrainGuard::COOL`) for 5 min back to back (`StrainGuard::COOL_FOR`, a
  held or missing read starts the count again), the measure #7306's hot
  seat uses, and only an ask after that stands it. Its health says so from
  the sit-down on, before a warm joint: `resting: the elbow sat down hot;
  it stays folded until it reads under 50 for 5 min, and then someone
  speaks to it, holds its head a second or runs a health check`, or for a
  load, tracking or long strain `resting: the shoulder sat down for a
  strain; it stays folded until someone speaks to it, holds its head a
  second or runs a health check`. The journal says the sit-down's rest, the
  cooling and the ask that ends it. A second hot or strained sit-down
  within the hour still seats it, as above. Nothing is said aloud at the
  sit-down.
- **The day's peaks are kept.** Each joint's highest load and temperature
  in each local day go to `/var/lib/pai-body/peaks/YYYY-MM-DD.json`
  (`{"day":…,"joints":{"elbow":{"load":…,"temperature":…},…}}`,
  `src/peaks.rs`), written whole at most every 5 min and only when a peak
  rose; a body started again the same day goes on from the file. Files past
  30 days are removed. The product unit has `StateDirectory=pai-body`. A
  failure to write is said once in the journal, and the body goes on.

Shown by tests only (`a_long_strain_twice_in_an_hour_seats_the_lamp_until_a_person_lets_it_stand`,
`without_the_strain_guard_a_load_under_the_bound_never_sits_it_down`,
`under_the_strain_guard_an_elbow_that_cannot_lift_is_said_at_once_and_seats_on_the_second_try`,
`a_joint_warming_eight_degrees_in_five_minutes_is_said_before_it_is_warm`,
the peaks' and the unseat reader's own;
`a_lamp_folded_for_a_strain_stays_down_on_an_old_talk_window_until_a_new_line`,
`a_lamp_folded_for_a_strain_under_a_held_lease_stays_down`,
`a_lamp_folded_for_a_strain_with_someone_in_front_of_it_stays_down`,
`a_lamp_folded_hot_stays_down_until_cool_and_then_a_new_line` for #7344);
not yet on a lamp.

The pose lamp-4ace is given is the old runtime's idle pose
(`crates/body/recordings/idle.csv`, first frame): head pitch 1,772, shoulder 2,657,
elbow 2,602, with this lamp's own roll and yaw. Its folded arm reads 2,048
and 2,047. On 2026-10-09 the old runtime saved a pose of this lamp with the
shoulder at 2,658 and the elbow at 2,650, so it has stood there; nothing
else about the pose has been checked on this unit, and the old runtime
reached it by moving all five joints together over five seconds.

### Someone at the lamp: it stays up for them, and stays alive (presence, #7301)

Without it a lamp folds 90 s after the last talk and then only breathes,
which reads as switched off with a person still at the desk. So
the body reads `room/presence` ([presence.md](presence.md)) at most once a
second (`presence_in.rs`):

- **Someone there.** A fresh value (said within its 3 s) that says
  someone, or nobody for under 120 s (`presence_in::GRACE_S`, someone
  reading face down). Anything else is nobody: an old value, the camera
  closed (nothing is said), a pause or a hand's sleep (`Asked::PAUSED`,
  `Asked::ASLEEP`). Off: nobody, always.
- **It stays up for them.** A lamp that is up keeps its `--awake-seconds`
  window open while someone is there, as the lease does. It never stands a
  folded lamp: an arrival alone raises nothing. Bounded:
  - by time: no more than 15 minutes (`QUIET_STAND`) after the last talk,
    call or arrival. Then it folds calmly at the window's end with the
    person still there, and stands again when spoken to or called;
  - by heat: not once the shoulder or the elbow reads 55 (`bus_out::WARM`),
    so it folds before the strain guard's hot sit-down at 69;
  - never through a fold of its own: a lamp resting after a load, heat or
    tracking retreat, unplugged, unable to lift or seated (#4501) is not
    kept up, and the window presence last gave it ends then, so it does not
    stand again when that rest is over (Sixth's P1 on #7313). A window from
    talk, a call or a gesture is kept as without the switch.

  Someone who leaves: folded about 120 s + 90 s after the last face or
  voice.
- **Alive while it stands.** Shifts at rest come every 20 to 60 s (`idle::
  ALIVE_GAP_LEAST`, `ALIVE_GAP_MOST`) instead of 40 s to 3 min, and a sixth
  move joins them: `settle`, the arm sagging toward its fold (table in
  "Shifts at rest" below). In every shift the arm only sags: each offset
  is taken toward the fold whatever its sign, scaled by the level's
  `idle_size`, and cut into the way between the fold and the stand, as a
  holder's pose is (`idle::sag`). The head's offsets are unchanged.
- **Livelier after talk or an arrival.** For 2 minutes after either
  (`LIVELY_FOR`) the shifts' waits and size are those of the owner's
  energy level + 2, for the next 2 of level + 1, then the owner's own (at
  most 5). Only the waits and the sag; never the speed or the stand. These
  minutes are presence's own, not the energy level's: they come at the
  owner's level 1 too.

At the product's level 1, after a talk:

| minutes after | as level | wait between shifts | arm sag x |
|---|---|---|---|
| 0 to 2 | 3 | 14 to 42 s | 1.1 |
| 2 to 4 | 2 | 17 to 51 s | 1.05 |
| after 4 | 1 | 20 to 60 s | 1.0 |

At level 5 the waits are 10 to 30 s and the sag 1.2 times. The settle
moves the head about 15 to 20 mm (estimated from lamp-4ace's link lengths,
not measured on lamp-52e6): about 1 degree of view at 1 m, against the
breath's 3 mm. It moves at most about 35 counts a second at level 1
(about 39 at level 5's 1.2 times), against the pose's 300, to stay quiet.

Rule 8: posture, as a breath let out. The base never turns and nothing
sweeps; the timing is irregular and the same move seldom comes twice.

Tests on the host only (`body/tests.rs`, `idle.rs`, `presence_in.rs`); the
ROW on lamp-52e6 is to come (#7301).

### How lively it moves: the energy level (#6893)

Body, Expression, Skills and Voice all follow it (lamp-52e6, row-6893h, 15 Nov, level 5 PASS, #6893). The body reads the character's
energy level, 1 to 5, from `character/energy` (`{"level": 1..5, "chosen": bool}`) at most once a second
(`energy_in.rs`). A level outside 1 to 5 or a message that does not read is not taken; a publisher gone
keeps the last level, not 1. A new level is taken once the lamp is settled: no gesture playing or
waiting, the head still (every joint under 1 count a second, so a turn keeps the pace it began with) or,
after `LEVEL_PATIENCE` 2 s of waiting, no head joint faster than the new level lets it go (a glance or
talk moving the head slower then no longer holds it), the stand not rising or folding. A shift at rest found playing does not keep it waiting: it is
eased to rest as a hand's yield eases a gesture (`easing_out`), but no joint faster than the clip's own
pace or than it was moving, the ease stretched past 0.7 s as needed (`settle`'s 54-count sag about
2.5 s, `look_up` about 1.3 s), so it only slows. A shift or an idle-priority gesture waiting (Expression's
`lively`) is dropped, and no shift begins while a level waits, so the level is taken within 5 s of the
send, energy_in's 1 s read included. A gesture asked of it (a skill, a
nod while talking, a turn to a voice) is never cut for a level; the level waits for its end (#7749).
Off, the body never reads it and runs at level 1. Level 1 is today exactly:
the limits and the stand pace the unit gives (`Limits::at(1)` returns them unchanged, a test pins it
against `deploy/product/pai-body.service`). Levels 2 to 5 (`energy.rs` `TABLE`) only go livelier, never
under what the unit gives:

| level | pose speed, counts/s (acceleration 6x) | stand and fold, s | idle wait x | idle size x |
|---|---|---|---|---|
| 1 | the unit's (300) | the unit's (6) | 1.0 (40 to 180 s; 20 to 60 s under presence) | 1.0 |
| 2 | 425 | 5.5 | 0.85 | 1.05 |
| 3 | 550 | 5 | 0.7 | 1.1 |
| 4 | 675 | 4.5 | 0.6 | 1.15 |
| 5 | 800 | 4 | 0.5 (20 to 90 s; 10 to 30 s) | 1.2 |

The idle size scales a shift's arm sag, and only under presence
("Someone at the lamp" above), which also makes the waits livelier for a
few minutes after talk or an arrival.

The idle wait is only the wait between shifts at rest (`Idler::share`). The awake time, the fold
`--awake-seconds` after the last mood, face or gesture, is the unit's at every level: a livelier lamp
never sits down sooner (#7314, `at_every_level_the_lamp_folds_no_sooner_than_at_level_one`).

A new level is taken only once the lamp is settled: no gesture playing or waiting, the pose's filter
still (every joint under 1 count a second), or after `LEVEL_PATIENCE` 2 s no joint faster than the new
level's pace, and the arm not rising or folding, so a speed cap never drops under a joint still moving.
At the 2 s mark nothing is cut or eased: a turn still going speeds up to the new pace, slewed as any
change of speed. On the host, a 480-count turn of the base lands in 1.12 s at level 5 and
1.92 s at level 1. Every other bound (strain, load, tip, reach, the servo's own speed) is untouched.
The same level also sets the head's roll standing, a lean toward a listener and the size of a nod
while it speaks (`energy.rs` `TABLE`):

| level | head roll standing, counts | listening lean, shoulder/elbow | nod x |
|---|---|---|---|
| 1 | the unit's (`--stand-roll`, none in the product) | none | 1.0 |
| 2 | the unit's | none | 1.1 |
| 3 | 106 | -10/-15 | 1.2 |
| 4 | 153 | -20/-25 | 1.3 |
| 5 | 200 | -25/-30 | 1.4 |

- **Roll.** `Limits::at` raises `stand_roll` to the level's, never under the unit's. It is the head's
  roll reach once stood, so it widens the moods' bounds (listening tilts 0.85 of it, about 170 counts
  at level 5), a holder's pose and its glance, gestures (a clip's roll is laid over the pose instead of
  dropped once `stand_roll` passes `roll`, played under the servo's speed by the stretch below) and the
  tilting shifts at rest. Tilting stood up needs a stand: a body started without `--stand` keeps the
  roll it was given at every level and says so once in the journal; it starts as ever. The roll's goal
  moves no faster than `ROLL_SPEED` (300 counts a second, acceleration 6x; `Limits::for_roll`) at any
  level, never under the unit's speed, while the rest of the pose takes the level's: at 800 a listening
  tilt that swapped sides (about 340 counts) left the servo about 95 counts behind at a load of about
  210, and the head met resistance on its roll 1 and 3 times in two level-5 windows against 0 at level 1
  (lamp-52e6, row-6893g, 15 Nov).
  Levels 1, 3 and 5 are evenly spaced in the standing head's swing: listening tilts 0.85 of the
  roll reach to alternating sides, 2 x 0.85 x `stand_roll` peak to peak, so at 120 counts level 3 swung
  204 counts, 17.9 degrees, against 7.7 at level 1 and 23.9 at level 5 (lamp-52e6, row-7153L2, 16 Nov).
  Level 3 is 106 counts, about 15.8 degrees, the midpoint; level 4 is 153, midway between 3 and 5
  (#7314, `level_three_swings_midway_between_one_and_five`).
- **Nod.** Speaking, what Expression asks of the head (its nods as speech pauses) is scaled by the
  level's share before `EXPRESSION_REACH` cuts it, so a nod never goes past that reach (60 counts of
  pitch): on the host Expression's 30 counts nod 30 at level 1 and 42 at level 5.
- **Listening lean (#6891).** `mood_lean(mood, level)`: speaking and reading lean `LEAN` at every level
  (as above); listening leans the level's own, eased in as the speaking lean is, and from one to the
  other at the same pace. Not for its name alone (`--look-at-name`), and let go while a hand on the
  lamp is given way to; a strain sits it down as ever, and V1's anti-tip rule cuts any lean back past
  its line (on the host, a stand at the line keeps the arm where level 1 has it).

How often clips start of themselves per level is `energy.rs` `GESTURE`, read under the same switch by
the voice, Expression and pai-skills (each with `energy_in::EnergyIn`, the body's reader):

| level | fill (answers with no cue) | fill gap, s | pause nod gap, s | `lively` cooldown | rearm |
|---|---|---|---|---|---|
| 1 | none | - | the catalogue's (4) | as written (music sway 30 min) | as written |
| 2 | 25% | 40 | 3.75 | 20 min | as written |
| 3 | 50% | 25 | 3.5 | 15 min | as written |
| 4 | 75% | 15 | 3.25 | 10 min | none |
| 5 | every one | 8 | 3 | 6 min | none |

- **Fill.** The voice (`body_link::Cue::heard_lively`): an answer whose opening `cue_for` gives no
  gesture gets a nod, an acknowledge or a curious at the level's share, never within the gap of the
  last fill and never the last fill again. A matched cue is sent as before at every level. At level
  5 (#8153) every answer gets a clip, its own cue's or a fill, at least 8 s after the last fill:
  with an answer every 25 to 45 s about 1.3 to 2.4 a minute, plus matched cues, against V1's 2.7 to
  5.8 starts a minute by its code (an emotion clip per answer and `idle.csv` after each). At rest
  nothing is added at any level: the shifts at rest as in the first table, no clip of its own, and
  no V1-style return clip after a gesture (a lamp that fidgets alone reads as a machine).
- **Clip size and pace (#8153).** A built-in clip (`clips::ALL`) asked of the body under the switch
  is played at the level's `clip_size` and `clip_pace` (`energy::livelier`, from the level taken when
  it is asked): each joint that many times as far, held to the gesture's reach (`GESTURE_REACH`,
  220, 220, 250, 360 and 360 counts), and its frames that many times as quick, each step still
  stretched under the servo's 1,000 counts a second (`Limits::clip_ceiling`, below). The reach and
  the anti-tip check at play time see the clip as played. Level 1, a move from a file, a shift at
  rest and the call's glance are played as they are, so level 1 is today exactly.

  Level 5 is almost V1 and never past it (the lead, 21 Nov): no joint swings, peak to peak over
  all a level plays, past V1's own swing of it over all of its recording (`clips::V1_SWING`, which
  the generator writes from `crates/body/recordings`), and no safety bound is loosened for it. Each
  joint's gain is the least of the level's size; what takes the farthest frame of the stretch V2
  cut, as that level plays it, to the reach (the rest of a longer recording held at the reach);
  what swings the joint as far as V1 did (never under x1: a joint the generator's own gains already
  took past V1 keeps level 1's size, grown no further: excited's and dance_jazz's head pitch,
  confused's, dance_waltz's elbow, and the base yaw that confused and dance_jazz carry for V1's
  head roll); and the base's hold below. A level takes no more than any level above it would, so
  over the stretch V2 cut no joint swings less at a level than at the one under it
  (`energy::tests::level_five_swings_no_joint_past_v1`,
  `the_swing_over_the_cut_never_drops_below_the_level_under_it`). At level 5 V1's swing holds
  sleepy on every joint, happy's head and shoulder, excited's shoulder, dance_chill's base, and
  dance_hype's and dance_waltz's shoulder.

  | level | clip size x | clip pace x |
  |---|---|---|
  | 1 | 1.0 | 1.0 |
  | 2 | 1.15 | 1.125 |
  | 3 | 1.3 | 1.25 |
  | 4 | 1.45 | 1.375 |
  | 5 | 1.6 | 1.5 |

  Three clips are held under that size, each at the largest gain (to 0.01) that keeps it inside V1's
  anti-tip rule on the deployed lamps' stand with a margin: no frame past 21.5 mm off the axis,
  half a millimetre under the 22 mm at which a clip is refused at play time, because a mood's lean
  at play time (listening, speaking) adds to the stand pose the host check uses; and none leaning
  the lamp back past 16 mm (`energy::CLIP_SIZE_CAP`,
  `cog::every_built_in_clip_at_every_level_passes_v1s_rule`; no bound moved): greeting 1.54,
  surprised 1.27 and dance_groove 1.59 (its lean back), found on the clips as cut; sleepy (1.44)
  and excited (1.27) were held too until V1's swing held them under it at level 5, and still are at
  levels 2 to 4, which play as before #8201 (`energy::UNDER_FIVE_CAP`, "Clip length" below). On the host at level 5,
  at the length played ("Clip length" below), the clips' worst frame is 2.70 to 21.46 mm off the
  axis (greeting 21.46, scanning 21.40, excited 20.13; level 1: 2.70 to 17.99; the lowest is
  `thinking`, head only, 24 clips), so seven clips
  come within 85% of 22 mm and are said in the journal as V1 said them (`tipping.close`), and the
  farthest back is 13.40 mm (laugh). The fastest joint of 13 of the first 21 clips as cut reaches the
  servo's 1,000 counts a second (#8183's count, not made again for `listening`, `scared` and
  `thinking`; level 1: headshake alone). The ten clips not cut
  from a longer recording (the eight, `listening` and `thinking`) take 0.67 to 0.70 of their
  level-1 time as the step lengths give it (headshake 1.00 by its step, 1.02 as played, below); the
  others play all of their recording at level 5 ("Clip length" below).

  The base (base yaw) carries the lamp's weight, so a level never asks it to change speed from one
  step to the next harder than level 1 already asks of it in some clip: `energy::BASE_BEND`, 7,690
  counts a second a second (headshake's 7,689.4, rounded up). On lamp-52e6 'curious' at x1.6 and
  x1.5 asked the base for about 11,200 and the base rang for half a second (row-8155b, 21 Nov).
  `energy::sized` first plays such a clip at a slower step, never slower than its own, and where even
  its own pace would ask more, keeps the base at the clip's own size while the head and arm still
  grow (headshake, dance_chill). At level 5, 17 clips play at the full x1.5 step; headshake,
  acknowledge, curious, dance_chill, dance_hype, dance_waltz and listening at a slower one, headshake and
  dance_hype at their own (headshake 1.02 of its level-1 time, the larger head stretched under the
  servo's speed; dance_hype all of its recording, 15.97 s). The bend is measured as the clip is played, each step at its
  own time once the servo's speed has stretched it, so a step stretched next to one that is not
  counts as it is (`energy::tests::no_level_bends_the_base_harder_than_level_one_does`, the slowed
  list in `level_five_plays_clips_bigger_and_quicker_never_past_the_reach_or_the_servo`).

  Level 5 against V1 (#6893's bar), peak to peak in counts over all of V1's `excited.csv` and
  `happy_wiggle.csv`, which level 5 plays (`energy::tests::level_five_sizes_excited_and_happy_against_v1`:
  none past V1 but where level 1's own gain is, none under 0.75 of V1 but a known gap):

  | clip | joint | V1 | level 5 | share | held by |
  |---|---|---|---|---|---|
  | excited | head pitch | 154 | 207 | 1.34 | over V1: level 1's own gain, 1.35 of V1, not grown |
  | excited | shoulder | 337 | 337 | 1.00 | V1 |
  | excited | elbow | 676 | 450 | 0.67 | the reach, 360 |
  | happy | head pitch | 314 | 314 | 1.00 | V1 |
  | happy | base yaw | 697 | 246 | 0.35 | x1.6 of a base cut to 0.22 of V1 |
  | happy | shoulder | 228 | 228 | 1.00 | V1 |
  | happy | elbow | 627 | 488 | 0.78 | |

  **Where V1 stays out of reach, and why.** V1 played its recordings at their recorded speed with
  no servo ceiling: its emotion clips peak at a median of about 2,000 counts a second (excited's
  elbow 1,579 in the stretch kept, 1,923 over the whole clip). Level 5 stops at the servo's 1,000,
  the speed the servos are written to follow (`Tuning::SERVO_SPEED_CAP`), so V1's fastest flicks
  come out slower and longer. Its size stops at the gesture's reach: happy's base yaw swung 697
  counts in V1 and swings 246 at level 5, about a third, because the reach holds yaw to 250 either
  way of the pose. Surprised stops at 1.27 because V1's own tip rule (`cog`, 22 mm, kept 0.5 mm
  clear) leaves it no room at 1.6. Closing any of these needs a servo, reach or tip bound
  raised, which #8153 does not do.
- **Clip length (#8153).** Thirteen built-in clips are a stretch V2 cut from a V1 recording (2 to
  9 s, "Gestures" below); the generator also writes all of each recording at the cut's size and
  frame time (`clips::WHOLE`, `NAME_WHOLE`, never played as it is). At level 5 such a clip plays
  all of it (`energy::longer`), taken from the first frame kept so it begins at nothing and, ended
  before the recording does, brought back to nothing over its last ten frames, never shorter than
  the clip itself, then sized and paced as above. The size, the reach, the servo's 1,000 counts a second
  and V1's tip rule are as above, none raised: a recording that would cross the tip rule (21.5 mm)
  or the lean back (16 mm) at its level-5 size is trimmed to as much as stays inside
  (`energy::WHOLE_TRIM`, found on the host by
  `cog::level_five_keeps_as_much_of_each_recording_as_v1s_rule_allows`), and every frame of every
  clip at levels 2 to 5 is checked against both
  (`cog::every_built_in_clip_at_every_level_passes_v1s_rule`; at level 5 the worst is 21.46 mm off
  the axis, greeting, and 13.40 mm back, laugh). The other eight clips are already all of
  their recording. Level 1 plays the clip itself.

  **Levels 2 to 4 play as before #8201** (the lead's call, V2 on #8153, 22 Nov 16:3x, the first
  builder's (b)): the clip itself, as long as level 1, at the level's size and pace in the table
  above, sleepy and excited held at 1.44 and 1.27 (`energy::UNDER_FIVE_CAP`), byte for byte what
  they were, except that no level moves a joint more than the level above it: where a joint would
  swing farther (peak to peak) or step faster (its largest step, counts a second) than the level
  above moves it over the stretch of the cut that level plays, that joint alone is lowered to it,
  the step kept (`energy::under_five`; `energy::tests::levels_two_to_four_play_as_before_8201_never_more_than_the_level_above`,
  which keeps the pre-#8201 builder as its reference and pins where the cap holds).

  Where the cap holds, 55 joint-levels in all (pinned in that test): there that joint moves
  no more than the level above it, so less than before #8201; every other joint of every clip
  at 2 to 4 is byte for byte as before, but the three floored below.

  | clip | joint: levels capped |
  |---|---|
  | curious | base yaw: 2, 3, 4 |
  | happy | shoulder: 2, 3, 4 |
  | caring | head pitch: 4 |
  | surprised | head pitch: 2, 3, 4; shoulder: 2, 3, 4 |
  | confused | head pitch: 2, 3, 4; base yaw: 2, 3, 4 |
  | sleepy | base yaw: 2, 3, 4; head pitch, head roll, shoulder, elbow: 3, 4 |
  | excited | shoulder: 2, 3, 4 |
  | scanning | head roll: 2, 3, 4 |
  | dance_chill | base yaw: 2 |
  | dance_hype | head pitch: 2, 3, 4; shoulder: 2, 3, 4; base yaw: 3, 4; elbow: 4 |
  | dance_waltz | base yaw: 4 |
  | dance_jazz | head pitch: 2, 3, 4; base yaw: 2, 3, 4; elbow: 3, 4 |
  | listening | shoulder: 4 |

  Four more joints are capped to exactly level 1's own, so nothing changes there: confused's
  head pitch at 4, sleepy's base yaw at 2 to 4, dance_chill's base yaw at 2 and dance_jazz's head
  pitch at 2 to 4. So is scared's base yaw at 2 to 4 (its turn is V1's head roll).

  **The floor** (V2 and the first builder on #8307, 22 Nov 20:2x; `energy::FLOOR`): where the cap
  alone would take a joint more than 10% under level 1's swing, levels 2 to 4 play level 1's own
  on that joint (the clip as it is, at the level's step). Three joints, at 2, 3 and 4, nine
  entries: caring's elbow (level 1 338 counts; the cap alone 231), dance_waltz's shoulder (48; 42,
  43, 43) and dance_waltz's elbow (307; 257). The accepted cost: level 5 (V1) moves those joints a
  little less than 2 to 4 do. The head roll is left out (`energy::UNFLOORED_ROLL`, V2 on #8307,
  23 Nov, after row-8307a): the product unit's `--reach 150,15,1,250`
  (`deploy/product/pai-body.service`) gives the roll 1 count and `stand_roll` is 0 at levels 1
  and 2, so level 1 plays about 2 counts of a clip's roll, not its frames' 309 (scanning), and a
  floor there would protect nothing; scanning's roll is capped at the level above like any other.

  On seven capped joints levels 2 to 4 sit just below level 1 as the clip's frames have it (V2's
  (A) on #8307): V1 at level 5 moves the joint less than the clip itself does, and the cap carries
  that down while level 1 stays the clip. They are curious's base yaw (level 1 142, level 2 133),
  happy's shoulder (171, 160), surprised's head pitch (190, 186), confused's head pitch (190, 178)
  and base yaw (142, 129), scanning's head roll (309, 199; the roll the floor leaves out, which
  level 1 plays at about 2 on the product unit) and dance_hype's shoulder (155, 143) (pinned in
  the same test, `BELOW_ONE`; only a joint capped at level 2 may).

  Level 5 on the host
  (`energy::level_five_plays_each_clip_for_all_of_its_v1_recording`; played seconds at the 1.5
  pace, each step stretched under the servo's speed):

  | clip | level 1, s | V1, s (rows) | level 5, s (rows) | trimmed by |
  |---|---|---|---|---|
  | acknowledge | 1.95 | 5.00 (101) | 4.37 (101) | none |
  | curious | 3.00 | 9.95 (200) | 8.36 (200) | none |
  | happy | 4.00 | 12.95 (260) | 8.94 (260) | none |
  | caring | 5.00 | 9.95 (200) | 5.62 (166) | rows 0 to 165: the tip rule |
  | surprised | 2.00 | 5.95 (120) | 4.16 (120) | none |
  | confused | 3.00 | 7.95 (160) | 5.41 (160) | none |
  | excited | 4.00 | 11.95 (240) | 8.53 (240) | none; the clip's bounce twice below level 5 |
  | scanning | 9.00 | 17.95 (360) | 11.25 (332) | rows 28 to 359: the tip rule |
  | dance_chill | 9.00 | 10.00 (201) | 8.00 (201) | none |
  | dance_groove | 8.00 | 15.95 (320) | 10.88 (320) | none |
  | dance_hype | 7.00 | 15.95 (320) | 15.97 (320) | none; at its own step, the base held |
  | dance_waltz | 9.54 | 10.00 (201) | 8.40 (201) | none |
  | dance_jazz | 9.00 | 11.95 (240) | 8.13 (240) | none |

  The time is under V1's by level 5's 1.5 pace, or less where the base holds the step (dance_hype at
  its own); the moves are all of V1's, no joint past V1's swing. A skill waits for a
  gesture's end as long as the longest level plays it in the slowest variant a clip asked for may take
  (0.8 times the pace, 1.25 times as long), `energy::longest_us`, and 3 s more. A longer clip holds
  a new energy level until it ends; a fill or a matched cue asked while it plays is dropped
  ("dropped: another gesture plays", as for any gesture: `--arbitration` is off in the product;
  only a skill's ask on the way home of a move with `hand_over_at_ms` and a long dance's second
  dance are laid over it instead, "A gesture laid over the one before it").
  A fill (nod, acknowledge, curious, the called look) gives way to any other gesture asked while
  it plays: it ends and the asked one plays, so a dance a person asked for is never dropped for a
  fill (#8640); a fill never takes the body from another gesture, nor from one waiting for a fill
  to ease out (a nod asked then is dropped and the waiting dance plays).
- **Pause nod.** Expression's pause clip waits `pause_cooldown_us`: the catalogue's cooldown at level 1,
  else the level's gap, never longer than the catalogue's and never under 3 s.
- **Music.** A skill trigger with `lively = true` (Music sway, [skills.md](skills.md)): its cooldown at
  most the level's, never longer than written; from level 4 its rearm is dropped.
- **Under pai-control's lease.** A fill, and a lively skill's gesture or move above level 1, say
  `"lively": true` on the mood socket (`Asked::lively`): the body drops it while pai-control holds it
  (`dropped: pai-control holds it`). Every other gesture is taken under the lease as before, so level 1
  is today exactly.

### Kept still for someone (`{"quiet":true}`, #7689)

The voice tells the body `{"quiet":true}` on the mood socket, a datagram of its own, as often as a mood
(every 40 ms), while its care hold holds (always on, [second-voice.md](second-voice.md), "Words of
self-harm"), and `{"quiet":false}` once when it ends. The body keeps it until `{"quiet":false}` or for
`MOOD_STALE` (1.5 s) after the last one, so a voice gone lets it go (`Asked::quiet`). While it holds:

- **No shift at rest:** the idle shifts do not begin, and no rest glance is taken from Expression.
- **What is under way ends:** as it begins, a gesture playing or waiting to begin (but a plain nod),
  whoever asked it, ends eased out, said `held`.
- **A plain nod only:** every other gesture, a lively one (a nod too), a skill's, and a paired computer's
  or an app's from pai-control, is dropped and said `held` (`body::QUIET_HELD`), which pai-control
  passes to its asker as the why. Nothing says why.
- **pai-control's lease stands back** as in a conversation: `{"lease":"suspended","why":"conversation"}`,
  so a holder's look, pose and limp wait.
- **The face is still followed** whenever the lamp listens or speaks, as before.

Only the voice sends it. The socket lets in root and the five units named in
[Who may ask: `senders`](#who-may-ask-senders-goal-9), and none of them passes a skill's or an app's
words through as a datagram. The bridge, in whose cgroup every app program runs, is let in for a
mood and a named gesture, so an app can reach the socket through it; it has no path that sends this
one. Expression's small
offsets (the head's breath) go on; only its rest glances stop.
A body built before it drops the datagram (`not a mood or a gesture this body has`) and keeps the mood.
A mood datagram with `quiet` in it is refused whole, as any unknown field is.

### A stand asked by voice

A person can ask the lamp lower ("get lower",
"sit down") and back ("back to normal") (#4135). The ask arrives as a share of
the lamp's own stand on `body/stand_asked` (`pai_msgs::StandAsked`, kept
like `robot/pause` until the next ask or until the bus is made again at power-up).
pai-body reads it at most once a second (`stand_in.rs`) and takes it in place
of `--stand-share` for as long as it is kept, never above it: a lamp brought up with `--stand-share 30` stands at most at 30 % whatever is asked (the Reviewer-lead's P2 on #4278), and a bus read that fails keeps the last share read. Anyone the lamp hears may ask, a TV included; an ask only ever lowers the lamp within its own stand, and stays until the next one or power-up. The core skill Pose
(`skills/pose`, its tool `set_pose`) publishes it through pai-skills' `stand`
step: 100 for normal, 60 for lower, 30 for sit ([skills.md](skills.md),
`do.stand`); on since lamp-52e6's run of 29 Oct.
Asked taller than its usual height, the lamp says so in words and
calls nothing:

- The arm goes there at the stand's own pace (the same spring as rising),
  and stays there through moods and conversations. The head follows its
  usual share of the way (`head_share`), so at 30 % the head is still beside
  its folded pose.
- Every share lies on the way the lamp already rises, from `--folded-arm` to
  `--stand`, so the tipping guard (`cog`, 16 mm held and 22 mm moving)
  bounds it as it bounds rising. No new pose needs its own proof, and none
  goes past the stand as made: "taller" than 100 % is never asked.
- A share is 1 to 100. Never 0: a lamp that folds is resting, and a lamp
  asked low is still awake and still looks at people. Anything else kept on
  the topic, or nothing, is the stand as made.
- A lamp below its full stand makes no gesture. Gestures are made for a lamp
  upright at its full height, as before; the gesture is dropped and said.
- Rest, sleep, a pause and leaving fold it as before. When it stands again,
  it goes back to the share still kept.

## Gaze and mood command topics

The body also accepts two streams of targets on the bus. Existing callers
still use their sockets. Publishers use version 1, kind `latest`, JSON
up to 512 bytes and a 250 ms lifespan. The body rejects an absent, zero
or longer lifespan. Intake accepts ages from zero through the declared
lifetime inclusive. With 250 ms declared, 250 ms passes and 251 ms fails.
There is no 50 ms bus grace here. A same-boot stamp uses monotonic time,
another boot is refused, and a header without a shared clock uses wall time.
The declarations are
`pai_body::gaze::Seen::declaration()` and
`pai_body::targets::MoodCommand::declaration()`.

| Topic and type | Example | Effect |
|---|---|---|
| `body/gaze_command` · `pai_msgs/BodyGazeCommand` | `{"face":{"x":0.25,"y":-0.5,"size":0.2,"turned":0.0}}` | One observation for the existing gaze filter. Send `{"face":null}` for no face. Subscribed only with the gaze socket configured; pai-skills sends a skill's `look_at` here when it runs as `pai-skills.service` as `pai` (the one sender pai-body can name; on the gaze socket elsewhere), and reads pai-body's own live subscriber (socket named `body`, `pai_body::ask::SOURCE`) as a measured gaze; a tap, a recording or the bridge does not count (#10709). |
| `body/mood_command` · `pai_msgs/BodyMoodCommand` | `{"mood":"reading","level":0,"toward":-0.5}` | `resting`, `listening`, `thinking`, `speaking` or `reading`, level 0–255. Only reading uses an optional horizontal target in −1 to 1. |

The body checks each datagram's kernel credentials against both the systemd
unit and its user. Gaze accepts pai-eyes and pai-skills as `pai`.
Mood accepts pai-voice as `root` and pai-skills as `pai`. Control and
Addons send moves or gestures on the socket, outside these target streams.
While Connect SDK is on (the default after setup), the bridge (pai-bridge.service as `pai`)
can publish both, using the same type and lifetime even on the first send.
A claimed source alone grants nothing. An unknown sender or unavailable
credential check leaves the command sockets working. Checked subscriptions
never read retained files.

Each 20 ms step
takes the newest valid target from each bounded drain (up to 32 messages per
topic: what is already queued is read whatever the clock says, so a preempted
step does not act on an older target, and a 500 µs deadline bounds only the
look for what arrived meanwhile), then reads the sockets. The socket wins
a same-step tie and reading retains its usual priority. A topic failure
leaves the other inputs available. Gestures, whole moves and quiet holds
remain socket commands. The body lease remains a separate lock. All
motion still goes through the body's readiness and movement checks.
See [Vietnamese](vi/body-commands_vi.md).

## Looking at a face

Not yet run on a lamp. This is what the code does against simulated servos
and a simulated camera.

With `--gaze-socket PATH` and `--gaze YAW,PITCH` the body takes where a face
is from `pai-eyes` ([eyes.md](eyes.md)) on that socket: one datagram a look,
`{"face":{"x":..,"y":..,"size":..,"turned":..}}` or `{"face":null}`. Anything
else is ignored, and only the newest waiting counts. With that socket it also
takes `body/gaze_command` (pai-eyes, pai-skills or pai-bridge, named by the
kernel), where a skill's look comes on a lamp (#10709).

The eyes normally send the largest near face. During an answer they send
the one face seen asking, if the speaking evidence identifies exactly one.
When that face leaves view, the body holds its aim
([eyes.md](eyes.md), "Turning to the one it answers").

A skill's look (`pai-skills`, "look at the face") comes on the same socket
in the same shape, and the body cannot tell it from the eyes' own: it is
taken or dropped by the same rules, and a look alone never stands a folded
lamp up. A face across the room is not a reason to get up; being spoken to,
somebody sitting in front of it for a second, or a gesture asked is. When
whether a face in view is looked at changes, the journal says so once, with
why (paused, asleep, folded or folding, neither listening nor speaking), and the
face line every five seconds says it too:

```text
pai-body: step N a face is not looked at: folded or folding
pai-body: step N a face is looked at
```

The camera is in the head, so turning toward a face moves the picture too.
The gaze (`src/gaze.rs`) therefore works in small corrections with stillness
between them:

- A sight counts only if no joint has been asked to move for 0.4 s and the
  lamp is not folded or folding. A picture taken while the head moved shows
  where the face was.
- The head turns only while the lamp is listening or speaking. Sights are
  also taken while it rests or thinks, so when it begins to listen it turns
  at once from what it already saw, with the listening pose, if the newest
  sight is no older than 1.5 s. Until 2026-12-15 it took three new sights
  after the pose had settled. Not yet run on a lamp.
- It lets go 2.5 s after the lamp last listened, thought or spoke, even with
  the face still in view: the offset goes back at 60 counts a second, so a
  person who sits there quietly is not stared at. Not yet run on a lamp.
- After three such sights in a row with a face in them it takes the middle
  one, across and down separately (their mean until 2026-10-13, when one
  stray face at the corner of a picture moved lamp-4ace's head).
  A face within 0.15 of the middle across and 0.20 down is being looked at
  already. While the lamp speaks those are 0.35 and 0.40, since its head
  should be still then for its microphone.
- Otherwise it adds 70% of what would bring the face to the middle to an
  offset of base yaw and head pitch: `--gaze` says how many counts of each
  bring a face from the right edge, and from the bottom edge, to the middle,
  and their signs say which way each joint moves the picture. Under the whole
  amount on purpose: a number set too high still settles.
- The offset is added to what the mood wants and goes through the same
  window, speed and load rules as every gesture. It is bounded by
  `--gaze-reach` (250 and 120 counts without it), and sideways that may be
  wider than the reach of the poses: the head turns further to a person
  than it does to think. On lamp-4ace on 2026-10-13 people standing at the
  lamp were further round than the 250 counts (22 degrees) it could then
  turn, the face staying at 0.44 to 0.75 of the half-picture off centre.
  The old runtime's recorded moves turn the base 42 degrees either way, and
  the gaze may now be given up to 500 counts (44 degrees). Then it waits to
  be still again.
- It never searches. With no face in the picture nothing is added, and when
  none has been seen for six seconds, or the lamp folds down, the offset goes
  back to nothing at 60 counts a second.

So a person who shifts in their chair is followed in a second or two, in one
or two moves; the look away to think, and back, happens as before, and the
head returns to where the face was.

The two numbers of `--gaze` have to be found on the lamp: nothing here knows
how wide its camera sees or which way its joints turn the picture. The old
runtime's own notes give its camera anything from 60 to 123 degrees across.

Found on lamp-4ace on 2026-10-13, standing, by telling the body a face was to
one side (a small script sending the eyes' datagram, no camera involved) and
comparing one frame taken by hand before and after: 250 counts more of base
yaw moved the scene 110 of the picture's 320 pixels of half-width to the
left, and 120 counts more of head pitch moved it 52 of 240 pixels of
half-height up. So a half-picture is worth 727 counts of yaw and 553 of
pitch, both positive, near the middle of a lens that sees about 128 degrees
across: `--gaze 727,553`. The body made the two corrections asked of it
(160 and then to its reach of 250) and held. No face was in front of the
lamp for any of this: its eyes have looked at an empty office for several
minutes without reporting one, and found one in a photo file on the lamp's
own processor in 50 ms.

The same day, with a photo of a face filling the screen of the computer the
lamp stands in front of: its eyes reported the face in 66 of 66 looks, an
eighth of the picture high. With the gaze first pushed 250 counts aside
the face was at -0.27 across; the next time the lamp listened the gaze went
to 113 (250 less 0.27 of 727 times 0.7) and the face to -0.11, inside what
counts as looked at. It has not yet been seen with a living person in front
of it.

### A lamp whose gaze is not measured (#8344)

The product unit passes `--gaze-socket` and `--gaze-reach` but no `--gaze`:
that is measured with a face, `pai-body-measure` does not write it, and it
is not a factory step. With gaze off a person who calls such a lamp from a
side desk is in the picture and never turned to (#8343, #8344), so a lamp
started with `--gaze-socket` and no
`--gaze` looks with the product camera's turn, `760,555`
(`gaze::PRODUCT_TURN`), and says so in its first lines:

```text
pai-body: gaze on the product's --gaze 760,555: this lamp's own is not measured
```

The four lamps measured with a face gave three distinct settings, lamp-4ace
727,553, lamp-fc4b 755,555, lamp-52e6 and lamp-06c1 782,557, all the same
camera (`--usb 01da:5875`), within about 4% of each other. A gain a few
percent off still settles, since each correction takes 70% of what it sees.
A `--gaze` in the lamp's `lamp.env` always wins. Nothing else changes: the
same stillness, sights, reach and no search, so a called lamp with nobody in
view still makes only the small glance of "Turning to a call" and lets it
go. Test: `an_unmeasured_lamp_looks_with_the_products_gaze`.
Its row on lamp-52e6 runs it with the lamp's own `--gaze` taken out by a
drop-in.

## Turning to a call

With `--look-at-name on` the body reads `name/heard` on the bus
([name.md](name.md)): the lamp's name, heard, subscribed to as `body`
whether or not `PAI_BUS` is on; a bus it cannot use is said once in its
log and no call is taken. On unless given `off` (the product passes
`--look-at-name on`); off, a call changes nothing the body writes (test
`without_the_switch_a_called_lamp_writes_exactly_as_one_never_called`).

- A hearing whose name began more than 1.5 s before it arrived is not a call.
  One while the voice says it speaks is not either, and nor is one within
  ten seconds of the last call taken.
- A call is taken as being spoken to for two seconds: a folded lamp rises,
  the head takes its listening pose, and the gaze turns it to a face it sees
  at once (above, "Looking at a face"), as when it is listened to; the
  voice's own listening carries on from there if the person goes on. A lamp
  that is folded looks at nobody until it stands.
- With no face in the last look, the lamp glances once it stands: the base
  turns about 60 counts (five degrees) to one side and the other and back,
  in a second (`clips::CALLED`). It waits as long as rising takes; a face
  seen before or during it ends it, and the gaze has them. It takes the place
  of a shift at rest, never of another gesture.
- It never searches: one glance, then it lets it go.
- The body accepts a valid name signal up to 1.5 seconds old on its next
  20 ms control step. It does not wait for the voice service to start listening.
  A false detection can therefore trigger a glance even without a follow-up.

On lamp-52e6 on 2026-10-14, with calls published by hand and nobody in view
([verification](verification/look-at-name-lamp-52e6-20261014/)): standing,
the base began its glance 135 to 204 ms after the call and reached about
3.5 degrees one way and 5 the other; folded, the lamp rose at once and
glanced 6.8 s later, once up. Said aloud from a Mac beside it, with
`pai-name` running, the voice had already gone to listening (and lifted
the head) 0.45 s into the line; the name was heard 0.55 to 0.95 s after
"Hey Lamp" ended, in four lines of six, and each time the base began its
glance 83 to 135 ms later. A call with somebody in view has not been seen
on a lamp.

## Leaning toward the person while it speaks

For #933. From the front, where the person sits, the head is a disc facing
them: a few degrees of pitch or roll cannot be seen (lamp-4ace,
2026-10-16). What reads is the base turning and the arm leaning. So a
lamp standing at its full height leans toward the person while it speaks:
the shoulder and the elbow come `LEAN` = 45 and 60 counts (about four and
five degrees) from the pose it stands in, eased in as the answer starts
and eased out as it ends. On by default; there is no flag.

- **Which way.** Down on both, the way V1's nod (`nod.csv`) takes them as
  the head dips toward the person.
- **How far.** That nod goes to 77 and 120 counts and keeps the lamp's
  weight inside V1's `motion.max_cog_offset_mm` (22 mm). About half of each
  moves the centre of gravity a few millimetres, whichever way the shared
  calibration has the joints (worked out with V1's
  `hal/drivers/motors/recording_stability.py` on `robots/lamp/urdf`).
- **How fast.** At least 1.5 s each way with an eased start and end, and
  longer if the elbow would otherwise go faster than the pose follows at
  (`--speed`): at 120 that is under 60 counts a second at its fastest.
- **When not.** Not while the lamp rises or folds, not while a gesture
  plays (the gesture moves the arm itself; the lean eases out and back in
  after), and not after it slumped. While the wire fails the lean is kept as
  it stands, a held place too: nothing new, and nothing dropped and taken
  again once the wire answers
  (`a_wire_failing_mid_lean_keeps_the_lean_as_it_stands`). Every arm check stays as it was: its load bound, its tracking, its warmth, and
  `--limp` with its protection for the arm during a rest.
- **A hand on the arm.** Under `--give-way`, a shoulder or an elbow that
  stops pushing against a hand is held where the hand has it. While the
  lamp wants to lean and the hand still reads on that joint (a load over
  its stall bound), the lean stays exactly where it was, neither in nor
  out, so the lamp does not lean into the hand again. The hold is taken
  into the lean once the lean eases out (the answer over, a gesture,
  folding), or once the lean is wanted and nothing reads on the joint any
  more, including a hold made before the answer. From then on the joint
  goes from where it was held toward where the lean wants it. That place
  is kept as an offset from the pose, so it folds with the rest of the
  arm. It moves no more than the lean's own step, and not at all toward a
  hand that still reads on it, except once the lamp is leaving: no stall
  check runs then, so a hand keeps nothing and the arm folds to its folded
  pose. So no goal jumps back into the lean, none
  goes past the held place toward a hand that is there, and a hand that
  has gone does not keep the next answer from leaning
  (`an_arm_held_while_it_speaks_is_not_leaned_into_again`,
  `a_lean_eases_out_from_where_a_hand_held_it`,
  `a_lean_eases_out_from_a_hand_still_there_after_the_answer`,
  `a_hand_letting_go_mid_ease_out_leaves_no_jump`,
  `a_held_shoulder_eases_out_as_an_elbow_does`,
  `a_held_lean_folds_with_the_arm_without_a_jump`,
  `a_hand_gone_does_not_keep_the_next_answer_from_leaning`,
  `a_hold_from_before_the_answer_does_not_keep_it_from_leaning`,
  `a_hand_on_the_elbow_does_not_take_the_fold_past_its_pose`). In
  #1010's reviews the held place was first kept by the hold alone, which
  let go 20 counts into the ease-out and jumped 40 counts back into the
  hand. Then it was kept as a fixed count, which stayed put through a fold
  and jumped 134–156 counts at the end, and was held again with no hand
  there, so the next answer did not lean.

With Expression on, a turn of the base that it asks while the lamp speaks,
a sway between sentences, is taken as any other turn it asks: within 70
counts, around the turn the pose already wants, at the speed the pose
follows at, and not for a base that has met resistance (see below). The
body takes it from `base_yaw` in `expression/body`; no new field.

Against simulated servos (`a_speaking_lamp_leans_in_and_back_and_its_base_sways_for_expression`,
`a_base_that_meets_a_hand_is_not_swayed_on_by_expression`): standing at
2,650 and 2,600, speaking for six seconds, the arm reached 2,605 and 2,540
and was back at 2,650 and 2,600 within four seconds of listening again; a
turn of 52 counts asked for 1.5 s moved the base's goal 35 to 52 and back,
no goal moving more than 3 counts in a step; and a base that met
resistance as the turn was asked stayed where it gave way for the two
seconds after.

**On lamp-52e6, 2026-10-16, 11:48**, body `92634401` (this and the reading
pose below, built from `fifth/reading-pose`), with its unit's flags
unchanged, and the lamp made to answer "Lamp, can you tell me a short
story?" from a Mac beside it. Its body journal, every half second:
speaking from 11:48:28.1 to 11:48:35.2, the arm's goals went from 2,657
and 2,602 to 2,645 and 2,586 at 0.5 s, 2,612 and 2,542 at 1.5 s, and held
there; the joints read 2,609 and 2,537 by 5.5 s (the shoulder 14 to 18
counts short of its goal for the first four seconds), at loads of 24 to
84. No retreat, stall or slump. The base did not sway: Expression on that
lamp still asks its sway of the head's roll (`sway_roll`), which this
lamp's reach of one count does not take. A Mac camera beside the lamp saw
it from the side; nobody has yet judged from the front how the lean reads.

## Reading: a look down at the desk

For #933 and the Desk tutor skill (#941). A skill that wants the lamp to
read a page in front of it sends `{"mood":"reading","level":0}` to the
mood socket, and says it again at least once every 1.5 s
(`MOOD_STALE`) for as long as the lamp reads. The body then:

- **Looks down.** The head's pitch goes as far down as its bounds let it,
  which stood up is as far as it may look up (`--reach`'s first figure: 150
  counts, about 13 degrees, on lamp-52e6), from the pose it stands in. No
  more: the bounds, `--pitch-window` beside the base and the pitch floor
  are all as before, and the pose is followed at `--speed`. The eyes do not
  lift it to a face and Expression does not nod it while it reads; the
  base's turn is as in any other mood.
- **Leans forward** as it does while it speaks (`LEAN`, above), with the
  same conditions but one: a gesture does not take the lean away. A
  skill's `acknowledge` or `curious` at the page is laid over the lean,
  which is held exactly where it is while the gesture plays and goes on
  easing in after, so the lamp keeps looking at the work instead of
  pulling back for two or three seconds and leaning in again (#1260
  review, 09:19). Held, the pose V1's anti-tip rule checks the gesture
  over as it begins (the lean included) is the pose it plays over: a
  gesture that would tip over it is refused whole, as any other is, and
  each step is still cut at the lean-back bound and eased at most
  `ARM_GOAL_STEP`. Speaking, a gesture still lets the lean go: that lean
  is toward a person, and the gesture is the move made at them instead.
  The gesture's pitch is laid over the reading pitch after the bounds,
  kept only from the pitch floor and the seam, so the whole of it is
  made: `curious` lifts 58 counts above it and dips 190 below;
  `acknowledge`'s pitch only lifts (28 counts), its nod is the arm's.
- **Holds** it, and comes back to the voice's mood once the skill stops
  saying `reading`: the pose is followed back at the same speed.
- **Stands up for it** if it is folded, as for any mood but rest.
- **Turns toward a place, if asked** (#1679, "light my book"):
  `{"mood":"reading","level":0,"toward":X}`, X from -1 (the picture's left
  edge) to 1 (its right), turns the base as the gaze would turn it to a face
  seen there: 70% of X times `--gaze`'s yaw for a half-picture, within
  `--gaze-reach`'s yaw (`Gaze::toward`), added to the base's turn of the pose
  and followed at `--speed` through the same window and rules as every pose.
  Held while `reading` with it is said; a `reading` without it, or the pose
  let go, takes it away at the same speed. Nothing without `--gaze`, which
  alone says how far a place in the picture is (so Skills refuses such a
  call aloud when no body takes its look, skills.md: no pai-body subscriber on
  `body/gaze_command` on a lamp, nothing on the gaze socket elsewhere), and nothing in any other
  mood or paused. A `toward` past -1 to 1 turns nothing. The place is the
  model's, from the voice's look at the desk (Point the light,
  `skills/point-light`): the eyes find faces only. A body before this
  refuses the whole datagram, `toward` and all, so the lamp's body and its
  skills go on together. Against simulated servos
  (`a_reading_lamp_turns_toward_the_place_it_is_asked_and_back`): X = -0.5
  with a 342-count half-picture turns the base 120 counts from where plain
  reading has it, at most 3 counts a step, and back after; nothing without
  a gaze or listening; past a reach of 100, 100. Not run on a lamp.
- **Never toward a person** (#1738, "look for my keys"): a `toward` on the
  side of the picture where the eyes last saw a face, within the 6 s the
  gaze keeps a face before it lets go (`LOST_US`), is not turned to: the
  base stays where plain reading has it, the head over the desk, and the
  journal says once per refused place `not turned toward X: a face is seen
  on that side; the head stays over the desk`. A face within 0.1 of the
  middle (`FACE_SIDE`) is on neither side; a face on the other side, or
  none, changes nothing (`Gaze::face_toward`). So the search skill's "never
  looks a person over" is the body's rule, not only the model's note.
  Against simulated servos
  (`a_search_does_not_turn_toward_the_side_a_face_is_seen_on`): a face at
  -0.5 keeps a -0.5 look exactly where plain reading is; a face at 0.5, or
  none, turns it the same 120 counts. Not run on a lamp.

While a skill says `reading`, the voice's own moods on the same socket
(`resting` between turns, sent every 40 ms) do not take the pose from it,
or the two would take turns at the head every step; once it is unsaid for
1.5 s they count again. A paused lamp rests as before, reading or not.
Of the moods that reach the body within one step, a `reading` counts
even when the voice's `resting` came after it, so every `reading` a skill
sends renews the hold (`of_this_step` in `src/bin/pai-body.rs`). Before
that, on lamp-52e6 at 14:30 with `reading` every second, the lamp fell to
rest twice in ten seconds when the two met in one step. After it, body `93a64bd1` at
14:36 to 14:40, `reading` every second for 20 to 30 s, four runs: with
the voice idle, twice with a Mac asking the lamp for a story (the voice
held both answers back, a busy room), and once with a second sender
saying `speaking` every 40 ms as well: `reading` without a break each
time, ending 1.5 s after the last one.

Against simulated servos
(`a_reading_lamp_looks_down_at_the_desk_holds_it_and_comes_back`): stood
up at 1,900, the head's goal went down to 2,048 to 2,050 and stayed there
for the six seconds of reading, under an asked Expression lift of 40
counts; the arm leaned by `LEAN`; afterwards both were back where the lamp
listened, no goal moving more than 3 counts in a step.

A gesture over reading, with lamp-4ace's and lamp-52e6's flags
(`a_reading_lamp_keeps_its_lean_through_a_gesture`,
`a_gesture_asked_as_the_reading_lean_eases_in_holds_it_where_it_was`,
`a_reading_lamp_makes_the_whole_of_a_gestures_pitch`): `acknowledge`
dips the elbow from the lean's 2,542 to about 2,220, never lifts the arm
above the lean, and leaves it at 2,612 and 2,542 on every step after
(before, it went back to 2,657 and 2,602 and leaned in again over 1.5 s);
asked while the lean is still easing in, the arm ends the gesture where
it began. The head's goal goes 50 or more counts above the reading pitch
and 180 or more below it for `curious`. No arm goal moves more than 50 a
write, no `Window` stop, nothing refused or cut by the anti-tip rule, no
pose past 22 mm. Speaking, the same `acknowledge` still lets the lean go:
the elbow is back at its stand pose (2,602) once it is over, then leans in
again (`a_speaking_lamp_still_lets_its_lean_go_for_a_gesture`).

**On lamp-52e6, 2026-10-16, 11:51**, body `92634401`, unit flags
unchanged, `reading` sent every half second for 14 s by a small script on
the lamp while the voice went on sending its own moods. The head's goal
went from 1,670 (lifted to a face) to 1,919 in 2.5 s and the joint read
1,919, three counts short of the stood pose's 1,772 plus 150; the arm
leaned to 2,612 and 2,542 and read 2,610 and 2,536, loads at most 48. The
mood stayed `reading` throughout, and went to rest 0.6 s after the script
stopped. The base, which the eyes had turned 380 counts toward a face,
came back toward straight ahead at about 60 counts a second while it read:
reading is not attending, so the eyes let the face go.

What the camera saw, measured on the lamp and never copied off it: the
eyes' frame (then their sight file, `/run/pai-eyes/sight.jpg`, 320 by
240, not the full look's 1,280 by 960; gone since #10152, eyes.md, "What
the model sees") in four bands from top to bottom, mean brightness and a
crude texture (mean difference between neighbouring pixels):

| | top | | | bottom |
|---|---|---|---|---|
| before, head lifted to a face | 146, 2.8 | 169, 7.4 | 79, 13.2 | 61, 14.1 |
| reading, 6 s | 151, 8.0 | 74, 13.3 | 78, 12.4 | 145, 9.2 |
| reading, 11 s | 166, 7.9 | 81, 13.4 | 73, 11.5 | 131, 8.0 |
| 8 s after | 174, 3.5 | 130, 14.6 | 70, 14.7 | 84, 8.8 |

So the view moved down: a bright surface, the desk, filled the bottom
quarter while it read. Whether a page there is readable at 1,280 by 960
needs a person at the lamp to look at a full look taken in this pose;
frames do not leave the lamp, so there is no photograph here.

## What Expression may add

On lamp-4ace since 2026-10-14, 10:05, switched on. What it did there is
at the end of this section.

The part that plans what the lamp shows ([expression.md](expression.md))
may ask the body to add a little to the pose it is in: a nod while the
person pauses is the first thing it is for. With `PAI_EXPRESSION_BODY=on`
in the body's unit (and the bus on), the body listens to `expression/body`
(`src/expression_in.rs`). Off by default.

- **What is taken.** The head's pitch, the head's roll and the base's
  turn, in radians, turned into counts (652 to a radian). A positive pitch
  dips the head, as in the body's own poses. The shoulder and the elbow
  are the arm that carries the lamp and are not moved for expression (the
  body leans them itself while the lamp speaks, above). A
  gaze is not taken: the body already looks at the face its own eyes
  report. A request for stillness adds nothing.
- **How it is applied.** Added to the pose the mood wants, before
  anything else is done with that pose. So it goes through everything the
  mood's pose goes through: each joint's reach, the speed and
  acceleration the pose is followed at (120 counts a second on lamp-4ace),
  the rest of a joint that has arrived, and the hold after resistance. It
  is cut first to 60, 45 and 70 counts (pitch, roll, turn: about five,
  four and six degrees), whatever was asked. Nothing is added while a
  gesture plays, and a lamp at rest is not stirred by it (but see "A
  glance from rest" below).
- **With the gaze.** The base's turn from Expression (#933's sway between
  sentences, out at most about 52 counts from centre and back) is added to
  the turn the body's own gaze has, never instead of it. While Speaking
  the gaze corrects only a face more than 0.35 of a half-picture off the
  middle, and only from a head still for 0.4 s. On lamp-52e6
  (`--gaze 782,557`) 52 counts move a face about 0.07, so a face within
  about 0.28 of the middle is never pushed past 0.35 and the sway is left
  alone. A face further out than that is not corrected during a sway
  either: the sway moves the goal through its whole 1.6 s, and the gaze
  waits for a head still for 0.4 s. Expression's sway relies on this 0.35.
- **Which request counts.** One that passes its own check, is of this
  start of the machine (the kernel's boot identity), has not run out, was
  not made ahead of the body's clock, lasts no longer than a request may
  (a fifth of a second), and is newer than the one in hand from the same
  start of the planner. Anything else is not taken, and the body says so
  in its journal for the first three and then ever more seldom.
- **When the planner stops.** Its last request runs out 0.2 s later and
  the pose is the mood's own again, followed back at the same speed.
- **Never waited for.** A thread of its own takes requests from the bus;
  the body's loop looks at what has come and goes on.

The body's report at the end of a run has `expression_steps`: the steps
in which something was added.

Against simulated servos, a lamp standing and listening, asked for a dip
of 40 counts for 0.6 s: the head's goal dipped 24 to 41 counts and was
back within 6 of where it listened from, no goal moving more than 3
counts in a step, and neither the tilt nor the turn moved. Asked for 500
counts of dip and of turn, it dipped no more than 60 and never under its
own reach, and turned 60 to 70. Asked while at rest, nothing was written.

**On lamp-4ace, 2026-10-14, 10:09, without a sound.** The lamp was made to
stand and listen through its mood socket (a socket of its own for the
trial, so that the voice's own word of its mood did not mix with it), and
its head was asked for five dips the way Expression asks: requests on
`expression/body` every 20 ms, each lasting a fifth of a second, easing
out to an offset and back (`cargo run -p pai-body --example
expression_ask`). The joints were recorded from `body/joint_states`, one
reading every 80 ms.

| Asked | The goal dipped | The head itself dipped | Farthest, after the asking began | Back within 6 counts |
|---|---|---|---|---|
| 40 counts, out in 0.4 s and back in 0.4 s | 28 | 20 (1.8 degrees) | 0.72 s | 1.12 s |
| the same | 24 | 17 (1.5 degrees) | 0.65 s | 1.13 s |
| the same | 25 | 30 (2.7 degrees) | 0.73 s | it came to rest 11 counts from where it began |
| 55 counts, out in 0.5 s, held 0.15 s, back in 0.5 s | 37 | 26 (2.3 degrees) | 0.78 s | 1.42 s |
| the same | 49 | 38 (3.3 degrees) | 0.78 s | 1.89 s |

The base's turn did not move. The body took every request (it says when
it does not) and met no resistance.

What that shows: the way from a request on the bus to the head moving
works on the lamp, the head makes about half to two thirds of a dip
asked at this pace, it is at its farthest about 0.3 s after the request
is, and a dip and its way back take a little over a second. The head
does not start until 20 counts are asked of it, which is the first
150 ms of an eased move, and then it has to catch up. It can end up to
12 counts from where it began: a joint that is within 20 counts of
where it is wanted rests there.

What it means for a nod: the built-in one (23 counts, over 0.32 s) cannot
be made by this head. And a nod that takes a second cannot be made inside
a pause in someone's speech here, because 0.6 s of quiet ends their turn;
what this head can do is nod once as someone finishes, on its way to
looking aside to think. That needs the planner to carry a move begun
while listening on into thinking.

Not shown: what it looks like. Five photographs were taken during the
trial, one every five seconds; a move of a second and three degrees
needs film, or someone watching.

### A glance from rest

Task 32 (#710), on lamp-52e6 since 2026-10-14, 18:11, for the trial only;
on unless given `off` (since 2026-10-15; it was off unless set). With `--rest-glance on` (and `PAI_EXPRESSION_BODY=on`), a
lamp at rest takes what Expression asks of its head, so that a resting
lamp lifts its head at a sudden sound and lets it go (the repository's
rule 8). Without it, a lamp at rest is not stirred, exactly as before.
A glance does not begin until 2.5 s after the last talk, call or arrival (2026-12-15): begun while the head was still at the listening pose, it took that as where the head rests and kept it there. On our test lamp, after its name was heard, the head stayed lifted at the listening pose, 60 to 100 counts above its rest, until a nod.

- **What is taken.** The head's pitch and roll only, cut first to 50 and
  25 counts (`REST_GLANCE_REACH`, about four and two degrees) and then to
  each joint's own reach and bounds; the roll is held to the reach it has
  folded or stood (one count on lamp-52e6). Never the base's turn, never
  the arm.
- **From where it rested.** Taken out of rest, the glance is laid on where
  the head and the base came to rest, not on home, and the head goes back
  there when the requests run out, at the speed the pose follows at, and
  rests again. The base is not written. Rising or folding, or a mood other
  than rest, ends the glance and the lamp goes on as before. Where it
  rested is where it has rested for a second, or, as a glance begins,
  where a head already still at rest is held: the factory's self-test may
  begin before that second and asks its next move within it, and laid on
  the pose instead, lamp-52e6's head was not led back (no lead in the
  journal) and rested 17 below (#2818).
- **Led from below.** A head lifting from rest has its goal 40 counts
  ahead (`GLANCE_LIFT_LEAD`), never past its bounds: from below,
  lamp-52e6's head did not start for a goal 30 ahead. So is a head coming
  back up after a glance dipped it, once it has read more than 6 counts
  below its way for 12 steps in a row (240 ms, `GLANCE_LEAD_DEBOUNCE`) and
  until it is within 3 (`GLANCE_LEAD_KEEP`): unled, lamp-52e6's stopped 26 short of where
  it rested and rested there, and the factory's `head_move` failed (#2818).
  Led without coming a count closer for 1 s (`GLANCE_LEAD_STILL_STEPS`),
  it is led no more until it is back: a glance is judged as a gesture, so
  nothing else ends a lead into a hand or a stall. A head creeping back
  against its weight, with pauses, keeps its lead: cut after 200 ms,
  lamp-52e6's rested 15 to 19 low. The journal says when a lead starts and
  ends, and why (`glance lead starts` / `ends: arrived` / `ends: no
  progress for 1 s` / `ends: the glance is over`), with the head, its way
  and its goal. The 40 counts come on over 250 ms and go off over 250 ms
  (`GLANCE_LEAD_RAMP`): switched in one step, two steps asked up between
  gestures flicked the head. So a lift from below starts about 0.4 s after
  the head reads low (12 steps and the ramp; a head Expression asks up, 0.2
  s), where it started at once. What a gesture lays over the head is not
  counted as its lag. With one line and no ramp a head that lagged across it
  was led on and off every 6 to 13 steps and shivered: in the host test the
  goal turns round 7 times on the way back on main, 3 with only the ramp,
  once now; the debounce is what does it (6 steps: 3 turns; 12 and 25: 1),
  the 3 or 6 the lead is kept to makes no difference there.
- **Judged as a gesture.** While it glances and for half a second after,
  a head that lags or strains is let go as in a gesture, and the run goes
  on. The load, warmth and wire checks stay.

Against simulated servos, at rest for eight seconds and asked for 500
counts up, 500 of tilt and 40 of turn for 1.5 s: the goal rose 80 to 90
(50 and the lead), the tilt stayed within its one count, the turn did not
move, and four seconds later every goal was within 6 of where it rested.
Without the switch, the same run writes exactly what a run asked nothing
writes. Stood, with a head that stops 26 short of any goal it lifts to,
dipped 40 for a second: back within 2 counts of where it rested in 3 s
(26 short without the lead back).

**On lamp-52e6, 2026-10-14, 18:02 to 18:11**
([readings](verification/rest-glance-lamp-52e6-20261014/README.md)),
requests published by hand on `expression/body` in the shape of
lamp-4ace's "glance at a sound" (0.07 rad up in 250 ms, 0.03 rad of
tilt, back by 1.6 s):

- **Standing, at rest.** The head rose 40 counts (1,736 to 1,696, about
  3.5 degrees) within half a second, held, came back to 1,733 to 1,740 and
  rested; the roll moved its goal by one count, the base and the arm not
  at all.
- **Folded, at rest.** The head did not move: its goal may not go above
  `pitch_window` (1,740) while folded, 30 counts over where lamp-52e6's
  head rests (1,770), and a goal 30 ahead does not lift it. A folded
  lamp-52e6 glances only if that window is widened, which is not done
  here. With this lamp's own window (`--pitch-window 1670,1995`, task 38,
  "lamp-52e6" below) the same request at 20:41 lifted the folded head 57
  counts (1,764 to 1,707, about 5 degrees) within half a second; it was
  back at 1,758 two seconds later, roll goal one count, base and arm not
  written.

**On lamp-4ace, 2026-10-14, 18:40 to 18:44** (the first builder,
[readings](verification/rest-glance-lamp-4ace-20261014/README.md)), on by
default in its unit since 18:41. A minute with the switch off changed
nothing. A knock and a bang played from a loudspeaker a metre away did not
reach the ears' 30 dB threshold, so nothing was asked. One sudden sound
published by hand on `ears/sudden`, the lamp folded at rest: Expression
asked for its glance, and the head lifted 49 counts (1,952 to 1,903, about
4.3 degrees), highest about 1.2 s after, and was back within 6 counts a
second later; roll, base and arm as before. lamp-4ace's home pitch is 210
counts inside the folded window. Seen once, not explained: about 7 s
later the resting head was held 4 to 5 counts from its goal with its load
rising to 163, until its goal moved 8 counts and the load fell to 25.
Whether a folded lamp-52e6 should have its own window: #710's answer is a
lamp's own `--pitch-window` (#719, task 38), in lamp-52e6's unit since
2026-10-14 20:43.

## Who may ask: `senders` (goal 9)

The body reads requests (a mood, a gesture, a move sent whole) from the mood
socket and from the bus topic `body/request`. Neither is trusted by what its
payload says: the socket passes each sender's credentials (`SO_PASSCRED`) and the
topic's subscriber is told the sender the kernel named for each datagram
(`Bus::subscribe_passing_callers`, docs/bus.md). Both give the body the bus's one
`Caller` (process, user and unit, `pai_bus::caller`): the body reads no
cgroup of its own. The unit is read when the datagram is received, so a sender
that has already gone names none and is refused (a lamp's 5.15 kernel has no
`SO_PASSPIDFD`).

| Sender | A mood or a named gesture | A move sent whole | Priority it may claim | `replace` |
|---|---|---|---|---|
| root (`pai-voice` runs as root today, and so does every root tool: they get the voice's rights, no more) | yes | no | conversation | no |
| `pai-voice` as `pai`, should it ever | yes | no | conversation | no |
| `pai-control`, `pai-skills` as `pai` | yes | yes | conversation (what a request with no priority gets today) | yes |
| `pai-addons` as `pai` | yes | no | idle | no |
| `pai-bridge` as `pai` (the PhysicalAI SDK's bridge: `body/mood`, tutorial 6's `lamp.move`) | yes | yes | conversation | yes |
| anyone else, or no sender named | no | no | | |

"As `pai`" means as the user the lamp's parts run as: `pai` on the product, and the body's own user on a lamp whose parts all run as one login user (two older lamp models run every part, the body too, as that user and have no `pai`). The row is chosen by the unit either way: on such a lamp `pai-skills` is let in, a login shell or any other service of that user names no unit and is turned away. A test reads every lamp's deploy folder and fails if one of the five units runs as a user other than root or its body's.

A request from a sender that cannot be named (no credentials, a unit that cannot
be read, a kept value on the topic) is dropped and counted, never let through.
A claim above the sender's ceiling (the payload's `priority` or `replace`) is
lowered to it. The journal says what was turned away as one line a minute, as
numbers and never a payload: `requests turned away in the last minute: 2 no
sender named, 1 sender's user not served, 3 claims lowered to the sender's
ceiling`. `source` in a payload is a label for the journal, never a right.

One step reads at most 48 requests in all (32 from the socket, then 16 from the
topic). A flood on either side leaves the other its share; when the socket has
fewer than 32 waiting, the rest of the 48 goes to the topic. So a stop, a hand
on the lamp and a let-go in the same step wait for at most 48 judged requests: under a flood of 2,000
topic requests and 500 datagrams one step's intake took under 1.1 ms
(25 steps in five runs, one x86 build server; the five printed lines are in
#11519, taken from #10939), not on a lamp (the step is 20 ms); the lamp's own figure, the first ask after a body restart (p95 at most 26.6 ms, 98 or more of 100), is still owed and is not measured yet.

`--accept-own-user on` (the virtual lamp) lets in the user the body runs as with
no unit; on a laptop, which names no sender, an unnamed datagram is then that
user's. The body exits with it as root or as the lamp's user.

## Gestures

Not yet run on a lamp. This is what the code does against simulated servos.

A gesture is a short recorded move of the whole lamp: a nod, a shake of the
head, a greeting, a laugh, a shy dip, a stretch (`src/clips.rs`, with the
frames in `src/clips/data.rs`). Each is frames of offsets in encoder counts
for head pitch, head roll, base yaw, shoulder and elbow, a fixed time apart,
beginning and ending at nothing. They were recorded on the old runtime
(`crates/body/recordings/NAME.csv`) and are generated from those files by
`crates/body/tools/generate_clips.py`. These seven keep 35 to 60% of each one's size, and every clip is
slowed until no joint is asked to go faster than 900, 1,300, 1,000, 800
and 800 counts a second:

| Clip | Lasts | Mostly |
| --- | --- | --- |
| `nod` | 3.1 s | the arm bows 93 and 120 counts and comes back, the head with it |
| `headshake` | 5.1 s | head roll 135 either way, base yaw 85 |
| `greeting` | 5.0 s | shoulder up 221, elbow 153, head lifts 123 |
| `laugh` | 4.4 s | head back 134, shoulder back 111 |
| `shy` | 6.0 s | head dips 108, elbow folds 198 |
| `stretching` | 6.5 s | shoulder up 296, elbow 339 |
| `idle` | 10.0 s | shoulder and elbow sway about 40 either way, the head lifts 47 |

A built-in clip asked for, and a shift at rest, does not play the same way
twice in a row (`src/vary.rs`). The first play is as recorded; each repeat is
one of the other three variants of size and pace: a clip asked for at 0.75 to
1.2 times its size and 0.8 to 1.2 times its pace (six clips that would tip
never grow), a shift at rest at 0.85 to 1 times its size and 0.7 to 1.25 times
its pace. The journal says which for a clip asked for
(`pai-body: nod plays variant 2`), and nothing for a shift. A move from a file
plays as written, a skill's own `moves/NAME.json` too. A built-in clip a skill
asks for by name varies like any other, except any of the five long dances
(`dance_chill`, `dance_waltz`, `dance_groove`, `dance_hype`, `dance_jazz`):
asked by a skill (a `skill:` source), it plays as recorded
(`vary::as_recorded`), because where the second of two in a row is laid over
the first was checked on the recordings.

Added on 2026-10-16 (the V1 moves judged on lamp-4ace, `docs/skills.md`, "V1's moves and emotions: what we take"):
each is the most active stretch of its recording of the length given, begun at its stillest frame nearby, scaled
into the reach the test below allows (at most 80% of the recording), ended at nothing over its last half second and
slowed under the same speeds. They are what skills and expressions ask for by name. Filmed from the iMac on
lamp-4ace at 10:4x: `acknowledge`, `curious`, `happy`, `excited` and `caring` read from the front; `surprised`,
`confused` and `sleepy` are small there. At energy level 5 those cut from a longer recording play
all of it ("Clip length (#8153)" above, `clips::WHOLE`).

| Clip | From | Lasts | Mostly |
| --- | --- | --- | --- |
| `acknowledge` | `acknowledge` | 2.0 s | a quick bow: shoulder 222, elbow 325 |
| `curious` | `curious` | 3.0 s | a lean toward you: head 190, base 142, shoulder 133, elbow 142 (reworked) |
| `happy` | `happy_wiggle` | 4.0 s | a wiggle: elbow 335, head 190, shoulder 171, base 142 (reworked) |
| `caring` | `sad` | 5.0 s | a slow droop: elbow 333, head 157 |
| `surprised` | `shock` | 2.0 s | a recoil: head back 190, elbow 200, shoulder 195 (reworked for the tip line) |
| `confused` | `confused` | 3.0 s | a puzzled dip and turn: head 190, base 142 (reworked) |
| `sleepy` | `sleepy` | 9.2 s | a slow droop with a catch |
| `excited` | `excited` | 4.0 s | two quick bounces up: shoulder 248, elbow 219 (reworked) |
| `scanning` | `scanning` | 9.1 s | a look round, roll 191, yaw 123: only when a person asks |
| `dance_chill` | `music_chill` | 9.1 s | base sweeps about the standing pose, 142 either way (reworked) |
| `dance_groove` | `music_groove` | 8.1 s | a shoulder bounce about the standing pose, 85 back and 78 forward, elbow 158 (reworked) |
| `dance_hype` | `music_hype` | 7.0 s | the whole lamp, fastest of the five (reworked) |
| `dance_waltz` | `music_waltz` | 9.6 s | a slow lean on the elbow, 276 (reworked) |
| `dance_jazz` | `music_jazz` | 9.1 s | a head bob, 191 (reworked) |

Added on 2026-12-15 for the 30 feelings and signals (`crates/body/tests/body_language.rs` holds the list):

| Clip | From | Lasts | Mostly |
| --- | --- | --- | --- |
| `listening` | `listening` | 4.0 s | the head comes up and turns a little, the arm leans (reworked) |
| `scared` | `fear` | 4.0 s | the arm pulls back 200, the recording's head roll shaken on the base (reworked) |
| `thinking` | drawn (the generator's `DRAWN`) | 4.8 s | the head looks up and aside, searches, comes back |

A drawn clip has no recording, so it has no `V1_SWING` to be held to: the levels size it as any
clip, inside the reach and the tip rule (`clips::DRAWN`).

Reworked on 2026-10-16 after a person judged every clip on lamp-06c1 (#995): `curious`, `happy`,
`confused`, `excited` and the five dances are not scaled as a whole. Each joint has its own gain, as large as
its reach and its speed allow (1.6 at most), times the clip's emphasis, so that one joint leads and the rest
support it and none is slowed by more than a few per cent (`dance_waltz`, x1.06); the generator's `REWORKED` holds them. They carry no head roll: a head that
does not tilt standing does not tilt in a gesture (above), and on lamp-06c1 `body/joint_states` showed `confused`
and `headshake` command none of the 189 and 135 counts they ask, so a recording's roll is moved onto head pitch
and base yaw. `dance_chill`'s base and `dance_groove`'s shoulder swing about the standing pose (the middle of
the swing eased in and out over 0.6 s, `CENTRED`), and `excited` is its bounce twice (`REPEATS`), as the person
asked after a second look. `excited`'s shoulder emphasis is 0.75 so that, through `pai-lean` with V1's model
(`deploy/lamp-4ace/lean-first-software.json`, lamp-4ace's stand), its centre of mass stays within about 18 mm (23.3 at
1.0). `surprised` keeps its full head recoil with the shoulder at 0.6, 18.0 mm (25.7 before), and `dance_groove`
is 8.8: every clip is under V1's 22 mm line (#1072) with a margin. The other clips are as before, byte for byte.

The voice service asks for one on the mood socket, `{"gesture":"nod"}`, and
so does a skill (`pai-skills`); a name that is not a clip is dropped and
said. It asks at most once an answer, from the
first words of what the lamp itself says (`crates/voice/src/body_link.rs`,
`cue_for`): a nod with "yes", "sure", "of course", "okay"; a shake with "no",
"nope", "I don't think"; a greeting with "hello", "hi", "good morning"; a
laugh with "haha"; the shy dip with "thank you". Most answers begin with
none of these and get no gesture (above energy level 1, a small fill:
"How lively it moves" above). "No problem" and "no worries" get none.
The same in Vietnamese: a nod with "ừ", "dạ", "vâng", "đúng rồi", "có chứ";
a shake with "không", "chưa"; a greeting with "chào", "xin chào"; a laugh
with "hihi"; the shy dip with "cảm ơn"; none for "không sao" and "không có
gì", nor for a bare "có", which begins too many sentences that are not a
yes.

On a lamp with a body the voice writes one journal line when an answer's
gesture is decided, with no word of the answer: `pai-voice: reply gesture:
turn 12 nod (opening)`, `turn 13 none (no cue)`, `turn 14 curious (fill)`,
or `turn 15 none (care hold, was greeting)`. Counting them gives how many
answers ask for a move; whether the move fits is for people to judge.

An answer whose opening gives no gesture, and whose last sentence is
a question the lamp asks (it ends in `?`: "Would you like a biscuit?", "Bạn có
khỏe không?"), gets the `curious` tilt once, with its own line,
`turn 13 curious (question)`, after the `none` line. A question in quotation
marks, one inside a link, one in the middle of an answer, an opening question
that only echoes the person ("Nine plus two? Eleven."), and a plain "Không."
or an answer ending in "không" with no `?` get none.

Since 16 October (#985) the kept V1 emotions (above) are asked for the same
way, checked before the nod and the shake: `surprised` with "wow", "whoa",
"no way", "trời ơi"; `caring` with "oh no", "I'm sorry", "sorry to hear",
"oh dear", "that sounds hard", "tiếc quá", and with the lamp's own "Sorry,
...", "Sorry about", "Sorry for", "Sorry I", "xin lỗi" (until the body has a
move of its own for sorry); not with "sorry" in somebody else's words
(`"Sorry," said the fox`) or as a noun; `confused` with a bare "Sorry?",
"Pardon?" or "Huh?" (the lamp asking again, #930); `curious` with "hmm", "ooh", "interesting", "tell me more";
`acknowledge` with "got it", "on it", "will do", "done", "được rồi", "xong
rồi"; `happy` with "yay", "congratulations", "awesome", "that's great",
"that's fantastic", "wonderful", "that's amazing", "that is incredible",
"tuyệt", "hay quá" (a bare "amazing" or "incredible" is not one); `sleepy` with "good night", "sleep well", "chúc ngủ ngon". "No way!",
a shake before, is now a surprise.

What the body does with the request:

- A gesture plays only on a lamp standing still at its full height. Asked
  of a folded lamp that may stand (`--stand`), it stands up for it first,
  through the same way up as for any mood other than rest (with its
  anti-tip and arm-load rules), and stays up `--awake-seconds` after; the
  gesture waits for as long as rising takes and then three seconds more.
  Asked of one still rising (for a mood, or for a gesture asked just
  before), it waits for the rest of the rise, `(1 - stand) × --stand-seconds`
  and never less than the gesture it replaces, and then three seconds
  more. Not stood up for, and dropped: a lamp paused (`robot/pause`), one
  a hand on the head put to sleep (`dropped: asleep`, "Asleep" below),
  stopping, held by a hand where a joint gave way, or that let go under
  overload or a hand and lies where it slumped (until a mood or somebody
  in front of it stands it up), and one that may not stand. A gesture
  asked while another plays is dropped too, or, under `--arbitration on`,
  weighed by who asks ("Who may ask over whom" below). The exceptions are two
  asks laid over the one before it, not dropped: a skill's ask on the way home
  of a move with `hand_over_at_ms`, and a long dance's second dance ("A
  gesture laid over the one before it"); and pai-control's `replace` (a
  paired computer's motion, docs/control.md): it
  ends a skill's or idle gesture playing, eased out, and plays after it, but
  never while someone is talking with the lamp (listening, thinking or
  speaking) or over a gesture paused for that talk, when it is dropped as
  `dropped: the person is using the lamp`. Paused after a gesture was
  taken, the awake window it opened is given back, so the lamp folds as a
  paused body does: before it began, the gesture is dropped (`dropped:
  paused`); once it plays, the pause ends it there, eased out and said
  (`ended: paused`), and the lamp folds (the first builder, 29 Nov; it played
  to its end before).
- The body has no idea of night, or of Expression's sleep: a gesture from
  outside stands a folded lamp up at any hour. What keeps a sleeping lamp
  down at night is only the Policy's unprompted question ("not late at
  night or early in the morning", `crates/policy/src/moment.rs`), which a
  skill such as Stretch break is asked under `PAI_SKILLS_ASK=policy` with
  the hour known (`pai-policy --utc-offset-minutes` or `--zone`). With
  `PAI_SKILLS_ASK=skip`, nothing does.
- Each gesture asked, taken or dropped, is one journal line with why; one
  refused by the anti-tip rule is `dropped: it would tip`, besides its own
  line ("Not tipping over" below), and the gesture it was making when the
  run stops ends with `gesture over, as the run stopped`:

  ```text
  pai-body: step N gesture stretching taken: it was folded and stood up for it
  pai-body: step N gesture nod taken: it plays
  pai-body: step N gesture nod dropped: paused
  pai-body: step N gesture nod dropped: a hand holds it
  pai-body: step N gesture nod dropped: it has let go and lies limp
  pai-body: step N gesture nod dropped: it let go and lies where it slumped
  pai-body: step N gesture nod dropped: it does not stand this run
  pai-body: step N gesture nod dropped: another gesture plays
  pai-body: step N gesture nod dropped: another was asked after it
  pai-body: step N gesture nod dropped: stale, it was not standing 3 s after it could have been
  pai-body: step N gesture nod dropped: a joint could not keep up with it
  pai-body: step N gesture nod ended: 5 servo reads in a row were missed
  pai-body: step N gesture past_the_line dropped: it would tip
  pai-body: step N gesture over, as the run stopped
  pai-body: step N gesture stretching dropped: held by a hand (asked by skill:stretch-break)
  pai-body: step N gesture stretching dropped: busy, conversation (asked by skill:stretch-break)
  pai-body: step N gesture stretching ended: by conversation
  pai-body: step N gesture stretching ended: by a hand
  pai-body: step N gesture stretching ended: by a hand (the hand from a test input, --hold-from)
  pai-body: dropped from the mood socket, not a mood or a gesture this body has: {"gesture":"dance"}
  ```

  A read or a write that fails for a moment does not end a gesture playing
  (#8266): the joints hold the frame they have for that step (nothing new
  is asked while the wire fails), the clip's clock goes on, and it plays to
  its end. A miss that lasts five steps in a row (a tenth of a second)
  ends it as `ended: 5 servo reads in a row were missed`, which no `over`
  follows; one of the body's own (an idle shift, the glance for a call)
  says the same line without being told outward. The run itself still
  stops on a wire failing for half a second (25 steps, above). Until 22
  November one missed read ended it at once as a plain `over`: on
  lamp-52e6 a level 5 waltz played 4.78 s of its 8.40 s with
  `missed_reads=3` (row-8201b). A lamp's row need not wait for the wire
  to miss: `--miss-from` (a test input, under "Test input: --miss-from")
  misses reads on purpose at this same point.

  The same line is said at most once in five seconds, and the next time
  with how many like it were held back (`(N more like it before this)`), so
  a skill that asks in a loop cannot fill the journal. A gesture taken stays
  up for the whole of it: the lamp's awake window is stretched to the end
  of the clip, so it never folds mid-gesture.

  Until 16 October a gesture asked of a folded lamp was forgotten without a
  word: on lamp-4ace a skill's `stretching` at `stand 0.00` did nothing and
  the journal said nothing.
- Its offsets are laid over whatever the mood and the eyes have the lamp
  doing, outside the filter that follows the mood, and leave the lamp where
  it was. They change by at most 24, 34, 26, 21 and 21 counts a step and
  take no joint further than 220, 220, 250, 360 and 360 counts (the base's
  250 is the lamp's own yaw reach at most: a move the check takes is played
  whole; the base is never asked past home plus `--reach`'s yaw, or past where the look
  alone has it, whatever is laid over the look: a sway over a turned look stops
  at the reach, and the journal says `gesture's yaw cut to the reach`, once a
  gesture; the way back toward home is never cut).
- While one plays, and for half a second after, a joint of the head may be
  150 counts from its goal and read a load of 700, and the shoulder and
  elbow may be 260 from theirs. A quick move lags and reverses hard. If a
  joint goes past even that for its usual number of steps, the gesture is
  let go, its offsets go back to nothing at the same bounded speed, and the
  lamp carries on; the run does not end, and the report counts it
  (`gestures`, `gestures_dropped`).
- The eyes correct nothing while a gesture plays, since the picture is
  moving.
- One any frame of which would take the lamp more than 22 mm off its
  base's axis is refused whole ("Not tipping over" below).

With `--idle on` a lamp standing at rest shifts a little by itself now and
then: anything alive that stands with nothing to do does. Not on a clock
(until 2026-10-16 it was every 18 s, `idle` after `idle` all afternoon on
lamp-4ace, #705): each wait is drawn at random from 40 s to 3 min (20 s
to 60 s under presence, "Someone at the lamp" above). A lamp
left alone folds `--awake-seconds` after the last mood or face, and folded
it never shifts: that is how it is still with nobody near. Each shift is
one of five small moves (`crate::idle`), six under presence,
the one made last a third as likely as each other: not ruled out, as with
only two to choose from that would be strict turns, a pattern of its own.

| Move | Lasts | Mostly |
| --- | --- | --- |
| `idle` | 10.0 s | the old runtime's idle loop at half its size (table above); the only one that moves the arm, so not while a hand holds the shoulder or the elbow |
| `tilt_left`, `tilt_right` | 3.2 s | head roll 25 to one side, the head lifting 10; only on a head that tilts standing (`--stand-roll` past `--reach`'s roll), as elsewhere the roll is left out and both are the same lift under a degree. No deployed unit gives `--stand-roll`, so there the moves are `idle`, `look_up` and `dip` |
| `look_up` | 3.2 s | the head lifts 50 |
| `dip` | 3.2 s | the head lowers 40, a breath let out |
| `settle` | 6.0 s | only under presence: the shoulder 45 and the elbow 30 toward the fold, the head lifting 20 so the light stays on the desk; eased out 2 s, held 1.5 s, back 2.5 s; not while a hand holds the arm. On a lamp with no `--stand-roll` the moves are then `idle`, `settle`, `look_up` and `dip`, half of them the arm's |

A gesture asked in the middle of a shift at rest begins at once, and the offset the shift left (a settle holds the arm up to
54 counts low) eases out under it over `EASE_OUT`: it is never unwound at `GESTURE_STEP`, which read as a jerk.

Under presence the arm only sags in every shift, `idle`'s
sway too: each arm offset goes toward the fold, scaled by the level's
idle size, and stays between the fold and the stand (`idle::sag`).

The four head moves stay inside the reach of a glance at rest
(`REST_GLANCE_REACH`) and move neither the base nor the arm; they pass
V1's anti-tip rule with the built-in clips (`cog.rs`). A `--moves` file
may not take their names. No shift
while it is folded, rising or folding, while a mood other than rest is
heard (someone talking to it, a call taken as listening), while a call or
another gesture plays or waits, while the head or the base has given way to
a hand or is in one, while stillness is asked (Expression's `hold` for
someone working under the light, or a pause), or under
presence while pai-control's lease holds the body
(`Asked::held`, #7301; with the switch off a held lamp shifts as before);
any of these lets a shift
under way go and starts the wait again, so no shift comes right after it.

A shift and Expression's rest layer under `--rest-glance` (its breath and
drift, renewed every 20 ms at rest) are one layer, not two:

- A shift starts and ends where the rest offsets hold the head, with no
  dip back to plain rest before or after it; the breath goes on under it
  at half its size.
- One quiet window: no shift starts within 30 s of a drift
  (`SHIFT_QUIET`), and Expression begins no drift within 30 s of the body
  moving by itself (`BODY_QUIET_US`, `docs/expression.md`). A drift does
  not start the wait over; a shift that falls due inside the window waits
  for its end. The body tells a drift from the breath by the offsets'
  average over a breath (5.2 s) moving 5 counts, which it sees a couple of
  seconds into the drift: a shift begun in those seconds plays on, the two
  together as one move.

A gesture that is asked for replaces a shift. Each run draws from its own
seed (the clock at start; tests pass one with `Standing::seeded`). The
report counts shifts apart from gestures (`idles`); the journal names each
(`gesture look_up`).

A head that does not tilt when it stands (`--stand-roll` not given) does not
tilt in a gesture either: the roll in a clip is left out. On lamp-4ace that
joint turns a round head about its own axis.

The gestures need the servos' own speed bound out of the way:
`--servo-speed 1000`. The shoulder's and the elbow's are written as 800 or
more for a lamp that stands.

### A gesture laid over the one before it

A move file may say where its way home begins, `"hand_over_at_ms"` (whole
steps, more than 0, at most its length; absent means its end). A gesture asked
from there on by a skill or a paired computer (priority `skill`, over a gesture
of `skill` or lower) is taken at once, with or without `replace`, and the
first one's fate is `ended: handed on to the next motion`. A gesture asked at
the conversation's level (the voice's) is never laid over one: it is dropped
while one plays or ends it and waits for the ease, as before,
and built-in clips have no hand-over point, with one exception: a long dance
(below). The new clip plays from its own
first frame, laid over the pose and speed the lamp has (`src/blend.rs`): that
pose fades to nothing over 2.4 s (a quintic that starts with its position and
speed and ends still, so no goal jumps). Before it begins the sum of the two is
looked at: a joint past the lamp's reach, the reach map, a speed over 85% of
the limit (or 1.1 times the clip alone), an acceleration over 6000 counts a
second squared (or 1.25 times the clip alone), or a centre of gravity past 85%
of the anti-tip limit makes the fade shorter (down to 0.6 s); if none fits, the
old way plays (the first eases to nothing, then the new one begins). The look
is spread over a few steps, each held to 0.5 ms by the clock, and the old
gesture plays on meanwhile, so the new one may begin a few steps after the ask; the carry is then judged from the pose and speed the lamp has when
the look ends. Reach is checked every step of the sum, to the clip's end; the
anti-tip share every 200 ms (every 100 ms when settling the fade) and on the
last step; the reach map at the same spacing, but only while the fade lasts.
After the fade the sum is the clip alone, which the body's map holds step by
step as for any gesture. The speed share and the body's own anti-tip check
every step are the backstop. A hand or a pause that comes during the look drops the ask (said
`dropped`), and the old gesture is untouched. The journal says `blend X over
the pose it has, fade N s`, `blend X fell back to the ease: <why> (looked N
steps)` or `blend X ended early, the pose under it moved: <why>`, and the
body's report counts taken, fell back and cut. A hand, the stop, a pause and the strain guard end the
blended gesture as they end any other (a hand or talk does not end the product's
own dances, which are asked at the conversation's priority; they play on, as
before the blend), and so does the lamp's name heard (a
conversation beginning), for a gesture that is not at the conversation's priority (a
skill's or idle's, as `PAI_BODY_REQUESTS=on` stamps it, and only while its carry
lasts): one handed over or blended is ended and eased out, never paused. The
product's own dances are asked at the conversation's priority, so neither a hand
nor a call ends them. The held pose is taken fresh every step, and when it has
moved more than 20 counts under a blend the sum is looked at again; if it no
longer fits the reach or the anti-tip share the gesture ends, eased out, said
`ended early: the pose under it moved and it no longer fits`. A lease let go and sleep do not: a
playing gesture, blended or not, plays to its end first.

A long dance is what uses this today, and the one case laid over at the
conversation's level. `pai-skills` sends the second dance as soon as the body
says the first began. Both asks carry the skill's name (`"source":"skill:dance"`,
with or without `PAI_BODY_REQUESTS`) and, without that switch, no `priority`,
so a long dance plays on through talk as a short one does. The body keeps that
name on one of the five dances even without `--arbitration on`. An ask for the
dance that is playing, from the same skill at the same priority, is held until
that dance's point (`blend::REPEAT_TAILS`, 1.0 to 1.5 s before its end) and then
laid over the first as above; if the sum does not fit, the first eases out and
the second plays after it. The look for that sum is begun while the second is
held: on a hot lamp a look takes longer than the dance has left at its point.
One that was quick (`blend::QUICK_LOOK_STEPS`) is made again at the point, from
the pose the lamp has there. Because the map is asked only while the fade
lasts, a dance that leaves the map by itself (hype, where its head dips most)
still blends. The held one is dropped if the first is ended by anything else
or the body takes another gesture. An ask the body drops (the voice's nod
during its reply) leaves it waiting.

### Energy: gestures under the servo's speed, an S-curve follower (the energy level, #6893)

Off unless exactly `on`; on in the product (row-6893h on lamp-52e6, 15 Nov, level 5 PASS, #6893); off, nothing here changes. On (`Limits::energy`):

- **A gesture's step never outruns the servo.** Each step from one frame to the next whose
  biggest joint move would go faster than `--servo-speed` counts a second (the servo's own goal
  speed, 1,000 in the product unit) is stretched to take `largest move / --servo-speed`; a step
  under it keeps its time (V1's stretch, `Clip::at_within`, `Clip::duration_within_us`). The
  1,300 counts a second a clip may ask of head roll above is the one that does: played under the
  servo instead of lagging and snapping. The lamp stays up for the stretched length.
- **The pose follower's acceleration slews.** The critically damped follower ("What moves it")
  still pulls at most `acceleration` (six times `--speed`), but its pull changes by at most six
  times that a second (`follow_step`, `JERK`), an S-curve in place of a step; a joint at rest
  starts from none, and one held at `--speed` eases its pull off. The `--speed` cap itself
  still cuts sharply.

### Moves from files

With `--moves DIR` (#940, [skills.md](skills.md)) the body also reads the
moves in that folder once at start (`src/moves.rs`), one a file,
`NAME.json`:

```json
{"name": "wiggle", "step_ms": 750, "frames": [[0, 0, 0, 0, 0], [4, 0, 2, 6, 6], [0, 0, 0, 0, 0]]}
```

Each frame is offsets in encoder counts for head pitch, head roll, base
yaw, shoulder and elbow, as the clips above. A move is asked for by name on
the mood socket as they are (`{"gesture":"wiggle"}`) and played exactly as a
gesture: only on a standing lamp, with the same bounds, drop rules and
report counts. It is held to what the generator promises the clips:

- an optional `"hand_over_at_ms"` (whole steps, more than 0, at most the
  move's length): where its way home begins, from which a newer gesture of a
  skill may take over ("A gesture laid over the one before it");
- a name of 1 to 32 of `a-z`, `0-9`, `-` and `_`, not one of the body's
  own gestures (nor `called`), and not another file's (the first file in
  name order keeps it);
- `step_ms` from 40 to 1000, and 1.5 to 10 s in all;
- the first and the last frame nothing;
- no joint farther than 200, 200, the lamp's own yaw reach (`--reach`'s
  last figure, 250 counts, about 22 degrees, on lamp-75c9 and lamp-a63e; 150
  without `--reach`; never past the 250 any lamp may be given), 350 and 350
  counts, nor asked to go faster than 900, 1,300, 1,000, 800 and 800 counts a
  second (with a count of rounding at each end of a step). A wider sway is
  only slower: the speed and acceleration caps are the same. A move past the
  reach is refused with it in the words (`farther than 250, this lamp's yaw
  reach (--reach)`). The built-in clips keep to 150 and are unchanged.
  A lamp started without `--reach` has a yaw reach of 40 (`Limits::FOLDED`) but its moves are admitted to 150, and only on such a lamp (`Limits::yaw_unset`) is the base held to no less than those 150 whatever is laid over the look (`gesture_yaw_reach`), so an accepted move of 150 is played whole, as before; a lamp started with a `--reach` keeps its yaw as configured, even under 150.
  Given a `--stand` and a map file (#7513), the body reads the lamp's own reach map
  (`tools/reach`, `reach_map.rs`; `PAI_BODY_REACH_MAP_FILE`, default `/var/lib/pai-body/reach-map.json`, root's and read
  only) and, at full height, says once per change in its journal when the pose it is about to write is outside it, 48 counts
  in (back inside only 8 counts farther in). A read map also holds the whole pose where it was last written when a goal would put it outside (the map answers per pose, the other joints at their goals; a lamp already outside passes only goals no farther from the safe poses; nothing is held for a safety move, a fold, the way up or a hand). However the hold ends, back inside, a safety move such as a guard's sit-down, or a hand, it lets go eased: the pitch, shoulder and elbow go from where they were held by at most a clip's own step (`GESTURE_STEP`) in each 20 ms step, never the whole way at once; a joint a hand or a stall holds takes its goal as asked.
  The app's reach (the person, 14:04 on 10 Nov, for the dev lamps
  75c9 and a63e first; on in the product since #7513's switch-on, the first builder's
  "on by default once one guard has landed": the body takes it only with the lamp's
  reach map read and holding,
  else one journal line at start and today's reach for every joint, and only for the
  joints the map holds, the shoulder, the elbow and the head's pitch, `body::app_reach_mapped`;
  the head's roll and the base's yaw keep today's reach until the map covers them) a move may instead
  take each of those joints 90% of its hardware range from the pose, on each side
  (`moves::Reach::of_hardware`, `body::app_reach_of`): the head's pitch, roll
  and the base's yaw from the servos' stored ranges read at startup for a valid map, the shoulder and the elbow from the arm's
  window (the way between folded and stood up and `ARM_WINDOW_MARGIN` either
  side). On 75c9 (yaw 820..3,268 from 2,015, roll 897..3,153 from 2,044, pitch
  1,457..3,029 from 1,900) that is yaw 1,075 down and 1,127 up (-94 and +99
  degrees), roll 1,032 and 998, pitch 398 up and 1,016 down. The head's pitch
  floor then follows the servo's own lower limit less the margin (1,477 on
  75c9), not the 1,670 tuned for lamp-4ace's head. The body judges the move
  as it begins: one past that reach is dropped whole and said (`dropped: past
  this lamp's reach`), never played cut short (with the switch on but the
  servos' ranges unread, the reach is not known: a gesture past
  `GESTURE_REACH` is dropped and said, `dropped: this lamp's reach is not
  known`), and the door and the SDKs let a
  move through up to the most any lamp may take (`moves::CEILING`). The
  gesture's reach (`GESTURE_REACH`), the base's reach the look and a gesture
  are held to together, the arm's ease reach and the head's roll in a
  gesture (a lamp whose `--reach` roll is 1 does not tilt for a gesture, but
  does for an app's move) follow it. A head or base joint whose servo stores the whole turn
  (`0..=4095`, never calibrated) has no range to take 90% of: it keeps today's reach, and
  its pitch floor is left alone. On such a lamp (pai-sim's servos today) the switch lifts the door's pre-check but not the body's reach: a move past today's caps
  is no longer refused `bad_request` at the door, it is taken and then dropped by the body (`done`
  `dropped`, "past this lamp's reach"), which the SDK sees as a `done`, not an error. The head's pitch floor follows the servo's own limit
  less a margin everywhere in the run, so with the switch on the lamp's own look and idle
  may take the head that low too, not only an app's move. The lamp's own life (but for that
  pitch floor), the anti-tip rule
  (which refuses a shoulder alone past about 300 counts from the standing pose:
  the arm's usable reach is the rule's, not 90%), the heat stop and every speed
  and acceleration cap are as before.

A file that breaks any of these, is not JSON of exactly these three fields
or is longer than 256 KiB is refused, and its reason is said in the log.
The others are still taken. They are read in the order of their file names;
Mac `._` files and anything hidden are passed over. A folder of more than
64 moves, or more than 1,024 entries of any kind, is refused whole in one
line and not read through, so the start's work stays bounded and no move
plays or not by how many others are there. A folder that
cannot be read is said once, and the body runs with its own gestures. The
start says how many moves it took and their names.

A skill's own move (`do.body.move`, [skills.md](skills.md)) comes whole on
the mood socket instead, in one datagram of at most 16 KiB:
`{"move":{"name":"wiggle","step_ms":750,"frames":[...]}}`. The body holds it
to the same rules (`moves::check`), and
plays it as a gesture: the same drop rules (paused, held by a hand, slumped,
another playing), the same journal line of why it was taken or dropped, the
same smoothing and speed limits, and V1's anti-tip rule below as it begins.
One it cannot play is dropped, and the journal says
`dropped from the mood socket, a move this body cannot play: move "NAME": WHY`.
A refused move that names itself (any of the refusals below) is also told on
`body/gesture` with the step's news, `state` `dropped` and `why`
`dropped: a move this body cannot play: …` (with its `source` under
`--arbitration on`), so pai-control answers its asker `done dropped` with
that why at once, not after its 10 s lapse (#8999). It also carries `mark`,
the refused datagram's FNV-1a hash as 16 hex digits
(`pai_body::moves::mark`), and pai-control keeps the same mark of each move
it sends, so of two of that name sent the refused one is told, whichever was
sent first. A datagram of 16 KiB or more,
or one that is not a move with a name, still has no name to tell, and
waits for that lapse. Each refused datagram is told once (the journal line is
said at most once in 5 s), so an app sending past a limit gets one `dropped`
for each of its moves. Another app's refused datagram of that name has a mark
pai-control never sent, and a refusal with no mark matches nothing: either
tells pai-control's computers nothing, and a move of that name playing goes
on to its own end.
One with the name of a `--moves` file's move is dropped, and the journal says
`a --moves file's move has the name`, so one name never means two moves. A
datagram of 16 KiB or more (`recv` cuts it there) is dropped as
`a datagram longer than 16 KiB, not read`. The body keeps one sent move a
name: the same move sent again plays what was kept, and a changed one (the
skill edited) replaces it. Past 64 names, a move of a new name is dropped
until the body restarts; once the moves replaced in a run would hold more
than 4 MiB (`MOST_REPLACED_BYTES`: each replaced move stays in memory, as it
may still be playing, its frames and its name, about 1,650 of the largest
move), a changed move is dropped the same way (`sent moves changed already
hold 4096 KB`), and the kept ones still play.

### Who may ask over whom (#940)

A gesture or a move on the mood socket may say who asks: `{"gesture":"nod","source":"voice","priority":"conversation"}`,
or `"source"` and `"priority"` beside `"move"`. `source` is free text for
the journal (`skill:<name>`, `voice`); `priority` is one of `person`,
`safety`, `conversation`, `skill` and `idle`, in that order
([skills.md](skills.md), `pai_msgs::Priority`, the same order as the
ring's). With neither, it is `conversation`, as every caller was before.
Any other priority, or any other field, is not read and is dropped as `not
a mood or a gesture this body has`. Callers may stamp always; each body
decides by its own switch: only with `--arbitration on` (off unless given)
is who asks weighed, and off, `source` and `priority` (even `null`) are
read and not weighed, so a stamped gesture plays as an unstamped one (except a
`skill:` source on one of the five long dances, which the body keeps to know a
dance's second: "A gesture laid over the one before it"); off,
`priority` is kept only for an unprompted gesture to give way (below).
So the callers' stamping and every lamp's switch need not flip together.
The sender's own ceiling applies either way: a stamped `priority` or `replace`
above it is lowered even with `--arbitration off` (see
[Who may ask: `senders`](#who-may-ask-senders-goal-9)).
`pai-skills` stamps `skill:<name>` at `skill` with `PAI_BODY_REQUESTS=on`
([skills.md](skills.md), #1252); the voice sends its gestures unstamped,
so they are the conversation's.

- Safety wins without asking: the anti-tip rule, the guard on every arm
  goal (`ARM_GOAL_STEP`) and the stop for a hot or loaded joint act on
  whatever plays, as before.
- A person's hand wins next: a gesture asked while a hand holds a joint
  where it gave way is dropped as `held by a hand`, and one asked of a
  lamp that slumped is dropped as before.
- A gesture asked while another plays, at a higher priority than the one
  playing, ends it (`ended: by conversation`): its offsets ease back to
  nothing over 0.7 s (`EASE_OUT`), from the speed they had, on a cubic that
  slows into the end, so the change a step grows and shrinks by a count or
  two and never snaps back or stops dead (in the test, a stretch ended at
  its widest: the shoulder 1, 2, 2, 4 … 13 … 3, 2, 1 counts a step). Never
  more than the gesture's own step (24, 34, 26, 21 and 21 counts), the arm's
  through the same guarded write as every arm goal; the new one begins once
  they are back at nothing, except the two asks laid over the one before it
  (a skill's ask on the way home of a move with `hand_over_at_ms`, and a long
  dance's second dance: "A gesture laid over the one before it"), which do not
  wait for the ease. Ended mid-swing, it carries on past the
  gesture's own farthest before it turns, as anything moving does: over
  every frame of every built-in clip, by up to 50 counts of the head's
  roll (headshake), 32 of the shoulder (laugh), 28 of the elbow (nod), 18
  of the head's pitch and 16 of the base's turn (reviewer, 09:46 on
  #1239); never past `GESTURE_REACH`, and V1's 22 mm cut holds through it.
  A slump during the ease ends it with everything else, so the lamp taken
  up two minutes later carries no gesture's offsets. Not yet looked at on
  a lamp: it is, on lamp-52e6, a headshake ended mid-swing among it,
  before the switch goes on. Asked at the same priority or
  lower, it is dropped, naming who holds the body (`dropped: busy,
  conversation`), except those same two asks, which are laid over the one
  playing and not dropped ("A gesture laid over the one before it"). The
  body's own turn to a call is the conversation's.
- Of several gestures read in one step (the socket is read up to 32
  datagrams a step), the body is handed the highest priority, the newest
  on a tie, and each other one is said `pai-body: gesture NAME dropped:
  busy, person` (who holds it). Off, the newest, as before.
- The same holds for one waiting for the lamp to stand: a gesture asked
  lower than the one waiting is dropped; one asked as high or higher takes
  its place, as before. (A long dance's second dance does not wait in this
  place: it waits in its own slot for the dance's point, "A gesture laid over
  the one before it".)
- A shift at rest (`--idle`) never starts while a gesture plays or waits,
  as before, and any gesture asked ends one.
- An unprompted gesture, asked at `skill` or `idle`, is an invitation: it
  ends the moment a conversation begins, the mood turning from anything
  else to `listening`, `thinking` or `speaking` (a call taken counts),
  `ended: by conversation`; or a hand comes on the head (a joint gave way
  and is held), `ended: by a hand`. Whatever `--arbitration`. Checked every
  motor step, no wait: the step that reads the mood is the first of the
  same 0.7 s ease out as above, and `body/gesture` says it as any `ended`.
  One of the conversation's, safety's or a person's plays on; one at
  `skill` or `idle` still waiting to begin is dropped as `busy,
  conversation`. It is the turn into a conversation that ends it: a
  gesture a skill starts while the lamp already listens, or on the very
  step it turns to listen, plays on, which no skill does, since they ask
  only at rest. One still waiting when a hand comes is dropped with it, so
  it never begins after the ease out. On lamp-c0a4 on 21 October a
  skill's `stretching` played on 3 s after the person spoke. A hand on the arm is left to the arm's
  own rules (in the tests the lamp folds away from it, which ends the
  gesture with no `ended` line). After a hand has shown this once on a
  lamp, a test input can stand in for it (`--hold-from`, below in "Giving
  way to a hand"; off in every product unit).
- With `PAI_GESTURE_PAUSE=on` (#2602; off unless exactly `on`), turning to
  `listening` only **pauses** it: eased to a hold where it is over the
  same 0.7 s, its own clock standing still, as a creature stops
  mid-stretch to hear. It **ends** when the lamp answers, the mood
  `thinking` or `speaking`, or when the hold reaches 3 s, `ended: by
  conversation`, eased out as above. If the mood goes back to `resting`
  within 3 s with no answer (music, a cough, a line not said to the lamp),
  it **goes on** from where it was held: its clip is taken up from the
  point the hold carried it to, and the arm eases into it from still over
  0.7 s, never swinging back to where it paused. A
  conversation begun straight in `thinking` or `speaking` ends it at once,
  and a hand on the head ends it at once, paused or not. `body/gesture`
  says only the end; a pause and a going-on are not said, since nothing
  that reads it has a word for them. It goes on in the product after one
  lamp run with someone at the arm (the first builder, 22 Oct).

The journal line says who asked, when the datagram said (`(asked by
skill:stretch-break)`). Without the switch, a gesture asked while another
plays is dropped whoever asks, as before, except a skill's ask on the way home
of a move with `hand_over_at_ms` and a long dance's second dance, which are
laid over the one playing ("A gesture laid over the one before it").

#### Held by pai-control: `--lease-socket` (#3504, phase 0)

The lamp programming protocol's server, `pai-control`, keeps its own
leases, clients and the 10-minute cap. The body knows one holder only.
With `--lease-socket PATH` the body listens there for one stream at a time,
and lets one in only if the kernel names it `pai-control.service` run as
`pai`, or root (`pai_ipc::caller`); with `--lease-holder-uid N` (the
virtual lamp's, where nothing runs under systemd; no product unit passes it),
also any caller running as uid N, whatever its unit. The flag depends on the
kernel naming the peer (Linux peer credentials): it cannot make an unidentified
caller one, and it does not bypass the socket's filesystem permissions. "For
the virtual lamp only" is a deployment rule (no product unit passes it), not
something the body checks. A second, or anyone else, is answered `refused`
with why and closed. Lines of JSON each way
(`pai_body::lease`):

| Asked | Answered |
|-------|----------|
| `{"hold":{"for_ms":N}}`, N from 1 to 30000: taken or renewed | `{"lease":"held","tags":true}`, or `suspended` (also with `"tags":true`) or `lost` as below. `tags`: this body takes a `tag` on look and pose lines |
| `{"let_go":true}` | `{"lease":"free"}` |
| `{"look":{"yaw":Y,"pitch":P}}` (degrees, right and up positive, from the pose's own direction, as the gaze's look), `{"look":{"yaw":Y,"pitch":P,"from":"home"}}` (from where the head and base were found at start, as a computer's `joints` and `get` `body`: the body takes its pose's offset off, `body::aim_from_home`, and says `there` in the same frame), or `{"look":"ahead"}`, while held | once, later: `{"look":"there","yaw":…,"pitch":…,"clamped":…}`, or `{"look":"cut_short","why":…}`; at once while not held, or for another look: `{"look":"refused","why":…}` |
| `{"pose":{"roll":R,"shoulder":S,"elbow":E}}` (degrees, one at least; as `get('body')` counts them), while held | once, later: `{"pose":"there","roll":…,"shoulder":…,"elbow":…,"clamped":…}`, or `{"pose":"cut_short","why":…}`; at once while not held, while the body takes no pose, or for another pose: `{"pose":"refused","why":…}` |
| A look or pose line with `"tag":N` (N an unsigned 64-bit integer, pai-control's; any other `tag`, such as a string, a negative or a fraction, refuses the line, and that refusal carries no tag) | every answer to that line carries the same `"tag":N`: its `there`, `cut_short` or `refused`, and the `cut_short` of a line a newer one replaced carries the replaced line's own `tag`. A line refused at once can overtake one still owed, so a holder pairs answers by `tag`, not by order. A line without `tag` is answered as before, with none |
| `{"limp":true}` or `{"limp":false}`, while held | at once: `{"limp":"on"}` or `{"limp":"off"}`; `{"limp":"refused","why":…}` while not held; and unasked, once, `{"limp":"off","why":…}` when the hold ends |
| anything else, or a line over 1024 bytes | `{"lease":"refused","why":...}` |

**A holder's look** (`lease::Looking`, the protocol's `look`): degrees become
counts, 4,096 a turn, the base right with more and the head up with fewer
(every measured `--gaze` yaw is positive; lamp-75c9's base turned away from a
hand on the right with the sign the other way, 28 Oct). They are
cut to `--reach`'s yaw (or `--gaze-reach`'s, if larger) and to `--reach`'s up
and down, and said `clamped` when cut. The body eases the head there as the
gaze's own look, in the gaze's place, and keeps it there while held: nothing
of the head rests, relaxes or sleeps meanwhile, and every pose's bounds still
hold. It is judged against where the pose wants each joint (`Glimpse::wanted`),
not the eased goal or one a rest wrote where a joint stopped: `there` once the
head and base are within 6 counts (`THERE_WITHIN`) and have not moved for 10
steps (`THERE_STEPS`, 0.2 s); `there` too, from where they stopped and
`clamped` past half a degree, once stopped within `REST_SLACK` (24 counts) and
still for 50 steps (`REST_STOPPED_STEPS`, 1 s), as a resting head stops short
against its weight (lamp-75c9 on 7 Nov: 17 counts at load 80, cut short after
5 s before this). A look not there in 5 s (`LONGEST_LOOK`; said with how many
counts short when past the slack), another look, a
conversation or the lease's end cuts it short. A conversation keeps the aim for
when the lease is held again; any other end drops it, and the head goes back
to the pose's own direction. The head is woken to move only when the look
changes, so once there it arrives and stops being pushed at as any pose does
(`a_held_look_arrives_and_stops_being_written`). Each look line is answered
exactly once and in order, so pai-control pairs answers with its looks by
order alone: a line that isn't JSON goes to the lease as any other and is
`{"lease":"refused"}`, and pai-control only ever sends well-formed looks.
Tests: `a_held_lamp_looks_where_its_holder_asks_and_comes_back_when_let_go`,
`the_lease_door_aims_its_holders_look_and_says_when_it_is_there`.

**A holder's pose** (`lease::Posing`, the protocol's `joints` past yaw and
pitch; pai-control sends a `joints`' roll, shoulder and elbow as it,
docs/control.md): the head's roll from the found home and the shoulder and the elbow
from the folded arm, in degrees, each rising with counts, as `get('body')`
says them. A joint not named keeps where it is. The body takes it only while
held and standing still at its full height (a lamp given `--stand`) with no
gesture playing; otherwise it is refused with why ("this lamp's arm has no
stand pose (--stand)", "the lamp is not standing still at its full height",
"a gesture plays"), or an owed pose is cut short with it. It is laid on the
stand as a gesture's offsets are (`Asked::pose`, `POSE_REACH`), eased at the
gesture's step (21 counts of the arm a step), so every guard of a gesture
holds:
- each arm goal is cut into its window between the fold and the stand
  before it is made, and `Bus::goal_refused` still checks it; with the app's
  reach (the app's reach under the reach map, `body::app_reach_mapped`)
  the window is instead the app's reach around the stand, the one a computer's
  move takes, and the lamp's reach map holds the goal at its edge. A holder's
  look's pitch at full height takes that reach's pitch the same way, never under
  the floor, and a look the map holds at its edge is answered `there` and
  `clamped` from where the map kept the head (what the map cut comes off the look
  as applied), never `cut_short` as if a hand held it. A fold that comes while a
  look holds the head past today's reach down (a sit-down, or one for safety:
  tired, seated, put to sleep by a hand) waits for the head first: the arm stays
  where it is, the app's wide pitch is taken off the look, and the head comes back
  inside today's reach at the pose's speed before the arm goes down
  (`body::far_head_holds_fold`, the journal's "a fold waits for the head held far
  down"). A sit-down waits until the head is in. One for safety waits at most
  `FAR_FOLD_WAIT` (3 s, the head's own way back) and is never held off longer. It
  waits only before the arm starts down (the stand at full height): once the arm
  is going down the pose's bound shrinks with the stand and the head trails it,
  so a wait there would stutter the fold, and none is made. A
  run that is ending and a slump are as before. A stop adds no motion: a pose a
  computer holds stays held, and nothing folds under it;
- the roll stays inside the body's own roll reach (`--reach`, the stand's
  roll, as far as the lamp has stood), cut there as a glance is, whatever
  `POSE_REACH` allows: the product's 1 count keeps it level, and the answer
  says `clamped`;
- V1's anti-tip rule cuts any step that leans the lamp back, as every goal's.
  Only leaning back is guarded: a shoulder and elbow pose inside the
  fold–stand box is not checked for leaning forward, which is V1's own
  scope;
- the heat, load and strain stops, a hand and the lease's ends all hold.

It is `there` once the arm's goals have not moved for 10 steps and each of
the roll, the shoulder and the elbow is within 6 counts of its goal, or has
stopped (its position still within a count) within 50 counts of it for the
shoulder and the elbow (`POSE_SAG_WITHIN`) and within 20 for the roll
(`ROLL_SETTLE_WITHIN`: lamp-52e6's roll captures end 16 short, still; a roll
30 short that has not moved is on its way or held, #9093): a standing arm sags under its own load (lamp-75c9 on
2 Nov, at its stand: goals 2,639 and 2,570, positions 2,620 and 2,535, loads
88 and 152). One stopped farther short is held by something: the pose stays
owed and is cut short in time. `there` says the degrees the positions
reached, sag and all, and `clamped` when the window or the reach cut the
goal by more than half a degree, or when a joint stopped more than 2 degrees
(`POSE_SHORT_WITHIN`) short of what was asked, measured from where it reached, for the joints the line named
(an arm joint not named is not judged: a standing arm sags on its own weight; a
roll whose goal still moves is not settled)
(lamp-75c9: an elbow asked 43.0 degrees stood at 39.5 and was said unclamped
before: a `there` that says reached while short is a silent failure).
`a_pose_that_stopped_short_of_what_was_asked_says_clamped`. A pose not there in 6 s (`LONGEST_POSE`) is
cut short, "something holds the arm". A conversation keeps it for when the lease is
held again; any other end lets it go, back to the stand. Tests:
`a_held_standing_lamp_takes_its_holders_pose_inside_the_arms_window`,
`a_lamp_not_standing_says_why_it_takes_no_pose`,
`a_pose_is_refused_unless_held_and_a_named_joint_keeps_the_rest`,
`a_pose_is_there_once_still_and_says_what_was_kept`,
`a_pose_after_a_conversation_is_there_with_the_arm_sagging_short`,
`a_pose_stopped_far_short_of_its_goal_is_cut_short`,
`a_pose_with_a_joint_still_moving_stays_owed`.

**A holder's limp base** (`lease::Limping`, for recording a move by hand,
base yaw only, which cannot fall; the head's pitch comes later with a fall
guard): `{"limp":true}` while held writes base yaw's torque off, so a hand
may turn the base. It is left as it is while limp (`Bus::left`): no goal is
written to it, since a goal written to a servo turns its torque back on. Its
goal follows where it lies every step, so nothing jumps when torque comes
back. A read missed while limp keeps it limp; one missed before only keeps
it from going limp that step. It is taken back where it lies
(`take_hold`: its goal there, then torque on) on `{"limp":false}` or any end
of the hold: let go, lapsed, lost (a hand, privacy, a pause, a sleep) and a
conversation, said `{"limp":"off","why":…}` once. A base still being
turned as its torque comes on (moved more than `TAKE_HOLD_SLACK`) is held
where it got to, and the run goes on: the lamp is never let go on all five
for a hand on the base. A base its own protection left as it is (a status
flag, found so at start or raised while it was limp, which is no surprise on
a joint left so) is not taken back: nothing is written to it, not even the
hold, and it stays left while the rest goes on. The limp clears only the
mark it set itself. Every take-hold, a hand's rest and its retake included,
writes nothing to a joint left as it is, not its goal and not its torque, so
a hand resting on a lamp whose base is limp never turns the base back on.
The wake after a hand's let-go does not drive a limp base either: it wakes
where a hand turned it, is not judged short of home, and its home stays the
found one, so the head is let go once for the hand and not again. A stop
(SIGTERM) while the base is limp leaves it torque-off, as the end's hold
writes nothing to a joint left as it is. After a conversation the
holder asks again: torque never comes off by itself. Nothing else loses its
torque. While the base is limp nothing drives it: a holder's look is
refused, `{"look":"refused","why":"the base is limp"}`, and a gesture or move
asked on the mood socket is dropped and said, "dropped: the base is limp".
Either would be a no-op on the limp base, then a jerk when its torque came
back. The journal says each let go and taking back with the base's
counts. Tests: `a_held_limp_base_turns_by_hand_and_is_taken_back_where_it_lies`,
`a_limp_base_is_written_no_goal_so_its_torque_stays_off_under_the_hand`,
`a_limp_base_still_turned_when_taken_back_is_held_and_the_run_goes_on`,
`a_limp_base_flagged_by_its_protection_is_not_taken_back`,
`a_hand_resting_while_the_base_is_limp_never_retakes_the_base`,
`a_limp_base_turned_by_hand_never_fails_the_wake_after_a_hands_let_go`,
`a_limp_base_is_only_while_held_and_any_end_takes_it_back`,
`a_gesture_asked_while_the_base_is_limp_is_dropped_and_said`,
`the_lease_door_refuses_a_look_while_the_base_is_limp`.

Said unasked when it changes:
- `{"lease":"suspended","why":"conversation"}` while the mood is listening,
  thinking or speaking, and `{"lease":"held"}` again after.
- `{"lease":"lost","why":"hand|slumped|private|paused|asleep|lapsed"}`: a
  hand on a joint, the body let go under load or by a hand (its torque
  off) or let go waiting for a hand to set its pose right
  (`--refused-let-go`), the person's privacy mute, a pause, a hand's sleep,
  or a hold not renewed within its `for_ms`. These six are a closed set
  (`lease::LOST_WHYS`: `Said::lost` asserts each why is in it, so a
  seventh fails the first test that says it): a new one is added to
  pai-control's `LeaseWhy` in the same change, or the door would keep a
  lease the body has lost (Fourteen on #3900). It is not taken back when that
  ends; the holder asks again. A hold asked while one of these lasts is
  answered `lost` with why. A run that ends with a holder connected tells
  it `lost`/`slumped` first when the body gave out (an overload a second
  time within ten minutes), then closes.

Its holder gone, the lease ends at once, so the lamp's own life is back
within a step if `pai-control` stops, and within 30 s if it hangs. A
holder that doesn't read its answers is taken as gone too: an answer that
can't be written at once ends the lease. The door never holds the body's
step: each step lets in or refuses at most 4 new callers and reads at most
4 KiB of its holder, and a line past 1024 bytes ends the lease with
`refused`. The socket is mode 0660. Without the bus, the person's privacy
mute can't end a lease, and the body says so at start. While
held, the body takes no shift at rest and nothing from Expression (its
offsets and the rest glance), and a standing lamp stays up past its
`--awake-seconds`, as with someone in front of it. A hold never stands a
folded lamp up by itself: a gesture asked does that, as any gesture does.
Gestures and moves still come on the mood socket, at the caps above. The
product unit passes it (`/run/pai-body/lease.sock`, #4568).

The holder read-budget fixture queues more than 4 KiB with one nonblocking
write before reading its peer. It checks the line cutoff, the 4 KiB read
budget, and that every remaining queued byte is drained before EOF, without
waiting for space in an unread socket.

## The arm's lead (goal 7, our test lamp, 15 Dec)

A standing shoulder or elbow follows its goal with a play: after a rise it sits short of the goal (up to 35 counts of elbow, 20 of
shoulder, loaded 0.15 to 0.20) and holds there while the goal goes on, after a fall it sits at the goal (recordings of `scene-final2`
three times; the head and the base have a small symmetric play of 17 to 24 counts that no lead can cancel). While a
**move** (a skill's or a computer's, not a built-in gesture or an idle shift) plays over an arm that stands at full height, `lead.rs`
adds to the shoulder and elbow goals the sag, only while the joint's offset last went up: at most 25 and 40 counts, moved at most 100
counts a second, eased in on a rise, eased out on a fall and once the move ends, and no hunting between rise and fall on a reversal
under 8 counts. It is laid on the goals where the clip's offsets are, before the anti-tip rule and the reach map judge them, so both see
the goal as written; it is never past the clip's own reach, never on the stand goal (the stand ease of #7289 stays as it is: it protects
the motor), and it is gone at once for a hand, a stop, a let-go, a fold or a rise. A hand is seen on the next step: the signal that ends a gesture for a hand (the head or the base held), or a shoulder or elbow reading `LEAD_HAND_LOAD` (450) or more (our test lamp's elbow peaked at 300 to 316 in 12 runs, with and without the lead, so 450 is 134 above the highest; a hand stopping the arm reads hundreds more); the stall rule's 1.5 s would be too late. A hold the stall rule then makes is made of the pose without the lead. One missed reading does not drop it: the
lead is held where it is for that step (`Lead::hold`; it still eases down if the clip's reach closes), because 40 counts gone in one 20 ms
step would be a jerk of the body's own making.

"Up" is the direction from the folded count toward the stand count, as the stand ease reads it (`stand goal > folded`), not always the
larger count: `lead::direction` gives +1 or -1 for each joint, the clip's offsets are read and the lead is added in that direction, and
the room left is measured to the stored limit on that side. `Lead::added()` is what the lead added to each arm goal, signed as written; a stall's hold is made of the pose without it,
the blend takes it off the held pose (`blend::base_pose`), and the blend's look-ahead allows the most the lead may add (25 shoulder, 40 elbow,
either sign). The amounts (25 and 40 counts, 100 a second, 30 inside a stored limit) are measured on our test lamp at its load only: a lamp
with a different sag is led by the same amounts until it is measured. A move taking over a move in the same step keeps the lead's state
and its rate: it never jumps. A built-in gesture that replaces a move eases the lead out within 0.4 s (the sag returns under it).

## Not tipping over (V1's anti-tip rule)

The body keeps V1's anti-tip rule (#641, #642 in the first lamp software;
`src/cog.rs`). It works out how far the lamp's centre of gravity sits off
its base's axis. The model is V1's own (`robots/lamp/urdf/lamp.urdf`, in
`pai-lean`'s form as `deploy/lamp-4ace/lean-first-software.json`, which
agrees with V1's `cog_offset_mm` to 0.03 mm). The limits are also V1's:

| V1 | Limit | What the body does |
| --- | --- | --- |
| `check_stable`, `SAFETY.md` `motion.max_cog_offset_mm` | 22 mm off the axis, in any direction | A gesture, built in, from `--moves` or a skill's move, is checked frame by frame on the pose the lamp is in when it would begin (the idle shift too). If any frame goes past 22 mm, the whole gesture is refused and nothing moves. One that comes within 85% of 22 mm plays, and a line says so. |
| `limit_lean_back` in `/servo/move` and `nudge` | 22 mm behind the axis | Every step while a gesture plays, and while the lamp rises, folds or is folded. |
| `limit_lean_back` in `distribute_pitch`, `MAX_LEAN_BACK_MM` | 16 mm behind the axis | Every step of a lamp standing still at its full height: the mood's pose, the eyes, Expression, and anything else laid on the pose. |

V1 also cut a step short the same way. Halving ten times, it found the
largest share of the step from the last goals that stays inside the limit,
and wrote that. A pose already past the limit may only come forward. "Behind"
means along the arm's own heading, with base yaw left out. While a step is
held short, what follows the mood is held there with it, and a rise or fold
is taken back to where the arm stopped (the lamp then counts as not yet
stood up), so nothing jumps when the rule lets go. A lamp held at the line
is journaled once: the run of cuts ends only once what is asked is 1 mm
inside it. The check is made once, where the goals of every
step are made, just before they are written. That covers the mood's pose,
the eyes, Expression, gestures, moves and standing up, and anything that
later adds to the same goals. The other goal writes in `src/body.rs` move
nothing new, so they are not checked:

- the wake, which takes the head from where it was found to its folded home;
- lowering a shoulder found up onto its folded count;
- taking hold of, or stopping, a joint where it is read;
- resting a joint where it arrived;
- writing home at the end of a run of a lamp that is down.

By this model a folded lamp sits 18 mm (lamp-4ace) to 20 mm (lamp-52e6)
behind its axis. Standing it sits 2.7 mm in front. That is why the 16 mm
bound applies only to a lamp that stands. A test (`cog::tests`) checks that
every built-in clip passes the rule on both lamps' standing poses. No frame
may come within 85% of 22 mm, and no frame may lean the lamp back past 16 mm.
A regenerated clip therefore cannot be refused at runtime. No clip is let
off: since #1058 trimmed `surprised`, `excited` and `dance_groove`, every clip
is 18 mm or less at its worst frame (`surprised`, 18.0 mm), and none leans
the lamp back more than 8.8 mm (`dance_groove`). The journal has one line each time the
rule acts. A refused gesture's line names the clip, its worst frame and the
millimetres:

```text
pai-body: step N anti-tip: REFUSED gesture <clip>: frame <n> takes the centre of gravity <mm> mm off the base's axis, over V1's 22 mm (1 so far)
pai-body: step N anti-tip: cut a move short that would lean the lamp back 26.9 mm, over its 22 mm (V1's rule; 1 so far)
```

The report counts these under `tipping`. The masses in the model are V1's
estimates, 1.49 kg against the 7 kg in the spec. V1 also scored its 22 mm on
motor values it read as degrees ([lean.md](lean.md)). So these millimetres
are V1's numbers on V1's model. They are not a measurement of any lamp.

A pose with a count outside 0 to 4,095 is no pose a servo can be in. The
model takes it as infinitely far off the axis, and a step toward it is not
taken at all; it is not clamped to the seam, which is how an elbow goal of
37,639 was written as 4,095 on lamp-4ace (above, "Every arm goal inside its
window").

## Running it

```text
pai-body --device /dev/EXPLICIT_SERVO_ALIAS --unit-id PROVISIONED_UNIT --lock-directory /home/WORKER/private-motor-locks --mood-socket /run/pai-body/mood.sock [--home PITCH,ROLL,YAW] [--stand PITCH,ROLL,YAW,SHOULDER,ELBOW --folded-arm SHOULDER,ELBOW] [--gaze-socket /run/pai-body/gaze.sock --gaze YAW,PITCH]
```

Reach and speed can be chosen at start, each inside a cap fixed in the code:

Since 2026-10-15, `--wake`, `--rest-glance`, `--look-at-name` and `--idle`
are on unless given `off`: each passed its minute on lamp-4ace and runs
there (`docs/joining.md`, "The switch is for that first minute"). For those
four rows, "Without it" is what `off` leaves.

| Option | Meaning | Without it | Cap |
| --- | --- | --- | --- |
| `--reach UP,DOWN,ROLL,YAW` | farthest a goal may be from home, in counts | 45,15,30,40 | 180,25,100,250 |
| `--speed N` | fastest the commanded pose moves, counts a second | 50 | 300 |
| `--servo-speed N` | goal speed written to the three servos | 150 | 1,000 |
| `--servo-acceleration N` | acceleration written to them; each joint runs at the lower of this and its servo's own EEPROM cap (register 85, #7946), or of this and 50 when the cap can't be read, said once a start | 50 | 150 |
| `--stand P,R,Y,S,E` with `--folded-arm S,E` | the pose it stands in and the arm's folded one, in counts | never stands | shoulder and elbow each at most 1,400 from folded; a pitch under 1,670 must be inside the head pitch servo's own limits less 20 |
| `--body v2` with `--stand` | the lamp's body is v2: folded for two seconds with nothing asked of it, all five servos are let go so that they cool, and taken up again when something is asked ("Let go at rest") | v1: it holds its fold, torque on | `v1` or `v2` |
| `--stand-share N` | how much of the way up it goes, percent | 100 | 1 to 100 |
| `--stand-seconds N` | fastest the whole way is travelled | 5 | 2 to 20 |
| `--awake-seconds N` | how long it stays up after the last mood that was not rest | 90 | 5 to 3,600 |
| `--arm-load S,E` | load that sends it back down | 950,950, or 40 under `--force-limit` when that is given | 50 to 1,000, and under `--force-limit` |
| `--arm-strain-load N` | with the strain guard, a standing shoulder or elbow over this for `--arm-strain-seconds` sits it down (see "The strain guard") | 450 | 50 to 1,000 |
| `--arm-strain-seconds N` | how long over `--arm-strain-load` is a strain | 30 | 1 to 3,600 |
| `--force-limit N` | the most force the base's turn and, for a lamp that may stand, the shoulder and the elbow may push with, of 1,000 | not written: each servo keeps what it holds | 300 to 1,000 |
| `--give-way return\|stay\|off` (default return) | what a joint does after it gave way, and a joint that pushes without moving told to stop (below, "Giving way to a hand") | `off`: as before the option: no stall rule, a joint that gave way always comes back | return, stay or off |
| `--limp on\|off` (default on while giving way) | a hand forcing a joint past V1's contact floor lets go of the head and base, the arm still holding (below) | `off`: gives way without the slump | on or off; on needs `--give-way` |
| `--torque on` | take hold of a joint found without torque: its goal written as where it is, then torque on, and refused if it then moves more than 12 counts | a joint without torque is refused, and torque is not written | on or off |
| `--wake on` (default) | with `--home`, a joint found out of where it may start but within 400 counts of home is brought home slowly before anything else; an arm found off its way, or up on it with its head pitched farther than waking brings back, is folded first, elbow then shoulder, telling systemd how long each move takes (#5693); one whose fold would tip is let go for a hand to fold it with `--refused-let-go` when its shoulder and elbow were both found without torque, and kept held and refused otherwise; in the run, a joint held 30 to 50 counts short of its goal, still, rests where it is (see "Waking") | such a joint is refused | on or off |
| `--let-go-at-stop on\|off` (default off; the factory's, #1682) | asked to stop (SIGINT or SIGTERM), a lamp that got down, its head within 20 counts of home and its arm of its folded counts (inside the tracking bound and the arm's goal step, so an arm left a little short of folded keeps holding), has its last goals written and is then let go, torque off on all five, so that `pai-body-measure` can read it at rest; a standing lamp folds first, as always, and one that did not get down in time keeps holding (`asked_to_stop_standing_it_folds_first_and_only_then_lets_go_with_let_go_at_stop`, `asked_to_stop_folded_at_rest_it_lets_go_only_with_let_go_at_stop`, `asked_to_stop_with_its_elbow_short_of_folded_it_keeps_holding_with_let_go_at_stop`). A let-go run (with it, no `--home`, so no `--stand`, and no `--torque on`), all it writes being torque off, may take `--folded-arm SHOULDER,ELBOW` alone; then it is not refused for a head found outside its start window (lamp-0c89 rested at pitch 1755, under 1760, held with torque on) when its shoulder and elbow are each found within 20 counts of those, the same bound the let-go at a stop uses: it is let go at once, torque off on all five and no goal written, stays let go until asked to stop, and its report says why in `let_go_outside_window`. Its arm found standing, no `--folded-arm`, or any other run is refused there as before, nothing written (`a_let_go_run_outside_the_window_with_its_arm_folded_writes_torque_off_only`, `a_let_go_run_outside_the_window_standing_or_without_folded_counts_is_refused`, `a_run_that_is_not_only_a_let_go_outside_the_window_is_still_refused`). The folded counts must come from a read the person confirmed was folded, never from this run's own read of where the arm is now. The product's unit never passes it | a stop keeps the lamp held, torque on, until the power goes | on or off |
| `--refused-let-go on\|off` (default on, #2602) | a lamp found folded whose start is refused only because the head or the base is found out of where it may start (the head outside its start window when not waking, a joint farther from home than the start reach, or than `WAKE_REACH` (400) when waking) is let go instead of left as it was: torque off on the three it commands, and on the shoulder and the elbow too with `--stand`, no goal written. Each step while let go (every 100 ms) is watched with what it asks of a person, so the body's diagnostic on the bus is an error with that sentence and state `starting`, sent once per change, not with each read (#2938, the Reviewer-lead's P3 on #2940): every waiting step is passed on, the report goes when what it says changes, and the same again only every 2 s (`WAITING_RESEND`), so that `pai-health`, which takes a part as stale after 5 s, still has it fresh (`a_body_let_go_reports_once_per_change_and_slowly_again`); the voice says the sentence aloud once, and again when called by name ([speaking-first.md](speaking-first.md)) ("My head is tipped too far. Please move it gently back toward the middle, and I will start by myself."; "twisted" for the roll, "My base is turned too far" for the yaw), the journal says it once, and the first watched step says READY to systemd so the wait is not killed as a slow start. Once pitch, roll and yaw have been inside the start's own bounds, and all five still (3 counts a read at most), for ten reads in a row (a second), it takes hold where they are (goal, then torque, as `--torque on`) and starts as it would have, `--wake` bringing the head home slowly, each wake step watched; a joint that moves as it is taken hold of is let go again and waited for. Only what gravity already holds is let go (#2938): a head found tipped up out of range (its pitch under the range, the side it lifts toward, against its weight) keeps its torque, since let go it would drop onto the base or a hand; the roll, the base and a folded arm are let go, and it says "My head is tipped up too far, and I am holding it so it does not drop. I need someone to help me set it straight." (`refused_with_its_head_tipped_up_it_keeps_holding_the_head`). Ten minutes after it first let go in the run (`WAIT_ASKING`; a failed take-hold does not restart it), nobody having set it straight, it stops asking: it stays let go, reads every 0.5 s instead of 100 ms, and its diagnostic says "Nobody has set me straight, so I have stopped asking. I am let go, and I will start by myself once I am set straight."; set straight then, it still starts (`nobody_setting_it_straight_it_stops_asking_and_reads_less`). **A joint still held while the rest waits is judged by the run's own bounds** (El's P2 on #2940): a head tipped up keeps its pitch held, so that pitch counts steps over its load bound (`load_steps`) and at its temperature bound (`temperature_steps`) as the run does, and over either the wait ends on that stop (`Load` or `Temperature`) rather than pushing or heating on unchecked (`a_head_held_while_it_waits_is_judged_by_the_runs_load_and_heat`). **A shoulder that stops short while lowered on waking** (El's lamp-06c1 case, 22 Oct: lowered from 2,149 for 2,050, settled 2,140, past `Standing::FOUND_SLACK`, so every start ended on `Tracking` and systemd gave up after three) is let go too: the shoulder and the elbow, the head held where it is and judged by the same bounds, asking "My arm is not folded all the way down. Please fold it gently down, and I will start by myself.", and once a hand has folded it (the shoulder within `FOUND_SLACK` of folded, all still, for a second) it takes hold and starts again, the head judged then as any start's (`a_shoulder_that_stops_short_while_lowered_is_let_go_and_waited_for`). Any other stop while lowering ends the run as before. **An arm joint found limp outside its window** at a `--torque on` start (#6834: a customer lamp's elbow sagged to 3,226, its window 1,740..=2,991, after a stop let it go, so every start ended on `Window` within a second and systemd gave up) is never given that goal; what the start took hold of is let go again, as it was found, and it asks the same "My arm is not folded all the way down…", starting by itself once the shoulder is within `FOUND_SLACK` of folded and both arm joints are inside their windows, all still, for a second (`an_arm_joint_found_limp_outside_its_window_asks_to_be_folded_and_starts_once_it_is`). It does not drive the joint back into its window itself: a goal outside an arm joint's window is never written, and a person folds it. Off, it ends on `Window` as before (`an_arm_joint_taken_hold_of_outside_its_window_is_not_given_that_goal`). **A start after a wait is watched from its first step** (the Reviewer-lead's P2 on #3168): the wait has sent READY=1, so systemd's 5 s watchdog is armed; a shoulder lowered then is watched each step, and the run's schedule counts from the steps already taken, so its first step is due a tick later, never the wait's steps later (`a_shoulder_lowered_in_a_start_after_a_wait_is_watched_each_step`, `after_a_wait_its_run_is_watched_without_a_gap`; lamp-52e6's `Watchdog timeout` 4.4 s after taking hold). Asked to stop while let go, it ends let go (`Cancelled`). A lamp found up, a home given outside the start window, or any other refusal is refused as before. The exit report's `refused_let_go` holds what it last asked (`refused_for_its_pose_it_lets_go_says_so_and_stays_let_go_while_out_of_range`, `set_back_in_range_it_takes_hold_where_it_is_and_starts_by_itself`, `found_standing_out_of_range_it_folds_and_is_not_let_go`, `the_ranges_waited_for_are_the_starts_own_bounds`). It does not walk a joint home from farther than `--wake` already does: within 400 counts that is waking's job | refused with torque left as it was: on lamp-e82d a head knocked 1,060 counts from home kept torque on, systemd gave up after three starts, and only a power cut let a hand set it straight | on or off |
| `--gaze-socket PATH` with `--gaze Y,P` | where the eyes report, and the signed counts of yaw and pitch that a half-picture is worth; the socket without `--gaze`, `--gaze-reach` given or not (a factory `lamp.env` before its gaze is measured, as the product unit passes it) takes the product's turn `760,555` (#8344); without the socket, never looks | 900 either way |
| `--gaze-reach Y,P` | the farthest the gaze takes yaw and pitch; the yaw may be wider than `--reach`'s | 250,120 | 500, 200 |
| `--look-at-name on` (default) | the lamp's name heard on the bus taken as being spoken to for two seconds, and with nobody in view one small glance once it stands (see "Turning to a call") | a call is not taken | on or off |
| `--idle on` (default) | a standing lamp at rest shifts a little now and then | off | on or off |
| `--arbitration on` | a gesture or a move may say who asks (`source`, `priority`), and one asked higher ends the one playing (see "Who may ask over whom") | as before: `source` and `priority` are ignored, and a gesture asked while another plays is dropped, except pai-control's `replace`, which ends one at `skill` or lower (see "Gestures"), (a) a skill's ask on the way home of a move with `hand_over_at_ms`, and (b) a long dance's second dance, known by the skill's `source` on a dance, both laid over the one playing (see "A gesture laid over the one before it") | on or off |
| `--lease-socket ABSOLUTE_PATH` | pai-control may hold the body for up to 30 s at a time, renewed, while the lamp's own life stands back (see "Held by pai-control") | no lease: nobody can ask the lamp's own life to stand back | a short absolute path |
| `--lease-holder-uid N` | with `--lease-socket`: a caller running as user id N (above 0) may hold the body too, whatever its unit; for the virtual lamp only | only `pai-control.service` as `pai`, or root | a user id above 0, given once, and only with `--lease-socket` |
| `--hold-from ABSOLUTE_FILE` | a test input, for tests on a lamp only: while the file's first word is `held`, the head's pitch is taken as held by a hand (see "Test input: --hold-from" under "Giving way to a hand") | off: only a joint that gave way is a hand. No product unit passes it | an absolute file; `held`, or anything else for no hand |
| `--reach-map-owner-self on` | with the reach map: the map file may be owned by this body's own user instead of root (still never writable by anyone else); for the virtual lamp only (`pai-sim` writes its own map), no product unit passes it, pinned by `nothing_deployed_passes_a_test_flag` | root's file only | on or off |
| `--accept-own-user on` | the mood socket and `body/request` also let in requests from the user the body runs as, with no unit named ("Who may ask" above); for the virtual lamp only (`pai-sim` passes it). The body exits with it as root or as the lamp's user, so no product unit can carry it | off: root, and `pai` as one of the five parts | `on` or `off` |
| `--sleep-from ABSOLUTE_FILE` | a test input, for a lamp's ROW of a fold for safety with no person there: while the file's first word is `asleep`, the lamp is taken as put to sleep by a hand on its head (it folds; the lease is lost `asleep`), as `PAI_HEAD_TOUCH`'s sleep does; another word or no file is not | not put to sleep by a test | an absolute file |
| `--miss-from ABSOLUTE_FILE` | a test input, for tests on a lamp only: each write of the file whose first words are `miss N` (N from 1 to 25) makes the next N reads of the servos fail where a read with no reply fails (see "Test input: --miss-from" under "Giving way to a hand") | off: only the wire misses a read. No product unit passes it | an absolute file; `miss N`, or anything else for no miss |
| `--head-stall-load LOAD` | the head pitch's stall bound, this lamp's own (see "Giving way to a hand": a head that holds more than 100 to stand) | 100 | 100 to 230 |
| `--stand-roll N` | the head's tilt reach once the lamp has stood up, where that is more than the roll of `--reach` | no more than folded | 200 |
| `--pitch-window LOW,HIGH` | the window the head's pitch goal is kept in while the head is beside the base, this lamp's own; checked at start against the head pitch servo's own limits (registers 9 and 11), and the run refused with nothing written if it is not inside them | lamp-4ace's, 1,740 to 2,030, and the servo's limits are not read | LOW at least 1,670 (the head's floor) and under HIGH, and around `--home`'s pitch |

Every gesture is a share of the reach (listening lifts 40% of the way up and
tilts 85% of the roll; thinking lifts 70%, turns 90% of the yaw and rolls 40%
the other way; speaking sits 20% up and nods 15% of the way either
side), so a wider reach makes every gesture larger. The head's pitch window,
the load, tracking, drift, status and heat rules do not change with it.

It takes the same exclusive ownership of the servo port as
`pai-body-inspect`, so neither can run while the other does. Stop every
other owner of the port first.

**`pai-body-measure`** (#1682) is the factory's per-lamp step: the same
read-only rest read, made into this lamp's `lamp.env` (`pai_body::poses`):
`--home` and `--folded-arm` as found, `--stand` as lamp-4ace's with this
lamp's roll and yaw, the default `--pitch-window` checked against the pitch
servo's limits, `--torque on`, and `--gaze` left for its own measurement.
`--home`'s pitch is brought inside the body's home range, where the body
must find the head to start (`Limits::FOLDED.pitch_home`, 1760..2020 as the
code reads it): a rest pitch within `poses::HOME_PITCH_TOLERANCE` (20) counts
outside it is the head resting on its stop and takes the nearest edge, said
in a comment line of the file (lamp-0c89, #2396, rests at 1755 and gets the
low edge). Over the range (the head tipped up: on lamp-52e6 a falling pitch tips the head down) by more,
but within `WAKE_REACH` (400), is a head moved off home by a hand (#3504:
lamp-52e6 read 2213 after an SD card swap, lamp-3e83 2102 after handling,
each head staying where a hand left it): `--home` keeps the high edge, 2020,
and the comment line says so ("home pitch 2213 is 193 over the body's home
range 1760..2020: a head moved off home by a hand; 2020 kept, and the body
wakes it home (within 400)"). Farther over than that, or under by more than
the 20 (a head tipped up against its weight), it is refused, a head off its
stop, and the refusal says to fold the head onto its stop and measure again
(`a_home_pitch_moved_by_hand_within_the_wake_reach_keeps_the_edge`,
`a_home_pitch_far_outside_the_body_s_range_is_refused`). The body's own start
check is unchanged: it also reads the live pitch, which lies outside the
range, and lets it through only to wake it home, so the clamp helps a body
that wakes. `pai-body` wakes unless given `--wake off`, so the product unit,
the factory's stands and the seated template unit all do; neither file says
`--wake` (the product unit and the stands say it themselves, and a second
one is refused). A run with `--wake off` still refuses a head on its stop
under the range. `pai-body-measure` writes the file only with `--write`, never over one
already there, and refuses a read taken with torque on (install.md, "At the
factory, once per lamp"). A read that stops short says why in its refusal:
the port's preparation first (its lock folder must be the running user's or
root's, mode 0700, with no group- or world-writable folder above it), then
the plan's fault, then the port's cleanup.

With `--seated` (#2163) the same read makes a seated file: `--home` as found,
the default `--pitch-window` (checked the same way) and `--torque on`, and
nothing else. It has no `--stand` and no `--folded-arm`, so a body given it
commands the head and the base only. Without a stand, `--torque on` takes hold
of those three only. The body never writes a goal to the shoulder or the
elbow, and writes torque to them only to let go (off on all five, at a
surprise, an overload or a limp), as V1 does. `--torque on` is needed: the
lamp was read with torque off, and a body without it refuses to start.
The seated file is for the generic package's `pai-body` unit, which is how a
V1 lamp moves to V2. The product unit passes the stand's own options
(`--stand-share`, `--stand-seconds`, `--awake-seconds`, `--idle`), which need
a `--stand`, so it refuses a seated file. A product lamp is never seated: its
file is the factory's, written after its watched stand. Both are tested from
the unit files themselves. That file is for a lamp moved to V2 whose first stand
no person has confirmed yet. Its standing file comes later, from the
factory's watched stand. A read with torque on is refused here too: the tool
never turns torque off to get a read, since an arm that is up would drop
(Fifth on #2163).

**`pai-body-measure sweep`** (#3504, #3558's read side) records each
joint's range of motion by hand, as V1's `record_ranges_of_motion()` did:
the same read-only plan, run again and again on one open port
(`linux::inspect_repeatedly`) for `--seconds N` (1 to 600) while a person
moves each joint from one end to the other. It writes no register; every read
must show torque off on all five, or the sweep stops there, refused with
why. Each joint's reads are unwrapped one onto the next
(`poses::ArcTracker`): a jump of more than half a turn between two reads is
the 0/4095 seam crossed, not a move, and a read farther than
`poses::SWEEP_OUTLIER` (512 counts) from the read after it is a single
misread and dropped. So a joint is an arc, the positive way from one end to
the other, not a min and max: hw-first's elbow on lamp-3e83 read 3 to 4,095
as a min and max (#3558), where the arc is its two ends either side of the
seam, said as `3900-300 (across the seam)`; a whole turn or more is "a full
turn". It prints each arc with its span in counts and degrees, and a comment
line, `# Swept by hand: yaw 855-3283, shoulder 2056-3989, elbow 3900-300
(across the seam), roll 1223-3237, pitch 1470-3103.` With `--write FILE` it
appends that line to a `lamp.env` already there that has no sweep line yet,
and changes nothing else in it (never creates the file, never touches
`BODY_POSES`). Nothing reads the line yet: it is evidence for a per-unit
bound on the joints whose servos store 0 to 4,095 (the shoulder and elbow
V1 never calibrated), as #3558 asks
(`a_sweep_across_the_seam_keeps_both_ends`, `a_single_misread_is_dropped`,
`a_whole_turn_or_more_is_a_full_turn`, `jitter_at_rest_is_a_short_arc`,
`the_sweep_line_is_appended_once_to_an_existing_file`). Stop the body and
every other bus owner first.

**`pai-body-measure let-go`** (#3697, shutdown.md) is the body's park before
the power goes, run by `pai-setup shutdown-now` 0.4 s after the body has
stopped, as the body's user. It takes the port and its lock as the body does
(`linux::let_go_once`), reads each joint, and only for a lamp that is down (the
head within 20 counts of `lamp.env`'s `--home`, the arm within 20 of its
`--folded-arm` when it has one: the bound the let-go at a stop uses) writes
torque off to all five; then it reads each joint's torque back and prints one
JSON line, each joint with where it was and its torque. A lamp found up keeps
its torque and nothing is written (`a_down_lamp_is_let_go_and_each_joint_reads_back_let_go`,
`a_lamp_found_up_keeps_its_torque`). It exits 0 only when every joint reads
back let go.

**The first stand of a moved lamp, confirmed at the lamp** (#2396; the
first builder on #1711, 21 Oct). `pai-body-measure first-stand`
(`crates/body/src/first_stand.rs`, run by `deploy/units/pai-first-stand.service`
as root) is how a seated lamp gets its standing file without the factory:

- **The ask.** Once a face at least 0.12 of the picture's height has been in
  `eyes/near` (the eyes' near face) for 5 s, the lamp says "I'd like to stretch for
  the first time. When you're ready, say yes, or rest your hand on my
  head." through the
  voice's say service (`PAI_SAY=on` in the generic voice unit). The say
  service says it only after 15 s of quiet. Nothing is asked in the run's
  first 2 minutes, so an update's 45 s check that every part runs never
  meets the body stopped.
- **The yes.** A touch on the head pads or a button, held 1 s, read from
  `controls/state` (`head_active`, `buttons[].pressed`). It counts only if
  begun once the ask's words have ended (a hand on the head while the lamp
  speaks, a pet, is no answer): a hand already on the head must be lifted
  and put back. An ask not said to its end is asked again later, and the
  journal says why (`dropped (user_interrupted)`, `expired`).
- **Or a spoken yes** (the owner, 22 Oct: a customer doesn't know to touch):
  a line on `voice/heard`, its pieces joined and judged whole once it
  finishes, within the same window. Every piece of it must have been heard
  (the bus stamp) at least 1.5 s after the ask's words ended, so the lamp's
  own words and their echo never count, nor a line begun while it spoke; a
  line that is a run of the ask's own words is passed over too, and so is a
  line begun within 1.5 s of anything else the lamp says (`voice/said`) or of
  the voice last seen speaking (`voice/state`), so the tail runs from the end
  of what it plays. The
  ask ends on words that aren't a yes. The line must be short (5 words at
  most), no question, open with yes, yeah, yep, yup, sure, okay, ok, ready or
  go, and hold **only** those words, "please", "now", and the whole phrases
  "I'm ready", "do it", "let's go" and "go ahead"; and be more than "okay" or
  "ok", which are only "I heard you". "Yeah, I'm ready" and "Yes, go ahead"
  are a yes; "Yes?", "Go to sleep", "Okay, bye", "Yeah, nah", "okay hold on",
  a line cut off as "okay let's" and a lone "okay" are not (El on #2893 and
  #3093; `first_stand::is_yes`). A face must be near when it is heard. And, since a
  yes starts the arm (the first builder on #2602, 22 Oct 12:0x), **never in a
  busy room** (`room/state`): an ask made in one says only "Rest your hand on
  my head when you're ready", and takes the touch alone; nor once another
  line was heard in the window (a second voice, or "yes, wait"; an empty
  line is none), nor after
  the window (`first_stand::SpokenYes`). A yes not taken has a journal line
  saying why.
- **A beat before moving.** Once the yes is taken, by touch or by voice, the
  lamp says "Okay, here I go.", waits 1 s, and then starts. The words are read in
  memory and never journaled. It needs the voice on the bus (`PAI_BUS=on`),
  `voice/heard` and `voice/said` read as the subscriber `first_stand`;
  without them, or with `PAI_FIRST_STAND_SPOKEN=off` in the unit's
  environment, the ask is the touch-only one and the touch alone is the yes.
  So too when the owner's language is not English (`vi`, `ja`, `zh` or `ko`
  in the voice's file, which the unit names with `PAI_LANGUAGE_FILE`;
  `first_stand::takes_touch_alone`): the spoken yes is heard by English
  words only (Fourth's finding on #4710). The touch-only ask and "Okay, here
  I go." are then said in the owner's words (second-voice.md, "The fixed
  lines"); English is as before.
- **The stand.** `steps.sh`'s body step:
  1. `pai-body.service` is stopped and the lamp is read at rest. A lamp
     held with torque on is first let go by a body run.
  2. The arm stands at 30% and then at 100%, by `pai-body` run by hand as
     the body's user, with `--wake on` and the same options.
  3. The shoulder and elbow of its last full stand are written into
     `/etc/pai/body/lamp.env`, never over one already there.
  4. `pai-body.service` is started again, on that file.
- **A second touch while it moves stops it.** The body is sent SIGTERM,
  eases back and lets go, and nothing is written.
  - Controls that aren't known for 1 s while it moves stop it the same way,
    since a touch could no longer be seen.
  - The yes hand must be off the head and buttons before anything moves
    (up to 10 s, or nothing moves), so any touch while it moves is a stop.
  - The body and its read run as the body's user through `setpriv`, which
    execs them (`setpriv` is util-linux's, on the lamps' Debian base): the SIGTERM
    reaches the body itself, never a `runuser` that
    passes it on and kills the body 2 s later, mid-fold (Jarvis on #2541).
    However its run ends, a body still running is sent SIGTERM and given
    20 s to ease back, fold (about 6 s) and let go; only past that is it
    killed. So none is left holding the servo lock or cut short.
  - Its folder is a new one in the unit's private `/tmp`.
  - `lamp.env` is synced to disk before it is linked into place.
- **No yes, nothing moves.** Without a yes, touched or said, within 2 minutes the lamp
  waits. It asks at most twice, 10 minutes apart. After that a person asks
  again by removing the record and restarting the unit.
- **The record.** `/var/lib/pai-body/first-stand.json`: `asks`,
  `outcome` (`no_answer`, `stood`, `stopped` or `failed`), `at_unix_ms`,
  and `shoulder` and `elbow` once it stood. The app and the rollback read it
  there.
- **It always ends well.** A failed stand leaves the lamp seated and the
  unit active (`RemainAfterExit`).
- **Not built yet.** The app showing the same line has no path on a moved
  lamp, which has no `pai-cloud`.

The body does **not** read that file one release forward, on purpose
(#1680's one exception, a safety rule): an option a newer measure wrote that
this build does not read still stops the body, and the journal names it and
says why ("pai-body: /etc/pai/body/lamp.env: --…: an option this build
does not read, written by a newer measure; the body stays still until this
lamp is updated"). A pose option may be a bound the arm needs, as
`--pitch-window` once was; a body that stands still until it is updated is
the safe failure, not one that moves on bounds it knows to be incomplete
(the first builder on #2071, 20 Oct 06:28).

**`pai-body-mood`** (#1682) tells a body one mood on its `--mood-socket`,
as the voice does: one `{"mood":WORD,"level":LEVEL}` datagram (level 128
unless given). The factory's steps use it to stand a body run by hand on a
private socket. It never opens the servo port. The body now judges the sender, so
only root passes it: a login user running it names no unit and is refused.

### Reading a run without stopping it

Two lines let a run be read from the journal while it goes on (#705), since
at rest the step lines come only every thirty seconds:

- **A fold's end**, once a fold reaches folded: how long from the first step
  the arm came down, where the shoulder and the elbow were told to go against
  where they are, the head and base the same, and whether it sat down for a
  strain since it was last folded, on the way up, standing or on the way
  down (`FoldSaid`, `src/bus_out.rs`). A fold that rises again
  before it is down is not said.

  `pai-body: step 351 folded in 6.0 s; arm goals [2657, 2602] ended at [2650, 2602]; head and base goals [1968, 2069, 2015] at [1950, 2043, 2015]; nothing retreated since it was last folded`
- **The reads not used so far**, at the first step and every five minutes:
  the exit report's `bad_reads` per joint and its count of retreats
  (`ReadsSaid`).

  `pai-body: step 15010 bad reads so far: base_yaw 0, base_pitch 0, elbow_pitch 0, wrist_roll 3, wrist_pitch 1; retreats so far 0`

Both are on, with no switch.

### Reading its exit report

`pai-body exit-report` reads a line or a whole journal on stdin, finds the
newest exit report the body printed (`{"port":…,"body":{…}}`), and prints it
as plain lines for the morning report. It never opens the port. Call the
binary the unit itself runs, by its full path: lamp-4ace's unit names a hash
folder (`/opt/pai/body/<sha256>/pai-body`) and has no `current`, the
product unit names `/opt/pai/body/current/pai-body`. It needs a body
built with `exit-report` (#1364): an older one takes `exit-report` as a bad
option and exits 2 with its usage. Read the journal with `sudo` and
`-o short-iso`, so the `at:` line says when the run stopped (with `-o cat`
it is unknown):

```
BODY=$(systemctl show -p ExecStart --value pai-body | sed -n 's/^{ path=\([^ ;]*\).*/\1/p')
sudo journalctl -u pai-body --since yesterday -o short-iso | "$BODY" exit-report
```

Exit codes: 0 the newest report was read; 1 there is none on stdin; 3 the
newest could not be read (cut short by journald or a kill mid-write): it says
so with its `at:`, and the previous readable report follows labelled
"previous readable report, not the newest", never in its place; 4 stdin
cannot be read.

lamp-4ace's 15:25:38 exit of 2026-10-17 reads as below (the test fixture,
`lamp_4ace_1525_reads_as_plain_lines`; its `peak_temperature` and
`goal_writes` were not quoted from the lamp and are made up):

```
at: 2026-10-17T15:25:38+0700 lamp-4ace lamp-body[811]:
stop: base_pitch (joint 2): temperature unreadable; last read 55, last good 60
stood: yes, steps 618587
bad_temperatures: base_yaw 817, base_pitch 9354, elbow_pitch 2356, wrist_roll 448, wrist_pitch 323
temperature_flaps: not in this report
temperature_settles: 10: base_pitch 59->55, base_pitch 61->55, …
peak_temperature: wrist_pitch 50, wrist_roll 48, base_yaw 47
arm_peak_temperature: base_pitch 62, elbow_pitch 58
bad_reads: base_yaw 0, base_pitch 0, elbow_pitch 0, wrist_roll 0, wrist_pitch 0
goal_writes: 618001
```

It reads the report by `BodyReport`'s own field names (`src/exit_report.rs`).
Every field but `stop` may be missing and then says "not in this report": a
body built before `bad_reads`/`bad_temperatures` (2026-10-17 08:25),
`temperature_settles` (10:34) or `temperature_flaps` (#1364) still reads
(`a_body_older_than_the_temperature_fields_still_reads`, a real lamp-52e6
exit of 2026-10-14). A field renamed in `BodyReport` fails
`a_joint_flapping_between_67_and_71_stops_on_heat`, which reads a real report
back and requires every line by name.

## On the bus

With `PAI_BUS=on` in its unit the body publishes on the lamp's bus
([bus.md](bus.md)) under the name `body` (`src/bus_out.rs`). Without it,
or with a bus it cannot use (said once in its log), it runs exactly as
before.

| Topic | Type | When | What |
| --- | --- | --- | --- |
| `body/joint_states` | `pai_msgs/JointState` | every fourth step: 12.5 a second | Where each joint is, how fast it is turning, how hard its servo is working, and where it was last asked to be |
| `diagnostics` | `pai_msgs/Diagnostic` | once a second, and once more when it stops; let go for its pose, once per change and the same again every 2 s | How the body is, under the name `body` |
| `body/hand` | `pai_msgs/Hand` | with every step passed on | Whether a hand pushes it (below, "A hand on the bus") |
| `body/gesture` | `pai_msgs/BodyGesture` | an event, each time, whatever the step | What became of a gesture: `{"name", "state"}`, `began` when the body begins it, `over` when it ends (played out, let go as it played, replaced by another, whose `began` follows its `over`, or ended by the run stopping: a goal refused, a surprise, asked to), `dropped` when one asked is dropped before it began (paused, a hand, held by a hand or busy under arbitration, another playing or asked after it, slumped, stale, refused whole by the anti-tip rule as `dropped: it would tip`) or one playing is ended for a higher ask (`ended: by WHO`, #1239) or by pai-control's `replace` (`ended: replaced by a newer motion`) or by reads that failed five steps in a row (`ended: 5 servo reads in a row were missed`, #8266), which no `over` follows. A long dance's second laid over its first (`ended: handed on to the next motion`) says the first `dropped` and, in the same step, `began` for the second under the same name: no `over` is said for the first, and the second's `over` is the dance's only one. A gesture still waiting to begin when the run stops is not in the body's last step, so nothing is said of it. Several in one step are each said. Said where the journal says `gesture NAME`, `gesture over` and `gesture NAME dropped: ...` (one `GestureSaid` reads both), so the two never differ, but for the journal saying a repeated drop once in five seconds. The publisher looks for listeners with every message, so one that subscribed before it asked gets the `began`. Read-only: it asks nothing and changes no motion. A gesture let go as it played (a joint could not keep up) began, so it says `over`, not `dropped`, though its journal line says `dropped: a joint could not keep up with it`. One the publishing thread has no room for is let go and counted apart from the steps (`gestures_let_go`); pai-body's last line says both counts. Under `--arbitration on` (#940), a `dropped` also says whose it was, why and who holds the body, so the asker that lost is told: `source`, the name its datagram gave (kept only up to 64 printable bytes, inline, so the motor loop never allocates; a longer one is not kept); `why`, the journal's own reason (`dropped: busy, skill`, `ended: by conversation`); and `by`, the holder's name, only when a skill or the conversation that named itself holds the body, never for a hand, a pause or a lamp that doesn't stand. The body carries each name with its priority (`playing_by`, `pending_by`), and who wins, and every goal it writes, is as without them. Of two asks read in the same step, the one dropped as it is read (`kept_of`) is told on `body/gesture` too, with its asker and the one that keeps the body as `by` (the reviewer on #1473: two skills asking at once). Each is left out when not known, and with the switch off the message is byte for byte `{"name", "state"}` |

The joints are `base_yaw`, `shoulder`, `elbow`, `head_roll`, `head_pitch`,
in the order of their servos' numbers, 1 to 5.

- **Angles** are radians from the middle of each servo's turn (count
  2,048), growing the way the counts do: 1,024 counts is a quarter turn.
  They are not angles from the lamp's home pose, and their signs are the
  servos', not a convention of the lamp's.
- **`velocity`** is worked out from two positions 80 ms apart. The first
  message has none.
- **`effort`** is the share of its full strength each servo reports
  (its load register over 1,000), from 0 to 1 and without a direction. It
  is a relative load. The servos do not report torque in newton metres.
- **`commanded`** is the goal the body last wrote; for a shoulder or an
  elbow it never wrote, where it found them.
- A message means nothing a second after it was sent, so a body that has
  stopped is not read as where the lamp is.

The report is `ok` with no message, or a warning:

| Level | Message | When |
| --- | --- | --- |
| `warn` | `seated: the elbow retreated twice in an hour (strained); hold its head a second, or run a health check, to let it stand again` | With the strain guard, until a person or a self-test lets it stand (above, "The strain guard"). Said before a warm joint (#7281) |
| `warn` | `seated: the elbow sat down hot twice in an hour; it stands again by itself once it reads under 50 for 5 min, or when its head is held a second` | With the seat's cooling, a hot seat that will end by itself (#7281) |
| `warn` | `resting: the elbow sat down hot; it stays folded until it reads under 50 for 5 min, and then someone speaks to it, holds its head a second or runs a health check` (or `… sat down for a strain; it stays folded until someone speaks to it, …`) | With the rest's cooling, from a sit-down until a person asks it up (above, "The strain guard"); said before a warm joint |
| `warn` | `shoulder is warm: it reads 55, and the body stops at 69` | Any of the five joints reads 55 or more. The body ends its run, or sends the arm down, at its heat stop, 69; the number said is the body's own (`Limits::temperature`), not a fixed one |
| `warn` | `its elbow pushed as hard as it may and did not move, in two long rests' tries: …` | Without the strain guard, after two long rests begun by a stand that never lifted (#4390) |
| `warn` | `the elbow strained: it read a load of 500 too long while standing, and the lamp sat down to rest` | With the strain guard, while it rests from a long strain |
| `warn` | `the elbow pushed as hard as it may and didn't move` | With the strain guard, from a stand that never lifted until it is let stand again |
| `warn` | `elbow is warming fast: from 42 to 50 within 5 min, and it is said warm at 55` | With the strain guard, a joint 8 °C warmer within 5 min while under 55 |
| `warn` | `its arm sat down for a strain three times in half an hour: it rests folded and may rise again in N min` | Without the strain guard, during the long rest |
| `warn` | `a joint met resistance and stopped pushing, 2 times in the last minute` | A commanded joint gave way within the last minute |
| `warn` | `My arm isn't folded all the way down, so I won't stand up. …`, or another of the run's asks above | The run will not stand, and nothing above is said; the `asks` fact carries it on every report of the run, whatever the level (#6834) |
| `warn` | `stopped, as it was asked to` | Its last word after SIGINT or SIGTERM |
| `error` | `stopped: head_pitch was pushed against (load 260)`, and one such sentence for each other reason in "When it stops" | Its last word when it stopped itself or would not start |

Its facts are the mood, how far it has stood up, the warmest joint and
its reading, and how often a joint gave way in the last minute and since
it started, and, in a run that will not stand, `asks`.

**Paused.** Whether or not it publishes, a body that can reach the bus
reads `robot/pause` at most once a second ([keeper.md](keeper.md), "Named
states and the pause"). Paused, every mood is rest and nothing else asked
of it is taken, and it sees nobody; a gesture or move playing ends eased
(`ended: paused`) and the awake window is cleared, so a standing lamp folds
at once, even with somebody in front of it (the first builder's yes of 29 Nov;
before, it folded only when its awake time ran out); its report says `state`
`paused`. Nothing kept on the
topic, or a bus it cannot reach, is not paused.

**Asleep** (#1362). With `PAI_HEAD_TOUCH=on`, a body that can reach the
bus also reads `voice/mute` every quarter of a second, and at once when the
voice speaks to it while it is taken to be asleep. While the voice says a
hand held on the head put the lamp to sleep (its mute with the reason
`sleep`, [alive.md](alive.md)), every mood is rest, it sees nobody, it is
held still and a gesture asked is dropped (`dropped: asleep`). A standing
lamp folds now, over `--stand-seconds` (6 on the product), even with
somebody in front of it and whatever its awake time, once a gesture from
outside already playing has ended: the slow fold is the sleep a person
sees, as Expression's sleeping pose alone moves the head 0.023 rad. The
head still takes Expression's sleeping breath. Woken by a tap, the voice
says it is open again, and the body stands up at once, the lift, before
any mood of the voice's; it then stays up for its awake time as after a
mood. Only the voice's word is taken (the topic's publisher `voice`): the
same from another part, a mute for another reason, a value older than its
three seconds, nothing kept or a bus it cannot reach is not asleep, and is no wake
either: a folded lamp stays down until a mood or somebody in front of it
stands it up. Without the switch nothing is read.

The loop that talks to the servos never waits for the bus. It hands
every fourth step to a thread of its own, which has room for sixteen; a
step that finds no room is let go and counted, and the count is written
to the log when the body ends.

Not shown: this has run on a development Mac against a bus in a
temporary directory (six tests, one of which offers 40,000 steps to a
full thread and holds each to under a millisecond). The program that
owns the servos is built for Linux only and was not run there with the
bus. Which way each angle's sign runs on the lamp has not been looked at.

## First run on a lamp

lamp-4ace, 2026-10-12 15:18 UTC, the build of `6dfc18bb8`, started by hand
while a played conversation ran. It found pitch 2,000, roll 2,043, yaw 2,015,
wrote the four profile registers the roll and yaw servos lacked, and moved for
66 steps: 59 goal writes, pitch to 1,973, yaw to 2,033, no missed read, peak
loads 104, 96 and 88. Then it stopped itself on `temperature`, joint 1: the
yaw servo's temperature register read 72 on one step. It had read 45 at start
and read 44, 44 and 45 on three reads at rest within the next two minutes, so
that was one reading taken while the motor drew current, not heat. The goals
were held at 1,973, 2,046 and 2,033, where the joints were.

Two changes followed. A temperature now ends the run only when it is read on
every step for a second, and the highest reading is reported either way. And
the home can be given: a stop that holds the head where it is no longer moves
the pose the next start works around. The load bounds were 160, 110 and 110
with two steps; they are 170, 150 and 150 with three, above what this run
read.

## Second and later runs on the lamp

Same evening, with `--home 1950,2043,2015`.

- With `--reach 100,15,50,120 --speed 120 --servo-speed 300
  --servo-acceleration 60` it stopped itself 14 s after start on `load`,
  joint 4: asked to tilt, the roll servo stayed at 2,047 (four counts from
  where it was found) while its load rose to 156. In its first run it had also
  stayed within three counts, at a load of 96. In this folded pose the head
  does not roll that way. Roll is switched off there since (`--reach
  100,15,1,120`); which way it is blocked, and by what, has not been looked
  at.
- With roll off, across four played exchanges (two lines it ignored, two it
  answered) the body's own log shows: listening, pitch 1,950 to 1,911 in
  about a second; thinking, pitch to 1,878 and yaw from 2,023 to 2,108 one
  time and to 1,920 the next; speaking, yaw back and pitch moving between
  1,919 and 1,947 with the voice; then home. No stop, no missed read, loads at
  or under 84, and a commanded joint never more than 18 counts behind its goal
  while moving. The yaw servo comes to rest 8 to 15 counts short of its goal
  and holds there at a load of 44 to 72; roll rests 4 counts off at 28.
- Photographs from the office iMac, about a metre away, show the head turned
  during thinking and facing the camera during listening and speaking.

Since then a joint that has rested for a second within 24 counts of its goal
is given its own position as the goal, so that nothing pushes at rest.

It then ran for about 1 h 40 min of played exchanges without a stop, until
it was stopped by hand, and for 11 minutes after it was started again. Then
it stopped itself on `load`, joint 5: the head, coming down from its thinking pose as an answer
began and nodding on the first syllable, read 217 on the third of three
steps over 170. It was within 6 counts of where it had been and 19 from its
goal, the other joints read 28 and 56, and nothing was in its way. Peak
load on the yaw joint in that run was 104. From this: the nod is 15% of the
reach where it was 25% and follows the voice a third more slowly, the
commanded pose changes speed at six times the top speed a second where it
was eight, and the load rule wants six steps in a row, not three.

Three minutes into the next run it stopped the same way, at 190, the head
9 counts short of its thinking pose with the base turned to one side; it
had reached that pose at a load of 74 twenty minutes before. A photograph
shows nothing against the head. What resists it there is not known. Since
then a joint that meets resistance gives way and goes on (see "When it
stops").

That showed what the resistance was. In the next run, 18 minutes in, the
head gave way three times in 35 s and the run ended on the fourth: each
time it sat at 1,936 or 1,937 with its goal 3 to 8 counts above, the goal
of a small nod, and did not move while its load climbed from 48 past 170
in a second and a half. The nods had been made smaller the same night and
had gone under what the joint can move. Since then a joint that has
arrived rests until it is asked for a move large enough to make. Twelve
counts was not enough: over the next ten minutes the head gave way four
more times, each time at rest at 1,937 and asked to lift 11 or 12 counts,
which it did not begin to do while its load passed 170. It lifts 40 from
rest without reading over 90. The bound is 20 counts now.

## The force its servos are allowed (lamp-4ace, 2026-10-14)

The old runtime capped the force of the three joints that carry the lamp
(the base's turn, the shoulder and the elbow) at 600 of 1,000 while it
ran, so that the arm gives way sooner against a hand, and measured what
that cost in lag ([v1-verdicts.md](v1-verdicts.md), HAL-4.5). This body
writes no such cap, and what the servos hold had never been read.

It was read on 2026-10-14 at 07:48, with the body stopped for the few
seconds it took and nothing written: one read instruction for each
register and servo, from a script on the lamp, each reply checked by its
checksum. The names are the servo's published register table's, not
checked against this firmware.

| Register | Base turn | Shoulder | Elbow | Head roll | Head pitch |
|---|---|---|---|---|---|
| 16, the force limit it starts with | 1,000 | 1,000 | 1,000 | 1,000 | 1,000 |
| 48, the force limit now | 1,000 | 1,000 | 1,000 | 1,000 | 1,000 |
| 40, torque on | 1 | 1 | 1 | 1 | 1 |
| 36, the load at which it protects itself, in hundredths | 80 | 80 | 80 | 80 | 80 |
| 35, for how long, in hundredths of a second | 200 | 200 | 200 | 200 | 200 |
| 34, the force it falls back to then, in hundredths | 20 | 20 | 20 | 20 | 20 |
| 28, the current at which it protects itself | 310 | 310 | 310 | 310 | 310 |

So every joint may push with all it has. What makes the arm give way
today is this program alone (a load over its bound for six steps, a
joint off its goal for half a second, warmth: "Standing up" above), and
behind it the servo's own protection, which lets go only after two
seconds over 80%.

What the lamp's own movements use: the run of the body that ended with
that reading had every stand-up and gesture of a night's played tests in
it (204,330 steps, no retreat). Its report gives the highest load each
joint read: 428 at the shoulder and 490 at the elbow, and 229, 60 and
156 at the three joints of the head and base. A cap of 600 is above all
of them, so on this unit it would cost ordinary movement nothing, and it
would take four tenths off what the arm can push with against a hand or
an edge.

The cap is `--force-limit N`, off unless given. At start, after the
servos' speed and before anything moves, the body writes it (register
48, two bytes) to the base's turn, and to the shoulder and the elbow if
the lamp may stand, and reads it back from each; a joint that reads back
anything else ends the run there, with nothing moved. The servo keeps it
until it loses power and then starts again with its own. The load bound
comes down with it: a joint capped at 600 never reads 950, so a bound
left there would be a guard switched off. Unless `--arm-load` says
otherwise the bound is 40 under the limit (560 for 600, over the 490 this
lamp's own movements reached), and an `--arm-load` at or over the limit
is refused. The report has `force_writes` and `force`.

Two tests against the simulated servos: the write byte for byte, to
which joints, before the first goal, and nothing written without the
option; and a servo that does not keep the limit, which ends the run
before anything moves. One for the option.

**On lamp-4ace since 08:01 on 2026-10-14, at 600.** One scene, played to
the body with no sound, once without the cap and once with it: the body
was told on its own socket what the voice would tell it (listening for
eight seconds, so that it stands; thinking; then speaking, with a nod, a
shake of the head, a stretch and a laugh asked for), while its joints
were recorded from the bus at 12.5 a second and the lamp was photographed
every five seconds.

| | Without the cap | With it at 600 |
|---|---|---|
| Highest load read: base turn, shoulder, elbow | 192, 368, 481 | 192, 316, 438 |
| Farthest from its goal: base turn, shoulder, elbow, in counts | 76, 95, 68 | 72, 81, 58 |
| The shoulder's way up, 609 counts | 9.2 s | 9.3 s |
| Gestures begun, and let go | | 3, 0 |
| Sent back down, or met resistance | | never |

The body's own report of the run with the cap, which reads every step
and not twelve times a second: 3 writes of the limit, 600 read back, the
elbow's highest load 508 and the shoulder's 340, nothing dropped. Read
afterwards with the body stopped and nothing written: the base's turn,
the shoulder and the elbow hold 600 and will start again with 1,000; the
head's two joints hold 1,000. In the photographs it stands upright and
moves as it did.

So on this unit the cap costs its own movements nothing that one scene
can show, and the elbow's 508 is 52 under the bound that sends the arm
back down.

**Not shown:** that the arm gives way against a hand, which is the point
of it and needs a hand; a cold lamp, a warm one, or another unit, where
the same movements may ask for more; and anything about leaning: this
body still has no check that a pose keeps the lamp on its base. One
oddity in the same report: the highest warmth read was 150 for
two of the three head and base joints, which no servo here has been; a
single bad reading counted as a peak is the likely cause, and the guard
that acts on warmth needs a whole second of it.

## Giving way to a hand

Not yet tried by a hand on any lamp. Everything in this section is what
the code does against simulated servos.

V1's lessons, kept by the fifth builder's person: a short bump should
give way and come back gently; a person who holds or adjusts the head for
longer than about a second wants it to stay where they put it, and on V1
a hand held for that second made the joint go limp; the joints that carry
the lamp's weight (the shoulder, the elbow) must never go limp, since on
V1 releasing them dropped the arm with nobody touching it; and a joint
held still against its goal must not cook.

`--give-way return|stay|off`, `return` unless given (since #703: shown by
hand on lamp-52e6 on 2026-10-15, see
`docs/verification/give-way-hand-lamp-52e6/`). With `--give-way off` the body
does exactly what it did before the option, write for write.

**Both modes: a joint that pushes without moving is told to stop.** Any
of the five joints the body writes (the three it commands; the shoulder
and the elbow of a lamp given `--stand`) whose goal is more than 6 counts
from where it is, whose load is over 100 and which moves no more than 6
counts for 1.5 s, is given its own position as its goal (not one that gave
way and may be in a hand: held where a hand left it, it would never come
back). A folded arm at rest (its goal kept where it came to rest) has
nothing to push at but a hand: it is held where the hand has it for two
seconds, as a joint that gave way is, and then its goal goes back to where
it rested, the hand given way to again if still there. On lamp-52e6 on
2026-10-15 a hand lifted the folded elbow 103 counts; held there for good,
the next start found it 99 counts off its way and the lamp would not
stand. Otherwise it is held there
until what is wanted of it moves 20 counts or more from what was wanted
when it stalled (a new mood, the arm rising or folding), and then follows
again.

The exception is a fold that meets its stop early. When the folded shoulder
or elbow stalls 7 to 50 counts above its measured fold, the body holds the
reached position for two seconds, and keeps that goal for this rest if the
readings stayed steady, the joint was aiming at its measured fold, and the
stall was neither a hand carrying the joint away nor a repeated stop at the
same position (#8659). This also covers a stall just before the fold ends.
The saved pose stays unchanged. A stop kept this way may have been a hand or
something since taken away, so three minutes on, and then every five, the
fold is tried again: the goal goes down 10 counts a second and never more
than 12 under the joint. A joint that follows comes down onto its fold; one
that does not move for half a second keeps its stop.

A head or base joint that stalls while a gesture plays, and was not
carried there by a hand (the hand case, below in "A hand on the bus"), is
held instead until what is wanted of it with the gesture laid over moves 20
counts, so the gesture's later frames (its return) still drive it, and in
any case no longer than the gesture: the rest that follows is then the pose
the lamp stands in, never where it stalled. On lamp-06c1 (#3691) glad held
the head 110 counts up for 1.6 s, it stalled 27 counts short under its own
weight, and held on the mood pose alone it stayed up through the gesture's
return; the rest then kept that pose for 2.5 minutes. A stall a hand
carried in a gesture is held as with no gesture. Torque is never written
off for that. A joint that stops again within
6 counts of where it last stopped is held again but not counted in `stalls` and not
logged; a joint that has moved freely away, unloaded, for a second forgets
that place, so a later stall there is counted. On lamp-4ace on 2026-10-15 a standing shoulder
resting short of its goal under its own weight was counted and logged twice
a minute with nobody touching the lamp (67 lines in 28 minutes), each time
a scene moved its goal a little and it stopped at the same place. A hand that
takes a joint elsewhere and stops it there is counted as before. Why these
numbers:

- 1.5 s is longer than the rules already there take to stop a joint
  pushing at rest (arrived for 0.3 s, at rest for 1 s), so it catches only
  what they leave pushing, and shorter than the servos' own protection
  (80% load for 2 s, then 20% of their force: on the shoulder or the elbow
  that is the arm dropping), so this acts first. Heat comes from minutes
  of pushing, not seconds: the elbow on lamp-4ace reached 69 °C one day
  with the head resting on the base.
- A head whose own make holds more than 100 to stand is given its own
  bound for its pitch, in its `lamp.env`: `--head-stall-load LOAD`, 100 to
  230, under the head's own load bound (240 for six steps), so a head pushed
  hard is still stopped by that. lamp-75c9's head stood up holds 140 short
  of its goal: at 100 it was told to stop pushing 20 counts low each time it
  stood (28 Oct, 11:01 to 11:22), and at 230 it reached its goals with no
  stall in 18 minutes of following a hand (18:13 to 18:31). The same bound
  is the one a head that gave way is judged pushed by under `--give-way`. A
  hand that is light on the head (under the bound) is not felt as one there.
- 100 of 1,000 is over what a joint at rest at its goal reads on
  lamp-4ace (the head 68, the base resting short 44 to 72) and under the
  100 to 150 that lamp-52e6's shoulder pushes with for as long as it
  stands, 22 to 34 counts short of its goal.
- A standing shoulder or elbow carries the arm, so for those two the
  bound is the load each read once the lamp stood up (`stand` settled)
  plus 100, never under 100; rising, folding or folded it is 100 again.
  On lamp-4ace from 2026-10-15 to 16 the shoulder stood at a load of 112
  (elbow 23) and its own weight made 426 shoulder `stalls` in 3 h 50 min
  at rest. 100 over is twice the 50 lamp-52e6's standing shoulder wanders
  (100 to 150) and far under a hand stopping the arm, which reads hundreds
  (the arm's own bound, `--arm-load`, is 950). The head keeps 100,
  unless its lamp's `--head-stall-load` says more (above).
  That load is learned only while it reads 200 (100 + 100) or less, over
  what a free-standing arm carries (lamp-52e6 100 to 150, lamp-4ace 112):
  an arm already held by a hand or an obstacle when `stand` settles reads
  more, and learning that would lift its bound out of reach of the same
  push. Until it stands under 200 its bound stays 100.

The report counts each joint's (`stalls`: head pitch, head roll, base yaw,
shoulder, elbow) and the log says each one with the joints' positions and
loads.

**Both modes: a hand never ends the run.** For the three commanded
joints. A joint held more than its tracking (30 counts) off its goal for
120 ms while its load is over 100 gives way as one over its load bound
does: lamp-52e6's base turned 38 counts by a hand on 2026-10-15 read 120,
under the 220 that bound is. And while a joint that gave way is held, its
load and tracking are judged over a second instead of 120 ms and half a
second, since that is what a hand moving or holding it looks like: still
in the hand a second on, it gives way again where it is. Each step that
still reads the hand (its load over the bound, or the joint moved off where
it was put) keeps it held at least a second more, so one quiet read in
between is not the hand gone: on lamp-52e6 on 2026-10-19 a base held gently
read 172 to 196 with quieter reads between, was sent home into the hand
every two seconds, and the person felt it stiffen and jerk (#1115). The
bound is the lower of the joint's own and 100 only once the joint is more
than 15 counts from where its hold began (or where a hand left it, under
`stay`); still within that, only its own bound counts, so a joint resting
still at its own load over 100 is let go after its ease and goes back to
its moods and home, as any eased joint does, unless it went over the full
bound in this hold and still presses over its own rest load (by its load
alone, not by how far it stands from where it first gave): a still press at
300 easing to 130 on the head's 240, from a rest of 25, stays a hand and
its hold renews against the lower bound. On lamp-06c1 on 23 Oct the
head pitch read 124 to 136 at rest, its position unmoving all night, and
judged against 100 it was held for good, out of moods and home. On 22
Oct it gave way because its goal wandered 20 to 25 counts off it while it
never moved: its hold begins where it stood, not at that goal, unless it
moved from where it last tracked, as a hand moves it. A hand
that moves the joint, or presses past its own bound, still keeps it held.
On lamp-52e6 the
same morning, before this, a hand tilting the head took it 45 counts past
where it had given way and the run ended on tracking, and the third such
end in ten minutes left the lamp without a body. Under `--give-way` the
fourth give in a minute does not end the run either: a person may move
it as often as they like.

**`return`: a joint that gave way comes back,** as without the option
("When it stops"), once the hand has let go.

**`stay`: moved by a hand, it stays where it was put.** As above, and:

- In a hand for a second in a row (its load over its bound, or over 100
  if that is lower and it is off where its hold began, or it kept more than 15 counts off the goal it is held
  at), and it has been moved more than 15 counts from where it gave way
  (from its goal, for a joint that gave way because a hand had already
  moved it off it): a hand moved it. On lamp-52e6 a hand lifting the head
  6 degrees read 100 to 130, under the head's 240, and gave way 30 counts
  in; judged against 240 and from there, the head came back instead of
  staying. Judged against 100 it came back again (run 4): held 30 to 40
  counts off its goal, the light head on its soft servo read only 90 to
  130, around the bound and never over it for a second. A joint resting
  at its goal is never taken for a hand. Where it
  is becomes where it is left, inside the same reach and window as every
  goal (a hand that takes it past the reach leaves it at the edge, where
  the servo takes it at its own speed), and what the lamp is doing then
  is laid from there: later moods are relative to it. It is held two
  seconds more, so a hand still on it can go on moving it. The report
  counts each (`kept_where_put`) and the log says it.
- The same second and it has not moved: something holds it; it gives
  way again where it is, as with `return`.
- A bump that does not move it, or a hand that moves it for under a
  second, gives way and comes back as with `return`. A hand that lets go
  before the second sees the joint go back at the servo's own speed to
  where it gave way, and then to the pose its mood wants.

**`--limp on` (with `--give-way`; on unless given while it gives way, since #703, and off with `--give-way off`): a hand makes the
head and base go limp, as V1 did, while the arm keeps holding.** The hardware team's requirement: the lamp must
slump rather than let a servo be damaged. Under a hand that would strain a
servo it lets go, as the old runtime did, and never holds on. Until 2026-10-14 a joint that gave way only had its
goal set to where it was, its torque left on. On lamp-52e6 that day, run
with `--give-way stay` and the old overload option, a person could not push the
head at all and feared breaking it: the journal shows the roll moved from
2,019 to 1,958 at a load of 256 and the yaw from 2,035 to 1,986 at 188,
each giving way by its goal while the servo held stiff. On V1 a hard hand
made the lamp go limp at once.

V1 (`robots/lamp/servo_overload.json`, `hal/board/servo_overload.py` and
`hal/drivers/motors/animation_service.py` on `main`) stopped a joint
whose load read over its contact floor (base yaw 55%, head roll 75%, head
pitch 65%) for 0.05 s, pinning it where it was; if it was still pushed
for `release_after_s` (1.0 s), by a load over the floor that stopped it
or held more than `CONTACT_RELEASE_LAG` (1.0 degree) off where it was
pinned, the overload cut-off took over and torque went off on every
servo, so the lamp slumped, and was taken again 120 s later
(`retry_s`). The shoulder and the elbow had no fixed contact floor there
(their off-playback floors were load 57% and a lag of 14 and 12
degrees), but the cut itself dropped them with the rest. The body handles contact as follows.

- **Stopping.** Head pitch over 650, head roll over 750 or base yaw over
  550 of 1,000 (with `--force-limit`, the yaw's floor is 55% of that
  limit) for 3 steps (60 ms), or over the joint's own bound for six steps
  as before, whichever comes first, and the joint stops where it is: its
  goal becomes its position, as above ("When it stops").
- **Letting go.** Only a joint stopped by its contact floor, as only
  V1's contact stop handed over to the cut-off; one that gave way by
  `--give-way`'s lower bounds gives way and comes back (or stays) as
  above, never slumps the lamp. On lamp-52e6 on 2026-10-15 a head lifting
  itself after a slump, 37 counts short of its goal at a load of 144,
  gave way by the lower bound, read as a degree off where it gave, and
  made the lamp slump again every two minutes with nobody touching it.
  Still pushed in the second after it stopped (50 steps in a row): its load over the lower of the bound that stopped it and its
  floor, or more than 11 counts (about a degree) from where it stopped.
  Then the lamp lets go as under overload, but of the head and the base
  only: torque off on head pitch, head roll and base yaw, while the
  shoulder and the elbow keep their torque and their last goal, so a
  standing lamp stays standing (#3702: onboarding's giving-way step asks
  a person to push the head, and a lamp whose arm collapsed under that,
  `stand 0.00`, read as broken; V1 dropped the arm too). Nothing is
  written for 5 s, then the head and the base are held where they lie
  and brought home slowly, as after an overload; the arm, which never
  moved, is not lowered and its stand is kept. The arm held through
  those 5 s keeps the overload rule (the main loop's `trip_at` level for
  `OVERLOAD_STEPS` steps in a row). A person pressing the limp head down into a standing lamp strains
  the shoulder or the elbow, and one that trips lets go of all five as an
  overload does, a second entry in `released`, its 120 s rest and its
  second-within-ten-minutes end, rather than let a servo be damaged. The
  report's `arm_peak_load` and `arm_peak_temperature` include the rest. V1
  rested 120 s here too, its `retry_s`, which is for a servo cooling
  from overload; a hand is not heat, and a lamp limp for two minutes
  after a push reads as broken, where a creature pushed hard flops and
  gathers itself within seconds (the first builder on #780). 5 s is a
  little over V1's contact pause (`pause_s`, 3 s). The servos do not
  need longer: through run 8 on lamp-52e6 (2026-10-15 14:14 to 14:21,
  the slump included) the shoulder and the elbow read 44 to 48 °C, far
  under the 69 at which the body stops, and a hand on the base for a
  second or two warms nothing. A slump from arm overload still rests 120 s. The
  report counts it in `released` and, per joint, in `released_by_hand`
  (pitch, roll, yaw); the log says so. A first version (2026-10-15 13:41
  on lamp-52e6) let go of the base alone: the head did not slump, as the
  person noticed, unlike V1; the head is let go with it since.
- **A hand never ends the run.** Pushed again once it is up, or while it
  is brought up (a load or a tracking that would end the wake), it lets
  go again, as often as it is pushed: the rule that ends the run on a
  second trip within ten minutes applies only to arm overloads. On
  lamp-52e6 the first version's run ended on the base's load (236) with a
  hand still on it after it was taken again.
- **Found far off at start.** A base further from home than waking
  brings back (400), as a hand may leave it after a slump, is taken hold
  of where it lies and the lamp runs from there, its home moved by as
  much, as V1 took hold where the joints lay; never the head's pitch,
  which carries the head, nor its roll: a roll found up to half a turn off
  is woken home slowly like any joint, so that its degrees keep counting
  from `--home` (#9092). Without `--limp on` it is refused as
  before (on lamp-52e6 the base 545 counts off was refused at every
  restart, and the lamp had no body).
- **A shorter push** (a bump, or a hand that lets go within the second)
  gives way and comes back as before, its torque never touched: with the
  torque on, the servo pulls the joint back to where it stopped, and it
  is then asked for what its mood wants.
- **Asked to stop** while slumped, the body leaves the lamp as it lies,
  torque off, as under overload.

There is no chime. The body has no speaker.

Five tests against the simulated servos and one for the option: a short
push gives way and comes back, and so does a head moved for half a
second; a head moved 30 counts by a hand for 1.5 s stays there while the
lamp rests and the next mood lifts it 40 counts from there, no goal
jumping; a head pushed 150 counts up with a reach of 100 is kept at 100;
a head stopping 27 counts short of its goal at a load of 130 is told to
stop 75 to 78 steps after it stopped moving and is not pushed at again
while the mood is the same, and without the option goes on pushing; a
standing shoulder 30 counts short at 150 is held where it is, and no
torque write is ever anything but on; told to come back, a head tilted 60
counts by a hand at a load of 240 and held for three seconds, and a base
turned 40 counts at 120, give way, the run goes on, and each is back
where it was once let go, while without the option the same hand ends the
run; a folded elbow lifted 200 counts by a hand for three seconds is
given way to and is back where it rested once let go, and without the
option it has no stall rule and its goal never leaves where it rested;
a light head lifted 40 counts at 120 and held a second and a half stays
at 1,920 when told to stay, and is back at 1,960 when told to come back.

Four tests for `--limp on`: a base turned 30 counts by a hand at 600 and
held makes the lamp slump about a second after it stopped (torque off to the
head and the base, byte for byte; a standing arm is never written torque off
and stays standing), nothing is written for 5 s (and it is taken hold
of within a second after), and each joint is then held where it lies; pushed again once up, or while it is brought
up, it slumps again and the run goes on; without `--give-way` and
`--limp` the run ends on its load with no torque ever written. A base
found 545 counts from home starts held where it lies with `--limp on`
and is refused without it. A base pushed for 0.7 s gives way and comes
back, its torque never written; 700 on the head's pitch for 80 ms gives
way only with `--limp on`; an elbow pushed at 900 for 2 s is never
let go; and after a slump a head that sank 60 counts and lifts itself
home 37 counts short at 144 does not make the lamp slump again.

**Not shown:** that any of it is right against a hand. Whether a real
hand reads over the load bounds and the floors while it moves a joint
(V1's floors were set on lamp-a0ae and lamp-52e6 with its own loop),
how the lamp looks to the person while it slumps and is taken again, whether 1.5 s and 100
suit lamp-4ace's or lamp-52e6's servos, and what the temperature of a
joint held for minutes does with and without it. The measurements task 24
asks for (by hand, standing and folded, through a kitchen scale) have not
been made.

### Test input: --hold-from (#2668)

`--hold-from ABSOLUTE_FILE` is for tests on a lamp only, so a row a hand
on the head has shown once can run again with no person there. No product
unit passes it, and a test checks every file under `deploy/`
(`nothing_deployed_passes_a_test_flag`). The file's first word is read at
most every 100 ms (`hold_in::LOOK_EVERY`, a small read, never waited on):
`held` is the head's pitch held by a hand; `free`, any other word, an
empty file or none is no hand, and a file removed is a hand let go.

While it says `held`, the body takes the head as held exactly where a
joint that gave way would count (`in_hand_now`): a skill's or idle
gesture playing ends `ended: by a hand`, eased out, one waiting or asked
is dropped as held (`dropped: held by a hand`, or `dropped: a hand holds
it` with `--arbitration` off), no shift at rest starts, and the head's
pitch keeps the goal it has, asked nothing, as a hand's hold pins it.
Nothing of the giving way itself runs: no torque is written, no servo's
load or tracking is judged differently, nothing is counted as given way
or released by a hand, and the other joints follow the mood as ever. When
it says anything else the hand is gone on the next step, and the head
moves on from where it was held, no jump. It holds through a pause or a
hand's sleep, as a real hand would.

The journal says at start `pai-body: hold from a test input: FILE
(--hold-from, a test flag no product unit passes)`, then `step N hold from
a test input: the head's pitch held by a hand` and `... the hand lets go`
as it changes, and each `ended`/`dropped` line about a hand while it holds
ends `(the hand from a test input, --hold-from)`, so a lamp's result can
name it. `body/gesture` says the same as for a real hand, and `body/hand`
says `pushed` while it holds (#2904), so what a push ends, a skill's
search and the voice's, can be run from it. Tests:
`a_hand_from_the_test_input_is_said_as_a_push`,
`a_skill_gesture_playing_ends_by_a_hand_from_the_test_input_eased_out`,
`a_skill_gesture_still_waiting_is_dropped_by_a_hand_from_the_test_input`,
and `hold_in`'s own for the file.

### Test input: --miss-from (#8266)

`--miss-from ABSOLUTE_FILE` is for tests on a lamp only, so a row about a
gesture that meets a missed servo read need not wait for the wire to miss
one (0 in a night's run on lamp-52e6, 3 in 17,124 steps in another). No
product unit passes it, and a test checks every file under `deploy/` and
every lamp unit anywhere else in lampOS (`nothing_deployed_passes_a_test_flag`).
The file is read at most every 100 ms (`hold_in::LOOK_EVERY`, a small
read, never waited on). Each write of it whose first words are `miss N`,
N from 1 to 25, asks once: the body's next N reads of the servos in its
run fail at the point a read with no reply fails (`Asked::missed_by_test`),
so what follows is the wire's own miss path and nothing else changes: no
goal, torque or motion of its own. A write is told from the last by its
time or its text, so the same text written again within the clock's tick
is not seen; write another, or remove the file first. Any other text, an
empty file or none asks nothing, and a file already there at start asks
nothing, so a body started again does not miss for an old test. An ask
while some are still to miss keeps the larger count. Per the rules above,
1 to 4 hold a playing gesture's frame and it plays on to its `over`; 5 or
more end it as `ended: 5 servo reads in a row were missed`; 25 end the
run as a wire silent for half a second does.

The journal says at start `pai-body: missed reads from a test input:
FILE (--miss-from, a test flag no product unit passes)`, then `pai-body:
N servo reads to miss, from a test input (--miss-from)` for each write it
takes. Tests:
`one_or_three_reads_missed_on_purpose_leave_a_gesture_playing_to_its_end`,
`five_reads_missed_on_purpose_end_a_playing_gesture_and_say_so`,
`no_reads_missed_on_purpose_unless_asked`, and `miss_in`'s own for the file.

## Letting go under overload

During a hand's five-second rest under `--limp on`, the shoulder and
elbow keep holding the lamp up. The body still monitors them for overload.

- **When.** Either held arm joint reaches a load of 800 on 75 steps in a
  row (1.5 s). For a standing arm with a force limit the threshold is 80%
  of the limit, for example 480 at lamp-4ace's 600.
- **Letting go.** Nothing more is asked of the joints. Torque off
  (register 40, 0) is written to all five, each acknowledged; one that
  does not acknowledge is tried again on the next step. The lamp slumps.
  The report lists each time (`released`: the joint, the load that
  tripped it, the seconds since the body started) and the journal has a
  line when it lets go and one when it takes hold again.
- **Resting, 120 s.** It reads all five every step, so the report and the
  bus go on showing positions, status and warmth, and tells systemd it is
  alive. Moods, gestures and what the eyes see are taken and dropped. No
  goal is written: a goal written to one of these servos turns its torque
  back on (lamp-52e6). Asked to stop (SIGINT, SIGTERM), it ends there with
  torque left off; so does a wire that fails for half a second.
- **Taking the lamp up again.** Every joint is taken hold of exactly as
  `--torque on` does at start: its goal written as where it is, then
  torque on, each acknowledged; one that then moves more than 12 counts
  ends the run. What the servos read now is what later reads are judged
  against, since torque off and on may change a flag. A commanded joint
  left with a flag ends the run. Then the head, its roll and the base are
  brought home along the `--wake` path, whether or not `--wake` was given,
  exactly as after a power cut ("Waking"): a stir, a pause, then the rest
  at 20 counts a second at most (`--recover-speed` when given), never away from home; a head that drooped
  and must lift has its goal led up to 80 counts ahead of it, may lag up
  to 100 on the way, and one that stops within 50 counts of home is woken
  where it settles, the run then starting from there with its home moved
  by as much (`home` in the report). The wake's record is in `released`
  (`woke`), not in the start's `woke`. Before that, a shoulder left up
  over an elbow that fell folded (how a standing lamp slumps: on
  lamp-52e6 on 2026-10-16 the elbow fell from 2,595 to 2,080 in the rest
  and the shoulder stayed at 2,650) is lowered onto its folded count
  exactly as after a power cut ("Waking"), whether or not `--wake` was
  given, the head, the base and the elbow held where they lie; `lowered` in the
  report is then that one. The lamp is then folded: it counts as folded
  (`standing 0.00` on the bus, no `stand 1.00` in the journal while it is
  let go or taken up), its head is brought to its folded home, and the
  next mood other than rest, or a person in front of it, stands it by the
  ordinary way up with every check that way has. Without this, that run
  on lamp-52e6 refused to stand for good and sat 15 minutes with its
  shoulder up and its elbow down, its head pushing at a home that does
  not fit that arm, until a restart. Every step of this lowering (some
  22 s) is a step of the run and is watched, so systemd hears from the
  body each step (`WatchdogSec=5`); at start the same lowering comes
  before READY=1, when the watchdog is not yet armed. The read of the
  arm's torque before it, if it fails, is tried again for half a
  second, as any read of the run. A lowering that fails holds every joint where it is
  and ends the run, and the whole lamp is then let go (torque off), as at
  start. A stop asked during this lowering (SIGTERM, some 22 s) does neither:
  it holds every joint where it is with torque on, the shoulder part way
  down over a folded elbow, and the next start lowers it the rest of the
  way (`--wake`, "Waking"). The held joints' loads during it are kept with the
  run's peaks (`peak_load`, and the elbow's in `arm_peak_load`), so a run
  shows how near they came to their bounds. A hand's slump (`--limp on`) never lowers the shoulder, since the arm
  was never let go. Otherwise the arm is not lifted by that: it stays where
  it slumped until a mood or a person in front of the lamp next asks it
  to stand, and then rises by the ordinary way up from where it is, if
  that is on the way between folded and stood up; if not, the lamp runs
  folded and says why (`standing_refused`), as at start.
- **A second time within ten minutes** of the first, it lets go as before
  and the run ends there, torque off (`overload` in the report): a joint
  that keeps fighting should be looked at, not tried again.

**Not shown:** that any of it is right on a lamp. No hand has tried it;
whether a slumping lamp falls somewhere it should not (on V1 an arm let
go dropped with nobody touching it, which is why `--give-way` never
lets go of the shoulder or the elbow), how far the head drops onto the base and whether the
wake then brings it back as tested (after a power cut on lamp-52e6 the
head drooped some 250 counts, and a standing lamp's shoulder stayed up
at 2,633 while the elbow fell folded: an arm left like that is off its
way, so a standing lamp that lets go would most likely run folded
afterwards), and what heat does: whether 1.5 s at
80% warms a joint at all, and whether two minutes off cools one. The
level of 80% of a force limit is reasoned, not measured.

## lamp-52e6

The fifth builder's lamp, from 2026-10-14. The old runtime was stopped and
disabled there the same morning; the units it runs are in
[`deploy/lamp-52e6/`](../deploy/lamp-52e6/README.md). How it differs from
lamp-4ace, as read on it with the old runtime stopped:

| | lamp-4ace | lamp-52e6 | Where it was read |
|---|---|---|---|
| Joints found at rest: yaw, shoulder, elbow, roll, pitch | 2023, 2052, 2047, 2053, 1950 | 2035, 2053, 2069, 2035, 1771 | `pai-body-inspect`, torque off |
| Torque when the body starts | on, left so by the old runtime | off on all five once the old runtime stopped; the body refused ("torque is not on") | `pai-body-inspect`; the body's own refusal |
| `--home` | 1950, 2043, 2015 | 1771, 2035, 2035 | found at rest. lamp-4ace's head rests leaning toward the base; this one's rests at the old runtime's rest pose (1770), which is why 1950 is refused here |
| `--folded-arm` | 2048, 2047 | 2053, 2069 | found at rest |
| `--stand` | 1772, 2043, 2015, 2657, 2602 | 1772, 2035, 2035, 2657, 2602 | lamp-4ace's pose with this lamp's roll and yaw |
| `--gaze` | 727, 553 | 782, 557 | measured here the same way, below |
| Servo limits in each servo's memory (yaw, shoulder, elbow, roll, pitch) | pitch's lower limit 1657; the rest not read | 809–3239, 2047–3799, 0–4095, 1065–2413, 1451–3067 | read without moving |
| Gains each servo holds, P, D, I (yaw, shoulder, elbow, roll, pitch) | not read | 16/32/0, 16/32/0, 32/32/10, 16/32/0, 32/32/10: the old runtime's, kept in the servos; this body writes none | read with the body stopped |
| Head roll, folded | meets something four counts from where it rests | moves 23 counts one way and 27 the other from 2,040 and stops 13 to 17 short of a goal 40 away, at a load of 64 to 80 | a goal stepped by hand with the body stopped |
| The shoulder standing | | rests 22 to 34 counts short of 2657, pushing at a load of 100 to 150 for as long as it stands | the body's log, two runs |
| The elbow folded | | at its goal, still reading a load of 120 to 140 | the body's log, two runs |

What follows from it:

- **Torque.** With nothing of the old runtime left to give its servos
  torque, the body takes hold itself: `--torque on` sets the goal of a joint
  found without torque to where it is, then writes torque on. Tried on
  2026-10-14 with the yaw and roll servos' torque switched off and their
  goals 12 and 16 counts from where they stood: without the option the body
  refused ("wrist_roll torque is not on"); with it, two torque writes, both
  joints read the same position after as before (2061 and 2049), and the
  run went on for 282 steps until it was stopped. A goal written to these
  servos while their torque is off turns their torque back on, so a stale
  goal cannot be made by hand that way; the 12 and 16 counts were the ones
  the servos held.
- **The start window.** The head must be found between 1,760 and 2,020; on
  this lamp it rests at 1,770 to 1,773, ten counts inside. The pitch floor
  of 1,670 is lamp-4ace's servo limit; this lamp's is 1,451, so the floor
  takes a few counts off the standing lamp's thinking lift (asked 1,667, held
  at 1,680) and nothing else.
- **The folded head's window.** lamp-4ace's window (1,740 to 2,030) left
  this head, resting at 1,764 to 1,800, 30 counts of lift, too little to
  start it from below. Measured on 2026-10-14 at 20:30 with the body
  stopped, the lamp folded, only the head's pitch moved, a count at a time
  at about six counts a second with its force held to half: going down it
  met the base at 2,010 (still from 2,009 to 2,013 while its goal went on
  to 2,029, its load rising from 20 to 76, and stopped there); going up it
  rose freely from 1,811 to 1,474, a load of 76 to 120 all the way, as far
  as the servo's own lower limit (1,451) allows. So its own window is
  `--pitch-window 1670,1995`: 15 counts short of the base, as lamp-4ace's
  2,030 is of its 2,045, and the head's floor at the top. It holds
  `--home`'s 1,771. FOLDED's start window (1,760 to 2,020) is kept: a head
  found past 1,995 is brought into the window at the body's speed. In the
  unit since 20:43
  ([readings](verification/pitch-window-lamp-52e6-20261014/README.md)).
- **The gaze.** Measured as on lamp-4ace, with its eyes stopped and the face
  told to the body on its own socket: a face at 0.5 across brought 254
  counts of yaw, and the picture (640 by 480, one frame before and one
  after, its shift found by phase correlation and checked by eye) moved 104
  of 320 pixels to the left; a face at 0.3 down brought 116 counts of pitch
  and the picture moved 50 of 240 pixels up. So a half-picture is 782 counts
  of yaw and 557 of pitch, both positive. Once each.
- **Driven by mood.** With its voice stopped and a script telling the body
  what the voice would (listening 6 s, thinking 4 s, speaking 5 s with a
  nod once, resting 4 s, three times; then left at rest until it folded,
  spoken to until it stood, and left again), twice, 13:46 to 13:51 on the
build it was installed with and 14:05 to 14:11 on this one with
`--torque on`: eleven exchanges, five nods asked for and played, folded
four times and stood up twice. No stop, no joint gave way, no arm was sent
back down. Thinking turned the base 170 to 190 counts and it was back
within 15 counts of where it listened about two seconds after the voice
began. The warmth guard read single steps of 65 to 109 on joints that read
46 to 50 either side of them, as on lamp-4ace, and never acted on them.

The raw readings are in
[`verification/body-lamp-52e6-20261014/`](verification/body-lamp-52e6-20261014/README.md).

**Not shown on this lamp:** that a power cut leaves the servos as stopping
the old runtime did (task 23); how the arm gives way against a hand (task
24); the head's roll in use: it moves when folded here, but stays at a reach
of one count as on lamp-4ace until a tilt is chosen and watched; and
anything about leaning.

## How the head follows (lamp-52e6, 2026-10-14)

Read from the servos themselves, about every 16 ms, with the body stopped
and the lamp standing, at the profile the body writes (goal speed 1000,
acceleration 60). Once each.

| Joint, goal moved | First movement | 90% of the way | Farthest | Comes to rest |
|---|---|---|---|---|
| Head pitch, 40 down | 85 ms | 181 ms | 108% | 3 counts past |
| Head pitch, 40 up | 95 ms | 727 ms | 98% | 1 count short |
| Head roll, 40 either way | 116 to 118 ms | never | 52 to 60% | 16 to 19 counts short |
| Base yaw, 60 | 114 ms | never | 83% | 10 counts short |

Roll and yaw hold a proportional gain of 16 (pitch 32); a servo with it
stops well short of a small goal and pushes there, which is why the body
gives a joint that has arrived its own position.

A nod, head pitch down and back, asked of the servo directly:

| Asked | Reached | When | Back within 3 counts |
|---|---|---|---|
| 25 counts (2.2 degrees), held 0.15 or 0.3 s | 12 to 14 counts, once 24 | 146 to 283 ms | 0.27 to 1.2 s |
| 45 counts (4 degrees), held 0.15 s | 34 to 35 counts (3 degrees) | 179 to 210 ms | 0.31 to 0.37 s |
| 45 counts, held 0.3 s | 38 to 41 counts | 158 to 212 ms | 0.62 s, or not within the second watched |

The acceleration written (60, 100 or 150) changed little; the highest load
was 320, under the 600 the joints that carry the lamp are allowed. So the
quickest nod this head shows clearly is about 3 degrees down and back in
about a third of a second, when the servo is asked 45 counts for 0.15 s. The
body itself is slower than that: its commanded pose moves at `--speed`
(120 counts a second on this lamp), so 45 counts take 0.375 s each way
before the servo is involved, and anything under 20 counts from where a
joint rests is not asked at all.

**Not shown:** whether such a nod looks soft and natural to a person (no one
has watched it), its cost in heat over many nods, and the folded lamp's
nods. The raw readings are in
[`verification/head-follow-lamp-52e6-20261014/`](verification/head-follow-lamp-52e6-20261014/README.md).

## Verification without a lamp

Host tests, `cargo test -p pai-body` (266 passed, 0 failed, on macOS):
`body::tests` runs the engine against five simulated servos on a simulated
clock. They show that it writes only the three packets above, byte for byte;
that over a scripted exchange every goal names servos 5, 4 and 1, stays within
reach and moves at most two counts per write, and that the goals end exactly
where they were found; that it refuses each start condition with nothing
written, but torque off on all five for a joint found hot or loaded; that an
obstacle ten counts into a tilt ends the run within a few steps with the goal
held at the obstacle and then torque off on all five; that a new flag on the shoulder, a
changed flag or a nine-count move on the elbow, a head servo that stays hot,
and a silent wire each end it, while one hot reading does not; that a head
found 43 counts from a given home is brought there in small steps and never
away from it, and one found 100 counts away is refused; and that a mood that
stops arriving returns it home. With `--torque on`: that three joints found
without torque and with stale goals each get the goal, then the torque, byte
for byte, and none moves; that a joint whose goal write is not kept moves 30
counts and ends the run refused before any other motion; and that the
shoulder and the elbow are taken hold of on a lamp given `--stand` and never
written on one that is not. With `--wake on`: that a head found pressed on
the base at 2,095 rises out of it, never toward the base and never more
than a count a write, in a little over eight seconds, and then runs inside
its window; that a base found 300 counts round comes home without a goal
moving away from home, the way itself never over 20 counts a second; that
one found 450 away is refused with nothing written, as is a head on the base
without a home given; that an arm off its way with a flagged elbow is never
written and the lamp runs folded, saying why; and that a lamp found where it may start writes
exactly what it writes without the option. And lamp-52e6 as found after its power cut (torque off and goal 0 on all five, head drooped to 2,034), with its unit's options and `--stand` and `--torque on`, in a simulation whose head lags 37 counts at a load of 320 while it lifts: the head is lifted home, never toward the base, and the run goes on; a head that will not lift ends the wake held where it is, the report saying how far its goal got, and then lets go of all five. And a head that stops 32 short of home settles there: its goal and its home become where it is, and the run goes on. With `--wake on` too: lamp-52e6 as found unplugged standing (shoulder 2,633, elbow 2,074) has its shoulder lowered first, only ever down, under a count a write, the elbow never asked to move, and then stands when spoken to; without the option it is refused standing as before. A shoulder that does not come down as it is lowered ends the run held where it is, then torque off on all five. A head held 35 short at rest rests where it is, where without the option the run ends on tracking. A base that sticks 34 behind its goal is led round and settles 34 short, running from there; a shoulder that sways 7 counts while the base wakes is let, and one moved 20 ends the run. And lamp-52e6 powered up with every servo's torque off in each of twelve shapes inside its arm windows, with its unit's options (#5693): folded, its head on the base, its base turned 500, part way up, its shoulder up over a folded elbow, and its elbow up over a folded shoulder, its elbow half up, past its stand or well up, and standing with its head drooped to 2,250, each stands when spoken to; the drooped head is lifted to 2,030 before the elbow moves, never asked lower than it was found, and the shoulder moves only once the elbow is folded. A fold whose elbow is strained to 700 stops part way, holds, ends the run on that load and lets go of all five; an elbow that cannot turn stops the fold on tracking, and the arm alone is let go, the shoulder never asked to move, waiting for a hand; an elbow found at 3,100, past its window, is never folded nor given that goal. After the two reads on #5703: a lamp nudged at rest (shoulder 2,113, elbow 2,024) folds both and stands; from shoulder and elbow 3,000 the fold plan is refused by the anti-tip model with its reason, no arm goal is written but where the arm was found, and with the gate's comparison mutated off that test fails; that pose and elbow 2,602 with the head drooped to 2,250 each ask first for the arm to be folded, the arm let go, a simulated hand folds it at 20 s (and lifts the drooped head at 40 s when asked) and the lamp stands; the same 3,000 pose found with the arm held under torque is not let go: no torque off reaches the shoulder or the elbow, nothing asks for the arm to be folded, and no arm goal is written but where it was; from shoulder 2,593, elbow 2,899 and head pitch 2,420 (about 104 s to READY=1 in the simulation) every write before READY falls inside 90 s or the latest `EXTEND_TIMEOUT_USEC`; the goals stand still for about 1.1 s between the elbow's fold and the shoulder's, where a second's pause made it 1.8 s; and found standing with its head drooped 328 counts and the head's pitch or the base flagged, that joint is never written a goal nor its torque turned on.
`gesture::tests` bounds every wanted pose. `body_link::tests` in `pai-voice`
checks the datagram.

Standing up, in the same simulation with a shoulder and an elbow that follow
their goals: the five-joint write and the torque write byte for byte; that a
lamp spoken to rises to the pose and, left alone, folds down to exactly
where it was found, with every write naming servos 5, 4, 1, 2 and 3, the arm
never outside the way between folded and stood up and no arm goal moving
more than six counts in a write; that the elbow's old flag costs one torque
write to the elbow alone; that a head whose standing pitch is toward the
base stays inside its folded reach and window until the arm has made a
quarter of its way; that a shoulder strained for a second on the way up
sends the lamp down, where it stays though it is still spoken to; that an
elbow strained for longer ends the run; that a lamp found standing is taken
as it is and folds down when asked to stop, and one found off the way is
not stood; and that a flag that will not clear, or no home, leaves it a
folded lamp that runs as before.

Looking at a face (`gaze::tests`, and two in `body::tests` with a simulated
camera in the simulated head): that it turns to a face in two to six
corrections and then keeps still; that a `--gaze` set half again too high
still settles, and the reach is never passed; that nothing is corrected from
a moving picture, while it thinks or rests, or for a face a little off the
middle while it speaks; that with nobody there it does nothing, holds for a
few seconds when someone leaves and then lets go, and lets go when it folds;
that the head of a folded lamp does turn to a face while it listens, inside
its reach, and comes home; and that without a face, or without eyes, the
goals written are exactly those of a body that has none.

Gestures (`clips::tests`, several in `body::tests`, and `body_link::tests` in
`pai-voice`): every clip begins and ends at nothing and stays inside its
speed and size; a standing lamp asked to nod makes the clip's move, for the
clip's time, with no goal jumping, and stands afterwards exactly as it
stood; a gesture asked of a rising lamp, even one asked as the rise
begins or a second one asked while it rises for the first, waits for the
rest of the rise and begins when it stands, and one the lamp never stands
up for goes stale and is said; one asked of a folded lamp at rest stands it
up and then plays, and one asked of a paused, hand-held or slumped lamp is
dropped with its line and the lamp stays as it was; paused after it was
taken, it is dropped before it begins, or plays to its end, and the lamp
folds; a head joint that strains
ends the gesture and not the run; which first words get which gesture, that
one is asked once an answer, and the datagram's exact text.

Not shown by any of this: what a gesture looks like, sounds like or does to
the joints on a real lamp, at any of these speeds; that the head turns to a
real face, since no
camera was involved and the two numbers of `--gaze` are not known for any
lamp; anything about standing on a real lamp, where
the weight of the head, the slack in the joints and the loads these two
servos read have not been seen by this code; that the simulated servo resembles a real one (its
speed register is taken as counts a second, which is not established); that
roll and yaw are clear of the base and the arm in the folded pose, which no
Rust code has moved; that the load bounds suit the head's own weight (the head
at rest at 2,001 on lamp-4ace reads a load of 68, and read up to 116 while it
was moved there at about 47 counts a second); what the servos sound like to
the microphones.

## A hand on the bus

With `PAI_BUS=on`, pai-body says on `body/hand` (`pai_msgs::Hand`,
latest, kept 1 s) whether a hand is pushing it now, with every step it
passes on (every 80 ms): `pushed` is true while a head or base joint met
resistance and is held where it gave way, and a hand is on it. A push
starts on a step where the joint is more than 15 counts (`HAND_MOVED`)
from where it first gave way, reads a load over its own bound or, under
`--limp on` (the default), over its contact floor (a pitch pressed at 675
in a glance, under the glance's 700), or, pinned under `--limp on`, is
pushed as the slump judges it (a load over the lower of its bound and its
contact floor, or more than 11 counts, `LIMP_LAG`, off where it gave), so
a push that slumps the lamp is always said. Being moved that far is a
push even under the joint's load bound and contact floor, and "where it
first gave" is kept across the holds of one push: a joint that gives way
again within a hold's length (`EASE_STEPS`, 2 s) of its last hold keeps
where it first gave. A hand on lamp-52e6 (2026-10-27) turned the base about
30 counts a hold, each a stop-pushing of its own at loads of 104 to 160
under its 220; from where each hold began it never moved 15 counts, and
`pushed` was never said. A head or base joint the stall rule tells to
stop pushing (`--give-way`: over 100 for 1.5 s without moving, its goal
then where it is) is said as a push too, for half a second
(`STALL_HAND_STEPS`), when it was carried more than 6 counts away from
its goal from where it last stood there unpressed (within 2 counts, a
held servo's jitter, or wherever it was when its goal moved on while
unpressed, so a joint resting a few counts short under its weight starts
each move from where it rested) or was last held, however slowly and whatever its
load did on the way (the tester's roll on 29e7 went about a count a
second): a joint stuck short
of its goal under its own weight or against a shelf, never moved, is not,
nor is a rest found at the same place again:
a gentle hand turning the head is followed by that rule alone, under the
load that eases it (lamp-29e7 on 8080: the roll put 34 counts over a
minute at 100 to 144, its bound 150, and `pushed` was never said, so
onboarding's giving_way failed with the base held). Once started, it stays while
the joint is more than 15 counts off where it first gave, or reads over
half its bound and over its own resting load by a quarter of its bound (a
press at 300 easing to 130 on a pitch bound 240, that read 25 before, is
still a push), and it ends on the first step that is neither (the next
`body/hand` after a release says it is gone). A hand that keeps the joint
off, re-held where it is each second, stays a push until it lets go, or
until it has not moved 15 counts for 20 s (`HAND_STILL_STEPS`): its hold
is then not renewed and it is let go, and a hand truly still on it gives
way again. A joint moved and left there reads the same as one a hand holds
still: lamp-06c1's head, its weight 130 over the 100 a moved joint is
judged by, was said `pushed` until pai-body was restarted (#5196);
`since_us` is when that push began, on the body's
own clock (0 when not pushed). A joint held at its rest that reads only its
own weight and jitters a few counts is not a push, whichever lamp's
calibration: lamp-06c1's head, held where it gave way to its own push at its
rest, read 124 to 136 there and said `pushed` 8 times a second with nobody
at the lamp (2026-10-23). It adds a publication and changes nothing the
body does.

What it can feel: a load over a joint's bound, with or without
`--give-way`; with `--give-way` also a joint held off its goal at a load
over 100 (a light hand on the base) and a hand that keeps it held. Without
`--give-way` a hand still on the joint after it gave way ends the run
(`load`), so `pushed` lasts until then. The shoulder and the elbow are not
in it: a hand on the arm makes the lamp sit down, which the body's report
says. Eight tests: steps say a hand only while one is on a joint, and never
without one; a resting joint jittering inside that band, at any rest and
resting load, never says one, while a hand moving it or pressing past its
bound still does; a hand keeping a joint 40 counts off where it gave,
pressing under its bound, says one on every step of the hold and none
once it lets go (pitch and base); a pitch pressed over its contact floor
in a glance says one until it slumps; a base turned 33 counts a hold over
two holds, pressed under its bound, says one in the second hold and none
once the hand has gone, while one such turn held still does not; the bus
says it with each step passed on and keeps when the push began.

## Preparing to unplug (#1674)

With `PAI_UNPLUG=on`, the body accepts the core skill's kept request,
immediately closes the wake window and folds through its existing guarded
trajectory. It reports Ready only from fresh physically settled samples, not
from pause or the trajectory fraction. The inhibit lasts until reboot, including
across a body-service restart. See [the protocol and proof](unplug.md); no lamp
validation is claimed yet.
