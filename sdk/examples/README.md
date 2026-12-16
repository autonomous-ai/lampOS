# Small programs

Thirteen programs in one list, easiest first. A `.py` file is the whole program; a folder has its
`main.py` and a README.

## Run one

[Set up](../README.md#1-set-up) and set `ROBOT`. Run one program at a time from this folder, on an
awake, standing lamp (or the virtual one) with clear space around it. Ctrl-C ends it. **Press** means
a button on the virtual lamp's page.
Sending a program's output to a file or a pipe? Run it with `python -u`, or its lines wait until it ends.

| | Program | Run | What to expect |
|---|---|---|---|
| | **Level 1: a move or a light** | | |
| 1 | [Hello nod](hello-nod/README.md) | `python hello-nod/main.py` | Back at your desk: a nod and a warm glow. |
| 2 | [A curious look](new_gesture.py) | `python new_gesture.py` | A 2.7-second look to each side. |
| 3 | [Clap to dance](clap_dance.py) | `python clap_dance.py` | Clap once: it sways to each side, then laughs. |
| 4 | [Clap twice for light](clap-light/README.md) | `python clap-light/main.py` | Two claps switch the light, in your colour. |
| | **Level 2: it keeps following the room** | | |
| 5 | [Light that listens](sound_light.py) | `python sound_light.py` | Room loudness sets brightness 1–3. Your colour stays. |
| 6 | [Look this way](turn_to_face.py) | `python turn_to_face.py` | It turns to follow one nearby face. |
| 7 | [A little dance](little-dance/README.md) | `python little-dance/main.py` | Music plays: it sways in time, then listens. |
| | **Level 3: it speaks and thinks** | | |
| 8 | [Stretch reminder](sitting_nudge.py) | `python sitting_nudge.py --minutes 0.1` | After 6 seconds at the desk: a nod and a spoken stretch invitation. Without the flag: 50 minutes. |
| 9 | [Knock for a thought](knock_thought.py) | `python knock_thought.py` | Think fast. Knock once: it asks for purple light, then warm light while it says a short thought. It rests for 20 seconds. |
| 10 | [See you](see-you/README.md) | `python see-you/main.py` | Think fast. You leave after a long sitting: it turns your way with one warm line. |
| 11 | [Plan my evening](plan-evening/README.md) | `python plan-evening/main.py` | Think slow. Its agent plans your evening; you watch it think, then hear it. |
| | **Level 4: it remembers or stays** | | |
| 12 | [Replay a minute](record_replay.py) | `python record_replay.py record minute.json` | Records a minute of presence and joints. Replay it: `python record_replay.py replay minute.json`. |
| 13 | [Focus buddy](focus-buddy/README.md) | `python focus-buddy/main.py` | A quiet pomodoro: stretch, break and pride. `pai deploy` keeps it on the lamp all day. |

The body keeps 64 move names until restarted: send a program's moves under one name.
There is also a [music renderer](relaxing-music/README.md), a skill in Rust.

Not Python? [hello.mjs](hello.mjs) says hello and nods over [the bridge's wire](../reference/wire.md),
from Node 22 or newer with no packages: `node hello.mjs`.

## Know the limits

- **Light:** `sound_light` changes your saved light. It stops if something else changes the light,
  and restores yours on exit while still connected.
- **Recording:** use a new filename; it won't overwrite. To record other topics, name them after the
  filename: `python record_replay.py record light.json light/state`. Replay publishes under
  `demo/replay/`, never on the original topics. Watch them in Mirror.
- **Silence:** the face follower and room-loudness program stop when their input goes silent.

Try Knock for a thought on `pai sim`. With the program running, send a knock from another terminal (venv on, same `ROBOT`):

```sh
pai pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
```

Other sharp sounds can count as knocks. The light gives way to the lamp's conversation.
If think fast fails or takes more than five seconds, it uses a short fallback line.

## Check locally

From the repository root, with the environment active:

```sh
python -m pip install './sdk/python[test]'
python -m pytest -q sdk/examples/tests
python -m pytest -q sdk/examples/program-tests
python -m compileall -q sdk/examples
```

No lamp needed: the tests use a fake bridge.
