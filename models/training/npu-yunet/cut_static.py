#!/usr/bin/env python3
"""Make an image model's ONNX graph static for ACUITY, without changing what
it computes: batch fixed at 1, the input's height and width fixed (224 or
112 for HSEmotion's EfficientNet-B0, 256 for MobileCLIP-S0's image encoder),
and the shape arithmetic folded away (timm's "same" padding computes each
Pad from Shape, Gather, Sub, Div, Cast...; MobileCLIP's attention reshapes
from Shape, Gather, Concat). Folding is onnxruntime's basic level only:
constant folding, identity and cast removal, and Conv with a following
BatchNormalization, Add or Mul merged into the Conv's weights. Every op left
is a standard ONNX op (checked: no contrib domain).

Checked against the original at the same size on random inputs: the largest
difference relative to the largest output is printed and must be under
1e-4 (float rounding only).

Usage: cut_static.py <model.onnx> <out.onnx> <side> [--scale-input S]
  --scale-input  the random check's inputs are 0..1 (S = 1) or 0..255 / std...
                 only the range matters; default uniform 0..1
"""
import collections
import os
import sys
import tempfile

import numpy as np
import onnx
import onnxruntime as ort


def fixed(model, side):
    m = onnx.ModelProto()
    m.CopyFrom(model)
    g = m.graph
    assert len(g.input) == 1, [i.name for i in g.input]
    dims = g.input[0].type.tensor_type.shape.dim
    assert len(dims) == 4 and dims[1].dim_value == 3, dims
    dims[0].ClearField("dim_param")
    dims[0].dim_value = 1
    for d in (dims[2], dims[3]):
        d.ClearField("dim_param")
        d.dim_value = side
    for o in g.output:
        od = o.type.tensor_type.shape.dim
        od[0].ClearField("dim_param")
        od[0].dim_value = 1
    del g.value_info[:]
    return m


def main():
    src, out, side = sys.argv[1], sys.argv[2], int(sys.argv[3])
    original = fixed(onnx.load(src), side)
    with tempfile.TemporaryDirectory() as tmp:
        staged = os.path.join(tmp, "fixed.onnx")
        onnx.save(original, staged)
        opts = ort.SessionOptions()
        opts.log_severity_level = 3
        opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
        opts.optimized_model_filepath = os.path.join(tmp, "folded.onnx")
        ort.InferenceSession(staged, opts, providers=["CPUExecutionProvider"])
        model = onnx.load(opts.optimized_model_filepath)
    g = model.graph
    domains = {n.domain for n in g.node} - {"", "ai.onnx"}
    assert not domains, f"non-standard ops after folding: {domains}"
    model = onnx.shape_inference.infer_shapes(model)
    onnx.checker.check_model(model)
    onnx.save(model, out)

    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_DISABLE_ALL
    a = ort.InferenceSession(original.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    c = ort.InferenceSession(out, opts, providers=["CPUExecutionProvider"])
    name = a.get_inputs()[0].name
    rng = np.random.default_rng(1)
    worst = 0.0
    for _ in range(4):
        x = rng.random((1, 3, side, side), dtype=np.float32)
        ya = a.run(None, {name: x})[0]
        yc = c.run(None, {c.get_inputs()[0].name: x})[0]
        worst = max(worst, float(np.abs(ya - yc).max() / np.abs(ya).max()))
    ops = dict(collections.Counter(n.op_type for n in g.node))
    print(f"input {name} [1, 3, {side}, {side}]; output {[o.name for o in g.output]}; ops {ops}")
    print(f"largest difference against the original, relative to its largest output: {worst:.2e}")
    if worst > 1e-4:
        sys.exit("the cut differs from the original")


if __name__ == "__main__":
    main()
