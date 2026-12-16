"""Simple rules from the hand landmarks (MediaPipe's 21) and the body pose
(MoveNet's 17 COCO keypoints): the first lever's candidate, measured offline.

Hand landmarks: 0 wrist; thumb 1-4; index 5-8; middle 9-12; ring 13-16; pinky 17-20.
COCO: 5/6 shoulders, 7/8 elbows, 9/10 wrists (left/right).
"""
import numpy as np

FINGERS = {"index": (5, 6, 7, 8), "middle": (9, 10, 11, 12), "ring": (13, 14, 15, 16), "pinky": (17, 18, 19, 20)}
UP = np.array([0.0, -1.0])


def _angle(a, b):
    """Angle in degrees between two 2-D vectors."""
    na, nb = np.linalg.norm(a), np.linalg.norm(b)
    if na < 1e-6 or nb < 1e-6:
        return 180.0
    return float(np.degrees(np.arccos(np.clip(a @ b / (na * nb), -1, 1))))


def finger_states(lm):
    """Each finger: 'out' (straight and away from the wrist), 'in' (curled) or 'mid'."""
    p = lm[:, :2]
    w = p[0]
    out = {}
    for name, (mcp, pip, dip, tip) in FINGERS.items():
        bend = _angle(p[pip] - p[mcp], p[tip] - p[pip])
        far = np.linalg.norm(p[tip] - w) / max(np.linalg.norm(p[pip] - w), 1e-6)
        if bend < 40 and far > 1.15:
            out[name] = "out"
        elif bend > 70 or far < 1.0:
            out[name] = "in"
        else:
            out[name] = "mid"
    palm = np.linalg.norm(p[9] - p[0])
    tfar = np.linalg.norm(p[4] - p[5]) / max(palm, 1e-6)
    ip = _angle(p[3] - p[2], p[4] - p[3])
    mcp = _angle(p[2] - p[1], p[3] - p[2])
    # A thumb held out is often a little bent at its last joint (tuned on HaGRID's dev split).
    if ip < 50 and mcp < 40 and tfar > 0.5:
        out["thumb"] = "out"
    elif tfar < 0.35:
        out["thumb"] = "in"
    else:
        out["thumb"] = "mid"
    return out


def hand_gesture(lm):
    """One hand's static gesture: thumbs_up, point, open_palm (upright), or None."""
    s = finger_states(lm)
    p = lm[:, :2]
    four = [s[f] for f in ("index", "middle", "ring", "pinky")]
    up_dir = _angle(p[9] - p[0], UP)  # how far the hand is from upright
    # Thumbs-up: thumb out and pointing up, the four fingers curled, the thumb tip the
    # hand's highest point.
    if s["thumb"] == "out" and all(f != "out" for f in four) and sum(f == "in" for f in four) >= 3:
        if _angle(p[4] - p[2], UP) < 55 and p[4][1] <= p[:, 1].min() + 1e-6:
            return "thumbs_up"
    # Point: the index out, the other three curled (thumb free).
    if s["index"] == "out" and all(s[f] == "in" for f in ("middle", "ring", "pinky")):
        return "point"
    # Open palm, upright: the four fingers out, the hand within 45 degrees of upright.
    if all(f == "out" for f in four) and up_dir < 45:
        return "open_palm"
    return None


def open_upright(lm, tilt=60):
    """A hand open enough and upright enough to be waving."""
    s = finger_states(lm)
    n_out = sum(s[f] == "out" for f in ("index", "middle", "ring", "pinky"))
    return n_out >= 3 and _angle(lm[9, :2] - lm[0, :2], UP) < tilt


def pose_raised(kp, min_score=0.3):
    """Arms whose wrist is above its shoulder (MoveNet): a raised hand by the pose."""
    out = []
    for side, (sh, el, wr) in (("left", (5, 7, 9)), ("right", (6, 8, 10))):
        if kp[sh, 2] >= min_score and kp[wr, 2] >= min_score and kp[wr, 1] < kp[sh, 1]:
            out.append(side)
    return out


def reversals(xs, amp):
    """Direction changes in a series, each swing at least `amp` (a zigzag with
    hysteresis): right-left-right is 2."""
    if not xs:
        return 0
    lo = hi = xs[0]
    direction, n = 0, 0
    for x in xs[1:]:
        if direction == 0:
            hi, lo = max(hi, x), min(lo, x)
            if hi - x >= amp:
                direction, lo = -1, x
            elif x - lo >= amp:
                direction, hi = 1, x
        elif direction == 1:
            if x > hi:
                hi = x
            elif hi - x >= amp:
                n, direction, lo = n + 1, -1, x
        else:
            if x < lo:
                lo = x
            elif x - lo >= amp:
                n, direction, hi = n + 1, 1, x
    return n


class WaveDetector:
    """A wave: in the last `window` seconds, a series (an open upright hand's x, or a
    raised forearm's lean) swung back and forth at least `need` times, each swing at
    least `amp` of the hand's or forearm's own size."""

    def __init__(self, window=2.0, need=2, amp=0.35):
        self.window, self.need, self.amp = window, need, amp
        self.series = {}

    def add(self, key, t, value, size):
        s = self.series.setdefault(key, [])
        s.append((t, value / max(size, 1e-6)))
        while s and s[0][0] < t - self.window:
            s.pop(0)

    def gap(self, key, t, max_gap=0.35):
        """Forget a series not fed for max_gap seconds."""
        s = self.series.get(key)
        if s and t - s[-1][0] > max_gap:
            self.series[key] = []

    def waving(self):
        return [k for k, s in self.series.items() if reversals([v for _, v in s], self.amp) >= self.need]


def index_at_mouth(lm, kp, min_score=0.3):
    """The index tip at the face (a 'shh', HaGRID's mute), not a point: within half the
    eyes' distance x 1.5 of the mouth, read from MoveNet's nose and eyes.
    lm and kp in the picture's pixels."""
    if min(kp[0, 2], kp[1, 2], kp[2, 2]) < min_score:
        return False
    eyes = np.linalg.norm(kp[1, :2] - kp[2, :2])
    mouth = kp[0, :2] + np.array([0.0, 0.6 * eyes])
    return float(np.linalg.norm(lm[8, :2] - mouth)) < 1.5 * eyes
