#!/usr/bin/env python3
"""HSEmotion's expression model on the NPU against float, on the held-out
RAF-DB faces: the float ONNX (onnxruntime, the cut graph at that side, equal
to the original) on each face's bytes normalised as small_model.py does,
against each quantised run's logits (`pegasus inference` dumps, or the
.nb on Vivante's simulator), collected as <name>.npz with `output` [1, 8].

For each run: the share of faces whose top class equals float's, the
logits' largest difference, and per goal class n/N right (the dataset
label's goal against the read's goal, as small_model.py's table: happiness
= happy, sadness = sad, anger, contempt, disgust, fear = stressed, neutral
and surprise = none), with the share of named reads that are wrong. Faces a
run lacks (the simulator ran a subset) are left out of that run's row, and
float's row on the same faces is printed beside it.

Usage: compare_expression.py --set DIR --labels heldout.tsv --onnx CUT.onnx --side S
       --run "LABEL=NPZ_DIR" ... --out report.json
  --set DIR: the held-out faces, <name>.npy u8 [S, S, 3] (make_expression_set.py)
"""
import argparse
import collections
import glob
import json
import os

import numpy as np
import onnxruntime as ort

CLASSES = ["anger", "contempt", "disgust", "fear", "happiness", "neutral", "sadness", "surprise"]
GOAL = {"happiness": "happy", "sadness": "sad", "anger": "stressed", "contempt": "stressed",
        "disgust": "stressed", "fear": "stressed", "neutral": "none", "surprise": "none"}
GOALS = ["happy", "sad", "stressed", "none"]
MEAN = np.array([0.485, 0.456, 0.406], np.float32)
STD = np.array([0.229, 0.224, 0.225], np.float32)


def float_logits(onnx_path, set_dir, names):
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    s = ort.InferenceSession(onnx_path, opts, providers=["CPUExecutionProvider"])
    name = s.get_inputs()[0].name
    out = {}
    for n in names:
        u8 = np.load(os.path.join(set_dir, n + ".npy"))
        x = ((u8.astype(np.float32) / 255.0 - MEAN) / STD).transpose(2, 0, 1)[None]
        out[n] = s.run(None, {name: x})[0].reshape(-1)
    return out


def scores(names, labels, logits):
    right, total = collections.Counter(), collections.Counter()
    named = wrong = 0
    for n in names:
        truth = GOAL[labels[n]]
        said = GOAL[CLASSES[int(np.argmax(logits[n]))]]
        total[truth] += 1
        right[truth] += truth == said
        if said != "none":
            named += 1
            wrong += truth != said
    return {g: [right[g], total[g]] for g in GOALS}, [wrong, named]


def cell(rn):
    r, n = rn
    return f"{r}/{n} {100.0 * r / n:.1f}%" if n else "-"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", required=True)
    ap.add_argument("--labels", required=True)
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--side", type=int, required=True)
    ap.add_argument("--run", action="append", default=[])
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    rows = [line.rstrip("\n").split("\t") for line in open(args.labels)][1:]
    labels = {r[0]: r[2] for r in rows}
    names = [r[0] for r in rows if os.path.exists(os.path.join(args.set, r[0] + ".npy"))]
    ref = float_logits(args.onnx, args.set, names)
    report = {"side": args.side, "faces": len(names), "runs": {}}
    print(f"Held-out RAF-DB test faces at desk size (66 px, enlarged to {args.side}): {len(names)}\n")
    print("| run | faces | top class = float | logit max diff (p99 / max) | happy | sad | stressed | none | wrong when named |")
    print("|---|---|---|---|---|---|---|---|---|")
    goals, wrong = scores(names, labels, ref)
    report["runs"]["float"] = {"faces": len(names), "goals": goals, "wrong_when_named": wrong}
    print(f"| float ONNX | {len(names)} | - | - | " + " | ".join(cell(goals[g]) for g in GOALS) + f" | {cell(wrong)} |")
    for spec in args.run:
        label, _, d = spec.partition("=")
        got = {}
        for p in glob.glob(os.path.join(d, "*.npz")):
            n = os.path.basename(p)[:-4]
            if n in ref:
                got[n] = np.load(p)["output"].reshape(-1)
        have = [n for n in names if n in got]
        if not have:
            print(f"| {label} | 0 | | | | | | | |")
            continue
        same = sum(int(np.argmax(got[n]) == np.argmax(ref[n])) for n in have)
        diffs = np.array([float(np.abs(got[n] - ref[n]).max()) for n in have])
        goals, wrong = scores(have, labels, got)
        fgoals, fwrong = scores(have, labels, ref)
        report["runs"][label] = {"faces": len(have), "top_equals_float": [same, len(have)],
                                 "logit_diff_p99": float(np.percentile(diffs, 99)), "logit_diff_max": float(diffs.max()),
                                 "goals": goals, "wrong_when_named": wrong,
                                 "float_on_same_faces": {"goals": fgoals, "wrong_when_named": fwrong}}
        print(f"| {label} | {len(have)} | {same}/{len(have)} {100.0 * same / len(have):.1f}% | "
              f"{np.percentile(diffs, 99):.3f} / {diffs.max():.3f} | "
              + " | ".join(cell(goals[g]) for g in GOALS) + f" | {cell(wrong)} |")
        if len(have) < len(names):
            print(f"| float, the same {len(have)} | {len(have)} | - | - | "
                  + " | ".join(cell(fgoals[g]) for g in GOALS) + f" | {cell(fwrong)} |")
    with open(args.out, "w") as f:
        json.dump(report, f, indent=1)


if __name__ == "__main__":
    main()
