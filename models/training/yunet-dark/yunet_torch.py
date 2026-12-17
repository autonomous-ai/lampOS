"""YuNet's cut graph (cut_yunet.py's, 1x3x256x320, twelve NCHW outputs, cls and obj after their Sigmoid) as a
trainable torch module, and its weights written back into the ONNX graphs.

The graph is interpreted node by node (Conv, Relu, Sigmoid, MaxPool, Resize nearest x2, Add): every Conv's weight
and bias initializer becomes a parameter under its own ONNX name, so writing back is by name, and the graph that
comes out is the same graph with new numbers (same ops, same shapes, same names), which tract, onnxruntime and
ACUITY read as they read the original.
"""
import numpy as np
import onnx
import torch
import torch.nn.functional as F
from onnx import numpy_helper

OUTPUTS = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
           "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]


def _attrs(node):
    return {a.name: onnx.helper.get_attribute_value(a) for a in node.attribute}


class YuNet(torch.nn.Module):
    def __init__(self, onnx_path, logits=False):
        """logits: give cls and obj before their Sigmoid (for a numerically stable loss); the graph's own outputs
        are after it."""
        super().__init__()
        model = onnx.load(onnx_path)
        g = model.graph
        inits = {i.name: numpy_helper.to_array(i) for i in g.initializer}
        self.input_name = g.input[0].name
        self.logits = logits
        self.params = torch.nn.ParameterDict()
        self.keys = {}
        self.consts = {}
        self.nodes = []
        for n in g.node:
            a = _attrs(n)
            if n.op_type == "Conv":
                w, b = n.input[1], n.input[2] if len(n.input) > 2 else None
                for name in (w, b):
                    if name is not None and name not in self.keys:
                        key = f"p{len(self.keys)}"
                        self.keys[name] = key
                        self.params[key] = torch.nn.Parameter(torch.from_numpy(inits[name].copy()))
                self.nodes.append(("Conv", n.input[0], w, b, n.output[0],
                                   dict(stride=tuple(a.get("strides", [1, 1])), padding=tuple(a.get("pads", [0, 0, 0, 0])[:2]),
                                        dilation=tuple(a.get("dilations", [1, 1])), groups=a.get("group", 1))))
                assert a.get("pads", [0, 0, 0, 0])[:2] == a.get("pads", [0, 0, 0, 0])[2:], "asymmetric pads"
            elif n.op_type in ("Relu", "Sigmoid"):
                self.nodes.append((n.op_type, n.input[0], None, None, n.output[0], {}))
            elif n.op_type == "MaxPool":
                assert a.get("pads", [0, 0, 0, 0]) == [0, 0, 0, 0] and a.get("ceil_mode", 0) == 0
                self.nodes.append(("MaxPool", n.input[0], None, None, n.output[0],
                                   dict(kernel_size=tuple(a["kernel_shape"]), stride=tuple(a["strides"]))))
            elif n.op_type == "Resize":
                assert a["mode"] == b"nearest" and a["coordinate_transformation_mode"] == b"asymmetric"
                scales = inits[n.input[2]]
                assert list(scales) == [1, 1, 2, 2], scales
                self.nodes.append(("Resize", n.input[0], None, None, n.output[0], {}))
            elif n.op_type == "Add":
                self.nodes.append(("Add", n.input[0], n.input[1], None, n.output[0], {}))
            else:
                raise ValueError(f"op {n.op_type} not handled")
        # The Sigmoids that make cls_* and obj_* (cut_yunet.py puts them last).
        self.sigmoid_out = {n.output[0] for n in g.node if n.op_type == "Sigmoid" and n.output[0] in OUTPUTS}

    def forward(self, x):
        env = {self.input_name: x}
        for op, i0, i1, i2, out, kw in self.nodes:
            if op == "Conv":
                w = self.params[self.keys[i1]]
                b = self.params[self.keys[i2]] if i2 is not None else None
                env[out] = F.conv2d(env[i0], w, b, **kw)
            elif op == "Relu":
                env[out] = F.relu(env[i0])
            elif op == "Sigmoid":
                env[out] = env[i0] if (self.logits and out in self.sigmoid_out) else torch.sigmoid(env[i0])
            elif op == "MaxPool":
                env[out] = F.max_pool2d(env[i0], **kw)
            elif op == "Resize":
                env[out] = F.interpolate(env[i0], scale_factor=2, mode="nearest")
            elif op == "Add":
                env[out] = env[i0] + env[i1]
        return [env[name] for name in OUTPUTS]

    def write_onnx(self, src_path, dst_path):
        """src_path's graph with this module's weights, by initializer name. Works for the original graph and the
        cut one: they share the Conv initializers."""
        model = onnx.load(src_path)
        done = 0
        for init in model.graph.initializer:
            if init.name in self.keys:
                arr = self.params[self.keys[init.name]].detach().cpu().numpy().astype(np.float32)
                assert tuple(arr.shape) == tuple(init.dims), init.name
                init.CopyFrom(numpy_helper.from_array(arr, init.name))
                done += 1
        assert done == len(self.keys), (done, len(self.keys))
        onnx.save(model, dst_path)
        return done


def check_against_onnx(onnx_path, atol=1e-3):
    """The module's outputs against onnxruntime's on random pictures: the largest difference."""
    import onnxruntime as ort
    m = YuNet(onnx_path).eval()
    sess = ort.InferenceSession(onnx_path, providers=["CPUExecutionProvider"])
    rng = np.random.default_rng(3)
    worst = 0.0
    for _ in range(2):
        x = rng.uniform(0, 255, (1, 3, 256, 320)).astype(np.float32)
        ref = sess.run(OUTPUTS, {sess.get_inputs()[0].name: x})
        with torch.no_grad():
            got = m(torch.from_numpy(x))
        for r, g in zip(ref, got):
            worst = max(worst, float(np.abs(r - g.numpy()).max()))
    return worst


if __name__ == "__main__":
    import sys
    print("largest difference against onnxruntime:", check_against_onnx(sys.argv[1]))
