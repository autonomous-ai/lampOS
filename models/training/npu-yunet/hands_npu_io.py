#!/usr/bin/env python3
"""Inputs for, and the tensor description of, the palm and hand .nb files.

prep: make_hands_set.py's u8 inputs (<set dir>/<name>.npy, [S, S, 3], RGB
      interleaved) as ACUITY's inputs, float32 .npy [1, 3, S, S] of whole
      numbers 0..255 (<out>/bytes/<name>.npy, listed in <out>.txt with the
      container's /work prefix), and as the .nb's raw input for Vivante's
      simulator, the same bytes as they are (<out>/dat/<name>.dat).
meta: the .nb's input and outputs as JSON (shapes, dtypes, quantisation,
      byte sizes, layouts), from its nbg_meta.json.

Usage:
  hands_npu_io.py prep <set dir> <out dir> <container path of out dir>
  hands_npu_io.py meta palm|hand <nbg_meta.json> <network_binary.nb> <out.json>
"""
import glob
import hashlib
import json
import os
import sys

import numpy as np

LAYOUT_IN = {
    "palm": ("interleaved NHWC bytes, R, G, B, 192 x 192: the picture (or the person's region) "
             "letterboxed on black to 192 as hands.py's Palms makes it, each value as it is (0..255); "
             "the model's own 1/255 is inside (a pre-process node)"),
    "hand": ("interleaved NHWC bytes, R, G, B, 224 x 224: the palm's rotated crop resized to 224 "
             "(INTER_AREA) as hands.py's Landmarks makes it, each value as it is (0..255); the "
             "model's own 1/255 is inside (a pre-process node)"),
}
LAYOUT_OUT = {
    "regressors": ("[1, 2016, 18]: anchor by anchor (hands.py's order: stride 8's 24 x 24 cells x 2, then "
                   "stride 16's 12 x 12 cells x 6, row by row), its box cx, cy, w, h then 7 keypoints' x, y, "
                   "in 192-px units, relative to the anchor centre; the original ONNX's `Identity`"),
    "scores": "[1, 2016, 1]: each anchor's score logit (sigmoid gives the score); the original ONNX's `Identity_1`",
    "box_8": ("NCHW [1, 36, 24, 24], stride 8, 2 anchors a cell: anchor (y * 24 + x) * 2 + a "
              "(0..1151) has its 18 regressors at channels a * 18 .. a * 18 + 17 of cell (y, x): "
              "box cx, cy, w, h then 7 keypoints' x, y, in 192-px units, relative to the anchor "
              "centre ((x + 0.5) / 24, (y + 0.5) / 24)"),
    "box_16": ("NCHW [1, 108, 12, 12], stride 16, 6 anchors a cell: anchor 1152 + (y * 12 + x) * 6 + a "
               "has its 18 regressors at channels a * 18 .. a * 18 + 17 of cell (y, x), as box_8"),
    "score_8": "NCHW [1, 2, 24, 24]: anchor (y * 24 + x) * 2 + a's score at channel a of cell (y, x)",
    "score_16": "NCHW [1, 6, 12, 12]: anchor 1152 + (y * 12 + x) * 6 + a's score at channel a of cell (y, x)",
    "landmarks": "[1, 63]: 21 points' x, y, z, point by point, in the crop's 224 px (z relative, same scale)",
    "presence": "[1, 1]: hand presence, a probability (the model's Sigmoid is inside)",
    "handedness": "[1, 1]: handedness, a probability (the model's Sigmoid is inside)",
}
DTYPES = {"i16": np.int16, "u8": np.uint8, "i8": np.int8, "uint8": np.uint8, "int16": np.int16}


def prep(set_dir, out, prefix):
    os.makedirs(os.path.join(out, "bytes"), exist_ok=True)
    os.makedirs(os.path.join(out, "dat"), exist_ok=True)
    names = sorted(os.path.basename(p)[:-4] for p in glob.glob(os.path.join(set_dir, "*.npy")))
    with open(out.rstrip("/") + ".txt", "w") as lst:
        for name in names:
            u8 = np.load(os.path.join(set_dir, name + ".npy"))
            assert u8.dtype == np.uint8 and u8.ndim == 3 and u8.shape[2] == 3, (name, u8.shape)
            np.save(os.path.join(out, "bytes", name + ".npy"),
                    u8.transpose(2, 0, 1)[None].astype(np.float32))
            u8.tofile(os.path.join(out, "dat", name + ".dat"))
            lst.write(f"{prefix.rstrip('/')}/bytes/{name}.npy\n")
    print(f"{len(names)} inputs from {set_dir}")


def describe(kind, meta_path, nb, out):
    meta = json.load(open(meta_path))
    blob = open(nb, "rb").read()

    def port(name, p, layout):
        q = p.get("quantize", {})
        dt = q.get("qtype", p.get("dtype", "float32"))
        d = {"name": name, "acuity_name": p["name"], "shape": p["shape"],
             "viplite_sizes_innermost_first": list(reversed(p["shape"])),
             "dtype": {"i16": "int16", "u8": "uint8", "i8": "int8"}.get(dt, dt),
             "bytes": int(np.prod(p["shape"])) * np.dtype(DTYPES.get(dt, np.float32)).itemsize}
        if p.get("quantizer") == "dynamic_fixed_point":
            d["quantisation"] = {"kind": "dynamic_fixed_point", "fl": q["fl"], "real": f"q / 2^{q['fl']}"}
        elif p.get("quantizer") == "asymmetric_affine":
            d["quantisation"] = {"kind": "asymmetric_affine_per_tensor", "scale": q["scale"],
                                 "zero_point": q["zero_point"],
                                 "real": f"(q - {q['zero_point']}) * {q['scale']!r}"}
        else:
            d["quantisation"] = {"kind": "none (raw bytes)"}
        if "min_value" in q:
            d["calibrated_range"] = [q["min_value"], q["max_value"]]
        d["layout"] = layout
        return d

    ins = list(meta["Inputs"].values())
    assert len(ins) == 1
    outs = []
    for p in meta["Outputs"].values():
        short = p["name"].split("/")[0].replace("attach_", "")
        outs.append(port(short, p, LAYOUT_OUT[short]))
    desc = {"file": os.path.basename(nb), "bytes": len(blob), "sha256": hashlib.sha256(blob).hexdigest(),
            "input": port("input", ins[0], LAYOUT_IN[kind]), "outputs_in_npu_order": outs}
    with open(out, "w") as f:
        json.dump(desc, f, indent=1)


def main():
    cmd = sys.argv[1]
    if cmd == "prep":
        prep(*sys.argv[2:5])
    elif cmd == "meta":
        describe(*sys.argv[2:6])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
