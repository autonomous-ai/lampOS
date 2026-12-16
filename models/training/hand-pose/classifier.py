"""A small hand-pose classifier from the 21 landmarks, in place of rules.py's finger
rules, for the gestures the rules can't hold under 1 false an hour (thumbs-up, point):
trained on HaGRID stills' hands (the lamp's own palm + landmark path, static_features.py)
and on half the nobody-gesturing desk video's hands, scored on the other half and on
HaGRID's test split with lamp_rules.py's judging (holds, stillness, the face square).

Numbers only: landmarks in, labels out; no picture.

usage: classifier.py train --hagrid TRAIN_CROP.jsonl [--drop-ids IDS.txt] [--desk FEATURES.jsonl ...] --out MODEL.npz
       classifier.py score --model MODEL.npz --hagrid-test TEST_CROP.jsonl [--desk FEATURES.jsonl ...] [--lamp]

--lamp scores as pai-eyes judges (crates/eyes/src/hands/pose_net.rs): the net says only the
thumbs-up and the index up (CLASSES' "point"; `index_up` on humans/gestures), the finger rules
(rules.hand_gesture) the open palm a raised hand needs. Without it the net says all three.
"""
import argparse
import json
import os
import sys
from collections import Counter, defaultdict

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lamp_rules  # noqa: E402
import rules  # noqa: E402
import static_score  # noqa: E402

CLASSES = ("other", "thumbs_up", "point", "open_palm")
LABEL = {"like": "thumbs_up", "one": "point", "palm": "open_palm", "stop": "open_palm", "four": "open_palm"}


def features(lm_px, xy=False):
    """63 numbers: the points from the wrist, in palm lengths, image orientation kept
    (a thumb up and a thumb down differ). xy: 42, the depth left out."""
    p = np.asarray(lm_px, dtype=np.float64)[:, :2 if xy else 3].copy()
    if p.shape[1] == 2 and not xy:
        p = np.c_[p, np.zeros(len(p))]
    p -= p[0]
    s = np.linalg.norm(p[9, :2])
    if not np.isfinite(s) or s < 1e-6:
        return None
    return (p / s).reshape(-1)


def lamp_hands(r):
    """The hands the lamp would judge in a HaGRID row (static_lamp_eval.hands_of)."""
    return r["hands_crop"] if r.get("region") is not None else r["hands"]


def hagrid_samples(rows, drop_ids=()):
    X, y = [], []
    for r in rows:
        if r["id"] in drop_ids:
            continue
        for h in lamp_hands(r):
            if h["lm"] is None or (h.get("conf") or 0) < 0.5:
                continue
            lm = np.array(h["lm"]) * [r["w"], r["h"], r["w"]]
            c = lm[:, :2].mean(0) / [r["w"], r["h"]]
            label = None
            for lab, box in zip(r["labels"], r["boxes"]):
                if static_score.on_truth(c, [box]):
                    label = LABEL.get(lab, "other")
                    break
            if label is None:
                continue
            f = features(lm)
            if f is not None:
                X.append(f)
                y.append(CLASSES.index(label))
    return X, y


def desk_split(clip, index):
    """Half the desk video for training, half for scoring: by meeting, recording or clip."""
    path = clip["path"]
    if "ES2004a" in path:
        return "train"
    if "IS1009a" in path:
        return "test"
    if clip["label"] == "none:lamp":
        return "train" if (sum(map(ord, os.path.basename(path.rstrip("/")))) % 2 == 0) else "test"
    return "train" if index % 2 == 0 else "test"


def desk_hands(clip):
    w, h = clip.get("w") or 4, clip.get("h") or 3
    for f in clip["frames"]:
        for hd in f.get("hands") or []:
            if hd.get("lm") is None:
                continue
            yield f, hd, np.array(hd["lm"]) * [w, h, w]


V2_LABEL = dict(LABEL)


def held_people(static, plan, ann_dir):
    """The people of the offline test and dev stills and of the gestures kit's played stills."""
    ann = {}
    for f in os.listdir(ann_dir):
        for iid, v in json.load(open(os.path.join(ann_dir, f))).items():
            ann[iid] = v["user_id"]
    held = {ann[json.loads(line)["id"]] for line in open(static) if json.loads(line)["id"] in ann}
    for items in json.load(open(plan))["runs"].values():
        for it in items:
            iid = (it.get("meta") or {}).get("hagrid_id")
            if iid in ann:
                held.add(ann[iid])
    return held


def v2_samples(v2_dir, held, per, aspect, xy, seed=16):
    """HaGRIDv2's train annotations' hands (MediaPipe's 21 points, 2-D, as shares of the picture):
    each hand labelled by its own box's label; a person held out is passed over. The picture's size
    is not in the annotations: AS the 30k sample, most are 3:4 portrait, so x is taken as `aspect`
    of y's unit. At most `per` hands of each of the four classes, seeded."""
    rng = np.random.default_rng(seed)
    by = defaultdict(list)
    for f in sorted(os.listdir(v2_dir)):
        if not f.endswith(".json"):
            continue
        for v in json.load(open(os.path.join(v2_dir, f))).values():
            if v["user_id"] in held:
                continue
            for lab, lm in zip(v["labels"], v["hand_landmarks"]):
                if not lm or len(lm) != 21:
                    continue
                p = np.array(lm, dtype=np.float64)[:, :2] * [aspect, 1.0]
                feat = features(p, xy=xy)
                if feat is not None:
                    by[CLASSES.index(V2_LABEL.get(lab, "other"))].append(feat)
    X, y = [], []
    for k, fs in sorted(by.items()):
        idx = rng.permutation(len(fs))[:per]
        X += [fs[i] for i in idx]
        y += [k] * len(idx)
        print(f"v2 {CLASSES[k]}: {len(idx)} of {len(fs)} hands")
    return X, y


def train(a):
    rows = [json.loads(x) for x in open(a.hagrid)]
    drop = set()
    if a.drop_ids:
        drop = {line.strip() for line in open(a.drop_ids) if line.strip()}
    X, y = hagrid_samples(rows, drop)
    if a.xy:
        X = [x.reshape(21, 3)[:, :2].reshape(-1) for x in X]
    n_hagrid = len(X)
    for path in a.desk or []:
        for i, line in enumerate(open(path)):
            clip = json.loads(line)
            if desk_split(clip, i) != "train":
                continue
            for _, _, lm in desk_hands(clip):
                f = features(lm, xy=a.xy)
                if f is not None:
                    X.append(f)
                    y.append(0)
    if a.v2:
        held = held_people(*a.held)
        print(f"held-out people: {len(held)}")
        Xv, yv = v2_samples(a.v2, held, a.v2_per, a.v2_aspect, a.xy)
        X += Xv
        y += yv
    X, y = np.array(X), np.array(y)
    print(f"training on {len(X)} hands ({n_hagrid} HaGRID, {len(X) - n_hagrid} desk): "
          + ", ".join(f"{c} {int((y == k).sum())}" for k, c in enumerate(CLASSES)))
    from sklearn.neural_network import MLPClassifier
    model = MLPClassifier(hidden_layer_sizes=(64, 32), alpha=1e-3, max_iter=400, random_state=15,
                          early_stopping=True, validation_fraction=0.1)
    # Balance: each class weighted to equal total by repeating the smaller ones.
    counts = Counter(y.tolist())
    most = max(counts.values())
    idx = np.concatenate([np.random.default_rng(15).choice(np.where(y == k)[0], most, replace=True)
                          for k in counts])
    model.fit(X[idx], y[idx])
    np.savez(a.out, W=np.array(model.coefs_, dtype=object), b=np.array(model.intercepts_, dtype=object),
             classes=np.array(CLASSES))
    print(f"saved {a.out}: layers {[w.shape for w in model.coefs_]}")


def load(path):
    m = np.load(path, allow_pickle=True)
    return list(m["W"]), list(m["b"])


def predict(model, f):
    W, b = model
    x = f
    if W[0].shape[0] == 42 and len(f) == 63:
        x = f.reshape(21, 3)[:, :2].reshape(-1)
    for i, (w, bb) in enumerate(zip(W, b)):
        x = x @ w + bb
        if i < len(W) - 1:
            x = np.maximum(x, 0)
    e = np.exp(x - x.max())
    return e / e.sum()


def pose_of(model, lm_px, threshold, upright_open=True, lamp=False):
    if lamp:
        net = pose_of(model, lm_px, threshold, upright_open)
        if net in ("thumbs_up", "point"):
            return net
        return "open_palm" if rules.hand_gesture(np.asarray(lm_px)[:, :2]) == "open_palm" else None
    f = features(lm_px)
    if f is None:
        return None
    p = predict(model, f)
    k = int(np.argmax(p))
    if k == 0 or p[k] < threshold:
        return None
    label = CLASSES[k]
    if label == "open_palm" and upright_open:
        # As the rules: an open palm counts when the hand is within 45 degrees of upright.
        v = lm_px[9][:2] - lm_px[0][:2]
        if np.degrees(np.arccos(np.clip(-v[1] / max(np.linalg.norm(v), 1e-6), -1, 1))) >= 45:
            return None
    return label


def score(a):
    model = load(a.model) if a.model else None
    if getattr(a, "chin", None):
        lamp_rules.CHIN_DX, lamp_rules.CHIN_DY = a.chin
    rows = [json.loads(x) for x in open(a.hagrid_test)]
    rows = [r for r in rows if r["split"] == getattr(a, "split", "test")]
    for threshold in a.thresholds:
        out = {}
        for truth in ("thumbs_up", "point", "raised_hand"):
            n = near = seen = 0
            for r in rows:
                if r["truth"] != truth:
                    continue
                n += 1
                aspect = r["w"] / r["h"]
                face = lamp_rules.face_from_pose(r["kp"], aspect)
                if not lamp_rules.near_face(face):
                    continue
                near += 1
                hands = []
                for h in lamp_hands(r):
                    if h["lm"] is None or (h.get("conf") or 0) < 0.5:
                        continue
                    lm = np.array(h["lm"]) * [r["w"], r["h"], r["w"]]
                    c = lm[:, :2].mean(0)
                    hands.append({"x": c[0] / r["w"], "y": c[1] / r["h"],
                                  "palm": np.linalg.norm(lm[9, :2] - lm[0, :2]) / r["w"],
                                  "pose": pose_of(model, lm, threshold, lamp=a.lamp)})
                g = lamp_rules.Gestures()
                said = []
                for k in range(lamp_rules.RAISED_HOLD_LOOKS):
                    said += g.look(k * 250_000, hands, face, aspect)
                tb = [b for l, b in zip(r["labels"], r["boxes"]) if l == r["cls"]]
                seen += any(k == truth and static_score.on_truth((x, y), tb) for k, x, y in said)
            out[truth] = (seen, near, n)
        false = defaultdict(int)
        minutes = defaultdict(float)
        for path in a.desk or []:
            for i, line in enumerate(open(path)):
                clip = json.loads(line)
                if desk_split(clip, i) != "test":
                    continue
                src = clip["label"].split(":", 1)[1]
                src = src if src in ("ami", "lamp") else "hmdb"
                w, h = clip.get("w") or 4, clip.get("h") or 3
                aspect = w / h
                g = lamp_rules.Gestures()
                for f in clip["frames"]:
                    if f.get("hands") is None:
                        continue
                    face = lamp_rules.face_from_pose(f["kp"], aspect)
                    if not lamp_rules.near_face(face):
                        g.look(int(f["t"] * 1e6), [], None, aspect)
                        continue
                    hands = []
                    for hd in f["hands"]:
                        if hd.get("lm") is None:
                            continue
                        lm = np.array(hd["lm"]) * [w, h, w]
                        hands.append({"x": hd["c"][0], "y": hd["c"][1], "palm": hd["size"],
                                      "pose": pose_of(model, lm, threshold, lamp=a.lamp)})
                    for k, _, _ in g.look(int(f["t"] * 1e6), hands, face, aspect):
                        false[(src, k)] += 1
                if clip["frames"]:
                    minutes[src] += (clip["frames"][-1]["t"] - clip["frames"][0]["t"] + 0.1) / 60
        total_h = sum(minutes.values()) / 60
        line = f"threshold {threshold:.2f}: " + "; ".join(
            f"{k} {s}/{nn} near ({100 * s / max(nn, 1):.1f}%)" for k, (s, nn, _) in out.items())
        if total_h:
            line += " | desk test " + ", ".join(f"{m:.0f} min {src}" for src, m in sorted(minutes.items()))
            line += " | false/h " + ", ".join(
                f"{k} {sum(v for (s, kk), v in false.items() if kk == k) / total_h:.2f}" for k in lamp_rules.STILL)
        print(line)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    t = sub.add_parser("train")
    t.add_argument("--hagrid", required=True)
    t.add_argument("--drop-ids")
    t.add_argument("--desk", nargs="*")
    t.add_argument("--out", required=True)
    t.add_argument("--xy", action="store_true", help="42 inputs: the depth left out")
    t.add_argument("--v2", help="HaGRIDv2 train annotations folder (with hand_landmarks)")
    t.add_argument("--v2-per", type=int, default=12000)
    t.add_argument("--v2-aspect", type=float, default=0.75)
    t.add_argument("--held", nargs=3, metavar=("STATIC", "PLAN", "ANN_DIR"),
                   help="whose people to hold out of --v2")
    s = sub.add_parser("score")
    s.add_argument("--model", required=True)
    s.add_argument("--hagrid-test", required=True)
    s.add_argument("--desk", nargs="*")
    s.add_argument("--thresholds", type=float, nargs="*", default=[0.5, 0.7, 0.9])
    s.add_argument("--lamp", action="store_true", help="the net for thumbs-up and index up, the rules for the open palm")
    s.add_argument("--split", default="test", help="HaGRID's split scored: test (reported) or dev (for choosing)")
    s.add_argument("--chin", nargs=2, type=float, help="lamp_rules' chin zone (CHIN_DX CHIN_DY)")
    a = ap.parse_args()
    train(a) if a.cmd == "train" else score(a)


if __name__ == "__main__":
    main()
