# Small programs

The seven starter programs live in `sdk/examples/`. See also the [showcase](showcase/README.md) and the [music renderer](relaxing-music/README.md).

## Run one

[Set up](../README.md#1-set-up) and set `ROBOT`. Run one program at a time from this folder, on an
awake, standing lamp with clear space around it.
On `pai sim`, [play the room yourself](../guide/concepts.md#play-the-room-yourself) for light and face tracking.
Sending a program's output to a file or a pipe? Run it with `python -u`, or its lines wait until it ends.

| Program | Run | What to expect |
|---|---|---|
| [Clap to dance](clap_dance.py) | `python clap_dance.py` | Clap once: it sways to each side, then laughs. |
| [Look this way](turn_to_face.py) | `python turn_to_face.py` | It turns to follow one nearby face. |
| [A curious look](new_gesture.py) | `python new_gesture.py` | A 2.7-second look to each side. |
| [Light that listens](sound_light.py) | `python sound_light.py` | Room loudness sets brightness 1–3. Your colour stays. |
| [Stretch reminder](sitting_nudge.py) | `python sitting_nudge.py --minutes 0.1` | After 6 seconds at the desk: a nod and a spoken stretch invitation. Without the flag: 50 minutes. |
| [Knock for a thought](knock_thought.py) | `python knock_thought.py` | Knock once. It asks for purple light, then warm light while it says a short thought. It rests for 20 seconds. |
| [Replay a minute](record_replay.py) | `python record_replay.py record minute.json` | Records a minute of presence and joints. Replay it: `python record_replay.py replay minute.json`. |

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
python -m compileall -q sdk/examples
```

No lamp needed: the tests use a fake bridge.
