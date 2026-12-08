#!/usr/bin/env python3
"""Cut SFace (face_recognition_sface_2021dec.onnx, the eyes' --recogniser)
for ACUITY, without changing what it computes:

- The input's Sub 127.5 and Mul 1/128 are left out: the .nb's pre-process
  node does them on the u8 crop (mean 127.5, scale 0.0078125), so the cut
  model's input is the crop already scaled, NCHW [1, 3, 112, 112], RGB.
- Each BatchNormalization after a Conv or the Gemm is folded into its
  weights and bias, as ACUITY fuses them; the one after a PRelu (bn1)
  stays. Dropout (an identity at inference) is dropped.
- Batch fixed at 1; the output is fc1, [1, 128] (not yet of length one:
  the eyes make the print a unit vector on the CPU, as they do now).

Checked against the original on random crops: the largest difference is
printed (float rounding only).

With `--raw-input` the input's Sub and Mul stay in the model, so its input
is the aligned crop as the eyes make it, 0..255: for an .nb whose input is
int16 fixed point (the crop's fractions kept), not u8 bytes.

Usage: cut_sface.py <face_recognition_sface_2021dec.onnx> <out.onnx> [--raw-input]
"""
import copy
import sys

import numpy as np
import onnx
from onnx import helper, numpy_helper

MEAN, SCALE = 127.5, 0.0078125


def main():
    src, out = sys.argv[1:3]
    raw_input = "--raw-input" in sys.argv[3:]
    original = onnx.load(src)
    model = copy.deepcopy(original)
    g = model.graph
    inits = {i.name: i for i in g.initializer}
    arr = lambda name: numpy_helper.to_array(inits[name]).astype(np.float64)  # noqa: E731

    def set_init(name, value):
        inits[name].CopyFrom(numpy_helper.from_array(value.astype(np.float32), name))

    consumers = {}
    for n in g.node:
        for i in n.input:
            consumers.setdefault(i, []).append(n)
    producer = {o: n for n in g.node for o in n.output}
    drop, rename = set(), {}

    # The input's scaling: Sub then Mul, both by scalars.
    sub, mul = g.node[0], g.node[1]
    assert sub.op_type == "Sub" and mul.op_type == "Mul" and sub.input[0] == g.input[0].name
    assert abs(float(arr(sub.input[1]).reshape(-1)[0]) - MEAN) < 1e-9
    assert abs(float(arr(mul.input[1]).reshape(-1)[0]) - SCALE) < 1e-12
    if not raw_input:
        drop |= {id(sub), id(mul)}
        rename[mul.output[0]] = g.input[0].name

    folded = 0
    for n in g.node:
        if n.op_type == "Dropout":
            drop.add(id(n))
            rename[n.output[0]] = n.input[0]
        if n.op_type != "BatchNormalization":
            continue
        before = producer.get(n.input[0])
        if before is None or before.op_type not in ("Conv", "Gemm") or len(consumers[n.input[0]]) != 1:
            continue
        eps = next((a.f for a in n.attribute if a.name == "epsilon"), 1e-5)
        gamma, beta, mean, var = (arr(x) for x in n.input[1:5])
        s = gamma / np.sqrt(var + eps)
        w = arr(before.input[1])
        if before.op_type == "Conv":
            w = w * s[:, None, None, None]
        else:
            trans_b = next((a.i for a in before.attribute if a.name == "transB"), 0)
            alpha = next((a.f for a in before.attribute if a.name == "alpha"), 1.0)
            beta_g = next((a.f for a in before.attribute if a.name == "beta"), 1.0)
            assert alpha == 1.0 and beta_g == 1.0
            w = w * (s[:, None] if trans_b else s[None, :])
        bias_name = before.input[2] if len(before.input) > 2 and before.input[2] else None
        b = arr(bias_name) if bias_name else np.zeros(s.shape)
        b = (b - mean) * s + beta
        set_init(before.input[1], w)
        if bias_name is None:
            bias_name = before.name + "_folded_bias"
            g.initializer.append(numpy_helper.from_array(b.astype(np.float32), bias_name))
            inits[bias_name] = g.initializer[-1]
            if len(before.input) == 2:
                before.input.append(bias_name)
            else:
                before.input[2] = bias_name
        else:
            set_init(bias_name, b)
        # The fused op writes the BatchNormalization's output.
        before.output[0] = n.output[0]
        drop.add(id(n))
        folded += 1

    kept = [n for n in g.node if id(n) not in drop]

    def resolve(name):
        while name in rename:
            name = rename[name]
        return name

    for n in kept:
        n.input[:] = [resolve(i) for i in n.input]
    del g.node[:]
    g.node.extend(kept)
    used = {i for n in g.node for i in n.input}
    for i in list(g.initializer):
        if i.name not in used:
            g.initializer.remove(i)
    for vi in list(g.value_info):
        g.value_info.remove(vi)
    # The original lists its weights as graph inputs too (an old exporter).
    for i in list(g.input):
        if i.name in inits or i.name not in used:
            g.input.remove(i)
    g.input[0].type.tensor_type.shape.dim[0].dim_value = 1
    g.output[0].type.tensor_type.shape.dim[0].dim_value = 1
    onnx.checker.check_model(model)
    onnx.save(model, out)

    import collections
    import onnxruntime as ort
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    a = ort.InferenceSession(original.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    c = ort.InferenceSession(model.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    rng = np.random.default_rng(1)
    worst = 0.0
    for _ in range(8):
        x = rng.integers(0, 256, (1, 3, 112, 112)).astype(np.float32)
        ya = a.run(None, {a.get_inputs()[0].name: x})[0]
        yc = c.run(None, {c.get_inputs()[0].name: x if raw_input else (x - MEAN) * SCALE})[0]
        worst = max(worst, float(np.abs(ya - yc).max() / np.abs(ya).max()))
    print(f"folded {folded} BatchNormalization; ops {dict(collections.Counter(n.op_type for n in g.node))}")
    print(f"largest difference against the original, relative to its largest output: {worst:.2e}")


if __name__ == "__main__":
    main()
