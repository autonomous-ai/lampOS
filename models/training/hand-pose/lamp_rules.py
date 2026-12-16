"""pai-eyes' gesture judging (crates/eyes/src/gestures.rs), the still gestures, in
Python, for the offline measure: the same constants and the same steps, fed from the
features files (hands at the look's rate, MoveNet's points standing in for the eyes'
near face). Keep it in step with gestures.rs.

A look: the near face (or none: no hands judged), the hands found (each: centre in
shares of the frame, palm length in shares of its width, still pose, open), at a time.
"""
import numpy as np

HOLD_LOOKS = 4  # thumbs-up and point (gestures.rs HAND_SIGN_HOLD_LOOKS; the lamp's `index_up`)
RAISED_HOLD_LOOKS = 5  # gestures.rs HOLD_LOOKS
HAND_GONE_US = 700_000
SAME_HAND_PALMS = 2.5
RE_ARM_LOOKS = 3  # a raised hand said again only after this many looks without it
SIGN_RE_ARM_LOOKS = 4  # gestures.rs HAND_SIGN_RE_ARM_LOOKS: a thumbs-up or point, after this many
STILL_PALMS = 0.5  # a hold breaks when the hand moved more than this between looks
LET_GO_CHANCE = 0.5  # gestures.rs: a thumbs-up or point said is let go only on looks its chance is under this
# Where a gesture's hand may be, in face widths from the face's centre (dx across, dy down):
RAISED_BESIDE = 0.8      # a raised hand's |dx| at least this (beside the head, not over the face)
CHIN_DX, CHIN_DY = 0.35, 1.1  # gestures.rs CHIN_ACROSS, CHIN_DOWN (0.5, 1.3 until 16 Dec): a thumbs-up or point there is a hand at the chin
NEAR_ENOUGH = 0.10  # who::NEAR_ENOUGH: a face this share of the picture's height
STILL = ("thumbs_up", "point", "raised_hand")
SAID = STILL  # what the lamp says: the point as `index_up`, thumbs-up and point from classifier.py's net (--lamp)


def face_from_pose(kp, aspect, min_score=0.3):
    """A face box (x, y, w, h in shares) as YuNet would give it, from MoveNet's nose,
    eyes and ears (shares of the frame): None when the head isn't seen."""
    kp = np.asarray(kp, dtype=np.float64)
    if kp[0, 2] < min_score:
        return None
    pts = [kp[i, :2] for i in (1, 2, 3, 4) if kp[i, 2] >= min_score]
    if len(pts) < 2:
        return None
    xs = [p[0] for p in pts] + [kp[0, 0]]
    fw = max(xs) - min(xs)  # in width shares
    if kp[3, 2] < min_score or kp[4, 2] < min_score:
        fw *= 1.6
    if fw <= 0:
        return None
    fh = 1.25 * fw * aspect  # in height shares
    return (kp[0, 0] - fw / 2, kp[0, 1] - 0.55 * fh, fw, fh)


def near_face(face):
    return face is not None and face[3] >= NEAR_ENOUGH


def reaches(face, x, y, aspect):
    fx, fy, fw, fh = face
    half_x = 2.75 * fw
    half_y = 2.75 * fw * aspect
    cx, cy = fx + fw / 2, fy + fh / 2 + 0.5 * fw * aspect
    return abs(x - cx) <= half_x and abs(y - cy) <= half_y


def neck(face):
    return face[1] + 1.25 * face[3]


def from_face(face, x, y, aspect):
    """A point's place from the face's centre, in face widths: (across, down)."""
    fx, fy, fw, fh = face
    return (x - (fx + fw / 2)) / fw, (y - (fy + fh / 2)) / (fw * aspect)


class Gestures:
    def __init__(self):
        self.tracks = []  # dicts: x, y, palm, at, runs[3], said[3]

    def look(self, now_us, hands, face, aspect):
        """hands: list of dicts {x, y, palm, pose ('thumbs_up'|'point'|'open_palm'|None), and
        optionally signs: the net's chances of thumbs_up and point (none: 0, every look without
        the pose lets it go)}. Returns the gestures said: list of (kind, x, y)."""
        self.tracks = [t for t in self.tracks if now_us - t["at"] <= HAND_GONE_US]
        if face is None:
            hands = []
        said = []
        taken = [False] * len(self.tracks)
        for hand in hands:
            if not (np.isfinite(hand["x"]) and np.isfinite(hand["y"]) and hand["palm"] > 0):
                continue
            if not reaches(face, hand["x"], hand["y"], aspect):
                continue
            best, best_d = None, None
            for i, t in enumerate(self.tracks):
                if taken[i]:
                    continue
                apart = np.hypot(hand["x"] - t["x"], (hand["y"] - t["y"]) / aspect) / max(t["palm"], hand["palm"])
                if apart <= SAME_HAND_PALMS and (best_d is None or apart < best_d):
                    best, best_d = i, apart
            if best is None:
                self.tracks.append({"x": hand["x"], "y": hand["y"], "palm": hand["palm"], "at": now_us,
                                    "runs": [0, 0, 0], "said": [False, False, False], "without": [0, 0, 0]})
                taken.append(False)
                best = len(self.tracks) - 1
            taken[best] = True
            t = self.tracks[best]
            moved = np.hypot(hand["x"] - t["x"], (hand["y"] - t["y"]) / aspect) / max(t["palm"], hand["palm"])
            if moved > STILL_PALMS:
                t["runs"] = [0, 0, 0]
            t.update(x=hand["x"], y=hand["y"], palm=hand["palm"], at=now_us)
            dx, dy = from_face(face, hand["x"], hand["y"], aspect)
            at_chin = abs(dx) < CHIN_DX and dy < CHIN_DY
            raised = hand["pose"] == "open_palm" and hand["y"] < neck(face) and abs(dx) >= RAISED_BESIDE
            holds = [hand["pose"] == "thumbs_up" and not at_chin, hand["pose"] == "point" and not at_chin, raised]
            signs = hand.get("signs") or (0.0, 0.0)
            let_go = [signs[0] < LET_GO_CHANCE or at_chin, signs[1] < LET_GO_CHANCE or at_chin, not raised]
            for k, h in enumerate(holds):
                if not h:
                    t["runs"][k] = 0
                    if let_go[k]:
                        t["without"][k] += 1
                        if t["without"][k] >= (RE_ARM_LOOKS if STILL[k] == "raised_hand" else SIGN_RE_ARM_LOOKS):
                            t["said"][k] = False
                    continue
                t["without"][k] = 0
                t["runs"][k] += 1
                need = RAISED_HOLD_LOOKS if STILL[k] == "raised_hand" else HOLD_LOOKS
                if t["runs"][k] >= need and not t["said"][k]:
                    t["said"][k] = True
                    said.append((STILL[k], hand["x"], hand["y"]))
        for i, t in enumerate(self.tracks):
            if not (taken[i] if i < len(taken) else False):
                t["runs"] = [0, 0, 0]
        return said
