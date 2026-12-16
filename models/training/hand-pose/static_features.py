"""HaGRID stills through the planned hand path (palm detector, hand landmarks) and the
lamp's pose model: every hand's 21 landmarks and the 17 keypoints, as numbers, so
the rules can be scored offline (static_score.py). No picture is shown or written.

usage: static_features.py HAGRID_DIR MODEL_DIR OUT.jsonl [--per N] [--neg-per N] [--seed S] [--workers W]
Each class's images are shuffled with the seed; the first 200 are the dev split
(rules tuned on them), the next N the test split (reported).
"""
import argparse
import json
import os
import random
import sys
from multiprocessing import Pool

import cv2 as cv
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hands  # noqa: E402

TARGET = {"like": "thumbs_up", "one": "point", "palm": "raised_hand", "stop": "raised_hand", "point": "point"}
NEGATIVE = ["fist", "ok", "call", "peace", "mute", "rock", "dislike"]
DEV = 100
M = {}


def init(models):
    M["palms"], M["marks"], M["pose"] = hands.Palms(models), hands.Landmarks(models), hands.MoveNet(models)


def run(job):
    cls, split, path, boxes, labels = job
    img = cv.imread(path)
    if img is None:
        return None
    h, w = img.shape[:2]
    hs = []
    for p in M["palms"](img)[:4]:
        r = M["marks"](img, p)
        c = p["box"].reshape(2, 2).mean(0)
        hs.append({"palm": round(p["score"], 3), "pc": [float(c[0] / w), float(c[1] / h)],
                   "conf": None if r is None else round(r["conf"], 3),
                   "lm": None if r is None else np.round(r["lm"] / [w, h, w], 4).tolist()})
    kp = M["pose"](img)
    kp[:, 0] /= w
    kp[:, 1] /= h
    return {"cls": cls, "split": split, "id": os.path.basename(path)[:-4], "w": w, "h": h,
            "truth": TARGET.get(cls, "none"), "boxes": boxes, "labels": labels, "hands": hs,
            "kp": np.round(kp, 4).tolist()}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("hagrid")
    ap.add_argument("models")
    ap.add_argument("out")
    ap.add_argument("--per", type=int, default=400)
    ap.add_argument("--neg-per", type=int, default=150)
    ap.add_argument("--seed", type=int, default=15)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--classes", default="like,one,palm,stop," + ",".join(NEGATIVE))
    ap.add_argument("--dev", type=int, default=DEV)
    a = ap.parse_args()
    rng = random.Random(a.seed)
    jobs = []
    for cls in a.classes.split(","):
        ann = json.load(open(os.path.join(a.hagrid, "ann_train_val", f"{cls}.json")))
        folder = os.path.join(a.hagrid, "hagrid_30k", f"train_val_{cls}")
        have = sorted(f[:-4] for f in os.listdir(folder) if f.endswith(".jpg") and f[:-4] in ann)
        rng.shuffle(have)
        n = a.per if cls in TARGET else a.neg_per
        for k, iid in enumerate(have[: a.dev + n]):
            jobs.append((cls, "dev" if k < a.dev else "test", os.path.join(folder, iid + ".jpg"),
                         ann[iid]["bboxes"], ann[iid]["labels"]))
    with Pool(a.workers, init, (a.models,)) as pool, open(a.out, "w") as out:
        for k, r in enumerate(pool.imap(run, jobs, chunksize=8), 1):
            if r is not None:
                out.write(json.dumps(r) + "\n")
            if k % 200 == 0:
                print(f"{k}/{len(jobs)}", flush=True)


if __name__ == "__main__":
    main()
