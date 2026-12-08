#!/usr/bin/env python3
"""ACUITY's int16 dynamic fixed point, emulated in onnxruntime from a
`.quantize` table, so a quantisation can be judged on crops that must stay
on this Mac (a person's), and its saturating tensors found.

ACUITY names each tensor after its ONNX node: the node's name with ';' made
'_', and `_<index>` after it (`@<name>_<n>:out0`). For each tensor the table
quantises (`qtype: i16`, `quantizer: dynamic_fixed_point`, `fl`), the ONNX
graph gets `clip(round(x * 2^fl), -32768, 32767) / 2^fl` on that node's
output, and the weights and biases are rounded the same way. What is not
emulated: the NPU's own accumulators and rounding inside an op (measured
against the lamp's results instead).

Library use: `build(onnx, quantize)` gives a model and the tensors it
quantised; `ranges(onnx, crops)` gives each tensor's max |value|.

Usage:
  emulate_dfp.py check --onnx cut.onnx --quantize table.quantize --pack DIR [--headroom N] [--json out]
      the pack's crops through the emulated model, against its float references, by step
  emulate_dfp.py saturation --onnx cut.onnx --quantize table.quantize --pack DIR
      each tensor whose crops reach past its int16 range, by step
"""
import argparse
import json
import os
import re
import sys

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mesh_common as mc  # noqa: E402

SIDE = 256


BITS = {}


def table(path):
    """{acuity tensor name: fl} for the dynamic fixed point entries; each
    one's width (16, or 32 for biases, `i32`) in BITS."""
    out, name, entry = {}, None, {}

    def keep():
        if name and entry.get("quantizer") == "dynamic_fixed_point":
            out[name] = int(entry["fl"])
            BITS[name] = int(entry.get("qtype", "i16")[1:])

    for line in open(path):
        if line.startswith("  '@"):
            keep()
            name, entry = line.strip()[2:-2], {}
        elif name and line.startswith("    ") and ":" in line:
            key, _, value = line.strip().partition(":")
            entry[key] = value.strip()
    keep()
    return out


def key(name):
    return name.replace(";", "_")


def mapping(model, fls):
    """{acuity tensor name: ONNX node}. ACUITY's `_<index>` counts from the
    output back to the input, and two ONNX nodes may share a name (the
    converter reused some), so nodes of one name are paired with that
    name's entries in order: the earliest node with the highest index."""
    nodes_by_key, by_output = {}, {}
    for node in model.graph.node:
        nodes_by_key.setdefault(key(node.name), []).append(node)
        # A folded op (cut_sface.py) writes the folded node's output, and
        # ACUITY names the layer after that tensor.
        by_output.setdefault(key(node.output[0]), []).append(node)
    entries = {}
    for acuity in fls:
        base, _, part = acuity.rpartition(":")
        match = re.match(r"^(.*)_(\d+)$", base)
        if not match:
            continue
        stem, index = match.group(1), int(match.group(2))
        entries.setdefault((stem, part), []).append((index, acuity))
    out = {}
    for (stem, part), found in entries.items():
        nodes = nodes_by_key.get(stem) or by_output.get(stem)
        if not nodes:
            continue
        found.sort(reverse=True)
        if len(found) != len(nodes):
            continue
        for (index, acuity), node in zip(found, nodes):
            out[acuity] = node
    return out


def build(onnx_path, quantize_path, headroom=0, only=None, extra=None):
    """The model with DFP rounding after each quantised output and on its
    weights. `headroom` lowers every activation's fl by that many bits;
    `extra` {acuity name: fl} overrides single tensors."""
    model = onnx.load(onnx_path)
    g = model.graph
    fls = table(quantize_path)
    if extra:
        fls.update(extra)
    mapped = mapping(model, fls)
    inits = {i.name: i for i in g.initializer}
    quantised = {}
    for acuity, fl in fls.items():
        base, _, part = acuity.rpartition(":")
        stem = re.sub(r"_\d+$", "", base)
        if part == "out0":
            if stem == "planes":
                quantised[g.input[0].name] = (fl, "input")
            elif acuity in mapped:
                quantised[mapped[acuity].output[0]] = (fl - headroom, acuity)
        elif part in ("weight", "bias") and acuity in mapped:
            node = mapped[acuity]
            index = 1 if part == "weight" else 2
            if len(node.input) > index and node.input[index] in inits:
                t = inits[node.input[index]]
                v = numpy_helper.to_array(t).astype(np.float64)
                top = 2.0 ** (BITS.get(acuity, 16) - 1)
                q = np.clip(np.round(v * 2.0 ** fl), -top, top - 1) / 2.0 ** fl
                t.CopyFrom(numpy_helper.from_array(q.astype(np.float32), t.name))
    if only is not None:
        quantised = {k: v for k, v in quantised.items() if k in only}
    nodes = list(g.node)
    # Rewire every consumer of a quantised tensor to its rounded copy.
    new_nodes, renamed = [], {}
    for tensor, (fl, _) in quantised.items():
        renamed[tensor] = tensor + "__dfp"
    for node in nodes:
        node.input[:] = [renamed.get(i, i) for i in node.input]
    for tensor, (fl, _) in quantised.items():
        s = helper.make_tensor(tensor + "__s", TensorProto.FLOAT, [], [float(2.0 ** fl)])
        lo = helper.make_tensor(tensor + "__lo", TensorProto.FLOAT, [], [-32768.0])
        hi = helper.make_tensor(tensor + "__hi", TensorProto.FLOAT, [], [32767.0])
        g.initializer.extend([s, lo, hi])
        new_nodes += [
            helper.make_node("Mul", [tensor, tensor + "__s"], [tensor + "__m"]),
            helper.make_node("Round", [tensor + "__m"], [tensor + "__r"]),
            helper.make_node("Clip", [tensor + "__r", tensor + "__lo", tensor + "__hi"], [tensor + "__c"]),
            helper.make_node("Div", [tensor + "__c", tensor + "__s"], [renamed[tensor]]),
        ]
    outputs = [o.name for o in g.output]
    for o in g.output:
        if o.name in renamed:
            o.name = renamed[o.name]
    del g.node[:]
    g.node.extend(new_nodes + nodes)
    # Topological order: the rounding nodes go right after their producer.
    order, produced = [], {i.name for i in g.input} | {i.name for i in g.initializer}
    pending = list(g.node)
    while pending:
        rest = []
        for node in pending:
            if all(i in produced or i == "" for i in node.input):
                order.append(node)
                produced.update(node.output)
            else:
                rest.append(node)
        if len(rest) == len(pending):
            raise RuntimeError("cycle")
        pending = rest
    del g.node[:]
    g.node.extend(order)
    return model, quantised, outputs


def session(model):
    import onnxruntime as ort
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 8
    opts.log_severity_level = 3
    return ort.InferenceSession(model.SerializeToString(), opts, providers=["CPUExecutionProvider"])


def crops(pack, floats=None):
    """Each crop: its manifest line, its float reference and the input:
    the u8 bytes / 255 the NPU is given, or with `floats` (a folder of the
    crops' own `.f32`) the floats the CPU's mesh is given."""
    manifest = [json.loads(line) for line in open(os.path.join(pack, "manifest.jsonl"))]
    refs = {r["name"]: r for r in (json.loads(line) for line in open(os.path.join(pack, "reference", "float.jsonl")))}
    for m in manifest:
        if floats:
            x = np.fromfile(os.path.join(floats, m["name"] + ".f32"), np.float32)
        else:
            raw = np.fromfile(os.path.join(pack, "lamp", "inputs", m["name"] + ".dat"), np.uint8)
            x = raw.astype(np.float32) / 255
        yield m, refs[m["name"]], x.reshape(SIDE, SIDE, 3).transpose(2, 0, 1)[None].copy()


def check(args):
    extra = {}
    for spec in args.set or []:
        name, _, fl = spec.rpartition("=")
        extra[name] = int(fl)
    if args.float_model:
        model, quantised = onnx.load(args.onnx), {}
    else:
        model, quantised, _ = build(args.onnx, args.quantize, args.headroom, extra=extra)
    sess = session(model)
    name = sess.get_inputs()[0].name
    steps, every = {}, {"points": [], "mouth": []}
    for m, ref, x in crops(args.pack, args.floats):
        got = sess.run(None, {name: x})[0].reshape(-1)
        a = np.asarray(ref["landmarks"]).reshape(mc.POINTS, 3)
        b = got.reshape(mc.POINTS, 3)
        e = np.hypot(a[:, 0] - b[:, 0], a[:, 1] - b[:, 1])
        d = abs(mc.mouth_open(got) - ref["mouth_open"])
        for bucket in (steps.setdefault(m["step"], {"points": [], "mouth": []}), every):
            bucket["points"].append(float(np.percentile(e, 95)))
            bucket["points_all"] = bucket.get("points_all", []) + e.tolist()
            bucket["mouth"].append(d)
    def line(label, b):
        p = np.asarray(b["points_all"]); m = np.asarray(b["mouth"])
        return (f"{label:14s} crops {len(m):3d}  px mean {p.mean():.3f} p95 {np.percentile(p, 95):.3f} "
                f"max {p.max():.2f}  mouth diff mean {m.mean():.5f} max {m.max():.5f}  >=0.0075: {(m >= 0.0075).sum()}")
    print(f"input {'floats' if args.floats else 'bytes'}, headroom {args.headroom} bit(s), "
          f"{len(quantised)} tensors rounded, {len(extra)} set")
    print(line("all", every))
    for s, b in steps.items():
        print(line(s, b))
    if args.json:
        json.dump({s: {"px_p95": float(np.percentile(b["points_all"], 95)), "mouth_max": float(max(b["mouth"]))}
                   for s, b in list(steps.items()) + [("all", every)]}, open(args.json, "w"), indent=1)


def saturation(args):
    """Each quantised tensor's max |value| on the pack's crops, against its
    int16 range 32767 / 2^fl, by step."""
    model = onnx.load(args.onnx)
    fls = table(args.quantize)
    mapped = mapping(model, fls)
    watch = {}
    for acuity, fl in fls.items():
        if acuity.endswith(":out0") and acuity in mapped:
            watch[mapped[acuity].output[0]] = (fl, acuity.rpartition(":")[0])
    have = {o.name for o in model.graph.output}
    for tensor in watch:
        if tensor not in have:
            model.graph.output.append(helper.make_tensor_value_info(tensor, TensorProto.FLOAT, None))
    sess = session(model)
    name = sess.get_inputs()[0].name
    names = [o.name for o in sess.get_outputs()]
    over = {}
    for m, _, x in crops(args.pack):
        values = dict(zip(names, sess.run(names, {name: x})))
        for tensor, (fl, stem) in watch.items():
            peak = float(np.abs(values[tensor]).max())
            limit = 32767 / 2.0 ** fl
            if peak > limit:
                over.setdefault(stem, {"fl": fl, "limit": limit, "peak": 0.0, "steps": {}})
                o = over[stem]
                o["peak"] = max(o["peak"], peak)
                o["steps"][m["step"]] = o["steps"].get(m["step"], 0) + 1
    print(f"{len(watch)} tensors watched; {len(over)} saturate on some crop")
    for stem, o in sorted(over.items(), key=lambda kv: -kv[1]["peak"] / kv[1]["limit"]):
        print(f"  x{o['peak'] / o['limit']:.2f} fl {o['fl']} limit {o['limit']:.2f} peak {o['peak']:.2f}  "
              f"{stem[-60:]}  crops by step {o['steps']}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=["check", "saturation"])
    ap.add_argument("--onnx", required=True)
    ap.add_argument("--quantize", required=True)
    ap.add_argument("--pack", required=True)
    ap.add_argument("--headroom", type=int, default=0)
    ap.add_argument("--json")
    ap.add_argument("--floats", help="the crops' own floats (.f32), instead of the pack's bytes")
    ap.add_argument("--float-model", action="store_true", help="no rounding at all inside the model")
    ap.add_argument("--set", action="append", help="ACUITY_TENSOR_NAME=FL: one tensor's fl instead of the table's")
    args = ap.parse_args()
    {"check": check, "saturation": saturation}[args.command](args)


if __name__ == "__main__":
    main()
