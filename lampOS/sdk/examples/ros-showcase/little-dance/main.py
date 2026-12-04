"""A little dance: when music plays and you're at the desk, the lamp sways in time with it for a few
bars, then listens again. Louder music, bigger moves; it warms up into each song. It dances as a skill
does, so the moment someone starts talking to the lamp, the dance gives way."""
import random
import sys
import time
from collections import deque

import lampos.ros as lamp

loud = deque(maxlen=100)         # (when, dB over the room's quiet), 10 a second
music = deque(maxlen=24)         # (when, music or not), about twice a second
seen = {}                        # the newest presence and lamp state, with when they came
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
    yaw, bob = 5 + 5 * size, 3 + 3 * size            # degrees from standing (pitch: + is up; yaw: + is right)
    frames = [[0, 0, 0, 0, 0]]
    for i in range(int(9 / (2 * step))):             # 9.5 s at most: the body takes 1.5 to 10
        frames += [[0, 0, 0, 0, 0], [bob, 0, yaw if i % 2 else -yaw, -bob / 2, -bob / 2]]
    return frames + [[0, 0, 0, 0, 0]], round(step * 1000)


def dance_when_it_fits():
    lamp.connect()
    try:
        lamp.subscribe("ears/level", hear, timeout=3)
        lamp.subscribe("ears/classes", lambda m: music.append((time.monotonic(), m.get("scores", {}).get("music", 0) >= 0.5)))
    except lamp.UnknownTopic:                        # no room sound (no `sound` grant): nothing to dance to
        print("no room sound here (ears/level, ears/classes need the sound grant): it cannot hear music, so no dance")
        return 1
    lamp.subscribe("room/presence", lambda m: seen.update(presence=(m, time.monotonic())))
    lamp.subscribe("lamp/state", lambda m: seen.update(lamp=(m, time.monotonic())))
    moves, rest_until = 0, 0.0                       # moves danced to this song; resting until
    while True:
        time.sleep(0.5)
        heard = [is_music for _, is_music in recent(music)]
        if len(heard) < 8 or not any(heard[-8:]):    # 4 s without music, or the ears went quiet: a new song next
            moves = 0
        presence, at = seen.get("presence", ({}, 0.0))
        someone = presence.get("someone") is True and time.monotonic() - at <= 3   # a presence is good for 3 s
        resting = seen.get("lamp", ({}, 0.0))[0].get("talking") is False
        loudness = recent(loud)
        if not (len(heard) >= 14 and sum(heard) >= 0.8 * len(heard) and someone and resting and len(loudness) >= 60):
            continue                                 # fresh music, someone here, nobody talking with the lamp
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
    sys.exit(dance_when_it_fits())
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    pass
