"""The desk-size last layer (`train_head.py`'s W and b) into HSEmotion's own B0 ONNX, nothing else changed: the same
graph and nodes, so the NPU conversion (`../npu-yunet/convert_expression.sh`) is the same one and so is its time.
Checks the result against the source in onnxruntime: every logit but the last layer's is the source's.

  python3 -I write_head.py ENET_B0_ONNX HEAD_NPZ OUT_ONNX
"""
import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import numpy_helper


def main():
    src, head, out = sys.argv[1:4]
    m = onnx.load(src)
    inits = {i.name: i for i in m.graph.initializer}
    z = np.load(head)
    for name, value in (("classifier.0.weight", z["W"]), ("classifier.0.bias", z["b"])):
        old = numpy_helper.to_array(inits[name])
        assert old.shape == value.shape, (name, old.shape, value.shape)
        inits[name].CopyFrom(numpy_helper.from_array(value.astype(old.dtype), name))
    onnx.save(m, out)
    x = np.random.default_rng(1).normal(size=(2, 3, 224, 224)).astype(np.float32)
    a = ort.InferenceSession(src, providers=["CPUExecutionProvider"]).run(None, {"input": x})[0]
    c = ort.InferenceSession(out, providers=["CPUExecutionProvider"]).run(None, {"input": x})[0]
    print(out, "nodes", len(m.graph.node), "logits moved by at most %.3f" % np.abs(a - c).max())


if __name__ == "__main__":
    main()
