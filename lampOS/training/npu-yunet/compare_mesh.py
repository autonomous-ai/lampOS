#!/usr/bin/env python3
"""Compare quantised Face Mesh V2 runs with the float model on the same crops.

The float reference is the cut ONNX in onnxruntime on each crop's own floats
(`float/<name>.npy`, what the CPU's mesh is given); a quantised run is given
the crop's bytes (`bytes/<name>.npy`, what the NPU is given), so the rounding
of the input is part of what is compared. A run's landmarks are
`<dir>/<name>.npz` (`landmarks`, 1434 numbers: 478 points' x, y, z in the
crop's 256 pixels).

Reported per run:
- landmark error: each point's x-y distance from float's, in the crop's
  pixels: mean, p95, max, and the mean of each crop's worst point;
- mouth openness (`mouth_open`, the speaking read's input): |difference| mean,
  p95 and max, and how many crops differ by half the speaking bar (0.0075)
  or more;
- the same by the face's eye distance in the picture (the product meshes
  from the 320-wide picture).

Usage: compare_mesh.py --set DIR --onnx cut.onnx --run label=DIR ... --out report.json
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mesh_common as mc  # noqa: E402

HALF_BAR = 0.0075


def stats(values):
    v = np.asarray(values, dtype=np.float64)
    if v.size == 0:
        return None
    return {"mean": float(v.mean()), "p95": float(np.percentile(v, 95)), "max": float(v.max())}


def errors(ref, got):
    a = np.asarray(ref, np.float64).reshape(mc.POINTS, 3)
    b = np.asarray(got, np.float64).reshape(mc.POINTS, 3)
    return np.hypot(a[:, 0] - b[:, 0], a[:, 1] - b[:, 1])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", required=True)
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--run", action="append", default=[])
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    records = [json.loads(line) for line in open(os.path.join(args.set, "manifest.jsonl"))]
    sess = mc.session(args.onnx)
    floats = {}
    for r in records:
        crop = np.load(os.path.join(args.set, "float", r["name"] + ".npy"))
        floats[r["name"]] = mc.landmarks(sess, crop.reshape(3, mc.SIDE, mc.SIDE).transpose(1, 2, 0))
    report = {"crops": len(records), "runs": {}}
    print(f"{len(records)} crops; eye distance in the picture px: "
          f"{min(r['eye_px'] for r in records):.0f}..{max(r['eye_px'] for r in records):.0f}")
    print("| run | landmark px mean / p95 / max | worst point per crop mean | mouth_open diff mean / p95 / max | crops >= 0.0075 |")
    print("|---|---|---|---|---|")
    for spec in args.run:
        label, _, d = spec.partition("=")
        points, worst, mouth, over = [], [], [], 0
        by_size = {}
        for r in records:
            got = np.load(os.path.join(d, r["name"] + ".npz"))["landmarks"].reshape(-1)
            e = errors(floats[r["name"]], got)
            points.extend(e.tolist())
            worst.append(float(e.max()))
            fo, qo = mc.mouth_open(floats[r["name"]]), mc.mouth_open(got)
            diff = abs(fo - qo) if fo is not None and qo is not None else float("nan")
            mouth.append(diff)
            over += int(diff >= HALF_BAR)
            size = "eyes < 16 px" if r["eye_px"] < 16 else ("eyes 16-24 px" if r["eye_px"] < 24 else "eyes >= 24 px")
            by_size.setdefault(size, {"points": [], "mouth": []})
            by_size[size]["points"].extend(e.tolist())
            by_size[size]["mouth"].append(diff)
        ps, ws, ms = stats(points), stats(worst), stats(mouth)
        report["runs"][label] = {
            "landmark_px": ps, "worst_point_per_crop_px": ws, "mouth_open_abs_diff": ms,
            "crops_mouth_diff_at_least_half_bar": over,
            "by_eye_distance": {k: {"crops": len(v["mouth"]), "landmark_px": stats(v["points"]),
                                    "mouth_open_abs_diff": stats(v["mouth"])} for k, v in by_size.items()},
        }
        print(f"| {label} | {ps['mean']:.3f} / {ps['p95']:.3f} / {ps['max']:.3f} | {ws['mean']:.3f} | "
              f"{ms['mean']:.5f} / {ms['p95']:.5f} / {ms['max']:.5f} | {over} of {len(records)} |")
        for k, v in sorted(report["runs"][label]["by_eye_distance"].items()):
            print(f"|   {k} ({v['crops']}) | {v['landmark_px']['mean']:.3f} / {v['landmark_px']['p95']:.3f} / "
                  f"{v['landmark_px']['max']:.3f} | | {v['mouth_open_abs_diff']['mean']:.5f} / "
                  f"{v['mouth_open_abs_diff']['p95']:.5f} / {v['mouth_open_abs_diff']['max']:.5f} | |")
    with open(args.out, "w") as f:
        json.dump(report, f, indent=1)


if __name__ == "__main__":
    main()
