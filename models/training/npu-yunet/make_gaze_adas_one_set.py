#!/usr/bin/env python3
"""The `one` graph's inputs (gaze_adas_one.onnx, gaze_adas_onnx.py) from the sets make_gaze_adas_sets.py wrote, for
convert_gaze_adas.sh's `one` variant: for each sample of <sets>/{calib,heldout}/samples_eyes.txt, `eyes_head`
[1, 3, 60, 121] float32: its `eyes` planes in columns 0-119 and, in column 120's top row, its head angles (head/,
whole degrees plus 128, B yaw, G pitch, R roll; 0 elsewhere in that column), written to <sets>/<set>/one/ with
samples_one.txt; and for the held-out set, the float graph's gaze vector for each (heldout/float_one.tsv), which
compare_gaze_adas.py checks the quantised graph against. Generated faces only, as the sets it reads. Needs numpy and
onnxruntime. Usage: make_gaze_adas_one_set.py SETS_DIR GAZE_ADAS_ONE_ONNX"""
import os
import sys

import numpy as np
import onnxruntime as ort

sets, onnx_path = sys.argv[1:3]
sess = ort.InferenceSession(onnx_path, providers=['CPUExecutionProvider'])
for s in ('calib', 'heldout'):
    d = os.path.join(sets, s)
    os.makedirs(os.path.join(d, 'one'), exist_ok=True)
    names = [l.split()[0].split('/', 1)[1] for l in open(os.path.join(d, 'samples_eyes.txt')) if l.strip()]
    rows = []
    with open(os.path.join(d, 'samples_one.txt'), 'w') as listing:
        for name in names:
            eyes = np.load(os.path.join(d, 'eyes', name)).astype(np.float32)
            head = np.load(os.path.join(d, 'head', name)).astype(np.float32).reshape(-1)
            x = np.zeros((1, 3, 60, 121), np.float32)
            x[:, :, :, :120] = eyes
            x[0, :, 0, 120] = np.clip(np.round(head) + 128, 0, 255)
            np.save(os.path.join(d, 'one', name), x)
            listing.write(f'one/{name}\n')
            if s == 'heldout':
                g = sess.run(None, {'eyes_head': x})[0].reshape(-1)
                rows.append(f'{name}\t{g[0]:.9g}\t{g[1]:.9g}\t{g[2]:.9g}')
    if rows:
        open(os.path.join(d, 'float_one.tsv'), 'w').write('\n'.join(rows) + '\n')
    print(s, len(names), 'samples')
