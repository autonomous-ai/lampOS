# Goal 1 on a real lamp: every topic and service, from Python and `lm` (#9674)

Goal: all of the reference's topics and services are reachable by name from
Python and the CLI. The tests in `dev/python/tests/` prove it against `lm sim`;
this is the same measure on the team's own test lamp.

## Needs

- Connect SDK on: in the lamp's app, or on the lamp `sudo lamp-setup kit on`
  (`kit off` afterwards; the bridge, port 8765, is off without it). Hold the lamp
  lock (`os/tools/lamp-lock.sh`) for the whole run.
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

### 9 Dec 2026, 18:00 (UTC+7), build 18890, the team's test lamp

Under the lamp lock, kit switched on for the run and off after (the bridge was off
before and is off now). The lamp was idle: nobody in view for 10 minutes before, and
`room/presence` read "nobody" and `voice/state` "resting" when the run began. Nothing
was published or called, nothing spoke, nothing moved. Client: this branch's kit,
Python (`coverage.py`) and JavaScript (`lampos-kit`, the same listing and the same
30 s listen) at the same time.

Where each figure comes from: the run's output is committed in
[goal1-lamp-run-2026-12-09/](goal1-lamp-run-2026-12-09/) (no lamp name, address or key in it):
`coverage-python.txt` (the Python run, as printed), `lister-js.json` (the JavaScript run: per
group listed and spoke, the topics heard, the topics not listed, the services),
`lm-ls.txt` (`lm ls`) and `listened-silent.txt` (the 36 topics listened to that said
nothing, worked out from the JavaScript run and the catalog).

Listed / spoke in 30 s / spoke with the documented fields (Python and JavaScript
gave the same numbers: `coverage-python.txt` and `lister-js.json`, group by group):

| Group | In reference | Listed | Spoke | As documented |
|---|---|---|---|---|
| Body | 15 | 14 | 10 | 10 |
| Brain | 40 | 25 | 8 | 8 |
| Light | 10 | 10 | 6 | 6 |
| People and the room | 13 | 13 | 3 | 3 |
| Privacy | 3 | 0 | 0 | 0 |
| Senses | 20 | 16 | 4 | 4 |
| System | 13 | 12 | 8 | 8 |
| Voice | 28 | 22 | 10 | 10 |
| All | 142 | 112 | 49 | 49 |

- **Services:** 24 of 24 listed (`coverage-python.txt`, last lines; `lister-js.json`, `services`).
- **`lm ls`** (`lm-ls.txt`)**:** 120 topics and 24 services: the 112 above and 8 the reference does not
  have (`demo/replay/room/presence`, `demo/ros2_check`, `demo/team`, `demo/team_event`,
  `focus/state`, `room/lamp_people`, and two `tutorial/hello/run_*` topics left by
  earlier runs). `lm echo body/joint_states --once` printed a joint state with the
  documented five fields and `lm info` named them.
- **Types:** no listed topic had another type than the reference's. On 7 Dec 32 were typed `json`.
  Now the bridge names the type for all but the 14 below (`coverage-python.txt`).
- **Not listened to:** 27 listed topics (sound, pictures, people's words and faces;
  `coverage-python.txt`, "listed but not listened to").
- **Listened to, nothing heard in 30 s (36):** 112 listed - 27 not listened to = 85
  listened to; 49 spoke; 36 were silent (`listened-silent.txt`). Many are event topics that
  only speak when something happens, which a 30 s listen on an idle lamp does not show.
- **Typed `json` and not heard (14):** `coverage-python.txt`, "listed with no type": a subscriber
  alone made the name appear, and nothing showed a writer. Seven of them are among the 36
  silent (`attention/addressed`, `lamp/pause`, `messages/out`, `mood/state`,
  `selftest/speaker/request`, `update/check`, `update/engine_install`); the other seven
  are among the 27 not listened to (`humans/doing_more`, `humans/hands/tracked`,
  `humans/posture`, `memory/forgot`, `tasks/step`, `voice/arrival`, `voice/turn_record`).

### The 30 topics not listed, and why (from the code, one by one; the list is `lister-js.json`, `missing_topics`)

A product lamp lists a topic once something publishes or subscribes to it. These 30
are not listed on this lamp, and the code says why:

| Why | Topics |
|---|---|
| Off by a switch the product leaves off (25) | `world/state`; `devices/ask`, `devices/answer`, `devices/event`; `chat/in`, `chat/out`; `goals/set`, `goals/state`; `attachments/arrived`; `addon/ask`, `addon/decision`, `addon/proposal`; `apps/said`; `actions/done`, `actions/coverage`; `mood/nudge`; `voice/tone`, `voice/remarked`, `voice/turn_accounting`, `voice/turn_time`; `camera/image`; `mic1/audio`, `mic2/sleep_audio`; `stop/heard`; `speaker1/play` |
| Nothing creates them (5) | `voice/permission`, `logs`, `privacy/state`, `privacy/switch`, `privacy/observation` (the slide switch travels on `voice/privacy`, which is listed) |

`ears/body` and `lamp/did` never show on any lamp: the bridge hides them, and they are not in
the kit's lists. Three topics the lamp's code has and the kit's lists do not
(`body/unplug_request`, `body/unplug_cancel`, `expression/unplug_state`) were not
listed on this lamp either, since nothing was publishing or reading them at the time;
`body/unplug_state` is in the catalog and listed.

Not measured: the calls and the nod (step 4 needs an awake lamp that is nobody's but the
tester's); listening to the 27 topics left out for privacy; the services beyond being
listed. The 7 Dec step 4 table below stays the last measure of those.

### 7 Dec 2026, 22:06, the older bridge (kit 0.1.51, client 0.1.54), asleep and muted

Listed 101 of 142 topics, 29 spoke as documented, 24 of 24 services; 41 not listed and
32 typed `json`. Step 4 (`--limited-live`), plus one more locked pass for the nod, the
spoken word and the two list services:

| Service | Result on the lamp |
|---|---|
| `actions/call`, `actions/tools`, `skills/tools`, `schedule/call`, `eyes/who`, `tasks/call`, `think/fast`, `lamp/socket` (on a kit stream socket: the eyes' who socket is gone, #10152) | answered as documented |
| `apps/list`, `skills/list` | answered |
| `memory/call` | refused, as by design |
| `voice/say` | `refused`, "the lamp is muted": the call arrived; nothing was spoken |
| `body/mood` | `sent: true`; the body dropped the nod, "asleep": the lamp did not move |
| `body/gaze`, `skills/call`, `think/slow` | not called (outside the run's scope) |
| `apps/deploy`, `apps/start`, `apps/stop`, `apps/logs`, `apps/remove`, `skills/check`, `skills/push`, `skills/remove` | listed only (they change the lamp) |

Open: a spoken word and a played nod on an awake, unmuted lamp; the 14 listed topics typed
`json` that nobody was heard writing; the 3 unplug topics the kit's lists lack.
