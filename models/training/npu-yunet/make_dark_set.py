#!/usr/bin/env python3
"""Make the dark detector's calibration and check pictures: dark photos lifted
as the eyes lift a dark picture for a lifted look.

The dark detector (`yunet-dark/`) only ever sees the eyes' lifted pictures
(`os/crates/eyes/src/dark.rs`): a picture whose mean luma is from 1 to under
70 (BT.601, every second row and column of the 320x240 the frame fills),
each value times min(110 / luma, 8), rounded and held at 255. So it is
calibrated and checked on such pictures, made from DARK FACE (UG2+ 2021,
real night photos with labelled faces), laid out as `picture.rs` lays a
frame out: 320x240 in the top left of 320x256, the 16 spare rows black, BGR.

- `--calibrate`: from the training images (their number not a multiple of
  4), each cut around one labelled face so it is 16 to 110 px tall (log
  uniform, enlarged at most 3.5 times), the face's centre 20-80 % across and
  25-70 % down; one in ten cut anywhere. Seeded.
- `--check`: the held-out desk-framed crops (`index.jsonl`, image numbers
  that are multiples of 4: the face 0.2 of the picture tall, centred), in
  index order, the first N.

A picture that is not dark (luma 70 or more, or under 1) is skipped: the
eyes never give the dark detector one.

Usage:
  make_dark_set.py --calibrate --jpg DIR --labels DIR --count 300 --seed 20261216 --out DIR
  make_dark_set.py --check --crops DIR --index index.jsonl --count 60 --out DIR
Writes DIR/images/NNNN.png, DIR/tensors/NNNN.npy (float32 1x3x256x320, as
`yunet_common.bgr_tensor`) and DIR/manifest.jsonl (each face's box, x y w h).
Numbers only: nothing here shows a picture.
"""
import argparse
import json
import math
import os
import random
import sys

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import yunet_common as yc  # noqa: E402

PIC_W, PIC_H, FRAME_W, FRAME_H = 320, 256, 320, 240
LIFT_TO, MOST_GAIN, DARK_UNDER, LEAST_LUMA = 110.0, 8.0, 70.0, 1.0


def lift(pic):
    """The eyes' lifted picture (dark.rs `lifted`), or None if not dark."""
    sub = pic[:FRAME_H:2, :FRAME_W:2].astype(np.float64)
    luma = float((0.114 * sub[..., 0] + 0.587 * sub[..., 1] + 0.299 * sub[..., 2]).mean())
    if not LEAST_LUMA <= luma < DARK_UNDER:
        return None, luma
    gain = min(LIFT_TO / max(luma, LEAST_LUMA), MOST_GAIN)
    return np.minimum(np.floor(pic.astype(np.float64) * gain + 0.5), 255).astype(np.uint8), luma


def labels(path):
    rows = open(path).read().split("\n")
    out = []
    for r in rows[1:1 + int(rows[0])]:
        x1, y1, x2, y2 = (float(v) for v in r.split())
        if x2 > x1 and y2 > y1:
            out.append((x1, y1, x2, y2))
    return out


def frame(img, boxes, rng):
    """A 320x240 cut of img around one of its faces (or anywhere), and the faces in it."""
    ih, iw = img.shape[:2]
    usable = [b for b in boxes if b[3] - b[1] >= 6]
    if usable and rng.random() > 0.1:
        b = usable[rng.randrange(len(usable))]
        t = math.exp(rng.uniform(math.log(16), math.log(110)))
        s = min(t / (b[3] - b[1]), 3.5)
        cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
        x0 = cx - rng.uniform(0.2, 0.8) * FRAME_W / s
        y0 = cy - rng.uniform(0.25, 0.7) * FRAME_H / s
    else:
        s = rng.uniform(FRAME_W / iw, 1.5)
        x0 = rng.uniform(min(0, iw - FRAME_W / s), max(0, iw - FRAME_W / s))
        y0 = rng.uniform(min(0, ih - FRAME_H / s), max(0, ih - FRAME_H / s))
    m = np.array([[s, 0, -x0 * s], [0, s, -y0 * s]], dtype=np.float32)
    flags = cv2.INTER_AREA if s < 1 else cv2.INTER_LINEAR
    cut = cv2.warpAffine(img, m, (FRAME_W, FRAME_H), flags=flags, borderValue=0)
    faces = []
    for x1, y1, x2, y2 in boxes:
        a, b, c, d = (x1 - x0) * s, (y1 - y0) * s, (x2 - x0) * s, (y2 - y0) * s
        if 0 <= (a + c) / 2 < FRAME_W and 0 <= (b + d) / 2 < FRAME_H and d - b >= 8:
            faces.append([round(a, 2), round(b, 2), round(c - a, 2), round(d - b, 2)])
    return cut, faces


def write(out, n, pic, faces, extra, manifest):
    name = f"{n:04d}"
    cv2.imwrite(os.path.join(out, "images", name + ".png"), pic)
    np.save(os.path.join(out, "tensors", name + ".npy"), yc.bgr_tensor(pic))
    manifest.write(json.dumps({"name": name, "faces": [{"box": f} for f in faces], **extra}) + "\n")


def main():
    ap = argparse.ArgumentParser()
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--calibrate", action="store_true")
    mode.add_argument("--check", action="store_true")
    ap.add_argument("--jpg")
    ap.add_argument("--labels")
    ap.add_argument("--crops")
    ap.add_argument("--index")
    ap.add_argument("--count", type=int, required=True)
    ap.add_argument("--seed", type=int, default=20261216)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    os.makedirs(os.path.join(a.out, "images"), exist_ok=True)
    os.makedirs(os.path.join(a.out, "tensors"), exist_ok=True)
    n = 0
    with open(os.path.join(a.out, "manifest.jsonl"), "w") as manifest:
        if a.calibrate:
            rng = random.Random(a.seed)
            numbers = sorted(int(f.split(".")[0]) for f in os.listdir(a.labels) if f.endswith(".txt"))
            numbers = [k for k in numbers if k % 4 and os.path.exists(os.path.join(a.jpg, f"{k}.jpg"))]
            while n < a.count:
                k = numbers[rng.randrange(len(numbers))]
                img = cv2.imread(os.path.join(a.jpg, f"{k}.jpg"), cv2.IMREAD_COLOR)
                cut, faces = frame(img, labels(os.path.join(a.labels, f"{k}.txt")), rng)
                pic = np.zeros((PIC_H, PIC_W, 3), np.uint8)
                pic[:FRAME_H] = cut
                lifted, luma = lift(pic)
                if lifted is None:
                    continue
                write(a.out, n, lifted, faces, {"image": k, "luma": round(luma, 2)}, manifest)
                n += 1
        else:
            rows = [json.loads(line) for line in open(a.index)]
            rows = [r for r in rows if int(r["image"].split(".")[0]) % 4 == 0]
            for r in rows:
                if n >= a.count:
                    break
                img = cv2.imread(os.path.join(a.crops, r["crop"]), cv2.IMREAD_COLOR)
                pic = np.zeros((PIC_H, PIC_W, 3), np.uint8)
                pic[:img.shape[0], :img.shape[1]] = img
                lifted, luma = lift(pic)
                if lifted is None:
                    continue
                x1, y1, x2, y2 = r["face_in_crop"]
                write(a.out, n, lifted, [[x1, y1, x2 - x1, y2 - y1]],
                      {"crop": r["crop"], "luma": round(luma, 2)}, manifest)
                n += 1
    print(f"{n} lifted dark pictures in {a.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
