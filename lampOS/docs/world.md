# The world state (`lamp-world`, `world/state`)

Step 2 of the core loop (#9152, #9154): the lamp's senses, merged into one
snapshot of the moment that the other parts read, instead of each part
putting the room together on its own. lamp-world decides nothing and moves
nothing. The product unit sets `LAMP_WORLD=on` after setup. A standalone
process without that exact setting exits before opening the bus. The voice
worker still requires its own `LAMP_VOICE_WORLD_CONTEXT=on` to use the snapshot.
Its paired room and task check on lamp-dbda is scheduled for 14 December
2026, 10:30–12:00 GMT+7 (#10173).

```
 humans/faces/tracked ─┐
 humans/familiar ──────┤
 room/presence, room/state
 name/heard ───────────┤
 voice/state, voice/line, voice/heard, voice/said, voice/playout, voice/turn
 voice/mute, voice/privacy ─► lamp-world ──► world/state  (on change, and once a second)
 tasks/status ─────────┤                         │
 schedule/due ─────────┤                         ├─► the Policy (step 3, its own switch)
 voice/arrival ────────┤                         └─► the voice's "what I know now" (its own switch)
 ears/classes ─────────┘
```

## What it says

`world/state` is a `WorldState` (`crates/msgs/src/world.rs`), kept as the
topic's latest value, said at once when the moment changes and once a
second, each value good for 3 s.

| Field | What it is | From |
|---|---|---|
| `people_in_view` | Faces in view now | `humans/faces/tracked`, fresh within 5 s |
| `known_in_view` | Of them, a person the eyes recognise, as a count: 0 or 1, never who, and never more than the faces in view. A face list with nobody in it forgets the recognition: the next face counts once the eyes recognise it | `humans/familiar`, fresh within 5 s |
| `facing_lamp` | Faces turned to the lamp | the faces' `facing` |
| `someone_talking` | A person's line heard within the last 2 s, or the ears' speech score at 0.6 or more | `voice/heard`, `ears/classes` |
| `talking_to` | `lamp` when the newest line was answered; `each_other` when it was held back with two or more people in view or another voice heard; `unknown` otherwise, and 30 s after the newest verdict | `voice/turn`, or, when the voice says no verdicts, a finished line answered (`voice/said` with its request) or not within 10 s |
| `voices_recent` | 0 with no line heard in 60 s, 1 with lines, 2 when the voice saw another voice | `voice/heard`, `room/state`'s `another_voice` |
| `lamp_last_spoke_ms_ago` | How long ago the lamp's newest words ended; 0 while the voice says it speaks (a state said within 3 s). Absent until it has spoken | `voice/playout`, `voice/state` leaving `speaking`, a reply's `voice/line` |
| `lamp_last_spoke_kind` | `answer` (a reply to a request), `reminder` (a line with no request within 60 s of a due reminder), `greeting` (within 10 s of the voice's hello), `other` | `voice/line`, `schedule/due`, `voice/arrival` |
| `conversation_open` | A turn under way (listening, thinking or speaking, as the voice said within 3 s), the window open, or a call let out within its 15 s carry | `voice/state`, `name/heard` |
| `window_left_ms` | What is left of the voice's 20 s window after the lamp's newest words, as lamp-voice runs it under `LAMP_SIMPLE_CALL`: after answers and after its own reminders alike (the product owner, #9133). 20,000 while the lamp speaks, 0 when shut. A voice gone or begun again takes its window with it | as `lamp_last_spoke_ms_ago` |
| `tasks_running` | Agent tasks working, starting or installing | `tasks/status` |
| `privacy` | The microphone slide: `open`, `closed`, or `unknown` when not read within the last second or read with a fault. Only a reading the voice's own reader would take counts (`MicrophonePrivacy::from_message` on this boot's clock): an unsound lease, another boot's, or one whose message and lease disagree is refused. Never guessed open | `voice/privacy` |
| `muted` | The voice's own mute, apart from the slide, as said within its 3 s; not said, not muted | `voice/mute` |
| `quiet_hours` | Inside the owner's quiet hours from the app (off by default: never), in the lamp's own zone | `lamp_local_time::quiet_hours`, `--zone system` |
| `room` | `quiet`, `busy` or `unknown`; `unknown` once its publisher is gone | `room/state` |
| `at_ms`, `seq` | When the snapshot was made (the lamp's monotonic clock, ms) and its number since lamp-world began | |

## When a sense stops

Each state is only as good as its topic says it is (#9161):

- `voice/state` is said on each change and once a second: a state not said
  for 3 s is not known. A voice last said to be speaking spoke until then,
  so the window counts down from there and `lamp_last_spoke_ms_ago` grows.
- When the bus says `voice/state`'s publisher is gone (`SourceGone`), or a
  new publisher's first state shows the voice began again, the window goes
  with the voice: a voice begun again keeps none, and only its own words
  open one.
- `room/state` is said only when it changes, by a publisher that says it is
  alive between changes: it stands however long it is unchanged, and is
  `unknown` once the bus says its publisher is gone.
- `room/presence` and `voice/mute` last 3 s, faces and a recognition 5 s:
  older, they are not known.
- `tasks/status` keeps its last value: it is said when it changes.

## What it never says

Counts and states only. A heard or said line's words are read for their
time and their request number and dropped; no field of `WorldState` is text,
so no words, names, face ids or pictures can be in it. A test feeds canary
words through every input and checks none reaches the snapshot
(`crates/world/src/tests.rs`).

## Running it

The product unit `deploy/product/lamp-world.service` runs
`lamp-world --zone system --bus-root /run/lampos-bus` as `lampos`, in
`lampos-parts.slice` at `Nice=10`, after setup's marker, with no writable
path but the bus. To disable publication, override the unit with a drop-in:

```
[Service]
Environment=LAMP_WORLD=off
```

It publishes as `lamp_world` and reads every topic as `world`, names the
bus takes (`[a-z][a-z0-9_]{0,31}`; a test holds every name it uses to that
rule, #9161). It says how it is on `diagnostics` once a second, as the part
`world` (lamp-health takes a part silent for 5 s as stale): messages
received, ones it could not read, reads that failed, slide readings the
voice's own check refused (`refused`), and slide readings read after their
lease ran out (`late`), all since it started. It is at `warn` when a message
could not be read, a read failed or a slide reading was refused since the
report before. Of the slide's readings waiting at one look, only the newest
is taken: each is whole. On SIGTERM or SIGINT (systemd's stop) it says that
it stops on purpose (`state` = `stopping`), so that lamp-health forgets it
rather than counting it as failed, and exits with success.

Check it on a lamp with `lamp-bus tap world/state`.

## Draft mind view

For #10454, on an isolated test bus only, start lamp-world with
`LAMP_WORLD=on` and the additional argument `--mind`. The product unit
does not pass it. The existing 17 subscriptions and `world/state` stay
unchanged. The option adds one latest topic, `world/mind`, published by
`lamp_world` as `lamp_msgs/MindState` v1. No agent gets bus access here.
The private endpoint, reader account and integration with a real host
are separate work. Keep this draft out of releases.

The program samples kept values on the world thread at 100 ms intervals
and emits a full replacement even when only timestamps change. This covers
the declared 1 s heartbeat. The draft checks privacy
each pass with a 10 ms idle sleep. It tracks overlap of both the mute and
lease intervals, including checks between publications. A new generation
or a gap in coverage forces a replacement on detection. Ignore room and
conversation observations made before readmission. There is no voice-side wait.
The outer message expires after 3 s. Each field is null for unknown or
contains `value`, `observed_us` and exclusive `valid_until_us`, both in
microseconds on this boot's monotonic clock. A later publication never
extends a source deadline. An earlier declared expiry always wins.

| Facts | Evidence and upper bounds |
|---|---|
| Angles, posture | Measured degrees in base yaw, shoulder, elbow, head roll, head pitch order, 300 ms. Join by name. Convert measured radians to counts by rounding 2048 + radians × 4096 / (2π). Both arm joints must match the same calibrated endpoint exactly or both lie strictly between. Missing, inconsistent or older than 30 s calibration leaves posture unknown. No hardware tolerance assumed. |
| Expression, light, energy | Enabled sleep and waking intent 500 ms. Light on, preset colour and level 1–5 for 3 s. Movement energy 1–5 for 15 s. |
| Room | Presence 3 s, aggregate visible and facing counts 5 s, room class 3 s. A fresh empty face list means zero. Missing facing evidence stays unknown. Human speech activity lasts 300 ms. Recent voices use a 60 s window and inferred addressee uses a 30 s verdict. |
| Voice and controls | Voice state, link, software mute and speaker mute/volume 0–100 for at most 3 s. Slide uses the validated lease. Control readiness 300 ms. All touch inputs must be ready and under 100 ms old. Conversation uses the 20 s follow-on and 15 s call carry. Last utterance age and remaining window are in ms. |
| Sound and air | Room and floor levels in dBFS for 300 ms excluding own voice. Scored speech and music use a 0.6 threshold, clear own voice, 1.5 s publication and 2 s result limits. Base temperature °C, humidity %, particles µg/m³ and CO₂ ppm for 15 s. |
| Work and health | Task count requires a complete status within 3 s. A long unchanged job can therefore become unknown. Pending notices require a ready enabled scheduler within 3 s. No timer inventory. Board load, memory and disk fractions, heat, CPU °C and health summary last 15 s. |

The projector checks the live publisher instance. For legacy unstamped
headers (including body, air and health, whose counters start with
the process), it converts the bus wall publication time to monotonic µs
using a fixed pair of clock readings. It subtracts 1 ms for truncation
and checks both ages. A clock disagreement above 2 ms resets the pair
and invalidates each unstamped conversion. Before skipping any publication,
the projector records the current publisher and sequence even for unread
updates. If this baseline is missing or unreadable, the first subsequent
unstamped value establishes it and stays unknown. A new publication is
required even when the wall clock passes through the same timestamp.
Only publications later than the anchor millisecond qualify. This is
publication age. The bus cannot recover an unstamped sensor capture time. Sensitive observations require fresh unmuted voice evidence
and a valid microphone lease. They expire by the lease deadline even if
the next sample has yet to arrive. A new generation admits only new
observations. These checks grant no permission to capture or act.
The executable always selects `PersonalState::Omit`. The library's
`Include` input is for isolated tests of recognition and routine fields.
There is no command-line path to it. No names, utterances, camera frames,
track IDs or diagnostic text are passed through.

The future host must give `Dispatch::take` an independent current-boot
`Admission` immediately before each dispatch. Its inclusive `since_us`
is the start of uninterrupted permission for this controller and microphone
generation. Advance it on restart, generation change, mute or lapse even
when no dispatch occurred. Its `valid_until_us` is exclusive. Supply
`None` when uncertain. The filter remembers the highest floor and drops
older envelopes and individual observations. No identity goes on the bus.
It checks the envelope and per-field deadlines, ages speech offsets
and returns the names of facts lost since the last dispatch once.
A denied dispatch clears the view and fences earlier snapshots.
The target is under 1 ms for an in-memory turn check on the build host.
An expired permission or an unavailable publisher must never delay a turn.
