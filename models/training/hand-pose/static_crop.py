"""A second palm search in the person's region, for hands too small in the whole
picture: the region is built from the head as the eyes know it (a face box: here
emulated from MoveNet's nose, eyes and ears, as YuNet's box would give it), 5.5
face widths square, from above the head to the chest. Its hands are added to
static_features.py's rows as `hands_crop` (numbers only).

usage: static_crop.py FEATURES.jsonl HAGRID_DIR MODEL_DIR OUT.jsonl [--workers W]
"""
import argparse
import json
import os
import sys
from multiprocessing import Pool

import cv2 as cv
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hands  # noqa: E402

M = {}


def face_region(kp, w, h):
    """The search square from the head: None when the head is not seen."""
    kp = np.array(kp) * [w, h, 1]
    if kp[0, 2] < 0.3:
        return None
    pts = [kp[i, :2] for i in (1, 2, 3, 4) if kp[i, 2] >= 0.3]
    if len(pts) < 2:
        return None
    xs = [p[0] for p in pts] + [kp[0, 0]]
    fw = max(max(xs) - min(xs), 1.0)
    if kp[3, 2] < 0.3 or kp[4, 2] < 0.3:
        fw *= 1.6  # eyes only: a face is about 1.6 times its eyes' span... roughly
    cx, cy = kp[0, 0], kp[0, 1] + 0.5 * fw
    half = 2.75 * fw
    x0, y0 = int(max(0, cx - half)), int(max(0, cy - half))
    x1, y1 = int(min(w, cx + half)), int(min(h, cy + half))
    if x1 - x0 < 32 or y1 - y0 < 32 or (x1 - x0) * (y1 - y0) > 0.6 * w * h:
        return None
    return x0, y0, x1, y1


def init(models):
    M["palms"], M["marks"] = hands.Palms(models), hands.Landmarks(models)


def run(job):
    row, path = job
    img = cv.imread(path)
    w, h = row["w"], row["h"]
    reg = face_region(row["kp"], w, h)
    out = []
    if img is not None and reg is not None:
        x0, y0, x1, y1 = reg
        crop = img[y0:y1, x0:x1]
        for p in M["palms"](crop)[:4]:
            p = {"box": p["box"] + [x0, y0, x0, y0], "lm": p["lm"] + [x0, y0], "score": p["score"]}
            r = M["marks"](img, p)
            c = p["box"].reshape(2, 2).mean(0)
            out.append({"palm": round(p["score"], 3), "pc": [float(c[0] / w), float(c[1] / h)],
                        "conf": None if r is None else round(r["conf"], 3),
                        "lm": None if r is None else np.round(r["lm"] / [w, h, w], 4).tolist()})
    row["region"] = reg
    row["hands_crop"] = out
    return row


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("features")
    ap.add_argument("hagrid")
    ap.add_argument("models")
    ap.add_argument("out")
    ap.add_argument("--workers", type=int, default=3)
    a = ap.parse_args()
    jobs = []
    for line in open(a.features):
        r = json.loads(line)
        jobs.append((r, os.path.join(a.hagrid, "hagrid_30k", f"train_val_{r['cls']}", r["id"] + ".jpg")))
    with Pool(a.workers, init, (a.models,)) as pool, open(a.out, "w") as out:
        for k, r in enumerate(pool.imap(run, jobs, chunksize=8), 1):
            out.write(json.dumps(r) + "\n")
            if k % 200 == 0:
                print(f"{k}/{len(jobs)}", flush=True)


if __name__ == "__main__":
    main()
