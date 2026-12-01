# The world state (`lamp-world`, `world/state`)

Step 2 of the core loop (#9152, #9154): the lamp's senses, merged into one
snapshot of the moment that the other parts read, instead of each part
putting the room together on its own. lamp-world decides nothing and moves
nothing. It is off unless `LAMP_WORLD=on`, and off it exits at once with
nothing touched.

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
| `quiet_hours` | 22:00 to 07:00 in the lamp's own zone | `lamp_local_time::quiet_hours`, `--zone system` |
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
path but the bus. This candidate product unit sets `LAMP_WORLD=on`; the binary
still exits without touching anything unless that exact value is set. The
[switch-on evidence and gates](verification/world-context-switch-on/README.md)
keep this draft from shipping before the blind room test and matched isolated run.
To restore the off path, set this drop-in and restart the service:

```ini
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
