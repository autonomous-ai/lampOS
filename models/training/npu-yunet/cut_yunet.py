#!/usr/bin/env python3
"""Cut YuNet (face_detection_yunet_2023mar.onnx) for the A733 NPU.

- Fixes the input to the lamp's 1x3x256x320 (N, C, H, W; BGR, 0..255 floats).
- Removes each output's Transpose and Reshape, so the NPU gives the twelve
  head convolutions in NCHW and the lamp's CPU does the reordering. The six
  Sigmoids that followed the Reshapes of cls_* and obj_* are elementwise, so
  they move onto the convolutions and stay on the NPU (their 0..1 range
  quantises far better than the raw logits).
- Keeps the twelve output names, in the original order:
  cls_8 cls_16 cls_32 obj_8 obj_16 obj_32 bbox_8 bbox_16 bbox_32 kps_8 kps_16 kps_32
  with shapes [1, C, H/s, W/s], C = 1, 1, 4, 10.
- Checks that the cut graph, reordered on the CPU, equals the original graph
  at the same input size.

Usage: cut_yunet.py <original.onnx> <cut.onnx>
"""
import hashlib
import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import helper, TensorProto

WIDTH, HEIGHT = 320, 256
ORIGINAL_SHA256 = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4"
OUTPUTS = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
           "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]
CHANNELS = {"cls": 1, "obj": 1, "bbox": 4, "kps": 10}


def with_input_size(model):
    """A copy of the model whose declared input and outputs fit 256x320."""
    m = onnx.ModelProto()
    m.CopyFrom(model)
    dims = m.graph.input[0].type.tensor_type.shape.dim
    for d, v in zip(dims, [1, 3, HEIGHT, WIDTH]):
        d.Clear()
        d.dim_value = v
    for o in m.graph.output:
        for d in o.type.tensor_type.shape.dim:
            d.Clear()
            d.dim_param = "?"
    del m.graph.value_info[:]
    return m


def cut(original):
    model = onnx.ModelProto()
    model.CopyFrom(original)
    g = model.graph
    producer = {o: n for n in g.node for o in n.output}
    drop, add, renames = set(), [], {}
    for name in OUTPUTS:
        node = producer[name]
        sigmoid = False
        chain = []
        while node.op_type in ("Sigmoid", "Reshape", "Transpose"):
            sigmoid |= node.op_type == "Sigmoid"
            chain.append(node)
            node = producer[node.input[0]]
        assert node.op_type == "Conv", (name, node.op_type)
        assert [n.op_type for n in chain][-2:] == ["Reshape", "Transpose"], name
        drop.update(id(n) for n in chain)
        conv_out = node.output[0]
        if sigmoid:
            add.append(helper.make_node("Sigmoid", [conv_out], [name], name=f"{name}_sigmoid"))
        else:
            renames[conv_out] = name
    nodes = [n for n in g.node if id(n) not in drop]
    for n in nodes:
        n.output[:] = [renames.get(o, o) for o in n.output]
        n.input[:] = [renames.get(i, i) for i in n.input]
    nodes += add
    used = {i for n in nodes for i in n.input}
    inits = [i for i in g.initializer if i.name in used]
    outputs = []
    for name in OUTPUTS:
        kind, stride = name.split("_")
        stride = int(stride)
        outputs.append(helper.make_tensor_value_info(
            name, TensorProto.FLOAT, [1, CHANNELS[kind], HEIGHT // stride, WIDTH // stride]))
    inp = helper.make_tensor_value_info(g.input[0].name, TensorProto.FLOAT, [1, 3, HEIGHT, WIDTH])
    graph = helper.make_graph(nodes, "yunet_2023mar_320x256_cut", [inp], outputs, inits)
    out = helper.make_model(graph, opset_imports=model.opset_import, producer_name="lamp-npu-tools")
    out.ir_version = model.ir_version
    out = onnx.shape_inference.infer_shapes(out)
    onnx.checker.check_model(out, full_check=True)
    return out


def check(original, cut_model):
    """The cut graph's outputs, reordered as the original's, match it."""
    rng = np.random.default_rng(7)
    a = ort.InferenceSession(with_input_size(original).SerializeToString(), providers=["CPUExecutionProvider"])
    b = ort.InferenceSession(cut_model.SerializeToString(), providers=["CPUExecutionProvider"])
    worst = 0.0
    for _ in range(3):
        x = rng.uniform(0, 255, (1, 3, HEIGHT, WIDTH)).astype(np.float32)
        ra = a.run(OUTPUTS, {original.graph.input[0].name: x})
        rb = b.run(OUTPUTS, {cut_model.graph.input[0].name: x})
        for name, oa, ob in zip(OUTPUTS, ra, rb):
            c = ob.shape[1]
            ob = ob.reshape(c, -1).T.reshape(oa.shape)
            worst = max(worst, float(np.abs(oa - ob).max()))
    return worst


def main():
    src, dst = sys.argv[1], sys.argv[2]
    raw = open(src, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != ORIGINAL_SHA256:
        sys.exit(f"{src}: sha256 {digest} is not the pinned YuNet 2023mar")
    original = onnx.load_from_string(raw)
    model = cut(original)
    worst = check(original, model)
    print(f"cut vs original, reordered: max abs difference {worst:.3g}")
    if worst > 1e-4:
        sys.exit("the cut graph does not match the original")
    onnx.save(model, dst)
    print(f"wrote {dst}: {sum(1 for _ in model.graph.node)} nodes, sha256 "
          f"{hashlib.sha256(open(dst, 'rb').read()).hexdigest()}")


if __name__ == "__main__":
    main()
