"""Every other still of the local HaGRID 30k sample through the lamp's hand path, for training the
pose net on more people: static_features.py's whole-picture hands and MoveNet's keypoints, and
static_crop.py's palm search in the square around the head, in one pass, in the same row shape
(split "train"). Never a still of the offline test or dev rows (STATIC_FEATURES), nor any still of a
person in them or in the gestures kit's played stills (PLAN). Numbers only.

usage: static_more.py HAGRID_DIR MODEL_DIR STATIC_FEATURES.jsonl PLAN.json OUT.jsonl [--workers W]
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
import static_crop  # noqa: E402
import static_features  # noqa: E402

M = {}


def init(models):
    M["palms"], M["marks"], M["pose"] = hands.Palms(models), hands.Landmarks(models), hands.MoveNet(models)
    static_features.M.update(M)
    static_crop.M.update(M)


def run(job):
    row = static_features.run(job)
    if row is None:
        return None
    return static_crop.run((row, job[2]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("hagrid")
    ap.add_argument("models")
    ap.add_argument("static")
    ap.add_argument("plan")
    ap.add_argument("out")
    ap.add_argument("--workers", type=int, default=4)
    a = ap.parse_args()
    ann = {}
    for f in sorted(os.listdir(os.path.join(a.hagrid, "ann_train_val"))):
        cls = f[:-5]
        for iid, v in json.load(open(os.path.join(a.hagrid, "ann_train_val", f))).items():
            ann[iid] = (cls, v)
    used = set()
    held = set()
    for line in open(a.static):
        iid = json.loads(line)["id"]
        used.add(iid)
        if iid in ann:
            held.add(ann[iid][1]["user_id"])
    for items in json.load(open(a.plan))["runs"].values():
        for it in items:
            iid = (it.get("meta") or {}).get("hagrid_id")
            if iid and iid in ann:
                used.add(iid)
                held.add(ann[iid][1]["user_id"])
    done = set()
    if os.path.exists(a.out):
        done = {json.loads(line)["id"] for line in open(a.out)}
    jobs = []
    dropped = 0
    for d in sorted(os.listdir(os.path.join(a.hagrid, "hagrid_30k"))):
        cls = d[len("train_val_"):]
        for f in sorted(os.listdir(os.path.join(a.hagrid, "hagrid_30k", d))):
            iid = f[:-4]
            if not f.endswith(".jpg") or iid not in ann or iid in done:
                continue
            if iid in used or ann[iid][1]["user_id"] in held:
                dropped += 1
                continue
            jobs.append((cls, "train", os.path.join(a.hagrid, "hagrid_30k", d, f), ann[iid][1]["bboxes"],
                         ann[iid][1]["labels"]))
    print(f"{len(jobs)} stills to run; {dropped} dropped (held-out people or stills); {len(done)} done before",
          flush=True)
    with Pool(a.workers, init, (a.models,)) as pool, open(a.out, "a") as out:
        for k, r in enumerate(pool.imap_unordered(run, jobs, chunksize=8), 1):
            if r is not None:
                out.write(json.dumps(r) + "\n")
            if k % 500 == 0:
                print(f"{k}/{len(jobs)}", flush=True)


if __name__ == "__main__":
    main()
