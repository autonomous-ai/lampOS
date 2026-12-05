#!/usr/bin/env python3
"""SFace's NPU prints against the CPU's on the generated held-out crops:
same-crop cosine, likeness to kept prints and identity-bar flips.

Kept prints: for each generated identity (s0341-s0410), the float prints of
its enrolment-like "kept" crops (make_print_sets.sh). Checks: every
held-out crop (plain, with glasses, hard, hard with glasses), compared with
every identity's kept prints, so both the same person and strangers are
judged at each bar.

Each --run is "label=DIR" of .npz files (ACUITY's or Vivante's simulator,
fc1 per crop), "label=float-bytes" (the float model on the rounded u8
crop: the input path alone) or "label=float-flN" (the float model on the
crop in int16 fixed point at fl N: an int16 input path alone).

Usage: compare_print.py --sets DIR --onnx face_recognition_sface_2021dec.onnx
       --run label=DIR ... [--out report.json]
"""
import argparse
import glob
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import print_metrics as pm  # noqa: E402
import sface_common as sc  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sets", required=True)
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--run", action="append", required=True)
    ap.add_argument("--out")
    args = ap.parse_args()
    sess = sc.session(args.onnx)

    def load(s):
        return [json.loads(line) for line in open(os.path.join(args.sets, s, "manifest.jsonl"))]

    kept = {}
    for m in load("kept"):
        p = sc.print_of(sess, np.load(os.path.join(args.sets, "kept", "float", m["name"] + ".npy")))
        kept.setdefault(m["identity"], []).append(p)
    # At most five prints a person, as the eyes keep (who::MOST_PRINTS).
    kept = {k: v[:5] for k, v in kept.items()}
    held = load("heldout")
    cpu = {m["name"]: sc.print_of(sess, np.load(os.path.join(args.sets, "heldout", "float", m["name"] + ".npy")))
           for m in held}
    report, md = {}, [f"Kept prints: {sum(map(len, kept.values()))} of {len(kept)} generated people; "
                      f"checks: {len(held)} held-out crops against every person.", ""]
    for spec in args.run:
        label, _, src = spec.partition("=")
        rows = []
        for m in held:
            if src == "float-bytes":
                npu = sc.print_of(sess, np.load(os.path.join(args.sets, "heldout", "bytes", m["name"] + ".npy")))
            elif src.startswith("float-fl"):
                # The crop as int16 fixed point at that fl, 0..255 (fl 7: steps of 1/128).
                fl = int(src[len("float-fl"):])
                x = np.load(os.path.join(args.sets, "heldout", "float", m["name"] + ".npy"))
                npu = sc.print_of(sess, np.round(x * 2.0 ** fl) / 2.0 ** fl)
            else:
                hits = glob.glob(os.path.join(src, m["name"] + ".npz"))
                if not hits:
                    continue
                z = np.load(hits[0])
                npu = sc.unit(z[z.files[0]])
            rows.append({"name": m["name"], "set": m["set"], "eye_px": m["eye_px"], "cpu": cpu[m["name"]],
                         "npu": npu, "people": kept})
        summary, flips = pm.agreement(rows)
        by_set = {}
        for s in sorted({r["set"] for r in rows}):
            by_set[s] = pm.agreement([r for r in rows if r["set"] == s])[0]
        report[label] = {"all": summary, "by_set": by_set, "flips": flips}
        md += pm.lines(f"{label}", summary, flips)
        md.append("| set | checks | same-crop p5 | min | Δ person p99 | Δ max | flips |")
        md.append("|---|---|---|---|---|---|---|")
        for s, b in by_set.items():
            md.append(f"| {s} | {b['checks']} | {b['same_crop_cosine']['p5']:.4f} | {b['same_crop_cosine']['min']:.4f} | "
                      f"{b['likeness_delta_per_person']['p99']:.4f} | {b['likeness_delta_per_person']['max']:.4f} | {b['flips']} |")
        md.append("")
    print("\n".join(md))
    if args.out:
        json.dump(report, open(args.out, "w"), indent=1)


if __name__ == "__main__":
    main()
