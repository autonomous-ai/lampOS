# Small programs

Five programs, one idea each. For complete projects, see [Part 4: Build full programs](../README.md#part-4-build-full-programs).

## Run one

Follow the [start page’s setup](../README.md#1-set-up). Keep that environment active,
set `LAMP` to your lamp’s address, and run one program at a time from this folder.
Use an awake, standing lamp with clear space; keep privacy settings unchanged.

| Program | Run | What to expect |
|---|---|---|
| [Look this way](turn_to_face.py) | `python turn_to_face.py` | Follow one nearby face after three agreeing observations; clear the gaze on loss or exit while connected. The body looks only while the lamp listens or speaks: start it, then talk to the lamp ("Hey Lamp, …") within about an arm's length (your face at least 15% of its picture's height). It prints `looking toward face …` and `… gaze cleared` as it goes; Ctrl-C ends it quietly. |
| [A curious look](new_gesture.py) | `python new_gesture.py` | A 2.7-second yaw/arm gesture; wait up to 20 seconds for completion. Reuse the name `kit-curious`. |
| [Light that listens](sound_light.py) | `python sound_light.py` | Smooth room loudness into brightness levels 1–3, preserving colour and ignoring the lamp’s own voice. |
| [Stretch reminder](sitting_nudge.py) | `python sitting_nudge.py --minutes 0.1` | A six-second demo: continuous presence, one nod request, then a stretch invitation. Omit the flag for 50 minutes. |
| [Replay a minute](record_replay.py) | `python record_replay.py record minute.json` | Record one minute of presence/joint payloads. Then run `python record_replay.py replay minute.json`: it says `Replaying N payloads under demo/replay/ for 60 seconds.` as it starts and `Replayed N payloads under demo/replay/.` once the minute is over. |

Not Python? [hello.mjs](hello.mjs) is a whole program in Node with no packages (`node hello.mjs`):
it lists, listens, says hello and publishes over [the bridge's wire](../reference/wire.md).

Want a welcome, a clap switch or a spoken agent answer? Use
[Hello nod](../showcase/hello-nod/README.md),
[Clap twice for light](../showcase/clap-light/README.md) or
[Plan my evening](../showcase/plan-evening/README.md).

## Know the limits

- **Motion:** a folded lamp may stand first or drop a move; gaze does not stand it up.
  Stop on refusal, inspect the reason and do not retry automatically or disable the guard.
  The body’s completion report is separate from observing actual movement.
- **Light:** `sound_light` changes the lasting setting. Before its next brightness change,
  it checks for another writer and stops if the setting differs. On exit it restores the
  starting setting only while connected and still matching its last command. This is best
  effort; a killed process or disconnect can leave the changed setting.
- **Presence:** gaps, unknown samples and dropped messages reset the nudge’s dwell.
  Presence is not identity or posture. Speech already submitted may continue after departure;
  avoid running this beside another stretch reminder.
- **Recording:** use a fresh filename; overwrite is refused. Optional topic names follow it,
  for example `python record_replay.py record light.json light/state`. Files are limited to
  1 MiB and 10,000 messages. Replay validates the whole file, then publishes once at 1× under
  `demo/replay/`, never onto the original sensor/actuator topics. Watch those demo topics in
  Mirror. Receipt times and retained startup values are recorded; source age and upstream loss
  are not reconstructed. Keep recordings local.

Ctrl-C stops local work; it does not retract submitted speech or motion. Face and sound
programs also stop when their input goes silent. Nothing retries actuator requests automatically.

## Check locally

From the repository root, with the environment active:

```sh
python -m pip install './lampOS/dev/python[test]'
python -m pytest -q lampOS/dev/examples/tests
python -m compileall -q lampOS/dev/examples
```

Tests use the real Python client with a local fake bridge and deterministic clocks.
They cover refusal, loss, cleanup, units and bounded recording/replay; they do not establish
physical movement, acoustic timing or a 50-minute device run. If the SDK is in another checkout,
set `LAMP_PYTHON_SOURCE` to its `lampOS/dev/python` directory.
