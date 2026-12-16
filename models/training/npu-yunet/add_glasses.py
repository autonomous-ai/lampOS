#!/usr/bin/env python3
"""Generated faces with glasses drawn on, for SFace's NPU calibration and
check: the same non-personal faces (data/strangers-big) with a frame round
each eye, found by the float YuNet's marks.

Each face gets one pair, seeded by its number:
- lenses: ellipses or rounded rectangles round each eye, 0.34-0.46 of the
  eye distance across each side, 0.24-0.34 high, turned with the eye line;
- the frame: black, brown, grey or thin metal, 0.03-0.09 of the eye distance
  thick, with a bridge and the temples toward the ears;
- sometimes a tint (sun lenses or a light grey, 10-45 %) and sometimes a
  glare: a pale band across a lens, as a screen or a window gives.

Writes <out>/sNNNN.jpg (512 px) and manifest.jsonl (the glasses drawn).

Usage: add_glasses.py --model yunet.onnx --faces DIR --face-ids 1-410 --out DIR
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

SS = 4  # drawn at 4x and shrunk, for smooth edges


def draw(img, marks, rng):
    (rx, ry), (lx, ly) = marks[0], marks[1]
    d = math.hypot(lx - rx, ly - ry)
    angle = math.degrees(math.atan2(ly - ry, lx - rx))
    ux, uy = (lx - rx) / d, (ly - ry) / d
    vx, vy = -uy, ux  # down the face
    half_w = d * rng.uniform(0.34, 0.46)
    half_h = d * rng.uniform(0.24, 0.34)
    drop = d * rng.uniform(0.0, 0.08)
    thick = d * rng.uniform(0.03, 0.09)
    style = rng.choice(["black", "brown", "grey", "metal"], p=[0.4, 0.2, 0.2, 0.2])
    colour = {"black": (20, 20, 22), "brown": (30, 50, 80), "grey": (90, 90, 95),
              "metal": (170, 170, 175)}[style]
    if style == "metal":
        thick = d * rng.uniform(0.015, 0.03)
    shape = rng.choice(["ellipse", "rect"])
    tint = rng.random() < 0.3
    tint_strength = rng.uniform(0.1, 0.45) if tint else 0.0
    glare = rng.random() < 0.35
    h, w = img.shape[:2]
    big = cv2.resize(img, (w * SS, h * SS), interpolation=cv2.INTER_LINEAR).astype(np.float32)
    lens_mask = np.zeros(big.shape[:2], np.uint8)
    frame_mask = np.zeros(big.shape[:2], np.uint8)
    t = max(1, int(round(thick * SS)))
    centres = []
    for ex, ey in ((rx, ry), (lx, ly)):
        cx, cy = ex + vx * drop, ey + vy * drop
        centres.append((cx, cy))
        c = (int(round(cx * SS)), int(round(cy * SS)))
        axes = (int(round(half_w * SS)), int(round(half_h * SS)))
        if shape == "ellipse":
            cv2.ellipse(lens_mask, c, axes, angle, 0, 360, 255, -1, cv2.LINE_AA)
            cv2.ellipse(frame_mask, c, axes, angle, 0, 360, 255, t, cv2.LINE_AA)
        else:
            box = cv2.boxPoints(((c[0], c[1]), (2 * axes[0], 2 * axes[1]), angle)).astype(np.int32)
            cv2.fillPoly(lens_mask, [box], 255, cv2.LINE_AA)
            cv2.polylines(frame_mask, [box], True, 255, t, cv2.LINE_AA)
    # The bridge, between the lenses' inner edges, a little above centre.
    (ax, ay), (bx, by) = centres
    p0 = (ax + ux * half_w - vx * half_h * 0.3, ay + uy * half_w - vy * half_h * 0.3)
    p1 = (bx - ux * half_w - vx * half_h * 0.3, by - uy * half_w - vy * half_h * 0.3)
    cv2.line(frame_mask, tuple(int(round(v * SS)) for v in p0), tuple(int(round(v * SS)) for v in p1), 255, t, cv2.LINE_AA)
    # The temples, outward toward the ears.
    for (cx, cy), sign in ((centres[0], -1), (centres[1], 1)):
        q0 = (cx + sign * ux * half_w, cy + sign * uy * half_w - half_h * 0.2)
        q1 = (cx + sign * ux * (half_w + d * 0.45), cy + sign * uy * (half_w + d * 0.45) - half_h * 0.1)
        cv2.line(frame_mask, tuple(int(round(v * SS)) for v in q0), tuple(int(round(v * SS)) for v in q1),
                 255, t, cv2.LINE_AA)
    lens = lens_mask.astype(np.float32)[..., None] / 255
    if tint:
        dark = np.array([30, 30, 30] if rng.random() < 0.5 else [70, 60, 50], np.float32)
        big = big * (1 - lens * tint_strength) + dark * lens * tint_strength
    if glare:
        g = np.zeros(big.shape[:2], np.uint8)
        k = (ax + bx) / 2, (ay + by) / 2
        off = rng.uniform(-0.6, 0.6) * d
        gx, gy = k[0] + ux * off, k[1] + uy * off
        length, width = d * 1.4, d * rng.uniform(0.06, 0.16)
        cv2.ellipse(g, (int(gx * SS), int(gy * SS)), (int(length * SS / 2), max(1, int(width * SS / 2))),
                    angle + rng.uniform(30, 70), 0, 360, 255, -1, cv2.LINE_AA)
        gl = (g.astype(np.float32) / 255)[..., None] * lens * rng.uniform(0.25, 0.6)
        big = big * (1 - gl) + 245 * gl
    fm = frame_mask.astype(np.float32)[..., None] / 255
    big = big * (1 - fm) + np.array(colour, np.float32) * fm
    out = cv2.resize(np.clip(big, 0, 255).astype(np.uint8), (w, h), interpolation=cv2.INTER_AREA)
    return out, {"shape": str(shape), "style": str(style), "tint": round(tint_strength, 2), "glare": bool(glare),
                 "thick_of_eyes": round(thick / d, 3)}


def main():
    ap = argparse.ArgumentParser()
    for flag in ("--model", "--faces", "--face-ids", "--out"):
        ap.add_argument(flag, required=True)
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    found = ms.measure_faces(args.model, args.faces, ms.ids(args.face_ids))
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as manifest:
        for i, (img, face) in sorted(found.items()):
            rng = np.random.default_rng(1000 + i)
            out, drawn = draw(img, face["marks"], rng)
            cv2.imwrite(os.path.join(args.out, f"s{i:04d}.jpg"), out, [cv2.IMWRITE_JPEG_QUALITY, 92])
            manifest.write(json.dumps({"face": f"s{i:04d}", **drawn}) + "\n")
    print(f"{len(found)} faces with glasses in {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
