# A little dance

**Level 3 · Intermediate · `lamp.move`** · `little-dance/main.py`, 73 lines

## What you'll see the lamp do

Play music near the lamp while you're at the desk. After about ten seconds it joins in: it sways side to side in time, its head bobbing on each beat, for a few bars; then it rests and listens, and dances again, a little bigger. Louder music, bigger moves. Never for an empty room, never over a conversation.

## Features it uses

`lamp.subscribe` (`ears/classes`, `ears/level`, `room/presence`, `voice/state`, `body/gesture`), `lamp.move` (frames of degrees, made for each song), a beat found in the room's loudness.

## Run it

```sh
export LAMP=lamp-xxxx.local
python main.py
```

## The code

```python
"""A little dance: when music plays and you're at the desk, the lamp sways in time with it for a few
bars, then listens again. Louder music, bigger moves; it warms up into each song."""
import random
import time
from collections import deque

import lamp

lamp.connect()
loud = deque(maxlen=80)          # (when, dB over the room's quiet), 10 a second: the last 8 s
music = deque(maxlen=16)         # whether each half second sounded like music: the last 8 s
now = {}                         # the newest presence and voice state
floor = [-60.0]                  # the room's quiet: the ears say it once they know it


def hear(m):
    """The room's loudness over its quiet, 10 a second, leaving out the lamp's own voice."""
    floor[0] = m["floor_db"] if m.get("floor_db") is not None else floor[0]
    if not m.get("own_voice"):
        loud.append((time.monotonic(), m["level_db"] - floor[0]))


lamp.subscribe("ears/level", hear)
lamp.subscribe("ears/classes", lambda m: music.append(m.get("scores", {}).get("music", 0) >= 0.5))
lamp.subscribe("room/presence", lambda m: now.update(someone=m.get("someone")))
lamp.subscribe("voice/state", lambda m: now.update(voice=m.get("state")))
lamp.subscribe("body/gesture", lambda m: print("  body:", m["state"], m.get("why", "")) if m.get("name") == "little-dance" else None)


def beat_seconds():
    """The beat: the time (0.4 to 1 s) at which the rises in loudness best repeat; 0.6 s if none does."""
    times, levels = zip(*loud)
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
    """Side to side, reaching a side on each beat with a bob of the head and arm, back up through the middle."""
    step = beat / 2 if beat >= 0.6 else beat         # a quick beat is danced at half time
    yaw, bob = 5 + 5 * size, 3 + 3 * size            # degrees from standing (pitch: + is up; yaw: + is right)
    frames = [[0, 0, 0, 0, 0]]
    for i in range(int(9 / (2 * step))):             # 9.5 s at most: the body takes 1.5 to 10
        frames += [[0, 0, 0, 0, 0], [-bob, 0, yaw if i % 2 else -yaw, -bob / 2, -bob / 2]]
    return frames + [[0, 0, 0, 0, 0]], round(step * 1000)


moves, rest_until = 0, 0.0                           # moves danced to this song; resting until
while True:
    time.sleep(0.5)
    heard = list(music)
    if len(heard) >= 8 and not any(heard[-8:]):      # 4 s without music: the next song is a new one
        moves = 0
    playing = len(heard) == music.maxlen and sum(heard) >= 0.8 * len(heard)
    if not (playing and now.get("someone") and now.get("voice") == "resting") or len(loud) < 60:
        continue                                     # dance only for someone, never over a talk
    if moves >= 3 or time.monotonic() < rest_until:
        continue                                     # a few bars a song, with a rest between
    size = min(1.0, max(0.0, (sorted(db for _, db in loud)[len(loud) // 2] - 6) / 24)) * (0.6, 0.85, 1.0)[moves]
    beat = beat_seconds()
    frames, step_ms = sway(beat, size)
    print(f"dancing: a beat of {beat:.2f} s ({60 / beat:.0f} a minute), size {size:.2f}, {len(frames)} frames")
    lamp.move(frames, step_ms=step_ms, name="little-dance")
    moves, rest_until = moves + 1, time.monotonic() + len(frames) * step_ms / 1000 + random.uniform(15, 35)
```

## How it works

1. `ears/classes` scores each half second for music: 13 of the last 16 must be music, with someone at the desk and the voice resting.
2. The beat is the lag (0.4 to 1 s) at which rises in `ears/level`'s loudness repeat best; the loudness over the room's quiet sets the size.
3. `lamp.move` plays side to side on each beat, 9.5 s at most, under one name, so the body keeps one move for it, not one per dance.

## Try changing

- A style of your own: a shoulder bounce (the frames' last two numbers) instead of the sway.
- A shy dancer: only after 20 s of music, and only the first song in an hour.

*On this lamp the standing head can only dip, not lift, so the moves bob down (BUGS RD-12).*

Tested on the fake bridge, the sim and the real lamp: `../../REPORT.md`.
