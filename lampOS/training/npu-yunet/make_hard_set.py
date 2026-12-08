#!/usr/bin/env python3
"""Hard, non-personal pictures for the face mesh's NPU calibration: the
conditions the lamp met in a real session that the first calibration lacked.
Generated faces on public COCO desk pictures (as make_set.py), one face a
picture, each with some of:

- small: face box 5-14 % of the 256 rows (eyes about 5-14 px apart, as most
  faces at a desk in the 320-wide picture);
- dim: the whole frame at 0.08-0.35 of its light, then sensor noise (sigma
  2-8) and JPEG, as the dim-light steps;
- tilted down 20-45 degrees or turned 30-60 degrees: the face patch
  foreshortened by a perspective warp (cos of the angle along that axis, the
  near side larger);
- partly covered: an ellipse of a background colour over 20-50 % of the
  face, low or to one side (a hand, a cup);
- blurred: Gaussian sigma 0.5-1.5 px.

Writes the same layout as make_set.py (images/, tensors/, manifest.jsonl).

Usage: make_hard_set.py --model yunet.onnx --faces DIR --face-ids 1-330
       --backgrounds DIR --bg-names ... --count 400 --seed 7 --out DIR [--face-rows 0.05,0.14]
"""
import argparse
import json
import math
import os
import sys

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_set as ms  # noqa: E402
import yunet_common as yc  # noqa: E402


def warp(rng, crop, mask, box, marks):
    """Foreshortens the patch as a face tilted down or turned would be."""
    h, w = crop.shape[:2]
    kind = rng.choice(["pitch", "yaw", "none"], p=[0.4, 0.4, 0.2])
    if kind == "none":
        return crop, mask, box, marks, "none", 0.0
    angle = math.radians(rng.uniform(20, 45) if kind == "pitch" else rng.uniform(30, 60))
    squash, near = math.cos(angle), 1 + 0.35 * math.sin(angle)
    src = np.float32([[0, 0], [w, 0], [w, h], [0, h]])
    if kind == "pitch":
        # The top (forehead) nearer and wider, the face shorter.
        nh = h * squash
        top_pad = (w * near - w) / 2
        dst = np.float32([[-top_pad, 0], [w + top_pad, 0], [w, nh], [0, nh]])
        out_w, out_h = w, int(math.ceil(nh))
    else:
        nw = w * squash
        side = rng.choice([-1, 1])
        grow = (h * near - h) / 2
        if side > 0:
            dst = np.float32([[0, 0], [nw, -grow], [nw, h + grow], [0, h]])
        else:
            dst = np.float32([[0, -grow], [nw, 0], [nw, h], [0, h + grow]])
        out_w, out_h = int(math.ceil(nw)), h
    m = cv2.getPerspectiveTransform(src, dst)
    shift = np.float32([[1, 0, max(0, -dst[:, 0].min())], [0, 1, max(0, -dst[:, 1].min())], [0, 0, 1]])
    m = shift @ m
    size = (int(math.ceil(dst[:, 0].max() - min(0, dst[:, 0].min()))) + 1,
            int(math.ceil(dst[:, 1].max() - min(0, dst[:, 1].min()))) + 1)
    crop = cv2.warpPerspective(crop, m, size, flags=cv2.INTER_LINEAR, borderValue=0)
    mask = cv2.warpPerspective(mask, m, size, flags=cv2.INTER_LINEAR, borderValue=0)

    def move(p):
        v = m @ np.float32([p[0], p[1], 1])
        return (float(v[0] / v[2]), float(v[1] / v[2]))

    (x0, y0), (x1, y1) = move((box[0], box[1])), move((box[0] + box[2], box[1] + box[3]))
    return crop, mask, (min(x0, x1), min(y0, y1), abs(x1 - x0), abs(y1 - y0)), [move(p) for p in marks], kind, math.degrees(angle)


def paste_hard(rng, scene, source, rows=(0.05, 0.14)):
    img, face = source
    crop, mask, box, marks = ms.face_patch(img, face)
    crop, mask, box, marks, kind, angle = warp(rng, crop, mask, box, marks)
    target_h = rng.uniform(*rows) * ms.PIC_H
    s = target_h / max(box[3], 1.0)
    size = (max(1, int(round(crop.shape[1] * s))), max(1, int(round(crop.shape[0] * s))))
    patch = cv2.resize(crop, size, interpolation=cv2.INTER_AREA)
    pmask = cv2.resize(mask, size, interpolation=cv2.INTER_AREA)[..., None]
    bw, bh = box[2] * s, box[3] * s
    fx, fy = rng.uniform(0, ms.FRAME_W - bw), rng.uniform(0, ms.FRAME_H - bh)
    ox, oy = int(round(fx - box[0] * s)), int(round(fy - box[1] * s))
    sx0, sy0 = max(0, -ox), max(0, -oy)
    dx0, dy0 = max(0, ox), max(0, oy)
    sx1, sy1 = min(patch.shape[1], ms.FRAME_W - ox), min(patch.shape[0], ms.FRAME_H - oy)
    if sx1 <= sx0 or sy1 <= sy0:
        return None
    region = scene[dy0:dy0 + sy1 - sy0, dx0:dx0 + sx1 - sx0]
    a = pmask[sy0:sy1, sx0:sx1]
    region[:] = region * (1 - a) + np.clip(patch[sy0:sy1, sx0:sx1] * rng.uniform(0.8, 1.2), 0, 255) * a
    covered = False
    if rng.random() < 0.3:
        covered = True
        cx = fx + bw * rng.uniform(0.2, 0.8)
        cy = fy + bh * rng.uniform(0.55, 0.95)
        colour = scene[int(min(ms.FRAME_H - 1, max(0, cy))), int(min(ms.FRAME_W - 1, max(0, fx - 3)))].tolist()
        cv2.ellipse(scene, (int(cx), int(cy)), (max(1, int(bw * rng.uniform(0.25, 0.45))),
                    max(1, int(bh * rng.uniform(0.2, 0.4)))), rng.uniform(0, 180), 0, 360, colour, -1)
    return (fx, fy, bw, bh), kind, angle, covered


def main():
    ap = argparse.ArgumentParser()
    for flag in ("--model", "--faces", "--face-ids", "--backgrounds", "--bg-names", "--out"):
        ap.add_argument(flag, required=True)
    ap.add_argument("--count", type=int, required=True)
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--face-rows", default="0.05,0.14",
                    help="the face box's height as a share of the 256 rows, low,high (SFace: faces near enough to print)")
    args = ap.parse_args()
    rows = tuple(float(v) for v in args.face_rows.split(","))
    rng = np.random.default_rng(args.seed)
    sources = ms.measure_faces(args.model, args.faces, ms.ids(args.face_ids))
    order = list(sources)
    rng.shuffle(order)
    bgs = [os.path.join(args.backgrounds, n + ".jpg") for n in args.bg_names.split(",")]
    os.makedirs(os.path.join(args.out, "images"), exist_ok=True)
    made = 0
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as manifest:
        for n in range(args.count):
            scene = ms.background(rng, bgs[rng.integers(len(bgs))])
            fid = order[n % len(order)]
            got = paste_hard(rng, scene, sources[fid], rows)
            if got is None:
                continue
            box, kind, angle, covered = got
            dim = rng.random() < 0.5
            gain = rng.uniform(0.08, 0.35) if dim else float(np.exp(rng.uniform(np.log(0.5), np.log(1.3))))
            scene = scene * gain * rng.uniform(0.85, 1.15, 3)
            scene = scene + rng.normal(0, rng.uniform(2, 8) if dim else rng.uniform(0, 4), scene.shape)
            scene = np.clip(scene, 0, 255).astype(np.uint8)
            blur = rng.random() < 0.4
            if blur:
                scene = cv2.GaussianBlur(scene, (0, 0), rng.uniform(0.5, 1.5))
            ok, jpg = cv2.imencode(".jpg", scene, [cv2.IMWRITE_JPEG_QUALITY, int(rng.integers(55, 96))])
            scene = cv2.imdecode(jpg, cv2.IMREAD_COLOR)
            pic = np.zeros((ms.PIC_H, ms.PIC_W, 3), np.uint8)
            pic[:ms.FRAME_H, :ms.FRAME_W] = scene
            name = f"{n:04d}"
            cv2.imwrite(os.path.join(args.out, "images", name + ".png"), pic)
            manifest.write(json.dumps({"name": name, "face": f"s{fid:04d}", "box": [round(v, 1) for v in box], "pose": kind,
                                       "angle": round(angle, 1), "covered": covered, "dim": dim,
                                       "gain": round(gain, 3), "blur": blur}) + "\n")
            made += 1
    print(f"{made} hard pictures in {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
