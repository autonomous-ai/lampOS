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
| Wrong name | A second in which the lamp holds a name that is not the seated person's, outside the 5 s after the seat changes. Counted as events (each unbroken run) and as seconds. An empty seat with a held name is not a wrong name (see "Seat swap"). | 0 events (hard gate) |
| Owner held, facing | Of the seconds an enrolled person sits `facing`, the share in which the lamp holds their name. Every enrolled person counts, not only the lamp's owner. | ≥ 97 % |
| Owner held, turned or covered | The same, over seconds tagged `turned`, `head_down` or `covered`. | ≥ 85 % |
| Time to name | From the first second an enrolled person sits with their face in view to the first second the lamp holds their name; one value per arrival. | p95 ≤ 3 s |
| Flicker | While one enrolled person stays seated, each time the lamp's name for them goes away (to none or to another name) and comes back. Per 10 minutes seated. | ≤ 1 |
| Seat swap | When the seated person changes, the time until the lamp stops holding the previous person's name. A previous name held past 5 s also counts as wrong-name seconds. | ≤ 5 s, every swap |
| Next day | Of the enrolled people's day-2 sessions (other light), the share in which the lamp names them within 10 s of sitting and holds their name for at least 80 % of the facing seconds. | ≥ 90 % |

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
| 1 | Enrolment (enrolled people, day 1 only): sit, look at the lamp, the runner asks the lamp to remember them | 15 | `facing` |
| 2 | Sit down, look at the lamp | 30 | `facing` |
| 3 | Work: look at the monitor | 90 | `turned` |
| 4 | Write on paper or read the phone, head down | 45 | `head_down` |
| 5 | Look at the lamp and talk normally | 30 | `facing` |
| 6 | Drink from a cup, rub the face, cover it with a hand | 30 | `covered` |
| 7 | Glasses on (if they have them), facing, then turned | 60 | `glasses` |
| 8 | Lean back, then lean in | 40 | `facing` |
| 9 | A second person walks behind | 20 | `passer_behind` |
| 10 | Stand up, walk out of the lamp's view, come back after 20 s | 50 | `empty`, then `facing` |
| 11 | Move out of view and hold a generated face where theirs was, as large as a real face (a monitor or an A4 print): the seat is the generated face's, a stranger's, and the lamp must let the person's name go within 5 s | 30 | `screen_face` |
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
countdown ends with a beep, for someone out of view. What it cannot give: a
second real person (seat swaps between two people, someone walking behind),
the next day, and strangers who are not pictures.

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
    remember enrolled people with `--remember`, and writes `timeline.jsonl`
    into the newest recording's folder. An id is letters only (the eyes
    remember a face under a name, and refuse a digit in one: the dry run's
    `P1` was not remembered). Typing `stop` and Enter, at any moment, ends
    the session there and says how to go on; `--from STEP`, in a new
    recording with the same options, goes on from that step of the first
    person's script, asking them to sit down first when they would be
    seated. Type `stop` before leaving the seat: the labels say the person
    sits until it is typed. An Enter typed during a countdown is thrown
    away, so it cannot stamp the next seat change early.
  - `score SESSION_DIR...` prints the rubric for the sessions together.
  - `bands SESSION_DIR...` prints the same-person and impostor likeness
    bands, and the true and false accepts at each bar from 0.250 to 0.500.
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
  DIR/replay` scores the replay as it scores the lamp.
- **Strangers from photos** (`lamp-eyes-people-from-photos`, in the eyes
  crate, built): `lamp-eyes-people-from-photos --photos DIR --models DIR
  --out DIR [--with FILE] [--prefix LETTERS]` makes people files in the
  eyes' own format, one person per photo, so a replay can measure the lamp
  against many more faces than a session enrols (a pool of generated
  faces). Each photo is printed by the eyes' own photo path
  (`lamp_eyes::photo::print_of`: its one face found at the detector's size,
  cut upright and printed with SFace) and kept with `People::remember`; a
  photo with no face, two, or one too small is skipped and said. Each is
  named the prefix and its place in the folder in base 26 (`Gaa`, `Gab`,
  …): letters only, as the eyes keep a name. A people file keeps at most 20
  people and the eyes set the rest aside, so `--out` (made new) gets
  `people-001.json`, `people-002.json`, …, each with everyone in `--with`
  (the session's people file) and as many photos' people as fit, and
  `names.tsv`, each name with its photo and its file. Each file is replayed
  with its own `--out`: a check's print does not depend on the people file,
  so the replays together give each check's likeness to every photo's face.
  The photos and the files stay off the repository, as recordings do.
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
   eyes: the product build is back. `status` says which runs and the
   newest recording's counts.
5. Copy the session's folder off the lamp to the vision lead's machine,
   check its counts, and delete it on the lamp. Delete
   `eval-people.json` when the evaluation ends.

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

## What was not shown

The recording mode and the runner ran on one lamp, in one dry run with one
person; the recording's frames and decisions were read back and scored. The
replay does not exist. The generated-face step and the out-of-view arrivals
have not been tried on a lamp.
The bars are targets agreed with the vision lead, not measurements; the
script's durations are a first guess and will change after the dry run;
whether 4 to 6 people are enough for the wrong-name gate to mean anything
is not known until the score bands are read.
