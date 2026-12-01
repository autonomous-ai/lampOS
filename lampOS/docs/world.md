# The world state (`lamp-world`, `world/state`)

Step 2 of the core loop (#9152, #9154): the lamp's senses, merged into one
snapshot of the moment that the other parts read, instead of each part
putting the room together on its own. lamp-world decides nothing and moves
nothing. It is off unless `LAMP_WORLD=on`, and off it exits at once with
nothing touched.

```
 humans/attention ─────┐  (only with LAMP_WORLD_ATTENTION=on)
 humans/faces/tracked ─┤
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
second, each value good for at most 3 s. The optional attention mode below
shortens each envelope to the remaining life of its evidence. This table
describes the default mode; attention replaces its three face counts and
`talking_to` together.

| Field | What it is | From |
|---|---|---|
| `attention` | Absent in the default mode; `unknown` or `observed` with the attention switch on | `humans/attention`, as below |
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

## Optional attention evidence (#9154, #9172)

`LAMP_WORLD_ATTENTION=on` is read once at start, exactly `on`, and is off
unless set. It requires `LAMP_WORLD=on`; the producer separately requires
`LAMP_EYES_ATTENTION=on` and `LAMP_BUS=on`. Neither switch is added to a
product unit here. This consumer stays off until both parent changes
(#9161 and #9172) land and the 10:00 lamp-dbda ROWs pass. Its own two reads
are also required. No lamp was accessed to develop it.

Off, world has the same 17 subscriptions, wire fields and judgments as
before. On, it adds `humans/attention` and uses these rules:

| Attention evidence | World fields |
|---|---|
| No valid current observation, `observed:false`, malformed/refused input, or source gone | `attention:"unknown"`; all three face counts 0 as placeholders; `talking_to:"unknown"` |
| Current `observed:true`, empty faces | `attention:"observed"`; all three face counts 0, meaning observed empty; `talking_to:"unknown"` |
| Current observed tracks | `people_in_view` is the list length, `known_in_view` counts true `known` bits, `facing_lamp` counts true facing verdicts, all from the same observation and at most 16 |
| One track is both facing and mouth-moving, and a nonempty line was heard within 2 s | `talking_to:"lamp"`; an unknown mouth or facing verdict never satisfies the conjunction |
| Two away-facing tracks, a facing track and a different moving mouth, or any other ambiguous pair | `talking_to:"unknown"` |

`known:false` may mean not checked, not a confirmed stranger. Unknown
per-track facing or mouth verdicts are not positive votes. `EachOther`
cannot be derived from this contract: it contains no direction toward
another person. As agreed with First on 1 December at 03:06, that judgment
stays unknown until a separately reviewed relational signal exists. The
legacy voice-turn heuristic does not fill the gap with this switch on.

The reader checks the full declaration (type/version, latest, 500 ms,
2 s), the `eyes` source, JSON/type/kind, canonical publisher boot and
sequence, current kernel clock, nonfuture capture, exact 2 s expiry, and
the closed payload shape (at most 4,096 bytes, 16 unique passing IDs).
Capture time must advance. Every message in a look applies its retirement
effects before the final coherent state is published. An empty or
unavailable observation followed by a positive one in the same look
therefore cannot borrow the previous sitter's heard line. Exhausting the
64-message drain bound stays unknown until a later bounded look. The
reader retains counts and one same-track conjunction, never a face ID.
An empty/unavailable observation, eyes restart or source loss retires the
heard context too; a skipped-message gap also retires it because a missed
observation could have ended that sitting. Valid boundaries use capture
time. Rejected input, a wrong declaration, a read error or an exhausted
drain retires through the trusted local read time, including when no
capture has yet been accepted. Queued speech at or before that boundary
cannot restore it; an invalid claimed timestamp cannot set the boundary.

The heard line must be `voice`'s JSON `Speech` event with an advancing,
nonfuture timestamp and an alphanumeric character. Its text is discarded.
The current voice publisher does not stamp a kernel clock: that existing
path requires both local monotonic and wall ages under 2 s. If a clock is
stamped, it must match this boot. This is provider text arrival evidence,
not an acoustic timestamp or proof of who spoke. An empty line or voice
loss retires it. Sound-class scores alone cannot set `talking_to:"lamp"`.

At exactly 2 s from capture, attention becomes unknown even when `eyes`
is alive, or a different publisher keeps the topic alive. Unchanged
payloads do not renew capture age. The output envelope is stamped with
this kernel clock and shortened to the remaining attention life, and to
the heard line's remaining life when saying `lamp`. Fresh evidence can
renew unchanged counts before a short lease expires. A stopped world
therefore cannot leave an ordinary 3 s positive snapshot behind the
source's deadline. The bus's existing transport grace is up to 50 ms;
the reducer itself uses the strict 2 s boundary.

No detector, model, microphone, thread, network call or extra camera read
is added. The existing idle poll is 50 ms. Host cost and first/repeated
bus-to-output timing, with their limits, are recorded in the
[verification record](verification/world-attention-9154/README.md).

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
- `humans/attention`, when enabled, expires by capture at 2 s and becomes
  unknown on source loss; it never falls back to independent face topics.
- `room/presence` and `voice/mute` last 3 s, legacy faces and a recognition 5 s:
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
path but the bus. With `LAMP_WORLD=on` set by a drop-in:

```
[Service]
Environment=LAMP_WORLD=on
```

It publishes as `lamp_world` and reads every topic as `world`, names the
bus takes (`[a-z][a-z0-9_]{0,31}`; a test holds every name it uses to that
rule, #9161). It says how it is on `diagnostics` once a second, as the part
`world` (lamp-health takes a part silent for 5 s as stale): messages
received, ones it could not read, reads that failed, slide or attention
evidence refused (`refused`), and expired or non-advancing evidence
(`late`), all since it started. It is at `warn` when a message
could not be read, a read failed or evidence was refused since the
report before. Each accepted attention message contributes to `received`,
including intermediate messages whose retirement effects are applied
before publishing the final state. Of the slide's readings waiting at one
look, only the newest is taken: each is whole. On SIGTERM or SIGINT
(systemd's stop) it says that it stops on purpose (`state` = `stopping`),
so that lamp-health forgets it
rather than counting it as failed, and exits with success.

Check it on a lamp with `lamp-bus tap world/state`.
