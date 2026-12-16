"""A held thumbs-up or index up (classifier.py's `point`), its landmarks jittered look to look:
is it said once, as the lamp judges (classifier.py --lamp, lamp_rules.py), with and without the
let-go hysteresis (LET_GO_CHANCE; "off" also lets go after RE_ARM_LOOKS, as before it)? HaGRID test stills with a near face, each held LOOKS looks
(4 a second), every landmark moved by a normal of SIGMA palm lengths each look. Numbers only.

usage: jitter_hold.py --model MODEL.npz --hagrid-test TEST_CROP.jsonl [--sigma 0.02 0.04] [--looks 40]
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import classifier  # noqa: E402
import lamp_rules  # noqa: E402
import rules  # noqa: E402


BAR = 0.95


def read(model, lm, threshold=None):
    """(pose, signs) as hands::read: the net's thumbs-up or point at threshold, else the
    rules' open palm; signs, the net's chances of thumbs_up and point."""
    threshold = BAR if threshold is None else threshold
    f = classifier.features(lm)
    if f is None:
        return None, (0.0, 0.0)
    p = classifier.predict(model, f)
    signs = (float(p[1]), float(p[2]))
    k = int(np.argmax(p))
    if k in (1, 2) and p[k] >= threshold:
        return classifier.CLASSES[k], signs
    return ("open_palm" if rules.hand_gesture(lm[:, :2]) == "open_palm" else None), signs


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True)
    ap.add_argument("--hagrid-test", required=True)
    ap.add_argument("--sigma", type=float, nargs="*", default=[0.02, 0.04])
    ap.add_argument("--looks", type=int, default=40)
    ap.add_argument("--bar", type=float, default=0.95, help="the net's bar (pose_net.rs LEAST_SURE)")
    a = ap.parse_args()
    global BAR
    BAR = a.bar
    model = classifier.load(a.model)
    rows = [json.loads(x) for x in open(a.hagrid_test)]
    rows = [r for r in rows if r["split"] == "test" and r["truth"] in ("thumbs_up", "point")]
    for sigma in a.sigma:
        for hysteresis in (False, True):
            rng = np.random.default_rng(15)
            seen = {"thumbs_up": 0, "point": 0}
            twice = {"thumbs_up": 0, "point": 0}
            for r in rows:
                aspect = r["w"] / r["h"]
                face = lamp_rules.face_from_pose(r["kp"], aspect)
                if not lamp_rules.near_face(face):
                    continue
                lms = []
                for h in classifier.lamp_hands(r):
                    if h["lm"] is None or (h.get("conf") or 0) < 0.5:
                        continue
                    lms.append(np.array(h["lm"]) * [r["w"], r["h"], r["w"]])
                lamp_rules.SIGN_RE_ARM_LOOKS = 4 if hysteresis else lamp_rules.RE_ARM_LOOKS
                g = lamp_rules.Gestures()
                said = []
                for look in range(a.looks):
                    hands = []
                    for lm in lms:
                        palm = np.linalg.norm(lm[9, :2] - lm[0, :2])
                        moved = lm + rng.normal(0, sigma * palm, lm.shape)
                        pose, signs = read(model, moved)
                        c = moved[:, :2].mean(0)
                        hand = {"x": c[0] / r["w"], "y": c[1] / r["h"],
                                "palm": np.linalg.norm(moved[9, :2] - moved[0, :2]) / r["w"], "pose": pose}
                        if hysteresis:
                            hand["signs"] = signs
                        hands.append(hand)
                    said += [k for k, _, _ in g.look(look * 250_000, hands, face, aspect)]
                n = said.count(r["truth"])
                seen[r["truth"]] += n >= 1
                twice[r["truth"]] += n >= 2
            print(f"sigma {sigma:.2f} palm, hysteresis {'on ' if hysteresis else 'off'}: "
                  + "; ".join(f"{k} said {seen[k]}, said twice or more {twice[k]}" for k in seen))


if __name__ == "__main__":
    main()
