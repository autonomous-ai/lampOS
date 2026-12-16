"""The no-trained-net fallback for the thumbs-up and the index up: rules over the 21 MediaPipe points
only (rules.py's finger states; the models are Apache-2.0, nothing learnt from HaGRID), judged as the
lamp judges (lamp_rules.py: the holds, the chin, the face's square), on the same held-out sets as the
pose net (classifier.py score --lamp): HaGRID's test stills with a near face, and the held-out half
of the desk's nobody-gesturing video (false an hour). Variants make the rules stricter. Numbers only.

usage: rules_fallback.py --hagrid-test TEST_CROP.jsonl --desk F.jsonl ... [--variants plain strict ...]
"""
import argparse
import os
import sys
import types

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import classifier  # noqa: E402
import rules  # noqa: E402

UP = np.array([0.0, -1.0])


def angle_up(v):
    n = np.linalg.norm(v)
    return 180.0 if n < 1e-9 else float(np.degrees(np.arccos(np.clip(v @ UP / n, -1, 1))))


def strict_pose(lm, thumb_up_deg, index_up_deg, thumb_free_point):
    """rules.hand_gesture with the sign's finger held nearer upright, all other fingers in, and for
    the index up the thumb not out (unless thumb_free_point)."""
    p = np.asarray(lm)[:, :2]
    s = rules.finger_states(p)
    four = [s[f] for f in ("index", "middle", "ring", "pinky")]
    if s["thumb"] == "out" and all(f == "in" for f in four):
        if angle_up(p[4] - p[2]) < thumb_up_deg and p[4][1] <= p[:, 1].min() + 1e-6:
            return "thumbs_up"
    if s["index"] == "out" and all(s[f] == "in" for f in ("middle", "ring", "pinky")):
        if angle_up(p[8] - p[5]) < index_up_deg and (thumb_free_point or s["thumb"] != "out"):
            return "point"
    g = rules.hand_gesture(p)
    return g if g == "open_palm" else None


VARIANTS = {
    "plain": lambda lm: rules.hand_gesture(np.asarray(lm)[:, :2]),
    "strict": lambda lm: strict_pose(lm, 40, 30, False),
    "stricter": lambda lm: strict_pose(lm, 30, 20, False),
    "strict-thumbfree": lambda lm: strict_pose(lm, 40, 30, True),
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hagrid-test", required=True)
    ap.add_argument("--desk", nargs="*", default=[])
    ap.add_argument("--variants", nargs="*", default=list(VARIANTS))
    a = ap.parse_args()
    for name in a.variants:
        fn = VARIANTS[name]
        classifier.pose_of = lambda model, lm_px, threshold, upright_open=True, lamp=False, fn=fn: fn(lm_px)
        print(f"{name}: ", end="", flush=True)
        classifier.score(types.SimpleNamespace(model=None, hagrid_test=a.hagrid_test, desk=a.desk,
                                               thresholds=[0.0], lamp=True))


if __name__ == "__main__":
    main()
