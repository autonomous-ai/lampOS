# A little dance

**Level 3 · Intermediate · `lamp.move`** · `little-dance/main.py`, 89 lines

## What you'll see the lamp do

Play music near the lamp; a laptop speaker a metre away is enough. After about 10 seconds it sways in time for a few bars, then rests and listens. Louder music, bigger moves. Talk to the lamp and the dance stops.

## Features it uses

`lamp.subscribe` (`ears/classes`, `ears/level`, `voice/state`), `lamp.move`.

## Run it

Save the code below as `main.py`, then:

```sh
python main.py
```

On `lm sim` the room is quiet, so the program prints nothing until you send it music. From another terminal
(venv on, same `LAMP`), this sends 15 seconds of a beat:

```sh
python - <<'END'
import time, lamp
lamp.connect()
for i in range(150):                    # ten a second, as the lamp's ears do
    lamp.publish("ears/level", {"level_db": -48 if i % 5 else -36, "floor_db": -60})
    if i % 5 == 0:
        lamp.publish("ears/classes", {"scores": {"music": 0.9}})
    time.sleep(0.1)
END
```

The program prints `dancing: a beat of …` and then `danced`; `lm sim`'s terminal shows the move.

## The code

```python
"""A little dance: when music plays near the lamp (a laptop's speaker is enough), it sways in time with
it for a few bars, then listens again. Louder music, bigger moves; it warms up into each song. It dances
as a skill does, so the moment someone starts talking to the lamp, the dance gives way."""
import random
import time
from collections import deque

import lamp

loud = deque(maxlen=100)         # (when, dB over the room's quiet), 10 a second
music = deque(maxlen=24)         # (when, music or not), about twice a second
seen = {}                        # the newest voice state, with when it came
floor = [-60.0]                  # the room's quiet: the ears say it once they know it


def hear(m):
    """The room's loudness over its quiet, 10 a second, leaving out the lamp's own voice."""
    floor[0] = m["floor_db"] if m.get("floor_db") is not None else floor[0]
    if not m.get("own_voice"):
        loud.append((time.monotonic(), m["level_db"] - floor[0]))


def recent(samples, seconds=8.0):
    """The samples of the last 8 s; none once the newest is over 1.5 s old (that sense went quiet)."""
    now = time.monotonic()
    kept = [s for s in list(samples) if now - s[0] <= seconds]
    return kept if kept and now - kept[-1][0] <= 1.5 else []


def beat_seconds(loudness):
    """The beat: the time (0.4 to 1 s) at which the rises in loudness best repeat; 0.6 s if none does."""
    times, levels = zip(*loudness)
    dt = (times[-1] - times[0]) / (len(times) - 1)  # about 0.1 s: the ears' own windows
    rises = [max(0.0, b - a) for a, b in zip(levels, levels[1:])]
    mean = sum(rises) / len(rises)
    rises = [r - mean for r in rises]
    repeat = [sum(x * y for x, y in zip(rises, rises[lag:])) for lag in range(round(1.0 / dt) + 2)]
    lag = max(range(round(0.4 / dt), round(1.0 / dt) + 1), key=lambda k: repeat[k])
    if repeat[int(lag / 2 + 0.5)] > 0.7 * repeat[lag] and lag * dt >= 0.8:
        lag = int(lag / 2 + 0.5)                     # that was a bar of two beats: dance to the beat
    if repeat[0] <= 0 or repeat[lag] < 0.15 * repeat[0]:
        return 0.6                                   # no beat to hear: an easy sway
    a, b, c = repeat[lag - 1], repeat[lag], repeat[lag + 1]
    return (lag + (0.5 * (a - c) / (a - 2 * b + c) if a - 2 * b + c < 0 else 0)) * dt


def sway(beat, size):
    """Side to side, reaching a side on each beat with a bob (the arm dips, the head lifts), back through the middle."""
    step = beat / 2 if beat >= 0.6 else beat         # a quick beat is danced at half time
    yaw, bob = 12 + 8 * size, 8 + 5 * size           # degrees from standing (pitch: + is up, 13 at most; yaw: + is right)
    frames = [[0, 0, 0, 0, 0]]
    for i in range(int(9 / (2 * step))):             # 9.5 s at most: the body takes 1.5 to 10
        frames += [[0, 0, 0, 0, 0], [bob, 0, yaw if i % 2 else -yaw, -bob / 2, -bob / 2]]
    return frames + [[0, 0, 0, 0, 0]], round(step * 1000)


def dance_when_it_fits():
    lamp.connect()
    lamp.subscribe("ears/level", hear)
    lamp.subscribe("ears/classes", lambda m: music.append((time.monotonic(), m.get("scores", {}).get("music", 0) >= 0.3)))
    lamp.subscribe("voice/state", lambda m: seen.update(voice=(m, time.monotonic())))
    moves, rest_until = 0, 0.0                       # moves danced to this song; resting until
    while True:
        time.sleep(0.5)
        heard = [is_music for _, is_music in recent(music)]
        if len(heard) < 8 or not any(heard[-8:]):    # 4 s without music, or the ears went quiet: a new song next
            moves = 0
        resting = seen.get("voice", ({"state": "resting"}, 0.0))[0].get("state") == "resting"  # none said: at rest
        loudness = recent(loud)
        if not (len(heard) >= 14 and sum(heard) >= 0.4 * len(heard) and resting and len(loudness) >= 60):
            continue                                 # fresh music (a laptop's scores 0.3 or more), nobody talking with it
        if moves >= 3 or time.monotonic() < rest_until:
            continue                                 # a few bars a song, with a rest between
        size = min(1.0, max(0.0, (sorted(db for _, db in loudness)[len(loudness) // 2] - 6) / 24)) * (0.6, 0.85, 1.0)[moves]
        beat = beat_seconds(loudness)
        frames, step_ms = sway(beat, size)
        print(f"dancing: a beat of {beat:.2f} s ({60 / beat:.0f} a minute), size {size:.2f}, {len(frames)} frames")
        try:                                         # a skill's: it gives way the moment someone talks
            lamp.move(frames, step_ms=step_ms, name="little-dance", source="skill:little-dance", priority="skill")
            print("  danced")
        except lamp.LampError as e:                  # the body dropped it, and says why: the dance stops there
            print("  the dance stopped:", e)
        moves, rest_until = moves + 1, time.monotonic() + random.uniform(15, 35)


try:
    dance_when_it_fits()
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    pass
```

## How it works

- It dances when `ears/classes` heard music in 40% of the last 8 s and the voice is resting.
- The beat is how often loudness rises in `ears/level`. Louder music sways wider: 12 to 20 degrees.
- Each dance is one `lamp.move` of 9.5 s at most, asked as a skill's (`source`, `priority`).

## Try changing

- Your own style: a shoulder bounce (the frames' last two numbers) instead of the sway.
- A shy dancer: only after 20 s of music, once an hour.
- Company only: dance when `room/presence` saw someone in the last few seconds.

*A standing lamp's head lifts about 13 degrees but dips only about 1 (`body/limits`). Bob it up, not down.*
