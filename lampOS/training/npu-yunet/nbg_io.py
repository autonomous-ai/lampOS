#!/usr/bin/env python3
"""Inputs for, and outputs from, the exported .nb run on Vivante's simulator.

prep:    each picture's .npy (1x3x256x320 float, whole numbers 0..255) as the
         raw u8 planar bytes the .nb takes (<dir>/<name>.dat).
collect: the simulator app's output<i>_<dims>.dat files (raw, in each
         output's own dtype) dequantised with nbg_meta.json (dynamic fixed
         point q / 2^fl, affine (q - zero_point) * scale) into <name>.npz
         with the twelve YuNet output names.
meta:    the .nb's input and output tensors as JSON (shapes, dtypes,
         quantisation, byte sizes).

Usage:
  nbg_io.py prep <dataset.txt> <host prefix for /work> <out dir> [--hwc] [--i16 FL | --f16]
  nbg_io.py collect <nbg_meta.json> <runs dir> <out dir> [--names a,b]
  nbg_io.py meta <nbg_meta.json> <network_binary.nb> <out.json> [--mesh | --sface]
"""
import glob
import hashlib
import json
import os
import sys

import numpy as np

OUTPUTS = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
           "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]
DTYPES = {"i16": np.int16, "u8": np.uint8, "i8": np.int8, "uint8": np.uint8, "int8": np.int8,
          "int16": np.int16, "float16": np.float16}


def ports(meta, which):
    """The meta's ports in .nb order, each with its YuNet name."""
    out = []
    for key, p in meta[which].items():
        name = p["name"]
        short = name.split("/")[0].replace("attach_", "") if which == "Outputs" else "input"
        out.append((short, p))
    return out


def dtype_of(p):
    if "quantize" in p:
        return p["quantize"]["qtype"]
    return p.get("dtype", "float32")


def dequant(raw, p):
    q = p.get("quantize", {})
    if p.get("quantizer") == "dynamic_fixed_point":
        return raw.astype(np.float64) / 2.0 ** q["fl"]
    if p.get("quantizer") == "asymmetric_affine":
        return (raw.astype(np.float64) - q["zero_point"]) * q["scale"]
    return raw.astype(np.float64)


def prep(dataset, prefix, out, hwc=False, i16_fl=None, f16=False):
    """`hwc`: a [1, 3, H, W] .npy written interleaved, [1, H, W, 3].
    `i16_fl`: written as int16 fixed point at that fl (an .nb whose input is
    int16), not as u8 bytes; `f16`: as IEEE half floats (an .nb whose input
    is float16)."""
    os.makedirs(out, exist_ok=True)
    for line in open(dataset):
        line = line.strip()
        if not line:
            continue
        x = np.load(line.replace("/work", prefix, 1))
        if hwc:
            x = x.transpose(0, 2, 3, 1)
        name = os.path.join(out, os.path.splitext(os.path.basename(line))[0] + ".dat")
        if f16:
            x.astype("<f2").tofile(name)
            continue
        if i16_fl is not None:
            np.clip(np.round(x * 2.0 ** i16_fl), -32768, 32767).astype("<i2").tofile(name)
            continue
        u8 = x.astype(np.uint8)
        assert np.array_equal(u8.astype(np.float32), x), line
        u8.tofile(name)


def collect(meta_path, runs, out, names=None):
    meta = json.load(open(meta_path))
    outs = ports(meta, "Outputs")
    assert [n for n, _ in outs] == (names or OUTPUTS), [n for n, _ in outs]
    os.makedirs(out, exist_ok=True)
    n = 0
    for d in sorted(glob.glob(os.path.join(runs, "*"))):
        if not os.path.isdir(d):
            continue
        arrays = {}
        for i, (name, p) in enumerate(outs):
            f = glob.glob(os.path.join(d, f"output{i}_*.dat"))
            if len(f) != 1:
                sys.exit(f"{d}: no output {i}")
            raw = np.fromfile(f[0], dtype=DTYPES[dtype_of(p)])
            arrays[name] = dequant(raw, p).astype(np.float32).reshape(p["shape"])
        np.savez(os.path.join(out, os.path.basename(d) + ".npz"), **arrays)
        n += 1
    print(f"{n} simulator runs collected")


SFACE_INPUT = ("planar NCHW bytes, planes R, G, B, 112 x 112: the eyes' aligned face (who.rs `align`), "
               "each value rounded; the model's own (x - 127.5) / 128 is inside")
SFACE_INPUT_I16 = ("planar NCHW int16 fixed point, planes R, G, B, 112 x 112: the eyes' aligned face "
                   "(who.rs `align`), each value 0..255 times 2^fl, rounded (its fractions kept); the "
                   "model's own (x - 127.5) / 128 is inside")
SFACE_INPUT_F16 = ("planar NCHW IEEE float16, little-endian, planes R, G, B, 112 x 112: the eyes' aligned "
                   "face (who.rs `align`), each value 0..255 as a half float (its fractions kept, to 1/16 "
                   "at worst); the model's own (x - 127.5) / 128 is inside, its first layer int16")
SFACE_OUTPUT = "[1, 128]: fc1, the print before it is made of length one (the eyes do that)"


def describe(meta_path, nb, out, mesh=False, sface=False):
    meta = json.load(open(meta_path))
    blob = open(nb, "rb").read()

    def port(name, p):
        dt = dtype_of(p)
        q = p.get("quantize", {})
        d = {"name": name, "acuity_name": p["name"], "shape_nchw": p["shape"],
             "viplite_sizes_innermost_first": list(reversed(p["shape"])),
             "dtype": {"i16": "int16", "u8": "uint8", "i8": "int8"}.get(dt, dt),
             "bytes": int(np.prod(p["shape"])) * np.dtype(DTYPES.get(dt, np.float32)).itemsize}
        if p.get("quantizer") == "dynamic_fixed_point":
            d["quantisation"] = {"kind": "dynamic_fixed_point", "fl": q["fl"],
                                 "real": f"q / 2^{q['fl']}"}
        elif p.get("quantizer") == "asymmetric_affine":
            d["quantisation"] = {"kind": "asymmetric_affine_per_tensor", "scale": q["scale"],
                                 "zero_point": q["zero_point"],
                                 "real": f"(q - {q['zero_point']}) * {q['scale']!r}"}
        else:
            d["quantisation"] = {"kind": "none (raw bytes)"}
        if "min_value" in q:
            d["calibrated_range"] = [q["min_value"], q["max_value"]]
        return d

    ins = ports(meta, "Inputs")
    assert len(ins) == 1
    desc = {
        "file": os.path.basename(nb), "bytes": len(blob), "sha256": hashlib.sha256(blob).hexdigest(),
        "input": dict(port("input", ins[0][1]),
                      layout=({"i16": SFACE_INPUT_I16, "int16": SFACE_INPUT_I16, "float16": SFACE_INPUT_F16}
                              .get(dtype_of(ins[0][1]), SFACE_INPUT))
                      if sface else ("interleaved NHWC bytes, R, G, B: the eyes' mesh crop (mesh.rs `crop`), "
                              "each value * 255 rounded; the model's own scale 1/255 is inside")
                      if mesh else
                      "planar NCHW bytes, planes B, G, R (OpenCV order), 0..255; a 320x240 "
                      "camera frame fills rows 0..239, rows 240..255 are black (eyes picture.rs)"),
        "outputs": [dict(port(n, p), layout=SFACE_OUTPUT if sface else ("[1, 1434, 1, 1]: 478 points' x, y, z, point by point, "
                                             "in the crop's 256 pixels")
                         if mesh else
                         "NCHW; cell (row, col) of channel c at [c * H * W + row * W + col]")
                    for n, p in ports(meta, "Outputs")],
    }
    with open(out, "w") as f:
        json.dump(desc, f, indent=1)


def main():
    cmd = sys.argv[1]
    if cmd == "prep":
        fl = int(sys.argv[sys.argv.index("--i16") + 1]) if "--i16" in sys.argv else None
        prep(*sys.argv[2:5], hwc="--hwc" in sys.argv, i16_fl=fl, f16="--f16" in sys.argv)
    elif cmd == "collect":
        names = sys.argv[sys.argv.index("--names") + 1].split(",") if "--names" in sys.argv else None
        collect(*sys.argv[2:5], names=names)
    elif cmd == "meta":
        describe(*sys.argv[2:5], mesh="--mesh" in sys.argv, sface="--sface" in sys.argv)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
