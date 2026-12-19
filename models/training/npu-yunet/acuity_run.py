#!/usr/bin/env python3
"""Turn `pegasus inference` dumps into one .npz per picture for compare.py.

pegasus writes, per iteration i, each output as text floats (dequantised)
`iter_<i>_attach_<name>_out0_<k>_out0_<shape>.tensor` and the input as
`iter_<i>_input_<n>_out0_<shape>.tensor`. Iteration i is line i of the
dataset list. The input dump is checked against the picture's own .npy, so a
reordered or channel-swapped feed is caught.

Usage: acuity_run.py <inference dir> <dataset.txt> <host prefix for /work> <out dir>
       [--outputs a,b] [--input-scale S] [--input-mean M]
"""
import glob
import os
import re
import sys

import numpy as np

OUTPUTS = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
           "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]


def read(path):
    shape = [int(v) for v in re.search(r"_out0_([0-9_]+)\.tensor$", path).group(1).split("_")]
    return np.fromfile(path, dtype=np.float32, sep=" ").reshape(shape)


def main():
    """Options after the four paths: `--outputs a,b` (default YuNet's
    twelve) and `--input-scale S` (the input dump is the picture's .npy
    times S, the input meta's scale: 1/255 for the mesh). `--input-mean`
    and `--input-scale` take one value or three, per channel (R, G, B), as
    HSEmotion's ImageNet normalisation needs."""
    global OUTPUTS
    args = sys.argv[1:]
    inf, dataset, prefix, out = args[:4]
    scale, mean = 1.0, 0.0
    rest = args[4:]

    def per_channel(value):
        # One number, or three (per channel, R, G, B: the planes' axis 1).
        vals = [float(v) for v in value.split(",")]
        return vals[0] if len(vals) == 1 else np.array(vals).reshape(1, -1, 1, 1)

    while rest:
        flag, value, rest = rest[0], rest[1], rest[2:]
        if flag == "--outputs":
            OUTPUTS = value.split(",")
        elif flag == "--input-scale":
            scale = per_channel(value)
        elif flag == "--input-mean":
            mean = per_channel(value)
        else:
            sys.exit(f"unknown {flag}")
    os.makedirs(out, exist_ok=True)
    lines = [l.strip() for l in open(dataset) if l.strip()]
    worst_input = 0.0
    for i, line in enumerate(lines):
        arrays = {}
        for name in OUTPUTS:
            hits = [p for p in glob.glob(os.path.join(inf, f"iter_{i}_attach_{name}_out0_*.tensor"))
                    if not p.endswith(".qnt.tensor")]
            if len(hits) != 1:
                sys.exit(f"iteration {i}: {len(hits)} dumps for {name}")
            arrays[name] = read(hits[0])
        inputs = [p for p in glob.glob(os.path.join(inf, f"iter_{i}_input_*.tensor"))
                  if not p.endswith(".qnt.tensor")]
        if inputs:
            fed = read(inputs[0])
            want = (np.load(line.replace("/work", prefix, 1)).reshape(fed.shape) - mean) * scale
            worst_input = max(worst_input, float((np.abs(fed - want) / scale).max()))
        stem = os.path.splitext(os.path.basename(line))[0]
        np.savez(os.path.join(out, stem + ".npz"), **arrays)
    print(f"{len(lines)} pictures; worst input difference from the .npy fed: {worst_input:g}")
    # One count of the coarsest input step used here (int8 dynamic fixed
    # point keeps 0..255 at fl -1, a step of 2) rounds by 1 at most; a
    # reordered or channel-swapped feed differs by tens.
    if worst_input > 1.01:
        sys.exit("the inputs pegasus ran are not the pictures listed")


if __name__ == "__main__":
    main()
