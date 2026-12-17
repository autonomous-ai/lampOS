"""Reachy Mini poses and Pollen recordings. No camera, sound or actuator loop."""

import math
from dataclasses import dataclass

import numpy as np
from scipy.spatial.transform import Rotation

# Adapted from v1 hal/drivers/motors/reachy_service.py and Reachy Mini's
# rotation policy. Keep the SDK spellings as well as v1 skill names.
MAX_DPS = 800
MOVES = {
    "curious": "curious1",
    "happy_wiggle": "cheerful1",
    "sad": "sad1",
    "thinking_deep": "thoughtful1",
    "idle": "serenity1",
    "excited": "enthusiastic1",
    "shy": "shy1",
    "shock": "surprised1",
    "listening": "attentive1",
    "laugh": "laughing1",
    "confused": "confused1",
    "sleepy": "tired1",
    "greeting": "welcoming1",
    "goodbye": "resigned1",
    "nod": "yes1",
    "acknowledge": "understanding1",
    "stretching": "relief1",
    "scanning": "inquiring1",
    "headshake": "no1",
    "wake_up": "enthusiastic2",
    "happy": "cheerful1",
    "surprised": "surprised1",
    "caring": "calming1",
}
for style, number in zip(
    ["groove", "jazz", "classical", "hiphop", "rock", "waltz", "chill", "hype"],
    "12312312",
):
    MOVES["music_" + style] = MOVES["dance_" + style] = "dance" + number


def rotation(head):
    matrix = np.asarray(head, dtype=float).reshape(4, 4)
    if not np.isfinite(matrix).all():
        raise ValueError("invalid head pose")
    return Rotation.from_matrix(matrix[:3, :3])


def nod_poses(head):
    """Pitch slightly in the head's frame, preserving its position and yaw."""
    start = np.array(head, dtype=float, copy=True).reshape(4, 4)
    down = start.copy()
    down[:3, :3] = (rotation(start) * Rotation.from_euler("y", 4, degrees=True)).as_matrix()
    return down, start


def peak_head_dps(move):
    """v1's 20 ms rotation window accounts for jitter and duplicate timestamps."""
    times = np.asarray(move.timestamps, dtype=float)
    if (
        times.ndim != 1
        or len(times) != len(move.trajectory)
        or len(times) < 2
        or not np.isfinite(times).all()
        or np.any(np.diff(times) < 0)
        or times[-1] <= times[0]
    ):
        raise ValueError("invalid recording timeline")
    heads = [rotation(frame["head"]) for frame in move.trajectory]
    peak = 0.0
    lo = 0
    for hi in range(1, len(times)):
        while lo + 1 < hi and times[hi] - times[lo + 1] >= 0.020:
            lo += 1
        dt = times[hi] - times[lo]
        if dt > 0:
            angle = (heads[hi] * heads[lo].inv()).magnitude()
            peak = max(peak, math.degrees(angle) / dt)
    return peak


@dataclass(frozen=True)
class Pose:
    roll: float = 0
    pitch: float = 0
    yaw: float = 0
    perk: float = 0

    def toward(self, target):
        """Limit ordinary changes to small steps even after losing a face."""

        def step(start, end, limit):
            return max(start - limit, min(start + limit, end))

        return Pose(
            step(self.roll, target.roll, 4),
            step(self.pitch, target.pitch, 6),
            step(self.yaw, target.yaw, 6),
            step(self.perk, target.perk, 20),
        )

    def send(self, mini, create_head_pose):
        head = create_head_pose(
            roll=self.roll, pitch=self.pitch, yaw=self.yaw, degrees=True
        )
        change = rotation(head) * rotation(mini.get_current_head_pose()).inv()
        # Allow for the peak speed of Pollen's minimum-jerk interpolation.
        duration = max(0.10, 2 * math.degrees(change.magnitude()) / MAX_DPS)
        right = math.radians(self.perk + self.roll)
        left = math.radians(-self.perk + self.roll)
        mini.goto_target(
            head=head,
            antennas=[right, left],
            body_yaw=math.radians(self.yaw * 0.32),
            duration=duration,
        )


def fraction(value):
    return type(value) in (int, float) and 0 <= value <= 1


class Attention:
    """Keep one passing face id. Apply camera error once per fresh picture."""

    def __init__(self):
        self.face = None
        self.yaw = self.pitch = 0.0
        self.seen = self.voice_at = self.mood_at = self.heard = -math.inf
        self.voice = "resting"
        self.energy = 0.5
        self.sleeping = False

    def read(self, topic, msg, now):
        if not isinstance(msg, dict):
            return
        if topic == "voice/state" and msg.get("state") in (
            "resting",
            "listening",
            "thinking",
            "speaking",
        ):
            self.voice, self.voice_at = msg["state"], now
        elif topic == "name/heard" and fraction(msg.get("score")):
            self.heard = now
        elif topic == "mood/state" and fraction(msg.get("energy")):
            self.energy, self.mood_at = msg["energy"], now
            self.sleeping = msg.get("asleep") is True
        elif topic == "humans/faces/tracked" and isinstance(msg.get("faces"), list):
            self.track(msg["faces"], now)

    def track(self, faces, now):
        candidates = []
        for f in faces:
            if (
                not isinstance(f, dict)
                or not isinstance(f.get("id"), str)
                or not f["id"]
            ):
                continue
            box = [f.get(k) for k in ("xmin", "ymin", "xmax", "ymax")]
            if not all(map(fraction, box)) or not fraction(f.get("confidence")):
                continue
            x, y, right, bottom = box
            if x < right and y < bottom and f["confidence"] >= 0.5:
                candidates.append(
                    (
                        f["id"] == self.face,
                        (right - x) * (bottom - y),
                        f["id"],
                        x + right - 1,
                        y + bottom - 1,
                    )
                )
        if candidates:
            _, _, self.face, dx, dy = max(candidates)
            self.seen = now
            if abs(dx) > 0.08:
                self.yaw = max(-28, min(28, self.yaw - dx * 10))
            if abs(dy) > 0.08:
                self.pitch = max(-13, min(13, self.pitch + dy * 7))

    def asleep(self, now):
        return self.sleeping and now - self.mood_at < 2.5

    def target(self, now):
        if self.asleep(now) or now - self.seen > 1.2:
            self.face = None
            self.yaw = self.pitch = 0
        if self.asleep(now):
            return Pose()
        gain = (
            0.5 + min(1, max(0, (self.energy - 0.3) / 0.4))
            if now - self.mood_at < 2.5
            else 1
        )
        state = self.voice if now - self.voice_at < 2.5 else "resting"
        roll = tilt = perk = 0
        if state == "listening":
            tilt, perk = 3, 12
        elif state == "thinking":
            roll, tilt, perk = 5, -3, 6
        elif state == "speaking":
            beat = math.sin(9 * now) + 0.4 * math.sin(5 * now)
            tilt, perk = 2 * beat, 7 + 3 * beat
        if now - self.heard < 0.45:
            tilt, perk = -6, 25
        return Pose(roll * gain, self.pitch + tilt * gain, self.yaw, perk * gain)
