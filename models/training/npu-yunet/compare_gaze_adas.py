#!/usr/bin/env python3
"""Compares a quantised gaze-estimation-adas-0002's held-out outputs (ACUITY's simulation, or the .nb's on the NPU
simulator or a lamp) with the float model's, as make_gaze_adas_sets.py wrote them. Needs numpy only.

  one   SIM.npy [N, 3]: gaze_vector per heldout/samples_one.txt line, against heldout/float_one.tsv
        (make_gaze_adas_one_set.py);
  3in   SIM.npy [N, 3]: gaze_vector per heldout/samples_3in.txt line, against heldout/float_3in.tsv;
  eyes  SIM.npy [N, 512]: eye_features per heldout/samples_eyes.txt line, against heldout/float_eyes.npy; then the
        CPU tail (gaze_adas_tail.npz) on both with the faces' own head angles (float_eyes_head.npy).

Prints the angle between the quantised and float gaze (p50, p95, max, degrees), how far the angle to the camera
moved, and how many samples crossed the 15-degree looking line. Usage:
  compare_gaze_adas.py one|3in|eyes SIM.npy HELDOUT_DIR [TAIL.npz]
"""
import math
import os
import sys

import numpy as np

kind, sim_path, held = sys.argv[1:4]
sim = np.load(sim_path).astype(np.float64)


def tail(feat, hp, t):
    x = np.concatenate([feat.reshape(-1), hp.reshape(-1)])
    x = np.maximum(t['fc1'] @ x + t['b1'], 0)
    x = np.maximum(t['fc2'] @ x + t['b2'], 0)
    x = x * t['bn_scale'] + t['bn_shift']
    return t['fc3'] @ x + t['b3']


if kind in ('3in', 'one'):
    rows = [l.split('\t') for l in open(os.path.join(held, f'float_{kind}.tsv'))]
    ref = np.array([[float(v) for v in r[1:4]] for r in rows])
    got = sim.reshape(len(sim), -1)[:, :3]
elif kind == 'eyes':
    t = {k: v.astype(np.float64) for k, v in np.load(sys.argv[4]).items()}
    feats = np.load(os.path.join(held, 'float_eyes.npy')).astype(np.float64)
    heads = np.load(os.path.join(held, 'float_eyes_head.npy')).astype(np.float64)
    sim = sim.reshape(len(sim), -1)
    d = np.abs(sim - feats)
    print(f'eye_features: max |q - float| {d.max():.4g}, mean {d.mean():.4g} (float range {feats.min():.3g}..{feats.max():.3g})')
    ref = np.array([tail(f, h, t) for f, h in zip(feats, heads)])
    got = np.array([tail(f, h, t) for f, h in zip(sim, heads)])
else:
    sys.exit('kind: one, 3in or eyes')
if len(got) != len(ref):
    sys.exit(f'{len(got)} simulated outputs for {len(ref)} float ones')
ref /= np.linalg.norm(ref, axis=1, keepdims=True); got /= np.linalg.norm(got, axis=1, keepdims=True)
err = np.degrees(np.arccos(np.clip((ref * got).sum(1), -1, 1)))
cam_r = np.degrees(np.arccos(np.clip(-ref[:, 2], -1, 1))); cam_g = np.degrees(np.arccos(np.clip(-got[:, 2], -1, 1)))
flips = int(((cam_r <= 15) != (cam_g <= 15)).sum())
print(f'{kind}, {len(err)} held-out samples: gaze angle to float p50 {np.percentile(err, 50):.3f}, p95 '
      f'{np.percentile(err, 95):.3f}, max {err.max():.3f} deg; angle to the camera moved p95 '
      f'{np.percentile(np.abs(cam_g - cam_r), 95):.3f} deg; crossed the 15-degree line {flips}')
