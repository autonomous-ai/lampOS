#!/usr/bin/env python3
"""Calibration and held-out inputs for gaze-estimation-adas-0002 on the NPU (convert_gaze_adas.sh), from generated
faces only: the vision evals' data/strangers-big, s0001-s0330 calibrate and s0341-s0410 are held out, as the other
conversions split them. Each face is set in a 1280x960 frame (grey 110, a random place) at two sizes (eyes about 80
and 55 px apart: a desk face and a farther one, both over the eyes' 12-px mesh gate), its light scaled by 0.5-1.15
(a dim room to a bright one), then read as the lamp's face path reads it (lampface.Face: YuNet on the 320 picture,
Face Mesh V2 on the face's crop, the Kabsch head pose) and cut as gaze_adas_common.py cuts the eyes (the Open Model
Zoo demo's eye squares, turned by the head's roll, 60x60 bicubic, B, G, R planes, 0..255).

Writes, under OUT_DIR/{calib,heldout}/ (float32, whole numbers 0..255 for the pictures):
  left/<n>.npy, right/<n>.npy   [1, 3, 60, 60]   left_eye_image (the picture-left eye) and right_eye_image
  head/<n>.npy                  [1, 3, 1, 1]     the face's (yaw, pitch, 0) in degrees (roll 0: the eyes are turned;
                                                 gaze_adas_3in.onnx takes the angles as [1, 3, 1, 1])
  head/<n>r.npy                 [1, 3, 1, 1]     random (yaw in +-45, pitch in +-35, 0): the same eyes with turned
                                                 heads, so the head input's range covers what a desk sees
  eyes/<n>.npy                  [1, 3, 60, 120]  left and right side by side (gaze_adas_eyes.onnx's one input)
  samples_3in.txt               one sample per line: left right head (relative paths), each face twice (own head,
                                random head)
  samples_eyes.txt              one sample per line: eyes (relative path)
and for heldout also float_3in.tsv (sample, the float model's unit gaze x, y, z, its angle to the camera (-z)) and
float_eyes.npy (the eyes graph's 512 features per samples_eyes.txt line) with float_eyes_head.npy (the head angles
fed to the tail for those lines). No picture of a real person is used or written.

Usage: make_gaze_adas_sets.py STRANGERS_DIR MODELS_DIR LAMPFACE_DIR ONNX_DIR OUT_DIR
  MODELS_DIR    face_detection_yunet_2023mar.onnx and face_mesh_v2.onnx (the vision evals' models/)
  LAMPFACE_DIR  the folder holding lampface.py (the vision evals' Python port of the eyes' face path)
  ONNX_DIR      gaze_adas_onnx.py's output (gaze-estimation-adas-0002.onnx, gaze_adas_eyes.onnx)
"""
import math
import os
import sys

import cv2
import numpy as np
import onnxruntime as ort

src, models, lampface_dir, onnx_dir, out = sys.argv[1:6]
sys.path.insert(0, lampface_dir)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lampface import Face  # noqa: E402
from gaze_adas_common import IntelGaze  # noqa: E402

face = Face(models)
# The eye squares' side as the eyes cut them: SCALE times the corners' distance. The default is Intel's demo's 1.8,
# chosen on no data of ours, as gaze_adas_common.py's and the pinned .nb's calibration. SCALE=1.6 makes the sets of a
# measured variant that does not ship: 1.6 read better on lamp-9e5f's re-record of MPIIFaceGaze photos, which are
# non-commercial (CC BY-NC-SA 4.0), so it is not a setting a sold lamp may take from them (README, "Eye squares").
SCALE = float(os.environ.get('SCALE', '1.8'))
gaze = IntelGaze(os.path.join(onnx_dir, 'gaze-estimation-adas-0002.onnx'), scale=SCALE)
eyes_net = ort.InferenceSession(os.path.join(onnx_dir, 'gaze_adas_eyes.onnx'), providers=['CPUExecutionProvider'])
rng = np.random.default_rng(20261216)
SIZES = (('a', 420), ('b', 290))


def frame_with(img_bgr, side, gain):
    f = np.full((960, 1280, 3), 110, np.uint8)
    x0, y0 = rng.integers(200, 1280 - side - 200), rng.integers(100, 960 - side - 100)
    f[y0:y0 + side, x0:x0 + side] = cv2.resize(img_bgr, (side, side), interpolation=cv2.INTER_AREA)
    return np.clip(f.astype(np.float32) * gain, 0, 255).round().astype(np.uint8)


for split, ids in (('calib', range(1, 331)), ('heldout', range(341, 411))):
    d = os.path.join(out, split)
    for sub in ('left', 'right', 'head', 'eyes'):
        os.makedirs(os.path.join(d, sub), exist_ok=True)
    lines3, linese, floats, feats, feat_heads = [], [], [], [], []
    missed = 0
    for i in ids:
        img = cv2.imread(os.path.join(src, f's{i:04d}.jpg'))
        if img is None:
            continue
        for tag, side in SIZES:
            frame = frame_with(img, side, float(rng.uniform(0.5, 1.15)))
            rgb = np.ascontiguousarray(frame[:, :, ::-1])
            got = gaze.inputs(rgb, face.read(rgb))
            rand = np.array([[rng.uniform(-45, 45), rng.uniform(-35, 35), 0.0]], np.float32)
            if got is None:
                missed += 1
                continue
            feed, roll, _ = got
            n = f's{i:04d}{tag}'
            np.save(os.path.join(d, 'left', n + '.npy'), feed['left_eye_image'])
            np.save(os.path.join(d, 'right', n + '.npy'), feed['right_eye_image'])
            np.save(os.path.join(d, 'head', n + '.npy'), feed['head_pose_angles'].reshape(1, 3, 1, 1))
            np.save(os.path.join(d, 'head', n + 'r.npy'), rand.reshape(1, 3, 1, 1))
            eyes = np.concatenate([feed['left_eye_image'], feed['right_eye_image']], 3)
            np.save(os.path.join(d, 'eyes', n + '.npy'), eyes)
            lines3 += [f'left/{n}.npy right/{n}.npy head/{n}.npy\n', f'left/{n}.npy right/{n}.npy head/{n}r.npy\n']
            linese.append(f'eyes/{n}.npy\n')
            if split == 'heldout':
                for hn, h in ((n, feed['head_pose_angles']), (n + 'r', rand)):
                    v = gaze.sess.run(None, dict(feed, head_pose_angles=h))[0][0].astype(np.float64)
                    v /= np.linalg.norm(v)
                    floats.append(f'{hn}\t{v[0]:.7f}\t{v[1]:.7f}\t{v[2]:.7f}\t{math.degrees(math.acos(-v[2])):.4f}\n')
                feats.append(eyes_net.run(None, {'eyes': eyes})[0].reshape(-1))
                feat_heads.append(feed['head_pose_angles'].reshape(-1))
    open(os.path.join(d, 'samples_3in.txt'), 'w').writelines(lines3)
    open(os.path.join(d, 'samples_eyes.txt'), 'w').writelines(linese)
    if split == 'heldout':
        open(os.path.join(d, 'float_3in.tsv'), 'w').writelines(floats)
        np.save(os.path.join(d, 'float_eyes.npy'), np.array(feats, np.float32))
        np.save(os.path.join(d, 'float_eyes_head.npy'), np.array(feat_heads, np.float32))
    print(split, len(linese), 'faces read,', len(lines3), '3-input samples,', missed, 'not read')
