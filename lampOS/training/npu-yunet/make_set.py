#!/usr/bin/env python3
"""Make non-personal YuNet pictures for NPU calibration and checking.

Generated faces (strangers-big, downscaled) are pasted onto public COCO desk
pictures with no people (look-set obj-* and nolook-*). Each picture is laid
out as the lamp's eyes give YuNet a camera frame (`picture.rs`): a 320x240
frame in the top-left of 320x256, the 16 spare rows black, BGR.

- Face box height: 10-35 % of the picture's 256 rows (uniform).
- Faces per picture: none 10 %, one 80 %, two 10 %.
- Position anywhere the box fits in the 320x240 frame; random background crop
  and flip; global brightness 0.35-1.5x, face brightness 0.8-1.2x, white
  balance +-15 %, sensor noise, sometimes a slight blur, JPEG quality 55-95.

Each face's box in its source picture is measured with the float YuNet, so
the pasted face height is the detector's own box height.

Usage:
  make_set.py --model yunet.onnx --faces DIR --face-ids 1-330 \
      --backgrounds DIR --bg-names obj-01,... --count 300 --seed 1 --out DIR
Writes DIR/images/NNNN.png, DIR/tensors/NNNN.npy (float32 1x3x256x320),
DIR/manifest.jsonl.
"""
import argparse
import json
import os
import sys

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import yunet_common as yc  # noqa: E402

FRAME_W, FRAME_H = 320, 240
PIC_W, PIC_H = 320, 256


def ids(spec):
    out = []
    for part in spec.split(","):
        a, _, b = part.partition("-")
        out += list(range(int(a), int(b or a) + 1))
    return out


def measure_faces(model, faces_dir, face_ids):
    """The float YuNet's best box in each source face picture (512 px)."""
    found = {}
    sess = None
    for i in face_ids:
        path = os.path.join(faces_dir, f"s{i:04d}.jpg")
        img = cv2.imread(path, cv2.IMREAD_COLOR)
        if img is None:
            continue
        h, w = img.shape[:2]
        side = 512
        if (h, w) != (side, side):
            img = cv2.resize(img, (side, side), interpolation=cv2.INTER_AREA)
        if sess is None:
            sess = yc.session(model, side, side)
        faces = yc.decode(yc.run_original(sess, img), side, side, 0.6)
        if faces:
            found[i] = (img, faces[0])
    return found


def face_patch(img, face):
    """A crop around the face with a soft head-and-neck mask."""
    x, y, w, h = face["x"], face["y"], face["w"], face["h"]
    cx, cy = x + w / 2, y + h / 2
    x0, x1 = int(max(0, cx - 1.05 * w)), int(min(img.shape[1], cx + 1.05 * w))
    y0, y1 = int(max(0, cy - 1.2 * h)), int(min(img.shape[0], cy + 1.25 * h))
    crop = img[y0:y1, x0:x1].astype(np.float32)
    mask = np.zeros(crop.shape[:2], np.float32)
    c = (int(cx - x0), int(cy - y0 - 0.08 * h))
    cv2.ellipse(mask, c, (int(0.8 * w), int(0.92 * h)), 0, 0, 360, 1.0, -1)
    cv2.ellipse(mask, (int(cx - x0), int(cy - y0 + 0.8 * h)), (int(0.5 * w), int(0.55 * h)),
                0, 0, 360, 1.0, -1)
    k = max(3, int(0.12 * w) | 1)
    mask = cv2.GaussianBlur(mask, (k, k), 0)
    box = (x - x0, y - y0, w, h)
    marks = [(mx - x0, my - y0) for mx, my in face["marks"]]
    return crop, mask, box, marks


def background(rng, path):
    img = cv2.imread(path, cv2.IMREAD_COLOR)
    h, w = img.shape[:2]
    scale = rng.uniform(0.55, 1.0)
    cw = int(min(w, h * 4 / 3) * scale)
    ch = int(cw * 3 / 4)
    x0 = rng.integers(0, w - cw + 1)
    y0 = rng.integers(0, h - ch + 1)
    crop = img[y0:y0 + ch, x0:x0 + cw]
    if rng.random() < 0.5:
        crop = crop[:, ::-1]
    return cv2.resize(crop, (FRAME_W, FRAME_H), interpolation=cv2.INTER_AREA).astype(np.float32)


def iou(a, b):
    ax0, ay0, aw, ah = a
    bx0, by0, bw, bh = b
    ix = max(0.0, min(ax0 + aw, bx0 + bw) - max(ax0, bx0))
    iy = max(0.0, min(ay0 + ah, by0 + bh) - max(ay0, by0))
    inter = ix * iy
    return inter / (aw * ah + bw * bh - inter)


def paste(rng, scene, source, placed):
    img, face = source
    crop, mask, box, marks = face_patch(img, face)
    target_h = rng.uniform(0.10, 0.35) * PIC_H
    s = target_h / box[3]
    size = (max(1, int(round(crop.shape[1] * s))), max(1, int(round(crop.shape[0] * s))))
    patch = cv2.resize(crop, size, interpolation=cv2.INTER_AREA)
    pmask = cv2.resize(mask, size, interpolation=cv2.INTER_AREA)[..., None]
    bw, bh = box[2] * s, box[3] * s
    for _ in range(50):
        fx = rng.uniform(0, FRAME_W - bw)
        fy = rng.uniform(0, FRAME_H - bh)
        tbox = (fx, fy, bw, bh)
        if all(iou(tbox, p) < 0.02 for p in placed):
            break
    else:
        return None
    ox, oy = int(round(fx - box[0] * s)), int(round(fy - box[1] * s))
    # Clip the patch to the frame.
    sx0, sy0 = max(0, -ox), max(0, -oy)
    dx0, dy0 = max(0, ox), max(0, oy)
    sx1 = min(patch.shape[1], FRAME_W - ox)
    sy1 = min(patch.shape[0], FRAME_H - oy)
    if sx1 <= sx0 or sy1 <= sy0:
        return None
    gain = rng.uniform(0.8, 1.2)
    region = scene[dy0:dy0 + sy1 - sy0, dx0:dx0 + sx1 - sx0]
    a = pmask[sy0:sy1, sx0:sx1]
    region[:] = region * (1 - a) + np.clip(patch[sy0:sy1, sx0:sx1] * gain, 0, 255) * a
    tmarks = [(ox + mx * s, oy + my * s) for mx, my in marks]
    return tbox, tmarks


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True, help="the original YuNet ONNX, to measure faces")
    ap.add_argument("--faces", required=True)
    ap.add_argument("--face-ids", required=True)
    ap.add_argument("--backgrounds", required=True)
    ap.add_argument("--bg-names", required=True, help="comma list of background file stems")
    ap.add_argument("--count", type=int, required=True)
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    rng = np.random.default_rng(args.seed)
    sources = measure_faces(args.model, args.faces, ids(args.face_ids))
    order = list(sources)
    rng.shuffle(order)
    print(f"{len(sources)} source faces measured", file=sys.stderr)
    bgs = [os.path.join(args.backgrounds, n + ".jpg") for n in args.bg_names.split(",")]

    os.makedirs(os.path.join(args.out, "images"), exist_ok=True)
    os.makedirs(os.path.join(args.out, "tensors"), exist_ok=True)
    kinds = np.array([0] * round(args.count * 0.1) + [2] * round(args.count * 0.1))
    kinds = np.concatenate([kinds, np.ones(args.count - len(kinds), int)])
    rng.shuffle(kinds)
    next_face = 0
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as manifest:
        for n, want in enumerate(kinds):
            bg = bgs[rng.integers(len(bgs))]
            scene = background(rng, bg)
            placed, record = [], []
            for _ in range(int(want)):
                fid = order[next_face % len(order)]
                next_face += 1
                got = paste(rng, scene, sources[fid], placed)
                if got:
                    placed.append(got[0])
                    record.append({"face": f"s{fid:04d}", "box": [round(v, 2) for v in got[0]],
                                   "marks": [[round(x, 2), round(y, 2)] for x, y in got[1]]})
            g = float(np.exp(rng.uniform(np.log(0.35), np.log(1.5))))
            wb = rng.uniform(0.85, 1.15, 3)
            scene = scene * g * wb
            noise = rng.uniform(0, 5)
            scene = scene + rng.normal(0, noise, scene.shape)
            scene = np.clip(scene, 0, 255).astype(np.uint8)
            if rng.random() < 0.25:
                scene = cv2.GaussianBlur(scene, (3, 3), 0)
            q = int(rng.integers(55, 96))
            ok, jpg = cv2.imencode(".jpg", scene, [cv2.IMWRITE_JPEG_QUALITY, q])
            scene = cv2.imdecode(jpg, cv2.IMREAD_COLOR)
            pic = np.zeros((PIC_H, PIC_W, 3), np.uint8)
            pic[:FRAME_H, :FRAME_W] = scene
            name = f"{n:04d}"
            cv2.imwrite(os.path.join(args.out, "images", name + ".png"), pic)
            np.save(os.path.join(args.out, "tensors", name + ".npy"), yc.bgr_tensor(pic))
            manifest.write(json.dumps({
                "name": name, "background": os.path.basename(bg), "faces": record,
                "gain": round(g, 3), "white_balance": [round(v, 3) for v in wb],
                "noise_sigma": round(noise, 2), "jpeg_quality": q}) + "\n")
    print(f"{args.count} pictures in {args.out}; {next_face} face pastes", file=sys.stderr)


if __name__ == "__main__":
    main()
