#!/usr/bin/env python3
"""SFace crops for NPU calibration and checking, made by the eyes' own code
from make_set.py's or make_hard_set.py's non-personal pictures (generated
faces on public COCO desk pictures; 320x256 with a 320x240 frame).

Each picture's faces are found by the float YuNet with the lamp's decode
(yunet_common); those near enough to be printed (height at least
`--least-rows` of the frame's 240 rows; the eyes' NEAR_ENOUGH is 0.10) are
aligned by `align_dump` (lampOS `crates/eyes/examples/align_dump.rs`):
lamp_eyes' `Picture::from_rgb` and `who::align`, the eyes' code itself.
Each face is named by the generated face it was pasted from.

Writes, per crop <prefix><picture>_<k>:
  bytes/<name>.npy  float32 [1,3,112,112]: the crop rounded to whole numbers
                    0..255, the u8 bytes the NPU is given (ACUITY's input)
  float/<name>.npy  float32 [1,3,112,112]: the crop as the CPU's model
                    takes it, unrounded
  manifest.jsonl    name, picture, identity, set, conditions, eye distance

Usage: make_print_set.py --pictures DIR --yunet ONNX --align-dump BIN
       --faces all|largest --set LABEL --out DIR [--least-rows 0.09] [--prefix P]
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sface_common as sc  # noqa: E402
import yunet_common as yc  # noqa: E402

FRAME_W, FRAME_H = 320, 240


def iou(a, b):
    ax1, ay1, bx1, by1 = a[0] + a[2], a[1] + a[3], b[0] + b[2], b[1] + b[3]
    w = max(0.0, min(ax1, bx1) - max(a[0], b[0]))
    h = max(0.0, min(ay1, by1) - max(a[1], b[1]))
    union = a[2] * a[3] + b[2] * b[3] - w * h
    return w * h / union if union > 0 else 0.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pictures", required=True)
    ap.add_argument("--yunet", required=True)
    ap.add_argument("--align-dump", required=True)
    ap.add_argument("--faces", choices=["all", "largest"], required=True)
    ap.add_argument("--set", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--least-rows", type=float, default=0.09)
    ap.add_argument("--prefix", default="")
    args = ap.parse_args()
    for d in ("bytes", "float"):
        os.makedirs(os.path.join(args.out, d), exist_ok=True)
    sess = yc.session(args.yunet)
    records = [json.loads(line) for line in open(os.path.join(args.pictures, "manifest.jsonl"))]
    work = tempfile.mkdtemp()
    meta = {}
    try:
        with open(os.path.join(work, "list.txt"), "w") as lst:
            for r in records:
                img = cv2.imread(os.path.join(args.pictures, "images", r["name"] + ".png"), cv2.IMREAD_COLOR)
                faces = [f for f in yc.decode(yc.run_original(sess, img)) if f["h"] / FRAME_H >= args.least_rows]
                if args.faces == "largest":
                    faces = sorted(faces, key=lambda f: -f["h"])[:1]
                if not faces:
                    continue
                ppm = os.path.join(work, r["name"] + ".ppm")
                cv2.imwrite(ppm, img[:FRAME_H, :FRAME_W])
                for k, face in enumerate(faces):
                    box = [face["x"], face["y"], face["w"], face["h"]]
                    if "faces" in r:
                        best = max(r["faces"], key=lambda f: iou(box, f["box"]), default=None)
                        if best is None or iou(box, best["box"]) < 0.3:
                            continue
                        identity = best["face"]
                        conditions = {"gain": r.get("gain"), "noise_sigma": r.get("noise_sigma")}
                    else:
                        identity = r["face"]
                        conditions = {k2: r[k2] for k2 in ("pose", "angle", "covered", "dim", "gain", "blur") if k2 in r}
                    name = f"{args.prefix}{r['name']}_{k}"
                    marks = " ".join(f"{v!r}" for xy in face["marks"] for v in xy)
                    lst.write(f"{ppm}\t{name}\t{marks}\n")
                    meta[name] = {"name": name, "picture": r["name"], "identity": identity, "set": args.set,
                                  "rows": round(face["h"] / FRAME_H, 4), "score": round(face["score"], 3),
                                  "eye_px": round(float(np.hypot(face["marks"][1][0] - face["marks"][0][0],
                                                                 face["marks"][1][1] - face["marks"][0][1])), 2),
                                  "conditions": conditions}
        done = subprocess.run([args.align_dump, os.path.join(work, "list.txt"), work],
                              check=True, capture_output=True, text=True).stdout
        made = 0
        with open(os.path.join(args.out, "manifest.jsonl"), "a") as manifest:
            for line in done.splitlines():
                name, status = line.split("\t")
                if status != "ok":
                    continue
                planes = np.fromfile(os.path.join(work, name + ".f32"), "<f4").reshape(1, 3, sc.SIDE, sc.SIDE)
                np.save(os.path.join(args.out, "bytes", name + ".npy"),
                        np.clip(np.round(planes), 0, 255).astype(np.float32))
                np.save(os.path.join(args.out, "float", name + ".npy"), planes.astype(np.float32))
                manifest.write(json.dumps(meta[name]) + "\n")
                made += 1
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"{made} crops from {len(records)} pictures ({args.set}) in {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
