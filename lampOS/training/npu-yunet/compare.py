#!/usr/bin/env python3
"""Compare quantised YuNet runs with the float ONNX, after the same CPU decode.

For each held-out picture the float cut ONNX runs in onnxruntime; each
quantised model's simulator outputs (twelve NCHW tensors, dequantised to
float32, saved by acuity_run.py as <dir>/<name>.npz) go through the same
decode (yunet_common.decode: the lamp's, score 0.6, NMS 0.3).

Faces are matched one to one, greedily by IoU (highest first, IoU >= 0.5).
Reported per model: faces found by both, missed (float only), extra
(quantised only), box IoU, landmark drift in pixels, score difference, and
each raw output's worst error and SNR against float. The pasted faces'
boxes give each run's own recall as a sanity line.

Usage: compare.py --set DIR --onnx cut.onnx --run int16=DIR --run int8=DIR --out report.json
"""
import argparse
import json
import os
import sys

import cv2
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import yunet_common as yc  # noqa: E402


box_iou, match = yc.box_iou, yc.match


def truth_faces(record):
    return [{"x": f["box"][0], "y": f["box"][1], "w": f["box"][2], "h": f["box"][3]}
            for f in record["faces"]]


def stats(values):
    if not values:
        return None
    v = np.asarray(values, dtype=np.float64)
    return {"mean": float(v.mean()), "median": float(np.median(v)), "p95": float(np.percentile(v, 95)),
            "min": float(v.min()), "max": float(v.max())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", required=True)
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--run", action="append", default=[], help="label=dir of <name>.npz")
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    records = [json.loads(line) for line in open(os.path.join(args.set, "manifest.jsonl"))]
    sess = yc.session(args.onnx)
    name_in = sess.get_inputs()[0].name
    floats, float_faces = {}, {}
    for r in records:
        img = cv2.imread(os.path.join(args.set, "images", r["name"] + ".png"), cv2.IMREAD_COLOR)
        outs = sess.run(yc.OUTPUTS, {name_in: yc.bgr_tensor(img)})
        floats[r["name"]] = outs
        float_faces[r["name"]] = yc.decode(yc.nchw_to_cells(outs))

    def recall(faces_by_name):
        placed = hit = 0
        for r in records:
            t = truth_faces(r)
            placed += len(t)
            hit += len(match(t, faces_by_name[r["name"]]))
        return hit, placed

    report = {"pictures": len(records),
              "placed_faces": sum(len(r["faces"]) for r in records),
              "float": {"faces": sum(len(v) for v in float_faces.values()),
                        "recall_of_placed": recall(float_faces)},
              "runs": {}}

    for spec in args.run:
        label, _, d = spec.partition("=")
        q_faces, ious, drift, drift_max, dscore, signed = {}, [], [], [], [], []
        found = missed = extra = 0
        raw = {o: {"max_abs": 0.0, "sig": 0.0, "err": 0.0} for o in yc.OUTPUTS}
        per_picture = []
        for r in records:
            z = np.load(os.path.join(d, r["name"] + ".npz"))
            outs = [z[o] for o in yc.OUTPUTS]
            for o, fo, qo in zip(yc.OUTPUTS, floats[r["name"]], outs):
                qo = qo.reshape(fo.shape)
                e = qo.astype(np.float64) - fo
                raw[o]["max_abs"] = max(raw[o]["max_abs"], float(np.abs(e).max()))
                raw[o]["sig"] += float((fo.astype(np.float64) ** 2).sum())
                raw[o]["err"] += float((e ** 2).sum())
            faces = yc.decode(yc.nchw_to_cells(outs))
            q_faces[r["name"]] = faces
            ref = float_faces[r["name"]]
            m = match(ref, faces)
            found += len(m)
            missed += len(ref) - len(m)
            extra += len(faces) - len(m)
            for i, j, v in m:
                ious.append(v)
                dd = [float(np.hypot(a[0] - b[0], a[1] - b[1]))
                      for a, b in zip(ref[i]["marks"], faces[j]["marks"])]
                drift += dd
                drift_max.append(max(dd))
                dscore.append(abs(faces[j]["score"] - ref[i]["score"]))
                signed.append(faces[j]["score"] - ref[i]["score"])
            per_picture.append({"name": r["name"], "float": len(ref), "quant": len(faces), "matched": len(m),
                                "float_scores": [round(f["score"], 4) for f in ref],
                                "quant_scores": [round(f["score"], 4) for f in faces]})
        report["runs"][label] = {
            "faces": sum(len(v) for v in q_faces.values()),
            "found": found, "missed": missed, "extra": extra,
            "recall_of_placed": recall(q_faces),
            "box_iou": stats(ious),
            "landmark_drift_px": stats(drift),
            "landmark_drift_worst_point_per_face_px": stats(drift_max),
            "score_abs_diff": stats(dscore),
            "score_signed_mean": float(np.mean(signed)) if signed else None,
            "raw_outputs": {o: {"max_abs_err": v["max_abs"],
                                "snr_db": 10 * np.log10(v["sig"] / max(v["err"], 1e-30))}
                            for o, v in raw.items()},
            "per_picture": per_picture,
        }
    with open(args.out, "w") as f:
        json.dump(report, f, indent=1)

    print(f"held-out: {report['pictures']} pictures, {report['placed_faces']} pasted faces; "
          f"float finds {report['float']['faces']} faces, recall of pasted "
          f"{report['float']['recall_of_placed'][0]}/{report['float']['recall_of_placed'][1]}")
    print("| model | faces | found | missed | extra | IoU mean / min | landmark drift px mean / p95 / max "
          "| score |diff| mean / max |")
    print("|---|---:|---:|---:|---:|---|---|---|")
    for label, v in report["runs"].items():
        iou, lm, sc = v["box_iou"], v["landmark_drift_px"], v["score_abs_diff"]
        print(f"| {label} | {v['faces']} | {v['found']} | {v['missed']} | {v['extra']} | "
              f"{iou['mean']:.4f} / {iou['min']:.4f} | {lm['mean']:.3f} / {lm['p95']:.3f} / {lm['max']:.3f} | "
              f"{sc['mean']:.4f} / {sc['max']:.4f} |")
    for label, v in report["runs"].items():
        print(label, "raw SNR dB:", {o: round(x["snr_db"], 1) for o, x in v["raw_outputs"].items()})


if __name__ == "__main__":
    main()
