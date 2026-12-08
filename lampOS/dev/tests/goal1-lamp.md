# Goal 1 on a real lamp: every topic and service, from Python and `lm` (#9674)

Goal: all of the reference's topics and services are reachable by name from
Python and the CLI. The tests in `dev/python/tests/` prove it against `lm sim`;
this is the same measure on the team's own test lamp.

## Needs

- Connect SDK on: in the lamp's app, or on the lamp `sudo lamp-setup kit on`
  (`kit off` afterwards; the bridge, port 8765, is off without it). Hold the lamp
  lock (`lampOS/tools/lamp-lock.sh`) for the whole run.
- The kit from the same commit as the catalog (`pip install ./dev/python`).
- Steps 1 to 3 only list and listen. Step 4 speaks and moves: run it only when the
  lamp is nobody's but the tester's.

## Steps and what is measured

| Step | Command | Measured |
|---|---|---|
| 1 | `python coverage.py lamp-1a2b.local --seconds 30` | per group: topics listed, topics that spoke, fields as documented; services listed |
| 2 | `lm ls --lamp lamp-1a2b.local` | the CLI lists the same topics and services as step 1 |
| 3 | `lm echo body/joint_states --once --lamp lamp-1a2b.local` | the CLI reads a live topic; `lm info body/joint_states` names its fields |
| 4 | `python conformance.py lamp-1a2b.local --limited-live --report run.json` | the calls it makes (see [README.md](README.md)): which services answer |

Not measured by these steps: services that change the lamp (apps, skills push and
remove, schedules) beyond being listed, and topics left out for privacy beyond
being listed.

## Results

2026-12-07, 22:06 (UTC+7), the team's test lamp, under the lamp lock, kit switched on for the
run and off after. Client: this branch (kit 0.1.54). The lamp's bridge was an
older build (commit `36052ca2f0`, kit 0.1.51). It was night: the lamp was asleep
and muted, and was left so.

Step 1, listed / spoke in 30 s / spoke with the documented fields:

| Group | In reference | Listed | Spoke | As documented |
|---|---|---|---|---|
| Body | 15 | 13 | 7 | 7 |
| Brain | 40 | 25 | 6 | 6 |
| Light | 10 | 7 | 1 | 1 |
| People and the room | 13 | 13 | not listened | not listened |
| Privacy | 3 | 0 | 0 | 0 |
| Senses | 20 | 16 | 3 | 3 |
| System | 13 | 12 | 8 | 8 |
| Voice | 28 | 15 | 4 | 4 |
| All | 142 | 101 | 29 | 29 |

- **Services:** 24 of 24 listed.
- **Not listened to:** 26 listed topics (sound, pictures, people's words and faces).
- **Not listed (41):** among them `privacy/state`, `privacy/switch`, `world/state`,
  `devices/*`, `goals/*`, `chat/*`. A topic is on the bus once something publishes
  it; whether each of these is off on this build or just had not been published
  was not checked.
- **Type said as `json` (32):** the bridge names no `lamp_msgs` type for them, for
  example `voice/state` and `light/state`, where the reference does.

Step 2: `lm ls` listed the same 101 topics and 24 services. Step 3: `lm echo`
printed a joint state with the documented five fields, and `lm info` named them.

Step 4 (`--limited-live`), plus one more locked pass for the nod, the spoken word
and the two list services:

| Service | Result on the lamp |
|---|---|
| `actions/call`, `actions/tools`, `skills/tools`, `schedule/call`, `eyes/who`, `tasks/call`, `think/fast`, `lamp/socket` | answered as documented |
| `apps/list`, `skills/list` | answered |
| `memory/call` | refused, as by design |
| `voice/say` | `refused`, "the lamp is muted": the call arrived; nothing was spoken |
| `body/mood` | `sent: true`; the body dropped the nod, "asleep": the lamp did not move |
| `body/gaze`, `skills/call`, `think/slow` | not called (outside the run's scope) |
| `apps/deploy`, `apps/start`, `apps/stop`, `apps/logs`, `apps/remove`, `skills/check`, `skills/push`, `skills/remove` | listed only (they change the lamp) |

"Listed" counts names, not writers: a subscriber alone lists a name, typed `json`,
so some of the 101 listed (among the 32 `json` ones) may have had no publisher.

Open: a spoken word and a played nod on an awake, unmuted lamp; the 41 unlisted
topics; the 32 `json` types.
