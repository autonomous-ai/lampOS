#!/usr/bin/env python3
"""Cut MediaPipe's palm detector and hand landmarks (OpenCV Zoo 2023feb ONNX,
Apache-2.0) for the A733 NPU, as cut_mesh.py cut Face Mesh V2.

Both models start with a Transpose from their NHWC input `input_1` (RGB,
0..1) to NCHW. It is left out, so each cut graph's input is planes,
`planes` [1, 3, S, S]; on the NPU a pre-process node takes the crop's
interleaved u8 bytes, scales them by 1/255 and makes the planes (ACUITY's
IMAGE_RGB node needs a 3-channel NCHW input behind it).

palm (192): each FPN step's 1 x 1 Conv is moved before its bilinear Resize
(exact; `_conv_before_resize` says why: the .nb otherwise drops the PRelu
after that Conv; `--resize-first` keeps the original order). The original's
two outputs, each two heads' Conv -> Transpose (NCHW to NHWC) -> Reshape ->
Concat, are all kept on the NPU, renamed:
  regressors [1, 2016, 18]  (Identity: box cx, cy, w, h and 7 keypoints'
                             x, y an anchor, in 192 px, relative to it)
  scores     [1, 2016, 1]   (Identity_1: score logits)
the anchors in hands.py's order (stride 8's 24 x 24 x 2, then stride 16's
12 x 12 x 6), so the CPU's decode of the original ONNX reads them as they
are. `--heads`: the four chains after the head Convs dropped instead (as
YuNet's cut did), the outputs the head convolutions in NCHW:
  box_8 [1, 36, 24, 24], box_16 [1, 108, 12, 12]   (18 regressors an anchor)
  score_8 [1, 2, 24, 24], score_16 [1, 6, 12, 12]  (score logits)
anchor (y * g + x) * a + k holds channel k * 18.. (boxes) / k (scores) at
(y, x): hands_npu_common.palm_from_nchw reorders them. With `--heads`,
`--sigmoid` adds a Sigmoid on each score head (elementwise, so it runs on
the NPU and the scores come out 0..1).

hand (224): keeps `landmarks` [1, 63] (Identity: 21 points' x, y, z in the
crop's 224 px), `presence` [1, 1] (Identity_1, after its Sigmoid) and
`handedness` [1, 1] (Identity_2, after its Sigmoid). The world landmarks
(Identity_3) and their Gemm are dropped. Its GlobalAveragePool (7 x 7 x 672)
becomes a depthwise 7 x 7 Conv whose weights are all 1/49: the same mean,
but the NPU's own average pooling divides by 49 as 21/1024 (0.49 % too
much; Vivante's simulator ran the .nb's landmarks 1.0049 times float's,
0.7 px off), while a convolution's int16 weight holds 1/49 to 2e-5.

Each cut is checked against the original on random inputs.

Usage: cut_hands.py palm|hand <original.onnx> <cut.onnx> [--resize-first | --heads [--sigmoid]]
"""
import hashlib
import os
import sys
from collections import Counter

import numpy as np
import onnx
import onnx.numpy_helper
import onnxruntime as ort
from onnx import TensorProto, helper

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

PINNED = {
    "palm": "78ff51c38496b7fc8b8ebdb6cc8c1abb02fa6c38427c6848254cdaba57fcce7c",
    "hand": "db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c",
}
SIDE = {"palm": 192, "hand": 224}


def _drop_input_transpose(g, nodes):
    first = [n for n in nodes if g.input[0].name in n.input]
    assert len(first) == 1 and first[0].op_type == "Transpose", [n.op_type for n in first]
    assert list(first[0].attribute[0].ints) == [0, 3, 1, 2], first[0].attribute
    planes = first[0].output[0]
    nodes = [n for n in nodes if n is not first[0]]
    for n in nodes:
        n.input[:] = ["planes" if i == planes else i for i in n.input]
    return nodes


def _needed(producer, names):
    needed, stack = set(), list(names)
    while stack:
        tensor = stack.pop()
        node = producer.get(tensor)
        if node is None or id(node) in needed:
            continue
        needed.add(id(node))
        stack.extend(node.input)
    return needed


def _finish(original, g, nodes, side, outputs, name):
    used = {i for n in nodes for i in n.input}
    inits = [i for i in g.initializer if i.name in used]
    inp = helper.make_tensor_value_info("planes", TensorProto.FLOAT, [1, 3, side, side])
    outs = [helper.make_tensor_value_info(n, TensorProto.FLOAT, shape) for n, shape in outputs]
    graph = helper.make_graph(nodes, name, [inp], outs, inits)
    made = helper.make_model(graph, opset_imports=[o for o in original.opset_import if o.domain == ""],
                             producer_name="lamp-npu-tools")
    made.ir_version = original.ir_version
    made = onnx.shape_inference.infer_shapes(made)
    onnx.checker.check_model(made, full_check=True)
    return made


def _conv_before_resize(g, nodes):
    """Each bilinear Resize whose one reader is a 1 x 1 Conv: the Conv moved
    before it (the two commute: a 1 x 1 Conv mixes channels pixel by pixel,
    bilinear weights sum to 1, so even the bias passes through).

    The palm's two FPN steps are Resize -> Conv 1 x 1 -> PRelu -> Add (the
    backbone's skip). Exported as they are, the .nb computes Conv + skip:
    the PRelu between the Conv and the Add is lost when the export fuses
    the Add into the Conv (Vivante's simulator, probe_palm.py: the .nb's
    sum is p086 + p067 to 0.2-0.7 %; ACUITY's own simulation keeps the
    PRelu). With the Conv first, the PRelu follows the Resize, not a Conv,
    and the .nb keeps it."""
    inits = {i.name: i for i in g.initializer}
    readers = {}
    for n in nodes:
        for i in n.input:
            readers.setdefault(i, []).append(n)
    moved = 0
    for r in [n for n in nodes if n.op_type == "Resize"]:
        after = readers.get(r.output[0], [])
        if len(after) != 1 or after[0].op_type != "Conv":
            continue
        c = after[0]
        attrs = {a.name: onnx.helper.get_attribute_value(a) for a in c.attribute}
        w = onnx.numpy_helper.to_array(inits[c.input[1]])
        if w.shape[2:] != (1, 1) or attrs.get("group", 1) != 1 or list(attrs.get("strides", [1, 1])) != [1, 1] \
                or any(attrs.get("pads", [0, 0, 0, 0])):
            continue
        sizes = onnx.numpy_helper.to_array(inits[r.input[3]]).copy()
        sizes[1] = w.shape[0]
        new_sizes = onnx.numpy_helper.from_array(sizes.astype(np.int64), r.input[3] + "_after_conv")
        g.initializer.append(new_sizes)
        small = c.output[0] + "_before_resize"
        c.input[0], out = r.input[0], c.output[0]
        c.output[0] = small
        r.input[0], r.input[3] = small, new_sizes.name
        r.output[0] = out
        nodes.remove(c)
        nodes.insert(nodes.index(r), c)
        moved += 1
    return moved


def cut_palm_full(original, conv_first=True):
    m = onnx.ModelProto()
    m.CopyFrom(original)
    g = m.graph
    producer = {o: n for n in g.node for o in n.output}
    keep = {"Identity": "regressors", "Identity_1": "scores"}
    nodes = [n for n in g.node if id(n) in _needed(producer, list(keep))]
    nodes = _drop_input_transpose(g, nodes)
    if conv_first:
        assert _conv_before_resize(g, nodes) == 2
    for n in nodes:
        n.output[:] = [keep.get(o, o) for o in n.output]
    outputs = [("regressors", [1, 2016, 18]), ("scores", [1, 2016, 1])]
    return _finish(original, g, nodes, 192, outputs, "palm_detection_mediapipe")


def cut_palm(original, sigmoid):
    m = onnx.ModelProto()
    m.CopyFrom(original)
    g = m.graph
    producer = {o: n for n in g.node for o in n.output}
    heads = {}
    for out_name, kind in (("Identity", "box"), ("Identity_1", "score")):
        concat = producer[out_name]
        assert concat.op_type == "Concat", concat.op_type
        for stride, src in zip((8, 16), concat.input):
            reshape = producer[src]
            assert reshape.op_type == "Reshape", reshape.op_type
            transpose = producer[reshape.input[0]]
            assert transpose.op_type == "Transpose" and list(transpose.attribute[0].ints) == [0, 2, 3, 1]
            conv = producer[transpose.input[0]]
            assert conv.op_type == "Conv", conv.op_type
            assert f"palm_{stride}" in conv.name, (conv.name, stride)
            heads[f"{kind}_{stride}"] = conv
    nodes = [n for n in g.node if id(n) in _needed(producer, [c.output[0] for c in heads.values()])]
    nodes = _drop_input_transpose(g, nodes)
    rename = {c.output[0]: k for k, c in heads.items()}
    for n in nodes:
        n.output[:] = [rename.get(o, o) for o in n.output]
    if sigmoid:
        for k in ("score_8", "score_16"):
            for n in nodes:
                n.output[:] = [k + "_logits" if o == k else o for o in n.output]
            nodes.append(helper.make_node("Sigmoid", [k + "_logits"], [k], name=k + "_sigmoid"))
    outputs = [("box_8", [1, 36, 24, 24]), ("box_16", [1, 108, 12, 12]),
               ("score_8", [1, 2, 24, 24]), ("score_16", [1, 6, 12, 12])]
    return _finish(original, g, nodes, 192, outputs, "palm_detection_mediapipe_heads")


def cut_hand(original):
    m = onnx.ModelProto()
    m.CopyFrom(original)
    g = m.graph
    producer = {o: n for n in g.node for o in n.output}
    keep = {"Identity": "landmarks", "Identity_1": "presence", "Identity_2": "handedness"}
    assert producer["Identity_1"].op_type == "Sigmoid" and producer["Identity_2"].op_type == "Sigmoid"
    nodes = [n for n in g.node if id(n) in _needed(producer, list(keep))]
    assert not any("Identity_3" in n.output for n in nodes)
    nodes = _drop_input_transpose(g, nodes)
    for n in nodes:
        n.output[:] = [keep.get(o, o) for o in n.output]
    gap = [n for n in nodes if n.op_type == "GlobalAveragePool"]
    assert len(gap) == 1
    shapes = onnx.shape_inference.infer_shapes(m).graph.value_info
    dims = {v.name: [d.dim_value for d in v.type.tensor_type.shape.dim] for v in shapes}
    _, ch, kh, kw = dims[gap[0].input[0]]
    weight = np.full((ch, 1, kh, kw), 1.0 / (kh * kw), np.float32)
    g.initializer.append(onnx.numpy_helper.from_array(weight, "gap_as_depthwise_weight"))
    conv = helper.make_node("Conv", [gap[0].input[0], "gap_as_depthwise_weight"], list(gap[0].output),
                            name="gap_as_depthwise", group=ch, kernel_shape=[kh, kw], pads=[0, 0, 0, 0],
                            strides=[1, 1])
    nodes[nodes.index(gap[0])] = conv
    outputs = [("landmarks", [1, 63]), ("presence", [1, 1]), ("handedness", [1, 1])]
    return _finish(original, g, nodes, 224, outputs, "handpose_estimation_mediapipe_landmarks")


def check(kind, original, made, sigmoid):
    import hands_npu_common as hc
    rng = np.random.default_rng(11)
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    a = ort.InferenceSession(original.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    b = ort.InferenceSession(made.SerializeToString(), opts, providers=["CPUExecutionProvider"])
    side = SIDE[kind]
    worst = 0.0
    for _ in range(4):
        x = rng.uniform(0, 1, (1, side, side, 3)).astype(np.float32)
        ra = a.run(None, {"input_1": x})
        rb = b.run(None, {"planes": x.transpose(0, 3, 1, 2).copy()})
        if kind == "palm" and len(rb) == 2:
            worst = max(worst, float(np.abs(ra[0] - rb[0]).max()), float(np.abs(ra[1] - rb[1]).max()))
        elif kind == "palm":
            boxes, scores = hc.palm_from_nchw(dict(zip([o.name for o in b.get_outputs()], rb)))
            want = ra[1][0, :, 0]
            if sigmoid:
                want = 1 / (1 + np.exp(-want.astype(np.float64)))
            worst = max(worst, float(np.abs(ra[0][0] - boxes).max()), float(np.abs(want - scores).max()))
        else:
            for p, q in zip(ra[:3], rb):
                worst = max(worst, float(np.abs(p.reshape(-1) - q.reshape(-1)).max()))
    return worst


def main():
    kind, src, dst = sys.argv[1:4]
    heads = "--heads" in sys.argv[4:]
    sigmoid = "--sigmoid" in sys.argv[4:]
    if sigmoid and not heads:
        sys.exit("--sigmoid goes with --heads")
    raw = open(src, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != PINNED[kind]:
        sys.exit(f"{src}: sha256 {digest} is not the pinned {kind} model")
    original = onnx.load_from_string(raw)
    if kind == "palm":
        made = cut_palm(original, sigmoid) if heads else cut_palm_full(original, "--resize-first" not in sys.argv)
    else:
        made = cut_hand(original)
    worst = check(kind, original, made, sigmoid)
    print(f"cut vs original: max abs difference {worst:.3g}")
    if worst > 1e-3:
        sys.exit("the cut graph does not match the original")
    onnx.save(made, dst)
    print(f"wrote {dst}: {dict(Counter(n.op_type for n in made.graph.node))}, sha256 "
          f"{hashlib.sha256(open(dst, 'rb').read()).hexdigest()}")


if __name__ == "__main__":
    main()
