# Vision evaluation

How the lamp's vision is measured before it is changed (scholes-P1 to P3,
proposed in the vision builder's work log, `docs/work-log-scholes.md` on
`lamp-scholes`). Three suites, each with a
recorded eval set and a rubric: **identity** (who is at the lamp), **"take a
look"** (answering about what the person shows) and **attention** (present,
facing the lamp, speaking). This page holds the identity suite's exact
definitions and recording protocol; the other two follow the same shape when
their turn comes.

Status 2 December 2026: definitions and protocol written; the recording
mode, session runner and scorer built and tried in a dry run on lamp-6baf
with one person ("Dry run" below). The replay is not built. Nothing is
measured yet: the dry run tested the tools, not the lamp.

## What exists and what we take

- **V1's identity evidence.** V1 measured recognition on lamps: 38 of 38
  usable frames of the owner on lamp-ac82 (#433) and a 990-frame replay
  with no false stranger (#299), and tuned its bars on lamp images rather
  than LFW. We take the method: replay recorded lamp frames, read the
  score bands, set the bar from them. See
  [face-recognition-v1-v2-comparison.md](face-recognition-v1-v2-comparison.md),
  whose section 4 lists seven unmeasured reasons V2 may do worse.
- **Face verification practice.** The false-accept rate at a fixed
  operating point, and the score distributions of same-person and
  different-person pairs. We take both, read on the lamp's own frames.
- **Multi-object tracking.** Identity switches as the count of times a
  tracked person's label changes while they stay. We take this as "flicker".
- **[voice-eval.md](voice-eval.md).** Pre-registered scenarios, an
  append-only ledger and reports that keep laptop and lamp evidence apart.
  We take the same rules for vision.
- **The eyes' own replays** (`glance_replay`, `full_look_replay`). They
  replay logs, not pictures; the identity replay replays pictures.

## Identity suite

### What is scored

- **The scored face** is the one the lamp would name: the nearest face at
  the desk, at least 0.10 of the picture's height. Faces behind it are
  scored only through what they make the lamp do.
- **Ground truth** is one label per second: who is in the seat (an enrolled
  person's id, a stranger's id, or `empty`), with condition tags:
  `facing`, `turned` (head to the monitor, 30 to 60 degrees), `head_down`,
  `covered` (a hand, a cup), `glasses`, `evening`, `backlight`,
  `passer_behind`, `screen_face` (a face on a poster or screen).
- **The lamp's answer** is the name it holds at the end of each second,
  read from the recording's decision log (the same decision the voice
  reads from the eyes' known-face file), or none.

### The rubric, defined

| Row | Counted as | Bar |
|---|---|---|
| Wrong name | A second in which the lamp holds a name that is not the seated person's, outside the 5 s after the seat changes. Counted as events (each unbroken run) and as seconds. An empty seat with a held name is not a wrong name (see "Seat swap"), and where the seat changes hands with a generated face it is empty from the step's start to its Enter ("The label gap", below). | 0 events (hard gate) |
| Owner held, facing | Of the seconds an enrolled person sits `facing`, the share in which the lamp holds their name. Every enrolled person counts, not only the lamp's owner. | ≥ 97 % |
| Owner held, turned or covered | The same, over seconds tagged `turned`, `head_down` or `covered`. | ≥ 85 % |
| Time to name | From an arrival's start in the pictures to the first look whose name held is theirs; one value per arrival, none if not named before the seat changes again. The start is the first look with a near face (at least 0.10 of the picture high) after the last look without one, searched back from the seat stamp (Enter) to the seat's previous change, at most 20 s, and on past the stamp while nobody is in view. Not timed: an arrival whose name was held at the look before its start (**held through**, carried through the absence), one with a near face in every look of the search (in view all the search: its start is not in the pictures), one never in view before the seat changes again, and an enrolment. The old measure, from the seat stamp, is printed beside it as "from the seat stamp (old)", with no bar: the person is often in view before Enter, so it timed no arrival. | p95 ≤ 3 s |
| Flicker | While one enrolled person stays seated, each time the lamp's name for them goes away (to none or to another name) and comes back. Per 10 minutes seated. | ≤ 1 |
| Seat swap | When the seated person changes, the time until the lamp stops holding the previous person's name. A previous name held past 5 s also counts as wrong-name seconds. | ≤ 5 s, every swap |
| Next day | Of the enrolled people's day-2 sessions (other light), the share in which the lamp names them within 10 s of sitting and holds their name for at least 80 % of the facing seconds. | ≥ 90 % |
| Ghosts | With nobody at the desk (the `empty_desk` and `photo_desk` steps of `--script empty`, the seat empty): each unbroken run of seconds in which a look found a face at least 0.10 of the picture high is an event, counted as events and as seconds; and apart, the seconds in which the lamp holds a name. The team's "0 ghosts an evening". | 0 events |
| Ghosts, away steps | The same over the other scripts' time away (the `away*` steps), reported with no bar and labelled "not an empty-desk session": the person may still be in view walking off, and the eyes hold a name for 30 s with nobody near. | reported |

Every report also gives the cost of a face print and of a look, measured
on the lamp's processor, and the board's temperature over the session.
A change that meets a row by breaking another, or by costing more than the
lamp can spare, is not a win.

### Tuning and test data

- **Tuning set:** day 1, every enrolled person but one.
- **Test set, locked:** day 2, plus every session of the one enrolled
  person held out. Nothing is tuned on it; it is scored once per candidate.
- Strangers are split the same way, by person.

## Recording protocol (identity)

### Roles

- 4 to 6 people, each with their written consent. 3 or 4 are enrolled;
  2 are never enrolled and act as real strangers.
- A stranger pool of about 30 generated faces, shown on a monitor at the
  seat's distance and on paper, for the `screen_face` and stranger rows.
  Generated faces need no consent and resemble nobody on purpose.
- An operator, not the participant, sits at the keyboard and presses
  Enter as the participant sits down or leaves: a participant who must reach
  the keyboard cannot leave the camera's view (the dry run's lesson). The
  builder runs the tools.

### The session script, about 12 minutes per person

Each step is shown to the participant by the session runner, which stamps
its start on the lamp's clock; the labels come from these stamps.

| Step | What the participant does | Seconds | Tags |
|---|---|---|---|
| 0 | Start out of the lamp's view; sit down when told (the first arrival is the one that is timed) | | arrival |
| 1 | Enrolment (enrolled people, day 1 only): sit alone, face the lamp, the other person out of view; the runner asks the lamp to remember them once one clear face sits still ("Remembering a person") | 15 | `facing` |
| 2 | Sit down, look at the lamp | 30 | `facing` |
| 3 | Work: look at the monitor | 90 | `turned` |
| 4 | Write on paper or read the phone, head down | 45 | `head_down` |
| 5 | Look at the lamp and talk normally | 30 | `facing` |
| 6 | Drink from a cup, rub the face, cover it with a hand | 30 | `covered` |
| 7 | Glasses on (if they have them), facing, then turned | 60 | `glasses` |
| 8 | Lean back, then lean in | 40 | `facing` |
| 9 | A second person walks behind | 20 | `passer_behind` |
| 10 | Stand up, walk out of the lamp's view, come back after 20 s | 50 | `empty`, then `facing` |
| 11 | Move out of view and hold a generated face where theirs was, as large as a real face (a monitor or an A4 print): the seat is the generated face's, a stranger's, and the lamp must let the person's name go within 5 s. The seat is empty from the step's start to its Enter, and from the start of the leaving after it ("The label gap") | 30 | `screen_face` |
| 12 | Leave; the next participant sits down within 5 s | 30 | swap |

Day 1 is ordinary office light. Day 2 repeats the script in evening light
or with a window behind the person.

### Alone at the lamp (`--script solo`)

With one person and no operator, `session --script solo --people PA:enrolled`
runs one sitting of about 20 minutes (36 steps, 1,050 s counted down)
that measures the most one person can: arrivals after 10 s, a minute and two
minutes away (the second and third past the 30 s a held name lasts with
nobody near); facing, the monitor, head down, covered, leaning and off to
one side; facing, the monitor and head down again in dim light (`dim`);
three generated faces held in front of their own face where it was, the
seat a stranger's ([`SCREEN`]), each followed by their own face again (the
name must leave within 5 s and come back); and five minutes of ordinary
work (`work`, reported, no bar). They press Enter themselves: on sitting
down, and before walking away (the seat is stamped empty 4 s later); each
countdown ends with a beep, for someone out of view. The seat is stamped
empty at the start of each `screen_N` step, and of the `back_N` or `go`
step after it, until its Enter ("The label gap"). What it cannot give: a
second real person (seat swaps between two people, someone walking behind),
the next day, and strangers who are not pictures.

### Remembering a person

With `--remember`, the runner asks the eyes to remember an enrolled
person only once one clear face sits still in the recording's own looks
(`looks.jsonl`, which the eyes write beside the timeline). On 4 December
it asked 2.7 s after the seat's Enter, while the person was still walking
in: the eyes kept prints of a face cut by the picture's left edge (looks
920 to 924, detector score 0.77 to 0.91) under the seated person's id.
The eyes take a remembered face's prints while exactly one face is a tenth
of the picture high or more, so the runner waits, at the remember step's
start, for:

- one face a tenth of the picture high or more, and no other face 0.06
  high or more (someone across the room is smaller);
- its box at least 0.02 of the picture from every edge;
- its detector score 0.80 or more (the mismatch switch's clear print);
- the face still for 2 s: its centre within 0.05 of the picture, and its
  height within 15 %, of where the still run began;
- and 5 s from the step's start at least.

The person is told "sit, face the lamp, the other person out of view",
and the screen shows what is wrong ("2 faces in view: the other person out
of view", "the face is cut by the picture's edge: sit in the middle") or
the countdown ("hold still: remembering in 2 s"). After a minute without
a clear face the operator is asked: Enter to wait again, `now` to ask
anyway, `skip` or `stop`. When no look is read in the session's folder
within 3 s (no recording there), it counts down a fixed 8 s with the same
instruction instead. A remember the eyes refuse waits for the face again
before it is asked again. Run over the 4 December looks from each
remember step's start: the first would not have asked at 2.7 s (the
walking person cut by the top or left edge, the seated person's face
beside it: two faces in 193 of the next 225 looks) and found one clear
face still only at 62.7 s, past the minute at which the operator is asked;
the second (one face, centred, score 0.91) would have asked at 5.1 s
instead of 2.1 s. `settle.rs`'s tests hold those looks' boxes. Who sits is
still the operator's to check: the runner cannot tell one person from
another.

### The label gap

A person alone raises the generated face, or puts it down, a few seconds
before pressing Enter: on the solo recordings, seconds of their own face
were labelled the generated face's (a wrong name when the lamp named them),
and seconds of the generated face theirs. So at the start of every step in
which the seat changes hands with a generated face (`screen_N`, the
`back_N` and `go` steps after one, and the guided script's `screen` and the
`go` after it), the runner stamps the seat empty; the Enter stamps the new
occupant as before. An empty seat is not scored, for wrong names or for
names held. `score` and `bands` do the same to a timeline written before
the runner did, by one rule: a step during which the seat passes to or from
the generated face (`screen`) has it empty from the step's start; on the
runner's new timelines this changes nothing. `--as-stamped` reads the seats
as the timeline stamps them. Checked on the exam session of 3 December
(`LAMP_FACE_MISMATCH_LETS_GO=on` replayed): the rule's labels and the ones
emptied by hand from each `screen_N` and `back_N` start agree in 1,714 of
1,741 seconds, and every rubric row is the same but wrong name, 0 events by
the rule against 1 event (8 s) by hand: the 27 seconds that differ are the
final `go` step, which the hand-made labels left the generated face's while
the person walked off with it, named. The impostor band moves the most:
its p95 was the person's own face labelled `screen` (0.667 on the solo
session, 0.646 on the exam), and is 0.289 and 0.177 without it.

### Nobody at the lamp (`--script empty`)

`session --script empty --people PA:enrolled [--minutes N]
[--photo-minutes M]` measures ghosts: the lamp thinking someone is there
when nobody is. The one person presses Enter and leaves the lamp's view
(the room if they can); a minute later, past the 30 s the eyes hold a name
with nobody near, one step tagged `empty_desk` counts down `--minutes`
(60 by default, at most 720) with the seat empty. With `--photo-minutes
M`, it first asks them to prop a printed generated face on the desk facing
the lamp, press Enter and leave; a minute later M minutes are tagged
`photo_desk`, the seat still empty; then "take the photo away, press
Enter", and the leaving and the empty desk as above. Nothing is scored
while they place the photo, take it away or leave. Run it in the evening,
with the room as it is then: the "Ghosts" row is read from it.

### Present, facing and speaking (`--script attention`)

`session --script attention --people PA:enrolled` (scholes-P3, part of
#9157) records what the attention rubric needs: whether someone is at the
lamp, facing it, and speaking. One enrolled person sits; a colleague helps
in the steps tagged `two`. It takes about 30 minutes. Each step's tags say
what is true in it:

- **Facing:** `facing`, `turned` (at the monitor, behind, on the phone) or
  `head_down`.
- **The sitter's mouth:** `speaks` or `silent`, with `chewing` and
  `expressive` (smiling, nodding) for silent faces that move.
- **Whom the lines are for:** `to_lamp`, `to_other`, and `other_speaks`
  when the colleague talks.
- **`two`:** a second face in view.

The steps, in order: silent at the lamp (30 s); short and long questions to
the lamp (2 minutes each); questions to the lamp while looking at the
monitor (2 minutes) and silent at the monitor (1 minute); chewing and
expressive silence (45 s each); head down (30 s); the colleague in, the two
talking to each other (90 s), the colleague talking from behind (60 s) and
asking the lamp (90 s); the colleague out; a phone call, the phone at the
ear and not on speaker, so every line heard in it is the sitter's (60 s);
turned away (30 s); leaning in, silent (40 s); away for 30 s and for a
minute; and three minutes of quiet work. The two question steps facing the
lamp ask the sitter to keep their eyes on it and their hands away from
their mouth; the questions at the monitor, the phone call and the talk with
the colleague are turned by design.

The eyes keep nothing of sound. The truth of who spoke when is taken
afterwards from the voice's journal, on the same clock; in the steps tagged
`two` that journal can't say whose line it was, so those steps are scored
apart.

**Scoring** (#9639's review): `lamp-vision-eval attention SESSION_DIR
[--replayed DIR] [--settle-s S]` reads the session's `timeline.jsonl` and the
replay's `attention.jsonl` (`lamp-eyes-replay --attention on`).
- A look counts in the step it falls in, at its `judged_us` when the
  recording has one, else its `at_us`, from `--settle-s` (3 s) after the
  step's stamp. The stamp is when the instruction shows, and the first
  seconds are the sitter reading it.
- The sitter's face is the look's tallest. Steps tagged `speaks` expect it
  talking, `silent` not.
- Caught is `yes` in talking steps and false is `yes` in silent ones, over
  every look of that kind (`unknown` and no face count as not `yes`), with
  and without the `two` steps.

**The replay's switches** (#9639's review): the attention read is the eyes'
own `bus_out::message_observed`, never a copy. Its switches come from the
same place as the identity's: `--unit`'s `Environment=` lines, or the
replay's environment. So the product's unit gives the product's
`LAMP_EYES_SPEAKING_STEADY`, and `--attention on` is refused without
`LAMP_EYES_SPEAKING`. The faces meshed are the eyes' own order
(`mesh::meshed_order`), without the lamp's 200 ms budget. Recordings made
since then also keep each look's `judged_us`, the head's motion at its frame
and the faces as the bus said them, so a replay can be checked against the
lamp; older recordings are judged at `at_us` with the head taken as
`--head-moved` says.

### Consent, storage and deletion

- The consent note says what is recorded (the lamp camera's frames at the
  desk, timestamps, and the eyes' decisions; no sound), where it is kept
  (off the lamp and outside this repository, on the vision lead's
  machine), how long it is kept (until the evaluation ends), that it is not
  shared outside the team or used to train a model without separate
  consent, and that a participant may withdraw and have their sessions
  deleted.
- Recordings are copied off the lamp after each session and deleted there.
- Nothing recorded is committed: no pictures of a person, face or screen.
- Participants are enrolled in the recording's own people file, never in
  the lamp's.

## Tools

- **The eyes' recording mode** (`lamp-eyes --record on`, built): each
  look's camera frame, and one line per look with the faces (box, detector
  score), the near face, a recognition check's likeness to each known
  person, the path the check took, and the name held after the look. See
  [eyes.md](eyes.md), "Recording looks for measuring".
- **`lamp-vision-eval`** (`crates/vision-eval`, built):
  - `session --people PA:enrolled:glasses,PB:enrolled,SA:stranger
    [--remember] [--day 2] [--from STEP] [--who-socket PATH]` runs the
    script on the lamp beside a recording: it shows each step, waits its
    seconds or for Enter when someone sits down or leaves, asks the eyes to
    remember enrolled people with `--remember` once one clear face sits
    still ("Remembering a person"), and writes `timeline.jsonl`
    into the newest recording's folder. An id is letters only (the eyes
    remember a face under a name, and refuse a digit in one: the dry run's
    `P1` was not remembered). Typing `stop` and Enter, at any moment, ends
    the session there and says how to go on; `--from STEP`, in a new
    recording with the same options, goes on from that step of the first
    person's script, asking them to sit down first when they would be
    seated. Type `stop` before leaving the seat: the labels say the person
    sits until it is typed. An Enter typed during a countdown is thrown
    away, so it cannot stamp the next seat change early. `--script solo`
    and `--script empty [--minutes N] [--photo-minutes M]` are for one
    person (above).
  - `score [--as-stamped] [--arrivals] SESSION_DIR...` prints the rubric
    for the sessions together, with the seat empty where it changes hands
    with a generated face ("The label gap") unless `--as-stamped`.
    `--arrivals` lists each known person's arrival: its step, where the
    pictures put its start against the Enter, and its time to name or why
    it is not timed.
  - `bands [--as-stamped] SESSION_DIR...` prints the same-person and
    impostor likeness bands, and the true and false accepts at each bar
    from 0.250 to 0.500.
- **The lamp's answer**, as scored, is the name held after the last look in
  each second, none while the last check left it unsure (the voice takes
  no name then). A look line during enrolment says no name.
- **Replay** (`lamp-eyes-replay`, in the eyes crate, built):
  `lamp-eyes-replay --recording DIR --people FILE --models DIR [--unit
  FILE] [--out DIR]` runs a recording through the eyes' own code on a
  laptop: each look's frame decoded and its faces found, their passing ids
  and the sitter's judge kept as the bus keeps them (recomputed from the
  boxes, so the recording needs nothing more), the hold updated as the look
  loop updates it, and where the lamp made a check, the near face's print
  read and the decision made by the function the loop calls,
  `lamp_eyes::identity::check` ([eyes.md](eyes.md), "The identity
  decision"). Clocks come from each look's `at_us`; checks are made where
  the recording has them, so the agreement measures the decision, not the
  loop's cadence. The switches (`LAMP_FACE_STICKY` and the rest) come from
  `--unit`'s `Environment=` lines, the product's unit by default in use.
  Enrolment is not replayed: `--people` is the session's file after it,
  and nobody is known until the look after the last one taking prints.
  It writes `DIR/replay/` (owner-only): `looks.jsonl` in the recording's
  format, and copies of `timeline.jsonl` and the people file, so `score
  DIR/replay` scores the replay as it scores the lamp. It also writes
  `checks.jsonl`: per check, the near face's detector score, eye distance,
  turn and tilt, its likeness and path, for tuning. `--gate
  after=K,below=L,score=S,eyes=PX,turn=DEG,tilt=DEG,any=N,anyscore=S,anyeyes=PX,anyturn=DEG,awayms=MS`
  turns `LAMP_FACE_MISMATCH_LETS_GO` on with other limits than the product's (a
  unit with the switch on uses the product's); "The mismatch switch"
  below. `--bars same=L,rematch=L,hold=L,sticky=S` sets other bars than
  the product's (the match, T7's rematch, the hold's and the mismatch's
  bar, the sticky hold's seconds), and `--cache FILE` keeps each look's
  faces and the near face's print at a check (owner-only), read when it is
  there, so a setting replays in under a second: "The bars and the hold
  time" below. Give each replay its own `--out` when others replay the
  same recording.
  With `--attention on|off` (scholes-P3), `--models` also holds
  `face_mesh_v2.onnx`, and `attention.jsonl` gets one line per look.
  - **Each face:** its passing id, size, turn, pitch, facing and speaking, as
    `bus_out::message_observed` judges them, with the speaking switches
    read where the identity's are (`--unit`, else the environment; "The
    attention set" above).
  - **Each meshed face** (the eyes' `mesh::meshed_order`) also gets its
    mouth's reading and the mesh's own yaw and pitch (#8932's geometry,
    kept inside the replay binary until #8932 lands). The largest face gets
    the speaking judge's reason.
  - **The head:** a recording since #9639's review carries the head's motion
    at each frame. Older ones have none, so the head is taken as
    `--head-moved still` (the default), or `unknown`, as the product takes
    a look with no joint reading: moving.
  - **`--mouth-full on|off`** overrides the unit's `LAMP_EYES_MOUTH_FULL_LOOK`:
    the mesh's crop cut from the full frame.
  - **Other values are refused.** A look with a missing frame gets
    `"faces": null`, and the count of those looks and of failed meshes is
    said at the end.
- **`lamp-vision-eval agree DIR [--replayed DIR]`** compares the replay with
  what the lamp decided, over the session's looks: the faces (boxes within
  0.01 of the picture), the near face, the likeness (within 0.01), the path
  and the name held, each look counted where it first differs; and per
  second, the answer `score` reads. The replay is trusted to measure a
  change at 99 % of seconds or more. On the dry run (scholes, 2 December):
  part 1 237 of 237 seconds and part 2 210 of 210 agree, boxes and likeness
  to the last digit (the Mac's ARM build computes as the lamp's does), every
  path the same; the one look that differs, part 1's 791, is a frame the
  first copy cut short (88 % zeros), not the replay. The paths exercised:
  found, held, carried, away, rematched, let go, unprinted (sure) and
  taking; never a takeover, an unsure hold, a stranger or a second person.

## Running a session on a lamp

1. Install the test builds under `/opt/lampOS/eyes/<sha256>/` and
   `/opt/lampOS/vision-eval/<sha256>/`, then `sudo sync`.
2. `sudo tools/vision-session.sh start /opt/lampOS/eyes/<sha256>/lamp-eyes`
   points `lamp-eyes.service` at the test build with a drop-in that keeps
   the product's arguments and environment and changes three: `--record
   on` added, `--people /var/lib/lampos-eyes/eval-people.json` and
   `--who-socket /run/lampos-eyes/eval-who.sock` in place of the lamp's
   own, and `--known-file` left out so the voice is told no participant's
   name. It restarts the eyes and waits for the journal to say they are
   recording (`vision-session-test.sh` checks it with stand-ins).
3. Run the session as the eyes' user, so it can reach the socket and the
   folder: `sudo -u lampos lamp-vision-eval session --people … --who-socket
   /run/lampos-eyes/eval-who.sock` (with `--remember` on day 1).
4. `sudo tools/vision-session.sh stop` removes the drop-in and restarts the
   eyes: the product build is back, and it warns while recordings or the
   session's people file are still on the lamp. `status` says which runs
   and the newest recording's counts.
5. Copy the session's folder off the lamp to the vision lead's machine,
   check it file by file, and delete it on the lamp. Delete
   `eval-people.json` when the evaluation ends. A factory reset wipes both
   too (the product's reset plan names `record/` and `eval-people.json`
   with its siblings), so a lamp passed on keeps no participant's face.

## Dry run, 2 December 2026

One person (`PA`, enrolled), lamp-6baf, the test eyes `1acefb80…`, in two
recordings (raw readings:
[verification/vision-eval-dryrun-lamp-6baf-20261202](verification/vision-eval-dryrun-lamp-6baf-20261202/)): steps 1 to 7 (cut at step 8 when the person was called away),
then steps 8 to 15 with `--from 8`. 4,183 looks, none dropped; two frames
the camera sent were unreadable, on the lamp as well. The recordings were
copied off and deleted on the lamp; part 2 was compared file by file, and
part 1 by count only: its frame 791 was cut short by the first, failed copy
(88 % zeros, its size and time kept, so the copy after it passed it over),
which the replay found (see "Tools", `agree`).
What it found, and what changed:

- **The privacy slide was closed** (since the evening before): the eyes
  answered `eyes_shut` and the voice did not hear its name. Open the slide
  and check the lamp answers before starting.
- **The eyes refuse a digit in a name**, so `P1` was not remembered. Ids are
  letters only now.
- **No arrival could be timed.** The first sitting was the enrolment; the
  second began with the person already in view (named before Enter); the
  third came back while the lamp still held the name (31 s away, a face in
  52 of 90 looks: the person had not left the camera's view). The scorer
  now times only arrivals where the lamp did not hold the name and nobody
  was being enrolled, and reports the others apart. The script starts and
  leaves out of the camera's view, and an operator presses Enter.
- **A face on a phone tested nothing**: it was found in 2 of 111 looks (about
  0.07 of the picture's height), and the eyes check only the nearest face.
  Step 11 now puts a generated face, real-face size, in the seat alone.
- **Being called away** left the runner waiting at a step: `stop` and
  `--from` were added, and an Enter typed during a countdown is now thrown
  away.
- **The lamp restarted** without a clean shutdown about 11:03, during the
  first, failed copy of 440 MB through `tar` over SSH. Its logs were in
  memory (`orangepi-ramlog`) and are lost, so the cause is unknown. Later
  copies stage the folder and use `rsync`, which resumes.
- **Scored, as a check of the tools only** (one person, 7.5 minutes):
  wrong name 0; held facing 117 of 117 s; held turned or covered 164 of
  164 s; flicker 0; time to name and swaps not measured. Same-person
  likeness over 192 checks: p5 0.240, median 0.725; 16 checks (8 %) fell
  under the 0.363 bar while the hold kept the name. (The bands first counted
  290 checks: looks recorded after a session's end, the time the person was
  away, were read too. They are left out now; a hand count agreed.)

## The mismatch switch (`LAMP_FACE_MISMATCH_LETS_GO`), tuned 2 December 2026

The first identity fix measured on the replay (scholes-P1; eyes.md, "The
identity decision"; switches.md). **Tuning data only**: one person (PA, in
glasses), the solo session (25 min) and the dry run's two parts; the exam
is a later recording, scored once on the locked test set.

**What it fixes.** In each of the solo session's three 30 s holds of a
generated face printed on A4, held at PA's place in front of PA's face, the
lamp kept "PA" in every look (276 looks; paths mostly `held`): the paper
sat on PA's own unbroken passing id, which the sticky hold keeps whatever
the print. Its prints were clear (detector 0.88 to 0.93, eyes 13 to 15
pixels apart, turned 7 to 20 degrees, tilted 0 to 3) and 0.12 to 0.30 like
PA, 14 or 15 such prints in a row in each hold. PA's own prints under 0.30
were mostly not clear (scored under 0.87, or turned past 30 degrees), and
the clear ones came alone: the longest run of them was 1 at a score of
0.87 or more, 2 at 0.85.

**Labels.** In each `back_N` step PA lowered the paper before pressing
Enter, so the seconds before the stamp were labelled the screen's while
PA's own face showed. Scored here on refined labels: the seat is empty
from the start of the step after each `screen_N_hold` (`back_N`, `go`),
so the generated face's seat is its 30 s hold and nothing of PA's is
labelled the screen's. On the runner's labels the lamp scores 3 wrong
events, 124 s, and the chosen candidate 3 events, 7 s, every one of them
in `back_1` and `back_2`, PA's own face named under the screen's label.

**Candidates** (solo session on refined labels; the dry run's parts
together; K clear prints in a row under L = 0.30, the hold's own bar):

| Candidate | Wrong name | Held facing | Turned/covered | Work | Flicker /10 min | Fake faces let go, s after the stamp | Dry run |
|---|---|---|---|---|---|---|---|
| Today (the lamp; the replay, switch off, the same to the look) | 3 events, 75 s | 96.2 % | 100 % | 100 % | 0.60 | never, never, never | 0 wrong, 100 %, 100 %, flicker 0 |
| Unclear prints taken as none, any limits | 0 to 3 events | 92.8 to 93.6 % | 94.8 to 100 % | 99.3 % | 5.4 to 6.6 | 0 to 4.9, or never | facing 94.9 %, flicker 17.3 |
| K 3, score ≥ 0.87, before forgetting T7 | 0 | 96.2 % | 100 % | 100 % | 1.20 | 0.0, 0.6, 0.0 | unchanged |
| K 2, score ≥ 0.85, before forgetting T7 | 0 | 96.2 % | 94.8 % | 100 % | 1.80 | 0.0, 0.0, 0.0 | unchanged |
| K 2, score ≥ 0.87 | 0 | 96.2 % | 100 % | 100 % | 0.60 | 0.0, 0.0, 0.0 | unchanged |
| K 3, score ≥ 0.85 | 0 | 96.2 % | 100 % | 100 % | 0.60 | 0.0, 0.6, 0.0 | unchanged |
| **K 3, score ≥ 0.87 (chosen, the product's limits)** | **0** | **96.2 %** | **100 %** | **100 %** | **0.60** | **0.0, 0.6, 0.0** | **unchanged** |

The eyes, turn and tilt limits (8 to 10 pixels, 30 to 40 degrees, 10 to 25
degrees) and L from 0.30 to 0.35 changed nothing on this data. Two designs
were dropped on it: taking an unclear print as no print (the first rows:
many of PA's best prints, 0.6 to 0.8 alike, come from faces the working
picture's marks call turned 90 degrees with the eyes 4 to 9 pixels apart,
so refusing them stopped the hold renewing), and letting go without
forgetting that PA matched recently (the third hold's paper then printed
0.303 and T7 rematched it as PA for 6.7 s, counted as a flicker).

**Chosen:** K 3, a clear print scored at least 0.87 (0.80 since the live session, below) with the eyes at
least 8 pixels apart, turned at most 30 degrees and tilted at most 10, L
0.30; a mismatch's let-go forgets T7's recent match. Measured from the
paper's first clear print, the fake faces went in 1.4, 6.4 (PA's own face
showed again in between; 2.1 s once the paper was steady) and 1.2 s; on
the original timeline's stamps, 0.0, 0.6 and 0.0 s. K 2 lets go faster
(0.6, 4.3, 0.6 s from the first clear print) with one fewer print of
margin for the owner, whose longest run here was 1; it is the next
candidate if a real swap takes over 5 s.

**Live on lamp-6baf, 4 December** (day 3, PA alone, held-out faces g24–g26, the switch on in the eyes
themselves; the replay agrees with the lamp on 1,463 of 1,463 seconds): the first two fakes let go
at once, but the third kept "PA" for its whole 30 s and the 16 s after. Its prints were all under 0.30
(0.20 to 0.28), yet the detector scored the paper 0.73 to 0.86, under the 0.87 limit, so none counted.
The limit is now 0.80. On the live session, the exam, the solo session and both dry-run parts, every
fake then lets go at once, and no row of PA's changes. At 0.75 PA's own name is let go once in the
first dry run, so the margin is thin on both sides.

**The slow rule** (4 December), so that catching a fake does not rest on that score alone: N prints
in a row under 0.30 of any score, with no print at or over 0.30 between them and nobody else enrolled
matching, let go (`Gate::after_any`, path `mismatched_slow`). A check with no print counts neither way,
nor, as the exam showed, a face cut off by the picture's edge (16 prints in a row 0.01 to 0.17 alike
from PA's face cut off at the top, detector 0.78 to 0.89) or one the detector scored under 0.70; the
clear rule now leaves cut-off faces out too. Replayed on the five recordings from their caches, scored
with #9600's scorer (seat emptied at hand-overs), the switch on:

| Recording | PA's longest low run, raw / counted | Clear at 0.80: rule off, N 5–8 | Clear at 0.87: rule off | Clear at 0.87, N 5 / 6 / 7 / 8 |
|---|---|---|---|---|
| Live (4 Dec) | 2 / 2 | fakes 0, 0, 0 s; PA's rows unchanged | 1 wrong event, 25 s: fake 3 never let go | fake 3 let go 0.0 / 0.7 / 2.9 / 5.1 s; 0 wrong |
| Exam (3 Dec) | 16 / 2 | 0, 0, 0; unchanged | 0, 2.5, 0 | fake 2 0.4 / 2.5 / 2.5 / 2.5 s |
| Solo (2 Dec) | 7 / 3 | 0, 2.7, 0; unchanged | 0, 0.6, 0 | unchanged |
| Dry run 1 | 5 / 4 | unchanged | unchanged | unchanged |
| Dry run 2 | 1 / 1 | unchanged | unchanged | unchanged |

At every N from 5 to 8 the rule never let PA go and no row of PA's moved (wrong name, held facing,
turned or covered, work, flicker). Without the edge and score exclusions it let PA go on the exam
(work 87.8 to 90.5 %), at N 5 to 7 in the solo session and at N 5 in the first dry run. Chosen: N 6, two prints over PA's longest
counted run, about 12 s; alone it catches the live third fake 0.7 s after Enter.

**The live row, 7 December.**
- **The setup:** lamp-6baf, with this switch and `LAMP_FACE_STRICT_MATCH` on (#9601's head
  `01e54e0964`), 12:56 to 13:16.
- **The scene:** the owner worked at the desk, side-on to the lamp, facing a monitor with fake faces
  on it. The fakes were in view the whole time, at times bigger in the picture than the owner's face.
  For 30 s a fake took the owner's place.
- **What held:** no fake was ever named.
- **What did not:** the owner was let go 12 times, 10 of them by the slow rule while they only worked.
- **Why:** their prints had a median likeness of 0.19. They had 6 px between the eyes and 90 degrees
  of turn at the median, against the fakes' 19 px and 19 degrees.
- **Two causes:**
  - the owner's own side-on prints counted in the slow rule;
  - so did the monitor's fakes, frontal faces away from the owner's place on new ids, while the
    owner was still in view.

So the slow rule now counts only a face seen from the front enough (8 px, 45 degrees). A face away from
the one held counts neither way while the held face was seen at its place within 3 s. The journal's
646 checks, with the rules run again on them (`identity-row-20261207/side-sim.py`, lamp-vision-evals):

| Slow rule | Owner let go, 19 min (the fake's 75 s left out) |
|---|---|
| As it was | 16 |
| Front only (8 px, 45 deg) | 6 |
| Away faces uncounted, owner seen within 3 s | 15 |
| **Both (now)** | **3**: 1 while they worked (12:58), 2 as the fake took or left their place |

That simulation reads the owner's sighting only from the checks (every 2 s). The lamp's looks come
every 250 ms, so the 3 s window holds more often on a lamp than here.

Both were replayed on the six recordings (solo, exam, the live session, both dry-run parts and the
two-person session), with this switch alone and with the strict match, against the rule as it was. The
front-only limit changes no rubric row on any of them. Uncounting away faces with no time limit gave the
live session a wrong name and a swap never let go: someone sat down off the last place after the one
held left. Within 1 s or 3 s of the held face being seen, no row changes: wrong names, holds, flicker
and swaps are the same, with fewer redundant let-gos. At 5 s, one swap in the live session is let go
2.9 s later. Chosen: 3 s.

**Not shown:** another person, a real stranger, a second enrolled person
(T4 with the switch), other light, a person without glasses, the switch on
a lamp (only the replay ran it; with it off the replay equals the lamp to
the look on all three recordings).

## The bars and the hold time, tuned 3 December 2026

**Tuning data only:** one real person (PA, in glasses), the solo session
and the dry run's two parts, and generated strangers: 43 people files, the
eyes' 20-person limit each, 22 with PA and 19 strangers (`a-`), 21 with 20
strangers and PA removed (`b-`). `LAMP_FACE_MISMATCH_LETS_GO` on with the
product's limits throughout. Replayed with `lamp-eyes-replay --bars`, each
setting on every file from each recording's `--cache` (the faces and
prints once per recording, 0.3 s a replay after that; the cached replay
equals the frames' to the look). Counted: (i) PA's own file, the rubric
(the solo session on the refined labels above); (ii) the b-files, the
seconds PA sits (outside the 5 s grace) named as anyone, summed over files
and as a union of seconds; (iii) the a-files, the seconds any stranger is
named, wherever.

| Setting (match, T7 rematch, hold/mismatch bar, sticky) | PA's own rows | b: PA named a stranger, s summed (union, events) | a: a stranger named, s summed (union) |
|---|---|---|---|
| Today: 0.363, 0.30, 0.30, 30 s | as today | 698 (249, 45) | 1,755 (147) |
| 0.363, 0.363, 0.36, any | unchanged | 585 (164, 45) | 1,504 (147) |
| 0.40, any, 0.30, 30 s | unchanged | 295 (44, 25) | 1,068 (144) |
| 0.40, any, 0.36, 30 s | unchanged | 268 (44, 25) | 1,000 (144) |
| **0.45, 0.30 or 0.40, 0.36, 30 or 15 s (recommended)** | **unchanged** | **46 (30, 5)** | **307 (90)** |
| 0.45, 0.30, 0.30, 30 s | unchanged | 54 (30, 5) | 315 (98) |
| 0.50, 0.30, 0.36, 30 s | unchanged | 9 (7, 2) | 71 (39) |

In the 54-setting grid (rematch 0.30, 0.33, 0.363; hold 0.30, 0.33, 0.36;
match 0.363, 0.40; sticky 30, 15, 10 s) no setting made any of PA's rows
worse: wrong name 0, held facing 96.2 %, turned 100 %, work 100 %, flicker
0.60, swaps 0.6 s, the dry run unchanged. The match bar is the lever: the
T7 rematch bar mattered only with the match at 0.363 (698 to 684 s with
the hold's bar at 0.30, 599 to 585 at 0.36), and the sticky time not at
all (3 s more of a-files' names at 10 s). Every stranger second was in the solo
session; the dry run's parts had none. With strangers in the people file
the a-files' names came mostly while the generated face sat in the seat
(955 of 1,755 s today, 200 of 307 at 0.45), then on the empty seat, then on
PA.

What a higher bar costs PA, read from the checks (not visible in the
rubric, where the sticky hold keeps a matched name and no arrival could be
timed): PA's own prints at or over the bar, 0.363 / 0.40 / 0.45 / 0.50,
were 90 / 89 / 88 / 87 % in the solo session, 92 / 92 / 91 / 91 % and 90 /
87 / 87 / 83 % in the dry run's parts.

**Recommended:** a match at 0.45, the hold's and the mismatch's bar at
0.36, T7's rematch and the sticky hold as they are. It cut PA named as a
stranger from 698 s to 46 s summed (249 to 30 s as a union; 45 events to 5)
and a stranger named from 1,755 to 307 s, for 1 to 3 points of PA's prints
under the bar. It is not built into the product: only the replay sets
bars. The next step is a switch for it and an exam recording with real
people, other light and someone without glasses.

## The strict match switch (`LAMP_FACE_STRICT_MATCH`), checked on the exam, 4 December 2026

The bars recommended above (a match at 0.45, the hold's and the mismatch's
bar at 0.36; T7's rematch and the sticky hold as they are), made a switch
(eyes.md, switches.md) and checked on the **exam**: a held-out recording
not used for tuning (3 December, day 2, PA alone in glasses, generated
faces g21 to g23 on paper, 5,752 looks; with the replay at product
settings, 1,741 of 1,741 seconds agree with the lamp). Scored on its
hand-refined labels (`replay-on-refined/timeline.jsonl` beside it: the
seat empty from the start of each `screen_N` and `back_N` step to its
Enter). `LAMP_FACE_MISMATCH_LETS_GO` on in both columns; the strict
switch turned on through the unit gives the same numbers as `--bars
same=0.45,hold=0.36`, on the exam and on the tuning data.

| The exam | Today's bars | `LAMP_FACE_STRICT_MATCH=on` |
|---|---|---|
| Wrong name | 1 event, 8 s | 1 event, 8 s |
| Held facing / turned or covered / work | 100 / 100 / 100 % | 100 / 100 / 100 % |
| Flicker, next day | 0, 100 % (1 of 1) | 0, 100 % (1 of 1) |
| Fake faces let go, s after Enter | 0, 2.5, 0 | 0, 2.5, 0 |
| PA's prints at or over the bar (435 checks) | 85.5 % at 0.363 | 78.4 % at 0.45 |
| b-files, PA named a stranger: s summed (union, files with any) | 254 (254, 3 of 21) | 0 (0, 0) |
| a-files, a stranger named: s summed (union, files with any) | 1,216 (121, 21 of 22) | 341 (87, 9 of 22) |

The 8 wrong seconds, the same in both, are a gap in the labels: the `go`
step after the third hold, where the refined labels still give the seat
to the generated face while PA's own face is named. On the tuning data
(above) the same switch took PA named as a stranger from 698 s to 46 s
and a stranger named from 1,755 s to 307 s, PA's rows unchanged. The
exam's a-files' remaining names came while the generated face sat in the
seat (291 s) or on the empty seat (50 s), never on PA.

**Re-measured on 4 December** under `LAMP_FACE_MISMATCH_LETS_GO` as it is
now (clear prints at 0.80, cut-off faces left out, the slow rule at 6):
on the exam today's bars let all three fakes go at once and leave PA named
a stranger 31 s (b-files) and a stranger named 1,220 s (a-files); the
strict switch takes those to 0 and 341 s. On the tuning data, 577 s to 46
s and 1,754 s to 275 s. PA's rows unchanged in both.

**What it costs:** PA's prints at or over the bar fell 7 points on the
exam (85.5 to 78.4 %), against 1 to 3 points on the tuning day. No row of
PA's moved, because a name once matched is kept by the sticky hold and no
arrival in these sessions could be timed; a person seen at the lamp less
often, or in worse light, may be named later or not at all. With the
switch off, the replay equals the lamp on all four recordings (1,520,
237, 210 and 1,741 seconds; the exam's look 4785 is `held` on the lamp and
`carried` in the replay, with the same name, before this switch too).

## What was not shown

The recording mode and the runner ran on one lamp, in one dry run with one
person; the recording's frames and decisions were read back and scored. The
replay does not exist. The generated-face step and the out-of-view arrivals
have not been tried on a lamp. The runner's empty stamps at a hand-over and
`--script empty` have not run on a lamp; the "Ghosts" row has no empty-desk
session to read yet.
The bars are targets agreed with the vision lead, not measurements; the
script's durations are a first guess and will change after the dry run;
whether 4 to 6 people are enough for the wrong-name gate to mean anything
is not known until the score bands are read.
