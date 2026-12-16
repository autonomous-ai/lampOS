"""SFace (the eyes' --recogniser) for the NPU check: the float print as the
eyes make it, likeness to kept prints, and the identity bars.

The eyes (crates/eyes/src/who.rs): the aligned crop is red, green and blue
planes, 112 x 112, values 0..255 (`who::align`); the model's output, 128
numbers, made of length one is the print (`Recogniser::print`); likeness is
the cosine (`who::likeness`), and a person's is the best over their kept
prints (`People::likeness_to`).
"""
import json

import numpy as np

SIDE = 112
PRINT = 128
CROP_VALUES = 3 * SIDE * SIDE
# The cut model's input: the crop scaled as the original's first two ops do
# (cut_sface.py), and as the .nb's pre-process node does.
MEAN, SCALE = 127.5, 0.0078125

# The bars a likeness is judged against (who.rs and identity.rs).
BARS = {
    "0.30 rematch, hold, the mismatch rule's under-0.30 (REMATCH_LIKENESS, HOLD_LIKENESS, NEAR_PERSON)": 0.30,
    "0.36 strict hold (#9601 STRICT_HOLD)": 0.36,
    "0.363 match (SAME_PERSON)": 0.363,
    "0.45 strict match (#9601 STRICT_SAME)": 0.45,
}


def session(onnx_path):
    import onnxruntime as ort
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 8
    opts.log_severity_level = 3
    return ort.InferenceSession(onnx_path, opts, providers=["CPUExecutionProvider"])


def unit(values):
    v = np.asarray(values, np.float64).reshape(-1)
    n = np.linalg.norm(v)
    return v / n if n > 1e-6 else None


def raw_of(sess, planes, cut=False):
    """The model's 128 numbers for one crop (planes [3, 112, 112], 0..255):
    the original takes it as it is, the cut model scaled."""
    x = np.asarray(planes, np.float32).reshape(1, 3, SIDE, SIDE)
    if cut:
        x = (x - np.float32(MEAN)) * np.float32(SCALE)
    return sess.run(None, {sess.get_inputs()[0].name: x})[0].reshape(-1)


def print_of(sess, planes, cut=False):
    return unit(raw_of(sess, planes, cut))


def likeness_to(kept, p):
    """A person's likeness: the best cosine over their kept prints."""
    return float(max(np.dot(k, p) for k in kept))


def people(path):
    """{name: [unit prints]} from an eyes people file."""
    data = json.load(open(path))
    return {person["name"]: [unit(p) for p in person["prints"]] for person in data["people"]}


def sides(value):
    """Which side of each bar a likeness is on (True: at or over)."""
    return {label: value >= bar for label, bar in BARS.items()}
