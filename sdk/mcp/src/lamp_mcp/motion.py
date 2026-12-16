"""Translate encoder offsets and eased poses to the degrees accepted by pai.Lamp.move."""

import math
from itertools import pairwise

JOINTS = ("pitch", "roll", "yaw", "shoulder", "elbow")
DEGREES = (-360 / 4096, 360 / 4096, 360 / 4096, 360 / 4096, 360 / 4096)
# The body's ceiling and counts per second. A robot can report tighter bounds.
LIMIT = (1300, 1300, 1300, 1000, 1000)
SPEED = (900, 1300, 1000, 800, 800)
STEP_MS = 50


def degrees(frames: list[list[int]]) -> list[list[float]]:
    if not 2 <= len(frames) <= 251:
        raise ValueError("a move needs 2 to 251 frames")
    result = []
    for row in frames:
        if len(row) != 5 or any(abs(n) > limit for n, limit in zip(row, LIMIT)):
            raise ValueError("each frame needs five offsets within the body's limits")
        result.append([n * scale for n, scale in zip(row, DEGREES)])
    return result


def eased(poses: list[dict[str, float]], hold_ms: int) -> list[list[float]]:
    if not 1 <= len(poses) <= 24 or not 0 <= hold_ms <= 10000:
        raise ValueError("give 1 to 24 poses and a hold of 0 to 10000 ms")
    points = [[0] * 5]
    for pose in poses:
        if (
            not pose
            or pose.keys() - set(JOINTS)
            or any(not math.isfinite(n) or abs(n) > 180 for n in pose.values())
        ):
            raise ValueError(f"name joints in degrees from {JOINTS}")
        points.append([round(pose.get(k, 0) / scale) for k, scale in zip(JOINTS, DEGREES)])
    points.append([0] * 5)
    # Half-cosine easing peaks at pi/2 times mean speed. Reserve 20% for rounding.
    segments = list(pairwise(points))
    steps = [
        max(
            8,
            math.ceil(
                max(abs(b - a) / speed for a, b, speed in zip(start, end, SPEED))
                * math.pi
                / 2
                / 0.8
                * 1000
                / STEP_MS
            ),
        )
        for start, end in segments
    ]
    pause = round(hold_ms / STEP_MS)
    holds = pause * len(poses)
    total = sum(steps)
    if total + holds < 1500 / STEP_MS:
        steps = [math.ceil(n * (1500 // STEP_MS - holds) / total) for n in steps]
    if sum(steps) + holds > 10000 / STEP_MS:
        raise ValueError("the poses would take more than ten seconds")
    frames = [points[0]]
    for index, ((start, end), n) in enumerate(zip(segments, steps)):
        for step in range(1, n + 1):
            share = (1 - math.cos(math.pi * step / n)) / 2
            frames.append([round(a + (b - a) * share) for a, b in zip(start, end)])
        if index < len(poses):
            frames.extend([end] * pause)
    return degrees(frames)
