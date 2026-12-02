# Vision evaluation

How the lamp's vision is measured before it is changed (scholes-P1 to P3,
[work-log-scholes.md](work-log-scholes.md)). Three suites, each with a
recorded eval set and a rubric: **identity** (who is at the lamp), **"take a
look"** (answering about what the person shows) and **attention** (present,
facing the lamp, speaking). This page holds the identity suite's exact
definitions and recording protocol; the other two follow the same shape when
their turn comes.

Status 2 December 2026: definitions and protocol written. The recording
mode, session runner and replay are being built. Nothing is measured yet.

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
- The person beside the lamp runs the sessions; the builder runs the
  tools.

### The session script, about 12 minutes per person

Each step is shown to the participant by the session runner, which stamps
its start on the lamp's clock; the labels come from these stamps.

| Step | What the participant does | Seconds | Tags |
|---|---|---|---|
| 1 | Enrolment (enrolled people, day 1 only): sit, look at the lamp, the runner asks the lamp to remember them | 15 | `facing` |
| 2 | Sit down, look at the lamp | 30 | `facing` |
| 3 | Work: look at the monitor | 90 | `turned` |
| 4 | Write on paper or read the phone, head down | 45 | `head_down` |
| 5 | Look at the lamp and talk normally | 30 | `facing` |
| 6 | Drink from a cup, rub the face, cover it with a hand | 30 | `covered` |
| 7 | Glasses on (if they have them), facing, then turned | 60 | `glasses` |
| 8 | Lean back, then lean in | 40 | `facing` |
| 9 | A second person walks behind | 20 | `passer_behind` |
| 10 | Stand up, leave the seat, come back after 20 s | 50 | `empty`, then `facing` |
| 11 | A generated face is held up on a screen or paper beside them | 30 | `screen_face` |
| 12 | Leave; the next participant sits down within 5 s | 30 | swap |

Day 1 is ordinary office light. Day 2 repeats the script in evening light
or with a window behind the person.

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
- **Replay** (not built): runs recorded frames through changed detection,
  recognition and identity code on a Mac. It needs the identity decision,
  now spread through the eyes' look loop, made one function both use. It
  is trusted only once its decisions agree with the lamp's recorded ones
  on at least 99 % of seconds of the same session.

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

## What was not shown

Nothing here has run on a lamp yet. The recording mode's own tests and the
scorer's tests ran on a Mac, both crates passed Clippy for Linux ARM64 and
were built for it; the eyes' loop hooks are Linux-only and have not run.
The bars are targets agreed with the vision lead, not measurements; the
script's durations are a first guess and will change after the dry run;
whether 4 to 6 people are enough for the wrong-name gate to mean anything
is not known until the score bands are read.
