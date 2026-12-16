#!/usr/bin/env python3
"""Cut Face Mesh V2 (face_mesh_v2.onnx, the eyes' --mouth-model) for the NPU.

- Fixes the batch to 1, and takes the input in planes: the model's first op
  turns its NHWC input `input_12` [1, 256, 256, 3] (red, green, blue from 0
  to 1, as `lamp_eyes::mesh::crop` makes it) into NCHW; that Transpose is
  left out, so the cut graph's input is [1, 3, 256, 256]. On the NPU a
  pre-process node takes the crop's interleaved bytes and makes the planes
  (ACUITY's IMAGE_RGB node needs a 3-channel NCHW input behind it).
- Keeps only the landmarks, the one output the eyes read (`landmarks_of`
  takes the largest): `Identity`, 478 points' x, y and z in the crop's
  pixels. The face-presence and the other score heads are left out.
- Ends at the landmarks' convolution, before its Reshape: [1, 1434, 1, 1]
  holds the same 1434 numbers in the same order as [1, 1, 1, 1434].
- Checks the cut graph against the original on random crops.

Usage: cut_mesh.py <face_mesh_v2.onnx> <cut.onnx>
"""
import hashlib
import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import TensorProto, helper

ORIGINAL_SHA256 = "09d24504cdc51240b6ccd8c457040c7cb61ab3485e0e08696dd44ce52ed8131a"
SIDE = 256
POINTS = 478


def fixed_batch(model):
    m = onnx.ModelProto()
    m.CopyFrom(model)
    for value in list(m.graph.input) + list(m.graph.output):
        dims = value.type.tensor_type.shape.dim
        if dims and dims[0].dim_param:
            dims[0].Clear()
            dims[0].dim_value = 1
    return m


def cut(original):
    model = fixed_batch(original)
    g = model.graph
    producer = {o: n for n in g.node for o in n.output}
    reshape = producer["Identity"]
    assert reshape.op_type == "Reshape", reshape.op_type
    conv = producer[reshape.input[0]]
    assert conv.op_type == "Conv", conv.op_type
    name = conv.output[0]
    # Only what the landmarks need.
    needed, stack = set(), [name]
    while stack:
        tensor = stack.pop()
        node = producer.get(tensor)
        if node is None or id(node) in needed:
            continue
        needed.add(id(node))
        stack.extend(node.input)
    nodes = [n for n in g.node if id(n) in needed]
    first = [n for n in nodes if g.input[0].name in n.input]
    assert len(first) == 1 and first[0].op_type == "Transpose", [n.op_type for n in first]
    assert list(first[0].attribute[0].ints) == [0, 3, 1, 2], first[0].attribute
    planes = first[0].output[0]
    nodes = [n for n in nodes if n is not first[0]]
    for n in nodes:
        n.output[:] = ["landmarks" if o == name else o for o in n.output]
        n.input[:] = ["planes" if i == planes else i for i in n.input]
    used = {i for n in nodes for i in n.input}
    inits = [i for i in g.initializer if i.name in used]
    inp = helper.make_tensor_value_info("planes", TensorProto.FLOAT, [1, 3, SIDE, SIDE])
    out = helper.make_tensor_value_info("landmarks", TensorProto.FLOAT, [1, POINTS * 3, 1, 1])
    graph = helper.make_graph(nodes, "face_mesh_v2_landmarks", [inp], [out], inits)
    made = helper.make_model(graph, opset_imports=[o for o in original.opset_import if o.domain == ""],
                             producer_name="lamp-npu-tools")
    made.ir_version = original.ir_version
    made = onnx.shape_inference.infer_shapes(made)
    onnx.checker.check_model(made, full_check=True)
    return made


def check(original, made):
    rng = np.random.default_rng(11)
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    a = ort.InferenceSession(fixed_batch(original).SerializeToString(), opts, providers=["CPUExecutionProvider"])
    b = ort.InferenceSession(made.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    worst = 0.0
    for _ in range(3):
        x = rng.uniform(0, 1, (1, SIDE, SIDE, 3)).astype(np.float32)
        ra = a.run(["Identity"], {original.graph.input[0].name: x})[0].reshape(-1)
        rb = b.run(["landmarks"], {"planes": x.transpose(0, 3, 1, 2).copy()})[0].reshape(-1)
        worst = max(worst, float(np.abs(ra - rb).max()))
    return worst


def main():
    src, dst = sys.argv[1], sys.argv[2]
    raw = open(src, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != ORIGINAL_SHA256:
        sys.exit(f"{src}: sha256 {digest} is not the pinned Face Mesh V2")
    original = onnx.load_from_string(raw)
    made = cut(original)
    worst = check(original, made)
    print(f"cut vs original landmarks: max abs difference {worst:.3g}")
    if worst > 1e-3:
        sys.exit("the cut graph does not match the original")
    onnx.save(made, dst)
    from collections import Counter
    print(f"wrote {dst}: {dict(Counter(n.op_type for n in made.graph.node))}, sha256 "
          f"{hashlib.sha256(open(dst, 'rb').read()).hexdigest()}")


if __name__ == "__main__":
    main()
