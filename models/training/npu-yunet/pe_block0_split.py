#!/usr/bin/env python3
"""Perception Encoder Core S16's first attention block, rewritten for int16 on the NPU without changing what it
computes (the activity read, #10814's follow-up).

Why: in block 0 one head (head 2) attends one-hot with query-key products up to ~150,000, while the other five heads'
products sit on large per-row offsets (50 to 4,000) and differ by only 1 to 20 within a row. All six share one
tensor, so int16 dynamic fixed point gives it one step for all: 8 (fl -3). That step erases the five heads' attention
and costs the whole embedding (cosine with float p50 0.977, against 0.9997 when only the attention products are left
unrounded, in the emulation).

Two exact changes, both in block 0 only:
1. Keys centred: a constant per head (the mean rotated key over tokens and calibration frames) is subtracted from
   every key. Each row's products all drop by the same q_i . c, and a softmax ignores a constant added to its row,
   so the attention is unchanged.
2. Heads apart: the query-key product and the softmax are done per head (6 MatMul and 6 Softmax, then a Concat),
   so each head's products get their own fixed-point step.

Checked on frames: the rewritten graph against the original, float, the largest difference relative to the largest
output (must be under 1e-4).

Usage: pe_block0_split.py CUT.onnx OUT.onnx CALIB_DIR [--n 64] [--check-dir DIR]
  CALIB_DIR: make_pe_set.py's u8 [256, 256, 3] .npy frames (the calibration set), for the key means.
"""
import argparse
import glob
import os

import numpy as np
import onnx
import onnxruntime as ort
from onnx import TensorProto, helper, numpy_helper

P = "/blocks.0/attn/"
Q = P + "Mul_4_output_0"          # the scaled queries [1, 6, 257, 64]
KC = P + "Concat_3_output_0"      # the rotated keys [1, 6, 257, 64], before the transpose
KT = P + "Transpose_1_output_0"   # the keys transposed [1, 6, 64, 257]
LOGITS = P + "MatMul_output_0"
SOFTMAX = P + "Softmax_output_0"


def frames(d, n):
    for f in sorted(glob.glob(os.path.join(d, "*.npy")))[:n]:
        u8 = np.load(f)
        yield ((u8.astype(np.float32) / 255.0 - 0.5) / 0.5).transpose(2, 0, 1)[None].copy()


def run(model, outs, xs):
    m = onnx.ModelProto()
    m.CopyFrom(model)
    have = {o.name for o in m.graph.output}
    for o in outs:
        if o not in have:
            m.graph.output.append(helper.make_tensor_value_info(o, TensorProto.FLOAT, None))
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    s = ort.InferenceSession(m.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    name = s.get_inputs()[0].name
    return [s.run(outs, {name: x}) for x in xs]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src")
    ap.add_argument("out")
    ap.add_argument("calib")
    ap.add_argument("--n", type=int, default=64)
    ap.add_argument("--check-dir")
    a = ap.parse_args()
    model = onnx.load(a.src)
    g = model.graph
    # 1. The key means, per head and dimension, over tokens and frames.
    ks = [r[0][0] for r in run(model, [KC], list(frames(a.calib, a.n)))]   # each [6, 257, 64]
    c = np.mean([k.mean(1) for k in ks], 0).astype(np.float32)            # [6, 64]
    heads = c.shape[0]
    print("key mean norm per head:", np.linalg.norm(c, axis=1).round(1).tolist())
    nodes = list(g.node)
    tr = next(n for n in nodes if n.output[0] == KT)
    mm = next(n for n in nodes if n.output[0] == LOGITS)
    sm = next(n for n in nodes if n.output[0] == SOFTMAX)
    assert tr.input[0] == KC and mm.op_type == "MatMul" and sm.op_type == "Softmax"
    g.initializer.append(numpy_helper.from_array(c.reshape(1, heads, 1, c.shape[1]), P + "key_mean"))
    centred = P + "KeyCentred_output_0"
    new = [helper.make_node("Sub", [KC, P + "key_mean"], [centred], name=P + "KeyCentred")]
    tr.input[0] = centred
    # 2. Heads apart.
    g.initializer.append(numpy_helper.from_array(np.ones(heads, np.int64), P + "head_split"))
    qs = [P + "QHead_%d" % h for h in range(heads)]
    kts = [P + "KHead_%d" % h for h in range(heads)]
    new.append(helper.make_node("Split", [Q, P + "head_split"], qs, axis=1, name=P + "QHeads"))
    new.append(helper.make_node("Split", [KT, P + "head_split"], kts, axis=1, name=P + "KHeads"))
    probs = []
    for h in range(heads):
        lo, pr = P + "Logits_%d" % h, P + "Probs_%d" % h
        new.append(helper.make_node("MatMul", [qs[h], kts[h]], [lo], name=P + "MatMulHead%d" % h))
        new.append(helper.make_node("Softmax", [lo], [pr], axis=-1, name=P + "SoftmaxHead%d" % h))
        probs.append(pr)
    new.append(helper.make_node("Concat", probs, [SOFTMAX], axis=1, name=P + "ProbsAll"))
    out_nodes = []
    for n in nodes:
        if n is mm or n is sm:
            continue
        out_nodes.append(n)
        if n is tr:
            pass
    # Put the new nodes where the old ones were: after the transpose and the queries are made.
    order, done = [], False
    produced = {i.name for i in g.input} | {i.name for i in g.initializer}
    pending = out_nodes + new
    while pending:
        rest = []
        for n in pending:
            if all(i in produced or i == "" for i in n.input):
                order.append(n)
                produced.update(n.output)
            else:
                rest.append(n)
        if len(rest) == len(pending):
            raise RuntimeError("cycle or missing input: %s" % [r.name for r in rest][:5])
        pending = rest
    del g.node[:]
    g.node.extend(order)
    onnx.checker.check_model(model)
    onnx.save(model, a.out)
    # The check: same embedding as the original on frames.
    orig = onnx.load(a.src)
    xs = list(frames(a.check_dir or a.calib, 16))
    out_name = orig.graph.output[0].name
    ya = [r[0] for r in run(orig, [out_name], xs)]
    yb = [r[0] for r in run(model, [out_name], xs)]
    diff = max(float(np.abs(p - q).max()) for p, q in zip(ya, yb)) / max(float(np.abs(p).max()) for p in ya)
    print("largest difference against the original, relative to its largest output: %.2e" % diff)
    assert diff < 1e-4
    # The heads' products after the change, for the record.
    r = run(model, [P + "Logits_%d" % h for h in range(heads)], xs[:4])
    for h in range(heads):
        v = np.concatenate([x[h].ravel() for x in r])
        print("head %d products %.1f .. %.1f" % (h, v.min(), v.max()))


if __name__ == "__main__":
    main()
