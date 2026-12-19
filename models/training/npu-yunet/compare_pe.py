#!/usr/bin/env python3
"""Perception Encoder Core S16's image tower on the NPU against float, on the held-out Charades frames (the activity
read, #10814): the float ONNX (onnxruntime, the cut graph) on each frame's (bytes / 255 - 0.5) / 0.5, against each
quantised run's embeddings (`pegasus inference` dumps, or the .nb on Vivante's simulator), collected as <name>.npz
with `image_embeds` [1, 384].

For each run: cosine similarity with float's, per frame (p1, p5, p50, min); and the activity head's read of each
segment (the mean of its frames' embeddings of length one, made of length one, W x + b, the largest class), as a
share of segments that read as float reads them, and per goal against the segment's label.

Usage: compare_pe.py --set DIR --frames heldout.tsv --head HEAD.json --onnx CUT.onnx --run "LABEL=NPZ_DIR" ...
       --out report.json
"""
import argparse
import collections
import glob
import json
import os

import numpy as np
import onnxruntime as ort


def unit(v):
    return v / np.linalg.norm(v)


def float_embeds(onnx_path, set_dir, names):
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    s = ort.InferenceSession(onnx_path, opts, providers=["CPUExecutionProvider"])
    name = s.get_inputs()[0].name
    out = {}
    for n in names:
        u8 = np.load(os.path.join(set_dir, n + ".npy"))
        x = ((u8.astype(np.float32) / 255.0 - 0.5) / 0.5).transpose(2, 0, 1)[None]
        out[n] = s.run(None, {name: x})[0].reshape(-1)
    return out


def reads(segments, emb, head):
    w, b, classes = np.array(head["weights"]), np.array(head["bias"]), head["classes"]
    return {v: classes[int(np.argmax(w @ unit(np.mean([unit(emb[n]) for n in f], 0)) + b))]
            for v, f in segments.items()}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", required=True)
    ap.add_argument("--frames", required=True)
    ap.add_argument("--head", required=True)
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--run", action="append", default=[])
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    head = json.load(open(a.head))
    rows = [line.rstrip("\n").split("\t") for line in open(a.frames)][1:]
    segments, truth = collections.OrderedDict(), {}
    for name, video, goal, _ in rows:
        segments.setdefault(video, []).append(name)
        truth[video] = goal
    names = [r[0] for r in rows]
    ref = float_embeds(a.onnx, a.set, names)
    fsaid = reads(segments, ref, head)
    right = lambda said: sum(said[v] == truth[v] for v in said)
    report = {"frames": len(names), "segments": len(segments), "runs": {"float": {"right": right(fsaid)}}}
    print("Held-out Charades segments: %d (%d frames)\n" % (len(segments), len(names)))
    print("| run | frames | cosine with float p1 / p5 / p50 / min | segments whole | read = float | read right |")
    print("|---|---|---|---|---|---|")
    print("| float ONNX | %d | - | %d | - | %d/%d |" % (len(names), len(segments), right(fsaid), len(segments)))
    for spec in a.run:
        label, _, d = spec.partition("=")
        got = {}
        for p in glob.glob(os.path.join(d, "*.npz")):
            n = os.path.basename(p)[:-4]
            if n in ref:
                got[n] = np.load(p)["image_embeds"].reshape(-1)
        if not got:
            print("| %s | 0 | | | | |" % label)
            continue
        cos = np.array([float(unit(got[n]) @ unit(ref[n])) for n in got])
        whole = collections.OrderedDict((v, f) for v, f in segments.items() if all(n in got for n in f))
        said = reads(whole, got, head)
        same = sum(said[v] == fsaid[v] for v in whole)
        report["runs"][label] = {"frames": len(got), "cosine": {
            "p1": float(np.percentile(cos, 1)), "p5": float(np.percentile(cos, 5)),
            "p50": float(np.percentile(cos, 50)), "min": float(cos.min())},
            "segments": len(whole), "same_as_float": same, "right": right(said)}
        print("| %s | %d | %.4f / %.4f / %.4f / %.4f | %d | %d/%d | %d/%d |" % (
            label, len(got), np.percentile(cos, 1), np.percentile(cos, 5), np.percentile(cos, 50), cos.min(),
            len(whole), same, len(whole), right(said), len(whole)))
    json.dump(report, open(a.out, "w"), indent=1)


if __name__ == "__main__":
    main()
