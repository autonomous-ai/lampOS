#!/usr/bin/env python3
"""The expression model's and MobileCLIP-S0's .nb: their tensor
description, and the raw inputs for Vivante's simulator.

meta: the .nb's input and output as JSON (shape, dtype, byte size,
      quantisation, calibrated range, layout), from its nbg_meta.json.
pick: the first N of a set's raw inputs (hands_npu_io.py prep's dat/, the
      bytes as the .nb takes them) linked into a folder, for nbg_sim.sh.

Usage:
  mc_npu_io.py meta expression|mobileclip|pe <nbg_meta.json> <network_binary.nb> <out.json> <side>
  mc_npu_io.py pick <dat dir> <list.txt> <N> <out dir>
"""
import hashlib
import json
import os
import sys

import numpy as np

LAYOUT_IN = {
    "expression": ("interleaved NHWC bytes, R, G, B, {s} x {s}: the face (RAF-DB here: shrunk to 66 px, the desk "
                   "size, enlarged to {s}, bilinear), each value as it is (0..255); the model's own ImageNet "
                   "normalisation, (v / 255 - (0.485, 0.456, 0.406)) / (0.229, 0.224, 0.225), is inside (a "
                   "pre-process node)"),
    "pe": ("interleaved NHWC bytes, R, G, B, 256 x 256: the 320x240 frame's short side scaled to 256 (bilinear), "
           "the middle 256 x 256, each value as it is (0..255); the model's own (v / 255 - 0.5) / 0.5 is inside (a "
           "pre-process node)"),
    "mobileclip": ("interleaved NHWC bytes, R, G, B, 256 x 256: the 320x240 frame's short side scaled to 256 "
                   "(bilinear), the middle 256 x 256 (preprocessor_config.json), each value as it is (0..255); "
                   "the model's own v / 255 is inside (a pre-process node; no mean or std)"),
}
LAYOUT_OUT = {
    "output": ("[1, 8]: logits of anger, contempt, disgust, fear, happiness, neutral, sadness, surprise "
               "(AffectNet's order); the read is the highest"),
    "image_embeds": ("[1, 512]: the image embedding, not yet of length one (divide by its norm, then the dot "
                     "product with each prompt's embedding of length one, x 100, is the zero-shot logit)"),
}
LAYOUT_OUT_PE = ("[1, 384]: the image embedding (Perception Encoder Core S16's pooled features), not yet of length "
                 "one; the activity read makes it so, averages the last 4 and applies its linear head")
DTYPES = {"i16": np.int16, "u8": np.uint8, "i8": np.int8, "uint8": np.uint8, "int16": np.int16, "int8": np.int8,
          "float16": np.float16}


def describe(kind, meta_path, nb, out, side):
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
        layout = LAYOUT_OUT_PE if kind == "pe" and short == "image_embeds" else LAYOUT_OUT[short]
        outs.append(port(short, p, layout))
    desc = {"file": os.path.basename(nb), "bytes": len(blob), "sha256": hashlib.sha256(blob).hexdigest(),
            "input": port("input", ins[0], LAYOUT_IN[kind].format(s=side)), "outputs_in_npu_order": outs}
    with open(out, "w") as f:
        json.dump(desc, f, indent=1)


def pick(dat, lst, n, out):
    os.makedirs(out, exist_ok=True)
    names = [os.path.splitext(os.path.basename(line.strip()))[0] for line in open(lst) if line.strip()][:n]
    for name in names:
        dst = os.path.join(out, name + ".dat")
        if not os.path.exists(dst):
            os.symlink(os.path.relpath(os.path.join(dat, name + ".dat"), out), dst)
    print(f"{len(names)} inputs in {out}")


def main():
    cmd = sys.argv[1]
    if cmd == "meta":
        describe(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5], int(sys.argv[6]))
    elif cmd == "pick":
        pick(sys.argv[2], sys.argv[3], int(sys.argv[4]), sys.argv[5])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
