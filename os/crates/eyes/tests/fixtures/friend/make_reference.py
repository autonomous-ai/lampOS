"""The reference for friend.rs's test (#1671): a made-up sitting (never a person's numbers) through the offline
judge the friend follows, `five_moods.Judge` in lamp-vision-evals `tools/mood/five_moods.py`: each read's shares,
movements, marks and box, and the mood the judge names (`null` while too little is seen).

    python3 make_reference.py OUT_JSON     # needs numpy, and five_moods.py beside it or FIVE_MOODS=<its folder>

The sitting: calm, happy, calm, sad, stressed (anger), contempt, a two-read yawn, calm, heavy eyes for most of a
minute, calm, a moving, talking face, and the face leaning in (a third taller where it was: the same sitting), one
read every 2 s; then no read for 20 s (a new sitting), and a face 140 px away (someone else: a new sitting).
"""
import json
import math
import random
import sys

import numpy as np

import os  # noqa: E402

sys.path.insert(0, os.environ.get("FIVE_MOODS", os.path.dirname(os.path.abspath(__file__))))
import five_moods as fm  # noqa: E402


def shares(kind, rng):
    """Eight shares leaning to one expression (anger, contempt, disgust, fear, happiness, neutral, sadness,
    surprise)."""
    lean = {"calm": 5, "happy": 4, "sad": 6, "stressed": 0, "contempt": 1}[kind]
    p = np.array([rng.uniform(0.0, 0.15) for _ in range(8)])
    p[lean] += rng.uniform(0.3, 1.2)
    return p / p.sum()


def read(t, kind, rng, eyes=None, jaw=None, steady=True, smile=None, at=(160.0, 110.0), tall=80.0):
    s = [0.0] * 52
    s[9] = s[10] = eyes if eyes is not None else rng.uniform(0.05, 0.3)
    s[25] = jaw if jaw is not None else rng.uniform(0.0, 0.08)
    s[44] = s[45] = smile if smile is not None else (rng.uniform(0.4, 0.8) if kind == "happy" else rng.uniform(0, 0.1))
    for i in range(11, 19):
        s[i] = rng.uniform(0.1, 0.2) if steady else rng.uniform(0.0, 0.9)
    yaw = rng.gauss(10.0, 1.5 if steady else 15.0)
    k = tall / 80.0  # marks: eyes 60 px apart in a face 80 tall, the nose along the eye line
    nose = 30.0 * k * math.sin(math.radians(yaw))
    cx = at[0] + rng.gauss(0, 2 if steady else 15)
    cy = at[1] + rng.gauss(0, 2 if steady else 15)
    marks = [cx - 30 * k, cy - 10 * k, cx + 30 * k, cy - 10 * k, cx + nose, cy + 5 * k, cx - 18 * k, cy + 25 * k,
             cx + 18 * k, cy + 25 * k]
    box = [cx - 0.375 * tall, cy - tall / 2, 0.75 * tall, tall]
    p8 = shares(kind, rng)
    return {"t": t, "p8": p8, "s52": np.array(s), "eyes": float(s[9]), "jaw": float(s[25]),
            "yaw": fm.signed_yaw(marks), "pitch": fm.pitch_share(marks), "marks": marks, "box": box,
            "cx": box[0] + box[2] / 2, "cy": box[1] + box[3] / 2, "h": box[3]}


def main():
    rng = random.Random(1216)
    plan = ([("calm", {})] * 22 + [("happy", {})] * 10 + [("calm", {})] * 8 + [("sad", {})] * 10
            + [("stressed", {})] * 10 + [("contempt", {})] * 6 + [("calm", {"jaw": 0.7, "eyes": 0.5})] * 2
            + [("calm", {})] * 8 + [("calm", {"eyes": 0.6})] * 22 + [("calm", {})] * 18
            + [("calm", {"steady": False, "jaw": 0.3})] * 8 + [("calm", {"tall": 106.0})] * 6
            + [("calm", {"gap": 20.0})] + [("calm", {})] * 7
            + [("calm", {"at": (300.0, 110.0)})] * 8)
    # The friend's levers as friend.rs sets them for the desk-size expression model (18 Dec).
    judge = fm.Judge(rise=[0.25, 0.25, 0.25], strong=0.5, calm=[0.035, 0.107, 0.248, 0.61], low_needs_own=True)
    judge.start()
    out, t = [], 0.0
    for kind, kw in plan:
        kw = dict(kw)
        t += kw.pop("gap", 0.0)
        r = read(t, kind, rng, **kw)
        said = judge.see(t, r)
        out.append({"at_us": int(round(t * 1e6)), "shares": [round(float(v), 3) for v in r["p8"]],
                    "movements": {str(i): round(float(v), 3) for i, v in enumerate(r["s52"]) if v},
                    "marks": [round(v, 2) for v in r["marks"]], "box": [round(v, 2) for v in r["box"]],
                    "said": said})
        t += 2.0
    # The reference judged the rounded numbers' own reads: judge them again from the rounded values.
    judge.start()
    for o in out:
        s = np.zeros(52)
        for i, v in o["movements"].items():
            s[int(i)] = v
        m, b = o["marks"], o["box"]
        r = {"p8": np.array(o["shares"]), "s52": s, "eyes": float((s[9] + s[10]) / 2), "jaw": float(s[25]),
             "yaw": fm.signed_yaw(m), "cx": b[0] + b[2] / 2, "cy": b[1] + b[3] / 2, "h": b[3]}
        o["said"] = judge.see(o["at_us"] / 1e6, r)
    json.dump({"reads": out}, open(sys.argv[1], "w"), separators=(",", ":"))
    import collections
    print(collections.Counter(o["said"] for o in out))


if __name__ == "__main__":
    main()
