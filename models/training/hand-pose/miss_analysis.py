"""Where the thumbs-up and index up are lost on HaGRID's test stills with a near face, as the lamp
judges them (classifier.py --lamp at the net's bar, lamp_rules.py): the palm not found on the
shown hand, its landmarks refused, the net under its bar (with its chance), or the judging (the
chin, the face's square). Split by the shown hand's size, the leading hand, and the angles.
Numbers only.

usage: miss_analysis.py --model MODEL.npz --hagrid-test TEST_CROP.jsonl --ann ANN_DIR [--bar 0.95]
"""
import argparse
import json
import os
import sys
from collections import Counter, defaultdict

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import classifier  # noqa: E402
import lamp_rules  # noqa: E402
import static_score  # noqa: E402

CLS = {"thumbs_up": "like", "point": "one"}


def angle_up(v):
    return float(np.degrees(np.arctan2(v[0], -v[1])))  # 0 up, + to the right


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True)
    ap.add_argument("--hagrid-test", required=True)
    ap.add_argument("--ann", required=True)
    ap.add_argument("--bar", type=float, default=0.95)
    ap.add_argument("--json")
    a = ap.parse_args()
    model = classifier.load(a.model)
    ann = {}
    for c in CLS.values():
        ann.update(json.load(open(os.path.join(a.ann, f"{c}.json"))))
    rows = [json.loads(x) for x in open(a.hagrid_test)]
    out = []
    for r in rows:
        if r["split"] != "test" or r["truth"] not in CLS:
            continue
        aspect = r["w"] / r["h"]
        face = lamp_rules.face_from_pose(r["kp"], aspect)
        if not lamp_rules.near_face(face):
            continue
        tb = [b for l, b in zip(r["labels"], r["boxes"]) if l == r["cls"]]
        box = max(tb, key=lambda b: b[2])
        k_true = classifier.CLASSES.index(r["truth"])
        on = []  # the lamp's hands on the shown hand
        hands = []
        for h in classifier.lamp_hands(r):
            pc_on = static_score.on_truth(h["pc"], tb) if h.get("pc") else False
            if h["lm"] is None or (h.get("conf") or 0) < 0.5:
                if pc_on:
                    on.append({"stage": "landmarks", "palm": h.get("palm"), "conf": h.get("conf")})
                continue
            lm = np.array(h["lm"]) * [r["w"], r["h"], r["w"]]
            c = lm[:, :2].mean(0)
            pose = classifier.pose_of(model, lm, a.bar, lamp=True)
            p = classifier.predict(model, classifier.features(lm))
            hand = {"x": c[0] / r["w"], "y": c[1] / r["h"], "palm": np.linalg.norm(lm[9, :2] - lm[0, :2]) / r["w"],
                    "pose": pose}
            hands.append(hand)
            if static_score.on_truth((hand["x"], hand["y"]), tb):
                on.append({"stage": "net", "chance": float(p[k_true]), "top": classifier.CLASSES[int(np.argmax(p))],
                           "tilt": angle_up(lm[9, :2] - lm[0, :2]), "thumb": angle_up(lm[4, :2] - lm[2, :2]),
                           "index": angle_up(lm[8, :2] - lm[5, :2]), "pose": pose,
                           "dx_dy": lamp_rules.from_face(face, hand["x"], hand["y"], aspect)})
        g = lamp_rules.Gestures()
        said = []
        for k in range(lamp_rules.RAISED_HOLD_LOOKS):
            said += g.look(k * 250_000, hands, face, aspect)
        seen = any(k == r["truth"] and static_score.on_truth((x, y), tb) for k, x, y in said)
        if seen:
            stage = "seen"
        elif not on:
            stage = "no palm on the hand"
        else:
            best = max(on, key=lambda o: o.get("chance", -1))
            if best["stage"] == "landmarks":
                stage = "landmarks refused"
            elif best["chance"] < a.bar:
                stage = "net under the bar"
            else:
                stage = "judging (chin or square)"
        a_ = ann.get(r["id"], {})
        out.append({"id": r["id"], "truth": r["truth"], "stage": stage, "box_w": box[2], "box_h": box[3],
                    "box_px": box[2] * r["w"], "lead": a_.get("leading_hand"), "face_h": face[3],
                    "on": on})
    for truth in CLS:
        rs = [o for o in out if o["truth"] == truth]
        st = Counter(o["stage"] for o in rs)
        print(f"== {truth}: {st['seen']}/{len(rs)} seen; lost: " + ", ".join(f"{k} {v}" for k, v in st.items() if k != "seen"))
        for name, key, edges in (("hand box width (share of picture)", "box_w", (0, 0.06, 0.09, 0.12, 1)),
                                 ("hand box width (px of 384p)", "box_px", (0, 25, 35, 50, 1000)),
                                 ("face height (share)", "face_h", (0, 0.15, 0.2, 0.3, 1))):
            parts = []
            for lo, hi in zip(edges, edges[1:]):
                b = [o for o in rs if lo <= o[key] < hi]
                if b:
                    parts.append(f"[{lo},{hi}) {sum(o['stage'] == 'seen' for o in b)}/{len(b)}")
            print(f"  by {name}: " + "; ".join(parts))
        lead = defaultdict(list)
        for o in rs:
            lead[o["lead"]].append(o)
        print("  by leading hand: " + "; ".join(f"{k} {sum(o['stage'] == 'seen' for o in v)}/{len(v)}" for k, v in sorted(lead.items(), key=str)))
        nets = [o for o in rs if o["stage"] == "net under the bar"]
        if nets:
            ch = sorted(max(x.get("chance", -1) for x in o["on"]) for o in nets)
            tops = Counter(max(o["on"], key=lambda x: x.get("chance", -1)).get("top") for o in nets)
            print(f"  net under the bar: chances {[round(c, 3) for c in ch]}; top class {dict(tops)}")
            key = "thumb" if truth == "thumbs_up" else "index"
            angs = [round(max(o["on"], key=lambda x: x.get("chance", -1)).get(key, 0)) for o in nets]
            print(f"  their {key} angle from up (deg): {sorted(angs)}")
        seen_ang = [round(max((x for x in o["on"] if x["stage"] == "net"), key=lambda x: x["chance"])[
            "thumb" if truth == "thumbs_up" else "index"]) for o in rs if o["stage"] == "seen"]
        if seen_ang:
            print(f"  seen ones' angle from up: p10 {np.percentile(seen_ang, 10):.0f}, p50 {np.percentile(seen_ang, 50):.0f}, "
                  f"p90 {np.percentile(seen_ang, 90):.0f}; |angle|>45: {sum(abs(x) > 45 for x in seen_ang)}")
        judged = [o for o in rs if o["stage"] == "judging (chin or square)"]
        if judged:
            print("  judging lost, dx/dy from the face: " + "; ".join(
                str([tuple(round(v, 2) for v in x["dx_dy"]) for x in o["on"] if x["stage"] == "net"]) for o in judged))
    if a.json:
        json.dump(out, open(a.json, "w"))


if __name__ == "__main__":
    main()
