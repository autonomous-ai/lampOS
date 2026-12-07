#!/usr/bin/env python3
"""Face Mesh V2 crops for NPU calibration and checking, made as the eyes
make them, from make_set.py's non-personal pictures (generated faces on
public COCO desk pictures, 320x256, a 320x240 frame).

Each picture's faces are found by the float YuNet with the lamp's decode
(yunet_common), and cropped as `lamp_eyes::mesh::crop` does
(mesh_common.crop). `--faces all` crops every face (calibration); `largest`
the largest only, as the eyes mesh one face a look.

Writes, per crop <picture>_<k>:
  bytes/<name>.npy   float32 [1,3,256,256], the crop's values rounded to
                     whole numbers 0..255: the u8 bytes the NPU is given
                     (in planes here; the NPU itself takes them interleaved)
  float/<name>.npy   float32 [1,3,256,256], the crop / 255 unrounded: what
                     the CPU's mesh is given (the float reference's input)
  manifest.jsonl

Usage: make_mesh_set.py --pictures DIR --yunet face_detection_yunet_2023mar.onnx --faces all|largest --out DIR
"""
import argparse
import json
import os
import sys

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mesh_common as mc  # noqa: E402
import yunet_common as yc  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pictures", required=True)
    ap.add_argument("--yunet", required=True)
    ap.add_argument("--faces", choices=["all", "largest"], required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    for d in ("bytes", "float"):
        os.makedirs(os.path.join(args.out, d), exist_ok=True)
    sess = yc.session(args.yunet)
    records = [json.loads(line) for line in open(os.path.join(args.pictures, "manifest.jsonl"))]
    made = 0
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as manifest:
        for r in records:
            img = cv2.imread(os.path.join(args.pictures, "images", r["name"] + ".png"), cv2.IMREAD_COLOR)
            faces = yc.decode(yc.run_original(sess, img))
            if args.faces == "largest":
                faces = sorted(faces, key=lambda f: -f["h"])[:1]
            for k, face in enumerate(faces):
                value = mc.crop(img, face, (320, 240))
                if value is None:
                    continue
                name = f"{r['name']}_{k}"
                # In planes, [1, 3, 256, 256], as the cut model takes them.
                planes = value.transpose(2, 0, 1)[None]
                np.save(os.path.join(args.out, "bytes", name + ".npy"),
                        np.clip(np.round(planes), 0, 255).astype(np.float32))
                np.save(os.path.join(args.out, "float", name + ".npy"),
                        (planes / np.float32(255)).astype(np.float32))
                manifest.write(json.dumps({"name": name, "picture": r["name"], "face": {
                    k2: (round(v, 3) if isinstance(v, float) else v) for k2, v in face.items() if k2 != "marks"},
                    "eye_px": round(float(np.hypot(face["marks"][1][0] - face["marks"][0][0],
                                                   face["marks"][1][1] - face["marks"][0][1])), 2)}) + "\n")
                made += 1
    print(f"{made} crops from {len(records)} pictures in {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
