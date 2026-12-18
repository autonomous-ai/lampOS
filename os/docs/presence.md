# Someone at the lamp, and the light going out when nobody is

Two pieces of #1677, built on 19 October 2026 and not yet run on a lamp:

- **`room/presence`**, one signal of whether anyone is at the lamp, said by
  the eyes. It is the signal the light reads. Messages was to read it too,
  to send a task's news to the app instead of into an empty room (#1673:
  "use one presence signal for both"), but it was built without it: no code
  of Messages reads this topic ([messages.md](messages.md); its news goes to
  the phone a minute after the texts' reader has it, unless the voice told
  it aloud).
- **Light out when you leave** (`skills/light-out/`), a skill: after ten
  minutes with nobody there, the light dims over about 30 s and goes out, as
  something falling asleep would, and comes back as it was the moment
  someone sits down or speaks (the owner, 19 Oct 07:2x, a core skill).

Both are off unless switched on (below). Unprompted behaviour follows
CLAUDE.md's rule 8 and [creature.md](creature.md): small, slow, never a
snap, never over anyone.

## What V1 did

V1's `hal/drivers/sensing/presence_service.py`, read on 19 October:

| V1 | Verdict |
|---|---|
| Presence from camera motion, and from the person's activity (a voice turn, a gesture) | Change: faces from the eyes and a voice heard. V2's eyes find faces, not motion; a voice heard covers someone out of the camera's view |
| Two stages: dim to 20% after 5 minutes (`HAL_IDLE_TIMEOUT_S`), off after 15 (`HAL_AWAY_TIMEOUT_S`) | Change: one, out after 10 minutes, faded over 30 s. A lamp that steps down twice is a timer; one slow fall is falling asleep |
| Off is the strip cleared | Change: out is the ring's ember, never dark: the ring at rest is the sign the lamp can hear ([ring-choreography.md](ring-choreography.md), "The lamp's own light") |
| On motion or activity, the person's light restored, not while asleep, not when they had turned it off | Keep: the ring shows the person's own light again by itself when the skill's ask ends; a light already off is left alone |
| "Sleep owns the strip": nothing while the device sleeps | Keep: never at night, the lamp's sleep (below) |
| An away event for the agent to announce sleep "in a cozy, sleepy way" | Drop: it never says a word about it. A lamp that announces it is leaving the light is a machine |
| Guard mode keeps it awake | Not taken: V2 has no guard mode |

## `room/presence`

`pai_msgs::RoomPresence` (`crates/msgs/src/presence.rs`), kept (`latest`),
said once a second while the eyes look and at once when `someone` or
`someone_now` changes, each good for 3 s ([msgs.md](msgs.md)):

| Field | Meaning |
|---|---|
| `someone` | A face seen, or a voice heard, within the last 20 s (`RoomPresence::SOMEONE_WITHIN_S`: the voice's Arrival forgave a face lost for the same 20 s, until its hello was removed, #2825), or a sure body in view holding them since; but once the body has been looked for and nobody found, nobody sooner: 3.5 s after a face that left with no body seen after it, 5 s after a body seen after the face or a voice, and only at 20 s after a body that held them alone for 3 s (below). The presence goal is measured on this field, the bus's `someone`: what the eyes know ("How it is measured", below) |
| `someone_now` | The same evidence within the last 5 s (`RoomPresence::NOW_WITHIN_S`), and never past `someone`: whether someone is at the lamp now, not held through a pause. Reported beside the goal's `someone`; never true while `someone` is false; absent from an older eyes' |
| `nobody_s` | How long nobody has been at the lamp, in whole seconds, from the last face, voice or body holding them, or from when the eyes began looking if no face or voice came since; 0 while someone is there |
| `by` | While someone is there, what last showed it: `face` or `voice` (a body holding someone leaves it as the face or voice that showed them); absent while nobody is (and from an older eyes'). At each change to someone the eyes also write `pai-eyes: someone at the lamp (face, 0.21 of the picture tall)` or `(voice)` in their journal (the tallest face as `humans/faces/tracked` publishes it, clamped to the picture), so a run tells a passer-by from someone at the desk (the first builder's lamp check, 19 Oct: four `someone`s in 15 minutes of an office at lunch, cause unknown); and at each change to nobody, why (18 Dec): `pai-eyes: nobody at the lamp (the room seen empty, 3.5 s after a face with no body seen after it)`, `(… 5 s after a body seen after the face)`, `(… 5 s after a voice)`, `(nothing for 20 s)` or `(nothing for 20 s, the picture dark)` |

Counts and times only: no picture, no face, nobody's identity.

**Who says it.** The eyes (`pai-eyes`, `crates/eyes/src/away.rs`, through
`bus_out.rs`), with `PAI_PRESENCE=on` beside `PAI_BUS=on` in their unit.
They own the larger part of the evidence, the faces; the voice's lines come
to them on `voice/heard`. A face published on `humans/faces/tracked`
counts when the detector is at least 0.70 sure of it
(`away::SURE_SCORE`, the voice's own bar for a face at the desk) or it is
at least 0.10 of the picture tall by its own height, before the picture's
edge cuts it (`away::NEAR_TALL`, `who::NEAR_ENOUGH`):
a sure face counts however far, a near one however unsure (on the lamp's
desk sessions the tallest face of someone there scored under 0.70 in 56 of
12,685 looks, and was 0.10 tall or more in 55 of them). A far face the
detector is unsure of does not: on the empty desk's six evenings of 5 Dec,
20 of the 23 faces found with nobody there scored under 0.70 (0.60 to 0.85
in all; a face here is a run of looks with one, a new one after 1.5 s with
none), and each had been read as someone for 20 s. Both are in #10725's
pre-release asset `lampos-rows-10725`, `offline/presence-sources.txt`
(parts B and C). `room/state` says how
the room sounds and `attention/addressed` one request at a time, so neither
carries this.

**Only a voice said to the lamp (`PAI_PRESENCE_VOICE=addressed`, part 2,
the first builder's yes on 19 Oct).** By default every finished line on
`voice/heard` is someone for 20 s, so in an office chatter near the lamp
keeps the light on. With `PAI_PRESENCE_VOICE=addressed` in the eyes' unit,
a voice counts only on a `voice/turn` the voice answered as said to the lamp
(`answered`, #1155), at that verdict's time; a turn it held back as not said
to it, and a line only heard, are nobody. `by` is still `voice`. The cost:
the verdict comes after the voice has judged the line, about 1 to 3 s after
the words end, so the light coming back on a voice alone, from out of view,
is that much slower; a face brings it back at once, and "Hey Lamp" from a
dark doorway is still answered. Off unless set: unset, it is `voice/heard`
as before.

A face that counts (above) contributes even at a distance and without movement.

**A body in view holds someone** (16 Dec, the presence goal). A face is
lost while someone writes head down or turns away, though they are there.
The eyes' own body runs (`humans/bodies/tracked`, MoveNet on the NPU,
[eyes.md](eyes.md), "The body in view") come back to them on that topic,
as any reader's would, and a sure body (both shoulders at least 0.3 sure
and 0.15 of the frame apart, `bodies::sure`) counts as a face would for
`someone` and `someone_now`. It holds someone a face or voice showed and
never begins anyone (`away::Away::body_run`): it counts only while
`someone` holds, and for at most 10 minutes after the last face or voice
(`away::BODY_HOLDS_AT_MOST_US`), so a coat on a chair or a poster is not
someone all night, and the body is run only while `someone` holds, so with
nobody there it is never looked for. It is decided once, there: the body's
runs read the same `someone`. On the presence kit's lamp run (monitor
material, #10739's first build, `bodies-1215-1837`) a sure body was found
on 482 of 503 runs with someone head down writing, and on 1 of the 361 runs
with nobody at the desk and no counted face for a second (the 10 s after a
leaving, an empty chair, a black screen), that one in the material's black
lead-in, before its first window (#11135's pre-release asset `lampos-rows-11135`,
`analysis/body-runs-by-scene.txt`).

**A room seen empty ends the pause** (16 Dec; by what showed someone last,
18 Dec). `someone`'s 20 s is held because the eyes can't tell a glance
away from a leaving by the face alone. The body runs can: a run that finds
no sure body to hold is the body looked for and nobody found. Once 3 such
runs at least 1 s apart came after the newest evidence
(`away::LOOKED_RUNS`, `LOOKED_OVER_US`), the room is seen empty, and
`someone` ends after what showed someone last (`away::Away::seen_empty_ends`):

| Last seen | `someone` ends | Why |
|---|---|---|
| A face, with no sure body seen after it | 3.5 s after the face (`away::FACE_LEFT_US`) | The face and the body went together: someone left the view. The presence material scores a leaving from 3 s after it, and 5 s held each 1 to 2 s too long; 3 s would be the scorer's own grace, with no room for the lamp saying it a little late, and 3.5 s scored the same as 3 s on both bodies blocks |
| A sure body seen at least 0.5 s after the newest face (`away::BODY_AFTER_US`), or a voice | 5 s after it (`RoomPresence::NOW_WITHIN_S`), as since 16 Dec | Someone in view with their face out of it, whom MoveNet loses for up to about 5 s at a time (lamp-9e5f, head down: 4.7 s); a voice heard out of view, which an empty view doesn't gainsay |
| A sure body that held them alone for 3 s or more (`away::BODY_ALONE_US`) | Not before 20 s, the pause | Head down writing or turned away: MoveNet loses a bent or turned body as it loses a leaving one |

A glance away with the body in view is still held, and `someone_now` ends
with `someone`. **In the dark** (18 Dec) a body run that finds nobody is no
look at the room: the body runs on the plain picture, not the lifted one
([eyes.md](eyes.md), "A dark picture"), and MoveNet sees nothing in a dim
room, so while the newest look's mean luma is under `dark::DARK_UNDER`
(70) such runs don't count (`away::Away::lit`) and the pause holds its 20 s,
as it does with no body runs (no NPU, or `PAI_EYES_NPU` off). A lamp that
took its own dim room for nobody would act like a machine (CLAUDE.md's rule
8). `nobody_s` still counts from the newest evidence.

**Readers keep their timing.** A reader that acts on a leaving reads
`someone` through `pai_msgs::HeldPresence`: held until nobody for 20 s
(`RoomPresence::SOMEONE_WITHIN_S`), with `nobody_s` 0 meanwhile, exactly as
`someone` read before; nobody from the start stays nobody, and a gap past a
value's 3 s holds nothing. Each keeps its own last reading. So a person who
turns away to pack for 6 s is not someone who left to Keep watch, a made
skill's `rearm = "ends"`, Who was here or pai-world (#11135's review).
The body reads `nobody_s` (120 s), which counts from the evidence as before.
The kit's readers do the same in Python: lamp-mcp tells an agent
`person.left` only once `nobody_s` is 20 or more after someone (and
`person.arrived` only after that), and the stretch reminder example
(`sdk/examples/sitting_nudge.py`) keeps its count through a shorter pause.
Any other kit reader that acts on a leaving does likewise: nobody is
`someone` false with `nobody_s` 20 or more, after someone; the hello-nod
example and the agent pattern already wait 60, and the reflex tutorial
(`sdk/guide/tutorials/05-reflex.md`) counts the room empty at 20. The exact
`someone`, the reading the presence goal measures, is read by `room/presence`
on the bus, the dev views that show it, lamp-mcp's `state` tool and
`robot://state/presence` resource (the value as said, for an agent to judge),
and focus-buddy (`sdk/examples/showcase/focus-buddy`), which falls back on it
only while `room/activity` is quiet and acts on its own minutes away (2 or
more).

**Never "nobody" when it is not known.** Nothing is said while the eyes are
not looking: the camera closed by the privacy switch, a mute or the voice
gone, or no look for 5 s (`away::BLIND_AFTER_US`, Expression's
`EYES_QUIET_US`). The last value then runs out 3 s later, and a reader knows
nothing. When looks come back the count of nobody begins again from then:
who came and went while the eyes were shut is not known. A gap of under 5 s
(a stalled read, the camera reopened at another size) counts on.

**Readers.**
- Light out when you leave: `nobody_s` above 599, below.
- Who was here (`skills/who-was-here`, #1685), an installable skill: when
  a person asks "was anyone here while I was out?", the model is told the
  spells someone was at the lamp over the last 12 hours, and when the lamp
  could not tell (a gap past a value's 3 s), each with its length and how
  long ago (`crates/skills/src/visits.rs`, `[history]` in
  [skills.md](skills.md)). Times only, in `pai-skills`' memory, a day at
  most, lost at a restart; a spell ends where `nobody_s` says the last
  evidence was (a face, a voice, or a sure body holding someone they
  showed), read through `HeldPresence`, so a pause under 20 s ends none. A spell in which no value's `by` said a face, only a voice,
  is told as someone heard near the lamp, not seen (a passer-by, or someone
  out of view); a value with no `by` (an older eyes') counts as a face.
- Messages (#1673) reads none: "nobody for 5 minutes" (`someone` false
  and `nobody_s` at least 300) was its plan, and it was built without it
  ([messages.md](messages.md); the table below).
- The body (#7301, presence, `crates/body/src/presence_in.rs`):
  a standing lamp stays up while someone is there, or was within 120 s
  (someone reading face down), on a value that has not run out; for at
  most 15 quiet minutes after the last talk or arrival, never once an arm
  joint is warm. A value run out is nobody, so
  with the camera closed the lamp folds 90 s after talk, as before. It
  never stands a folded lamp, nor stands again one folded for a load or
  heat retreat or its seat ([body.md](body.md), "Someone at the lamp").

**Two readings, and who reads which** (15 Dec, the presence goal). The same
evidence is said two ways. `someone_now` is the exact reading: someone
seen or heard in the last 5 s. `someone` holds it 20 s while the eyes can't
tell a glance from a leaving (until the body runs see the room empty,
above), so that what the lamp does on a leaving stays calm: a person who glances away, bends to a
bag or turns to a colleague is not someone who left, and a lamp that folds
or puts its light out 5 s after a glance acts like a machine (CLAUDE.md's
rule 8). Every reader keeps the grace it needs; none reads `someone_now`
yet, so none acts sooner than before:

| Reader | Reads | What it does on nobody | Grace before it acts | Since 16 Dec |
|---|---|---|---|---|
| The body (`presence_in.rs`) | `someone`, `nobody_s` | A standing lamp may fold once the quiet rule allows | 120 s (`GRACE_S`), its own | Unchanged: `nobody_s` counts from the evidence |
| Light out (`skills/light-out`) | `nobody_s`, through pai-skills | Fades the light out | 600 s | Unchanged (`HeldPresence`) |
| Messages (#1673) | none: its news goes to the phone a minute after the texts' reader has it unless the voice told it aloud ([messages.md](messages.md)) | | | No reader of this topic; listed here before by mistake |
| Who was here (`pai-skills`, `visits.rs`) | `someone`, `nobody_s`, through `HeldPresence` | Ends a spell where the last face or voice was | 20 s | Unchanged |
| Made skills ("when I come back to my desk") | `someone`, `nobody_s`, through `HeldPresence` | What the skill says, with its own `for`, `cooldown` and `rearm` | 20 s, plus the skill's | Unchanged: a 6 s turn away never re-arms it |
| Keep watch / Guard mode (`skills/guard-mode`, `watch.rs`) | `someone`, through `HeldPresence` | The desk empty: the watch counts; a visit ends; the asker's face back ends the watch aloud | 20 s | Unchanged: a 6 s turn away never starts it |
| pai-seen's gate (`gate.rs`) | `someone`, through `HeldPresence`, with a face in view | Asks for no frame; the sitting kept 120 s (`keep.rs`) | 20 s; a face in view is needed anyway | Unchanged |
| pai-world (`world/state`) | `someone`, `nobody_s`, through `HeldPresence` | Clears who was talking to whom after a while | 20 s, plus its own | Unchanged |
| pai-peek's dev views (`view.rs`, `page.rs`) | `someone`, `nobody_s` | Shows "someone here" or "nobody for N s"; acts on nothing | none, a display | Shows the exact reading: nobody 3.5 or 5 s after the last evidence once the room is seen empty (above) |
| lamp-mcp's events (`sdk/mcp`, `events.py`) | `someone`, `nobody_s`, held in Python | `person.left`, `person.arrived` to an agent | 20 s | Unchanged: a 6 s turn away is no left-then-arrived |
| lamp-mcp's `state` tool and `robot://state/presence` | `room/presence` as said | Shows it to an agent | none | Shows the exact reading, as peek does |
| The stretch reminder (`sdk/examples/sitting_nudge.py`) | `someone`, `nobody_s`, held in Python | Restarts its count of time at the desk | 20 s | Unchanged |
| The reflex tutorial (`sdk/guide/tutorials/05-reflex.md`) | `someone`, `nobody_s` | Counts the room empty; a nod when someone comes after it | 20 s (`nobody_s`) | Unchanged: a 6 s turn away gets no nod |
| focus-buddy (`sdk/examples/showcase/focus-buddy`) | `room/activity`; `someone` while that is quiet | A break after 2 min away; away after 2 min unseen | 120 s, its own | A pause counts up to 15 s sooner, well under its 2 min |

The voice is no reader: its answered turns are evidence
(`PAI_PRESENCE_VOICE=addressed`, above), and it reads `eyes/near` for
someone in front of the lamp. `room/activity` and `room/stood_up` are the
eyes' own judge of the sitter (a near face followed by place, away 20 s
after it is lost, [eyes.md](eyes.md)), not readers of this topic: they are
as before. What changes for every reader is only the face rule above: a far
face the detector is unsure of no longer brings the light back, opens
pai-seen's gate or begins a spell, and no longer keeps a standing lamp up
or the light on; a sure face, a near one (by the detector's own height, so
one cut by the picture's edge still is) or a voice still does at once. The
cost, a real person far from the lamp the detector is unsure of now read as
nobody, is measured by no labelled set: on the empty desk's evenings every
such face was nobody.

The body in view (16 Dec, above) changes one thing for every reader:
`someone` holds while a sure body is in view after a face or voice, so a
standing lamp stays up, the light stays on, a watch keeps
counting someone there and a spell goes on while someone writes head down
or turns away, for at most 10 minutes past the last face or voice; nothing
begins on a body alone. The room seen empty ending `someone` sooner changes
no reader's timing (`HeldPresence`, the table's last column).

**How it is measured** (the goal "99% of the time it knows if someone is
there", team/goals/Goals.md). Truth is a label per second, someone at the desk
or nobody, with the posture (sitting, turned, head down, leaning, standing,
a back turned, away), from the session's own stamps or a dataset's labels,
never from the lamp; 3 s either side of each change are not scored. The
lamp's answer is `someone_now` as a reader of the newest value sees it at
the end of each second; a value run out is not known and counted wrong.
That answer is `someone` (18 Dec, #11586's review: one signal for the goal,
the one the row has shown since #11135): what the eyes know. `someone_now`
is reported beside it, and readers that act on a leaving read
`HeldPresence`, which waits 20 s whatever the eyes say.
The score is the share of seconds right, with false present (of the
seconds nobody was there) and false absent (of the seconds someone was)
said apart, and each posture's n/N. Offline, with the eyes' own code on
recorded looks (`crates/eyes/examples/presence_signals.rs` gives a
recording's readings second by second through `away.rs` and
`activity.rs`; `lamp-vision-evals` `data/presence-20261215` holds the sets,
the truth and the scorer), on 15 Dec. The scorer's counts are in #10725's
pre-release asset `lampos-rows-10725`: `offline/presence-baseline.txt` (each
set's section: "as shipped: any face, 20 s", "face sure 0.70 or 0.10 tall,
20 s" and "… 5 s") and `offline/grid.txt`:

| Set | `someone` before (any face, 20 s) | `someone` now (a face that counts, 20 s) | `someone_now` (a face that counts, 5 s) |
|---|---|---|---|
| The lamp's desk sessions (facing, turned, head down, covered, leaning, dim, work, away 1 to 2 min) | 3,883 of 4,030 s (96.35%) | 3,891 (96.55%) | 4,008 (99.45%) |
| The empty desk, six evenings | 28,420 of 28,808 (98.65%) | 28,578 (99.20%) | 28,743 (99.77%) |
| AMI's meeting close-ups (24 seats) | 29,673 of 30,800 (96.34%) | 29,673 (96.34%) | 29,515 (95.83%) |

Before, the misses were the seconds after someone left, held 20 s (the
desk sessions' 6 departures read nobody 17.8 to 24.2 s after leaving,
median 21.8 s; the 3 s after each change are not scored; `someone_now`
read nobody 15 s sooner each time; `offline/presence-sources.txt`, part A)
and far faces with nobody there, each held 20 s; a seated person at the
lamp's desk was never missed. `someone_now` misses a face gone longer than
5 s: on AMI, people at a meeting turned to a colleague or out of their
close-up's frame. Standing at the desk and a back turned fully are in no
labelled set yet; the monitor kit plays them from AVA.

**On the lamp's monitor** (`lamp-vision-evals` `data/presence-20261215`; the
counts below are in #11135's pre-release asset `lampos-rows-11135`: the replay's
`analysis/rust-replay-bodies-block.txt` (before) and `-block-after.txt` (now), the lamp's own
blocks by scene in `analysis/lamp-scenes.txt`, the held signal in
`analysis/held-after-bodies-block.txt`:
AMI close-ups and AVA windows played muted on a display in front of
lamp-6baf, 1,122 scored seconds). The lamp's own recordings of
`humans/faces/tracked` and `humans/bodies/tracked` are replayed through
`away.rs` (`crates/eyes/examples/presence_replay.rs`, a 100 ms loop as
`bus_out`'s; no voice, which a recording does not hold). On the block run
with #10725's build the replay of its faces gives 1,071 seconds right
(#11135's asset `lampos-rows-11135`, `analysis/replay-10725-blocks.txt`), the
same as the lamp's own `someone_now` there. On the block run with the
body's first build (`bodies-1215-1837`, 2,579 body runs), 16 Dec:

| Scene | `someone` before | `someone` now | `someone_now` before | `someone_now` now |
|---|---|---|---|---|
| All, 1,122 s | 920 (82.00%) | 1,089 (97.06%) | 1,073 (95.63%) | 1,089 (97.06%) |
| False present, of 556 | 192 | 19 | 19 | 19 |
| False absent, of 566 | 10 | 14 | 30 | 14 |
| Head down, writing notes (182) | 173 | 174 | 158 | 174 |
| Turned away, standing, AVA (17) | 17 | 12 | 12 | 12 |
| The 10 s after a leaving (81) | 3 | 68 | 68 | 68 |
| Empty chair at the whiteboard (190) | 161 | 184 | 184 | 184 |
| Nobody, a black screen (285) | 200 | 285 | 285 | 285 |
| Sitting, standing in view, arriving (367) | 366 | 366 | 366 | 366 |

Before is #10725's faces; now is a sure body holding and a room seen empty
ending the pause (above). The 8 head-down seconds left are where that
build's runs stopped (it ran the body only while any face was within 20 s);
the turned-away cost is a person whose body MoveNet does not find at all.
These are offline and in-sample: the end (5 s), the runs (3 over 1 s) and
the sure body's bar were chosen on this block and the sets above; the lamp
check on lamp-9e5f (`data/presence-body-20261216`) is the held-out test.
It passed 8 of 8 (16 Dec 22:55, the branch's pre-rename lamp-eyes and
lamp-npu against the lamp's own; #11135's pre-release asset `lampos-rows-11135`,
`runs/presence-body-1216-2255/compare.txt`), each figure on its signal:
`someone` right in 1,046 of 1,079 seconds (96.94%) with the 43 false-present
seconds an office voice held set aside (1,046 of 1,122, 93.23%, with them),
against #10725's 920 of 1,122 (82.00%) on its own block, whose office was
quiet; `someone`'s false present by a face or a body 192 → 16; head down,
false absent, `someone` 9 → 8 and `someone_now` 24 → 8; turned away,
`someone` 0 → 7 of 17; no sure body 25 s or more into a black window; the
block's recording replayed through `away.rs` 96.79%; lamp-eyes 26.4% →
27.5% of a core and lamp-npu 1.6% → 3.9% (one block each).
Readers that act on a leaving still wait 20 s (`HeldPresence`, "Readers
keep their timing", above). What is left: the 5 s end after a leaving (13
seconds), faces on the screen while the labels say the chair is empty (6),
a back turned with no body found at all (5), and the office's voices on a
noisy day (`PAI_PRESENCE_VOICE=addressed`, below).

**18 Dec: the end by what showed someone last** (the table in "A room seen
empty ends the pause", above). Where #11135's lamp check's 76 wrong seconds
of 1,122 were (#11586's pre-release asset `lampos-rows-11586`,
`analysis/misses-heldout-lamp.txt`; its other figures are in that asset's
`analysis/tuning-lamp-block.txt`, `tuning-offline-sets.txt` and
`heldout.txt`, and the lamp kit is `lamp-vision-evals`
`data/presence-99-20261218`): an office voice the voice answered as said to
the lamp 43; the 5 s end after a leaving 12; head down, MoveNet losing the
body for over 5 s and the runs then stopping, 8; a back turned with no body
found at all 7; faces on the screen while the labels say the chair is empty
4; arriving 2.

**What was blind and what was not.** The tuning recordings are the bodies
block `bodies-1215-1837` on lamp-6baf, the lamp's desk sessions, AMI's
close-ups and the empty evenings. The first rule chosen on them alone (a 3 s
end after any evidence, a body alone for 3 s holding the 20 s) was tried
once on #11135's lamp-9e5f block: **96.61% (1,084 of 1,122), the only blind
result**, against #11135's 96.79% there. On that block MoveNet, head down,
found a sure body a second after the face went, then none for 4.7 s, then
sure again (`analysis/head-down-heldout-245-285.txt`); the 3 s end let
`someone` go 17 more seconds. The rule shipped keeps 5 s after a body seen
after the face for that reason, so it was **selected on that block**, and
its figures there are not a held-out result. The held-out test is the lamp
run of this rule on lamp-9e5f.

| `someone` | #11135 | This rule (3.5 s) |
|---|---|---|
| #11135's lamp-9e5f block, faces and bodies, 1,122 s (selected on it) | 1,086 (96.79%), fp 19, fa 17 | 1,109 (98.84%), fp 4, fa 9 |
| The same, the office's voice put back, voice-held seconds set aside | 1,044 of 1,077 (96.94%) | 1,064 of 1,077 (98.79%) |
| The same, every second | 1,044 of 1,122 (93.05%) | 1,064 of 1,122 (94.83%) |
| Tuning: the bodies block, 1,122 s | 1,089 (97.06%) | 1,108 (98.75%) |
| Tuning: the lamp's desk sessions, 4,030 s | 4,007 (99.43%) | 4,014 (99.60%) |
| Tuning: AMI's close-ups, 30,800 s | 29,520 (95.84%) | 29,475 (95.70%) |
| Tuning: the empty desk's evenings, 28,808 s | 28,578 | 28,578 (no body points) |

On the lamp-9e5f block the leaving edges go from 15 wrong to 0 and head
down from 8 to 0; a back turned with no body found (7), the faces on the
screen (4) and arriving (2) are left. **AMI pays 45 s**: false absent rises
by 57 (head down, writing notes, 76 to 95, the posture the body hold is for,
and sitting 1,128 to 1,166), false present falls by 12. People at a meeting
turn from their close-up, and MoveNet finds no body on 84% of the looks
with no face there (#11135's asset `lampos-rows-11135`,
`offline/body-rules.txt`), so a face lost there reads nobody at 3.5 s, not
5. Its bus `someone` says a leaving and takes it back within 20 s 39 times
in 30,800 s, against 34; the desk sessions have none either way. Readers
that act on a leaving read `HeldPresence` (20 s) and see none of it.

## Who is at the desk

`PAI_DESK_OWNER_HOLD=on` in the voice's unit (#9372, off unless set, on in
the product with the memory stack, #9390):
`crate::at_desk` holds who is at the lamp's desk, V1's `current_user`
(`hal/.../faceid/perception.py` `current_user_with_age`) rebuilt for a
personal lamp, with the owner first.

| Who | While |
|---|---|
| The owner (the onboarding file's `owner`) | their face is named, and for 5 min (`DESK_HOLD`) after it was last named, whoever came since |
| A known person, the one named last | the same, with no owner held |
| Someone unknown | the latest look saw a face the eyes named nobody for, within 30 s (`known_faces::GONE_AFTER`), with nobody known held |
| Nobody | otherwise |

It is fed by the face cache's own refresh (`memory_scope::FaceCache`: the
one known face it names and the faces the eyes count in view), so there is
no new reader. Only a fresh match names anyone at the desk: a name the eyes
only hold, sticky or unsure (`PAI_FACE_STICKY`'s held mark, as on a guest's
face swapped in where the owner's was, or the unsure hold's name moved aside,
#5738; `memory_scope::Naming`), is no naming, and its face in view counts as
one the eyes named nobody for (`Desk::saw_marked`, S5 on #9374). It holds memory
ids and times only, in the voice's memory, never on disk, and a privacy
change empties it. V1 kept a friend for an hour and a stranger for 30 min,
and let whoever came last win; here the owner ranks first and 5 min is the
lead's call. By itself it changes no memory
scope, answer or keep. Its uses are their own switches: the lamp's own lines
in the owner's scope (#9373), a faceless line's keep for an owner within
5 min (#9374), and the owner's memory told only with their face in a fresh
look (#9375).

With `PAI_OWNER_AWAY_KEEP=on` too (#9374, off unless set; it turns on in the product with #9565, owner-away fail-closed: a look at unknown faces ends owner-away, after that PR's own row), a heard line
with no face named is kept for the owner when they were named within 5 min
and no other face, known or one named nobody (a held name's among them), was
seen since or beside them, and no look since had the faces in view not
known (`at_desk::owner_away`), so any face in view not freshly the owner's,
or the eyes not reporting, ends it, and the one-face rule's tracker heard no other
voice (with `PAI_PERSON_SCOPE_ONE_FACE` off, never): its keep and journal
only, its reads the room's, no forget or correction run on it
([memory.md](memory.md), "The owner turned away").

## Light out when you leave

`skills/light-out/skill.toml`, in `pai-skills`' schema
([skills.md](skills.md)): a core skill (`kind = "core"`, version 1.0.0,
#1698) that may read `room/presence`, `voice/state` and `memory/rules` ("Keep
the light on", below) and use the light, and nothing more (`[permissions]`). A core skill comes with the lamp, so
this one is installed, but disabled until its lamp check
(`install::PRODUCT_SKILLS_OFF`): presence was to be switched on for Messages
too (#1673, which was built without it), and that must not put the light
out on lamps where nobody has watched it. A test holds the install's skills to exactly the core ones.

| | Default | Why |
|---|---|---|
| When | `nobody_s` above 599: nobody for 10 minutes | Faces and voices miss someone reading face down or turned to a second screen, which V1's motion caught; a light that goes out on someone still working is the failure that reads as a machine. Ten is between V1's 5-minute dim and its 15-minute off, and under Expression's 15 minutes for sleep |
| How | The light shown, off, asked of the ring over 30 s (`light = { out = true, over = "30s", until = "ends" }`) | The owner's "dims slowly, like falling asleep, never snapping off". Out is the ember |
| Back | The moment someone is there: the first `someone` (a face at the eyes' next look, at most 600 ms with nobody in view, or a voice heard) ends the skill's ask, and the ring shows the person's own light again, waking over about half a second | The person's light was never touched: the colour and level they chose, kept across a restart with `PAI_LIGHT_KEEP=on` |
| Once | Once each time the desk is left (`rearm = "ends"`) | It never goes out again until someone came back |
| Not in a turn | Only while `voice/state` is `resting`; ten minutes that come while the lamp speaks (a reminder into an empty room) wait up to an hour for it to rest (`wait = "1h"`) | |
| Not at night | Never starts from 23:00 to 06:00, the lamp's local time (`[quiet]`), Expression's night (`sleep.night` in the product catalogue) | The night is the lamp's sleep (below). A desk left since the night goes out at 06:00 |
| Ask | `[ask] policy = "light"`, an `unprompted` act for the Policy's gate; the product skips the ask (`PAI_SKILLS_ASK=skip`) | |

**The ring's fade** (`pai_msgs::LightRequest::fade_ms`, 1 to 60 s, #1677).
A skill's `out` step asks the ring on `light/request` for the light shown,
off, with its fade, renewed every 10 s while it holds. While that request is
the light shown, the face eases into it at rest with a time of a quarter of
the fade (`ring_face.rs`, `FADE_EASES`): 98% of the way at the fade's end,
the light falling as a share of itself, which the eye reads as an even
dimming. A turn's face over it comes as quickly as ever. When the request
ends the face settles back into the person's light as after a tap (about
half a second), waking rather than snapping on. A ring older than the field
ignores it and eases at its own 70 ms. Through the actions part (without
`PAI_LIGHT_REQUESTS=on`) the step is left alone and the run says so: the
person's light is never turned off as theirs.

**Sleep owns the night.** The lamp sleeps two ways. Put to sleep from the
head (#711), the voice is muted with the reason `sleep`: the ring shows the
asleep face and the camera is closed, so nothing is said on
`room/presence`, the skill's ask ends, and nothing is out to give back.
Expression's night sleep (23:00 to 06:00, after 15 minutes with nobody) is
the head's pose only and leaves the light as it is; the skill does not
start then. A light that went out before 23:00 stays out until someone
comes, whatever the hour.

**"Keep the light on."** Said to the lamp ("keep the light on", "don't turn
your light off when I leave"), it is kept as a rule with the voice's typed
memory rules (`PAI_MEMORY_RULES=on`): `keep_rule` with `about = "light"`
and `never`, kept in the room's scope (`r-everyone`) whoever says it, since
the light is one thing everyone at the lamp shares and it goes out only when
nobody is there (the first builder, 19 Oct). `memory/rules` then says
`keep_light_on: true`, and the skill's condition stops it:

    [[while]]
    topic = "memory/rules"
    field = "keep_light_on"
    not_equals = true
    unknown = "holds"

`unknown = "holds"` lets it run on a lamp without the rules switch, where
`memory/rules` says nothing; a value that has run out still does not hold.
With the switch on, the voice reads the room's rules once as it starts and
says them (`remember::tell_rules_at_start`, trying for up to a minute while
the memory starts), so the rule holds after a reboot before anyone has
spoken; a session that says its fact first is never replaced by it.
"You can turn your light off again" is `forget_rule` with `about = "light"`
and no number: every such rule of the room's goes, whoever asks (the room's
rules are not numbered for a known person). A person who asks for their
light while it is out gets it at once (the person's `light/command` is over
any skill's ask); said into a dark lamp, "keep the light on" is a voice
heard, so `someone` comes back and the skill's ask ends with it.

## Switching it on

1. `PAI_PRESENCE=on` in `pai-eyes`' unit, with `PAI_BUS=on` (the
   product's has the bus). **On in the product since 2 Nov** (the first
   builder's yes on #4710), with `PAI_PRESENCE_VOICE=addressed`: a skill
   made on the lamp on `room/presence` ("when I come back to my desk") ran
   only with it (lamp-9adf, 18:21). Light out stays off until its own check.
2. `PAI_LIGHT_REQUESTS=on` in the voice's and `pai-skills`' units (the
   product's have both), and `PAI_LIGHT_KEEP=on` for the person's light
   across a restart.
3. `skills/light-out/` in `/var/lib/pai/skills`, enabled. Install puts
   it there disabled until its lamp check (`install::PRODUCT_SKILLS_OFF`,
   with why); its own `skill.toml` copied over the installed one turns it
   on.
4. `pai-skills` with `--zone system` (the product's and lamp-4ace's) for
   the quiet hours; without a zone a skill with quiet hours never starts
   itself.

## Tests

- `crates/msgs`: the type, its check and its declaration, `someone_now`
  beside `someone` and never true without it (`tests/it/presence.rs`);
  `fade_ms`'s bounds and an older request without it (`arbitration.rs`).
- `crates/eyes`: `away.rs`'s judge (someone within 20 s and now within 5,
  nobody counted from the last face or voice, nothing when the eyes stop,
  the count begun again after, said at once when either changes; a face
  counted only when sure or near, `a_face_counts_when_sure_or_near`), and
  `bus_out.rs`'s `room/presence` on a real bus from looks and
  `voice/heard` (a far unsure face no one, a sure or near one someone,
  `only_a_sure_or_near_face_is_someone`); with `addressed`, a line heard and a turn held back nobody
  and an answered turn someone by voice
  (`with_addressed_only_an_answered_turn_is_someone`).
- `crates/voice`: the face fading into a light slowly, no frame falling by a
  tenth, a turn over it as quick as ever, the wake in about half a second
  (`ring_face.rs`); the ring giving the shown request's fade to the face,
  none under a self-test or once given back, a fade past a minute refused
  (`ring_light.rs`).
- `crates/skills`: the `out` step loaded and refused (`tests/it/skills.rs`), the
  program asking the ring for the light off with its fade and giving it back
  when the trigger ends, and leaving the light alone without the ring's
  switch.
- `skills/light-out/tests/`, six cases written by a script in the format
  `pai-bus record` writes (no lamp has published `room/presence` yet):
  out at ten minutes and back when someone sits down; waiting for the lamp
  to finish speaking; the night waited out to 06:00; nothing at night; back
  when the eyes stop looking; on when asked to keep the light on.

## The lamp check (Nine's)

On a lamp with the switches above, the office empty, nothing played:
1. Leave the desk: the light goes out about 10 minutes after the last face,
   over about 30 s, with no step seen; `skills/events` says
   `light out: asked of the ring, faded into over 30000 ms`.
2. Sit down: the light is back, as it was, within a second of being in
   view, measured from a camera's frames; then speak from out of the
   camera's view after it goes out again: back as well.
3. Read face down at the desk for 15 minutes: say how often `room/presence`
   said `someone: false`, and whether the light went out. If it did, the
   10 minutes or the evidence changes before the product takes it.
4. Mute the lamp while it is out: the asleep face shows, `skills/events`
   says the ask ended within about 8 s (the eyes stop saying it 5 s after
   their last look, and the last value runs out 3 s later), and unmuting
   shows the person's light.
5. The eyes' cost with presence on: their CPU in an empty room, before and
   after, over 20 minutes.

## Not done, and what may be wrong

- A face that never moves (a poster, a photo on the desk, a face on a
  screen) keeps `someone` true, so the light never goes out there: the
  safe way to be wrong. The eyes leave such faces out only with
  `--leave-still-faces on` (off unless given, [switches.md](switches.md)).
  lamp-4ace's unit gives it and the product's does not, so on the product a
  still face keeps the light on (the reviewer on #1721).
- A voice from a call or a television counts as someone: the light stays on
  then, which is the safe way to be wrong.
- A voice anywhere in the room counts as someone, not only one at the desk:
  with `PAI_PRESENCE_VOICE=addressed` a turn taken as said to the lamp
  from across an office keeps `someone` (20 s) and `someone_now` (5 s)
  true with nobody at the desk. In the presence kit's lamp run of 15 Dec
  (17:46, the material muted), the office's voices held 279 of the 383
  false-present seconds of `someone` and 100 of the 116 of `someone_now`;
  the faces alone, replayed on the same looks, gave 82.4% and 95.7%
  (`lamp-vision-evals` `data/presence-20261215/runs/presence-branch-1215-1746`,
  `evidence-replay.txt`, also in #10725's asset `lampos-rows-10725` as
  `runs/presence-branch-1215-1746/evidence-replay.txt`). Not changed yet: a voice's direction, or only a
  near voice, would make it the desk's.
- `light/reached` is said 350 ms into a fade, before the light is there; no
  reader waits for it on this skill.
- A restart of `pai-skills` while the light is out lets the ask lapse
  within 15 s (the light comes back) and puts it out again at its first
  `room/presence`, faded. A restart of the eyes begins the count of nobody
  again: the light comes back, and goes out 10 minutes later.
- Messages was to read the signal (Fourth's, in #1673); as built it reads
  none ([messages.md](messages.md)).
