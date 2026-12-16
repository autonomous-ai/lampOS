# Examples

[Set up your robot](../../README.md#set-up-your-robot) and set `ROBOT`. Run one program at a time from
`sdk/examples/`. On a real lamp, stand it at 100% and clear the space around it first.
On `pai sim`, [play the room yourself](../guide/concepts.md#play-the-room-yourself) for light and face tracking.
Use Ctrl-C to stop a program. When piping output, use `python -u` to see each line as it arrives.

| Level | Program | Run | What to expect |
|---|---|---|---|
| 1 | [Hello nod](hello-nod/README.md) | `python hello-nod/main.py` | Return to your desk for a nod and a warm glow. |
| 1 | [A curious look](new_gesture.py) | `python new_gesture.py` | The lamp looks to each side over 2.7 seconds. |
| 2 | [Clap twice for light](clap-light/README.md) | `python clap-light/main.py` | Two claps toggle the light. |
| 2 | [Light that listens](sound_light.py) | `python sound_light.py` | Room loudness sets brightness from 1 to 3 and keeps your colour. |
| 2 | [Clap to dance](clap_dance.py) | `python clap_dance.py` | One clap makes the lamp sway and laugh. |
| 3 | [A little dance](little-dance/README.md) | `python little-dance/main.py` | The lamp sways to music. |
| 3 | [Look this way](turn_to_face.py) | `python turn_to_face.py` | The lamp turns to follow one nearby face. |
| 3 | [Stretch reminder](sitting_nudge.py) | `python sitting_nudge.py --minutes 0.1` | After six seconds at the desk, the lamp nods and invites you to stretch. The default is 50 minutes. |
| 3 | [Replay a minute](record_replay.py) | `python record_replay.py record minute.json` | Capture presence and joints, then run `python record_replay.py replay minute.json`. |
| 4 | [See you](see-you/README.md) | `python see-you/main.py --now` | Hear a goodbye now. Omit the flag to wait until you leave after a long sitting. |
| 4 | [Knock for a thought](knock_thought.py) | `python knock_thought.py` | Knock once for a purple glow, then warm light and a short thought. The lamp rests for 20 seconds. |
| 5 | [Plan my evening](plan-evening/README.md) | `python plan-evening/main.py` | The agent plans your evening and the lamp speaks the answer. |
| 6 | [Focus buddy](focus-buddy/README.md) | `python focus-buddy/main.py` | Try a timed focus session with breaks. The guide also covers deployment. |

For Node 22 or newer, run `node hello.mjs`. [Hello](hello.mjs) says hello and nods over
[the bridge](../reference/wire.md) without extra packages. The [music renderer](relaxing-music/README.md)
has its own instructions.

## Know the limits

- The lamp remembers 64 move names until it restarts. Reuse one name for a program’s moves.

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
