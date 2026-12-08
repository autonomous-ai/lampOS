"""YuNet's CPU decode, as lampOS's eyes do it, and the float model's runs.

The decode is a line-by-line port of `lampOS/crates/eyes/src/faces.rs`
(`decode`, origin/lamp-voice): YuNet 2023mar is anchor-free, one prior point
per cell at strides 8, 16 and 32; score = sqrt(cls * obj), least 0.6; box
centre (col + dx, row + dy) * stride, size exp(dw, dh) * stride; marks
(col + mx, row + my) * stride; boxes that are not finite, smaller than 4 px,
larger than the picture or centred off it are dropped; then greedy NMS keeps a
box that overlaps every kept one by 0.3 IoU or less.
"""
import numpy as np

WIDTH, HEIGHT = 320, 256
STRIDES = (8, 16, 32)
LEAST_SCORE = 0.6
SAME_FACE = 0.3
OUTPUTS = ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
           "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]


def nchw_to_cells(outputs):
    """The cut model's twelve NCHW outputs as the original's (cells, C)."""
    cells = []
    for out in outputs:
        out = np.asarray(out, dtype=np.float32)
        c = out.shape[1]
        cells.append(out.reshape(c, -1).T.copy())
    return cells


def overlap(a, b):
    across = min(a["x"] + a["w"], b["x"] + b["w"]) - max(a["x"], b["x"])
    down = min(a["y"] + a["h"], b["y"] + b["h"]) - max(a["y"], b["y"])
    shared = max(across, 0.0) * max(down, 0.0)
    return shared / max(a["w"] * a["h"] + b["w"] * b["h"] - shared, 1e-6)


def decode(cells, width=WIDTH, height=HEIGHT, least=LEAST_SCORE):
    """Faces from twelve (cells, C) outputs, best first."""
    assert len(cells) == 12
    faces = []
    for level, stride in enumerate(STRIDES):
        columns, rows = width // stride, height // stride
        n = columns * rows
        face = cells[level].reshape(-1)
        obj = cells[3 + level].reshape(-1)
        boxes = cells[6 + level].reshape(n, 4)
        marks = cells[9 + level].reshape(n, 10)
        assert face.size == n and obj.size == n
        with np.errstate(invalid="ignore", over="ignore"):
            score = np.sqrt(np.clip(face, 0, 1) * np.clip(obj, 0, 1))
        for cell in np.nonzero(score >= least)[0]:
            col, row = float(cell % columns), float(cell // columns)
            step = float(stride)
            with np.errstate(over="ignore"):
                w = float(np.exp(np.float32(boxes[cell, 2]))) * step
                h = float(np.exp(np.float32(boxes[cell, 3]))) * step
            f = {
                "score": float(score[cell]),
                "x": (col + float(boxes[cell, 0])) * step - w / 2,
                "y": (row + float(boxes[cell, 1])) * step - h / 2,
                "w": w,
                "h": h,
                "marks": [((float(marks[cell, 2 * k]) + col) * step,
                           (float(marks[cell, 2 * k + 1]) + row) * step) for k in range(5)],
            }
            cx, cy = f["x"] + w / 2, f["y"] + h / 2
            values = [f["x"], f["y"], w, h] + [v for p in f["marks"] for v in p]
            sane = (all(np.isfinite(v) for v in values)
                    and 4.0 <= w <= width and 4.0 <= h <= height
                    and 0.0 <= cx <= width and 0.0 <= cy <= height)
            if sane:
                faces.append(f)
    faces.sort(key=lambda f: -f["score"])
    kept = []
    for f in faces:
        if all(overlap(k, f) <= SAME_FACE for k in kept):
            kept.append(f)
    return kept


def box_iou(a, b):
    ix = max(0.0, min(a["x"] + a["w"], b["x"] + b["w"]) - max(a["x"], b["x"]))
    iy = max(0.0, min(a["y"] + a["h"], b["y"] + b["h"]) - max(a["y"], b["y"]))
    inter = ix * iy
    return inter / max(a["w"] * a["h"] + b["w"] * b["h"] - inter, 1e-9)


def match(ref, got, least=0.5):
    pairs = sorted(((box_iou(r, g), i, j) for i, r in enumerate(ref) for j, g in enumerate(got)),
                   reverse=True)
    used_r, used_g, out = set(), set(), []
    for v, i, j in pairs:
        if v < least:
            break
        if i in used_r or j in used_g:
            continue
        used_r.add(i)
        used_g.add(j)
        out.append((i, j, v))
    return out


def session(model_path, width=WIDTH, height=HEIGHT):
    """An onnxruntime CPU session for a YuNet graph at width x height."""
    import onnx
    import onnxruntime as ort
    m = onnx.load(model_path)
    dims = m.graph.input[0].type.tensor_type.shape.dim
    for d, v in zip(dims, [1, 3, height, width]):
        d.Clear()
        d.dim_value = v
    for o in m.graph.output:
        for d in o.type.tensor_type.shape.dim:
            d.Clear()
            d.dim_param = "?"
    del m.graph.value_info[:]
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 4
    opts.log_severity_level = 3
    return ort.InferenceSession(m.SerializeToString(), opts, providers=["CPUExecutionProvider"])


def bgr_tensor(image_bgr):
    """An HxWx3 BGR u8 image as the detector's 1x3xHxW float input, 0..255."""
    return np.ascontiguousarray(image_bgr.transpose(2, 0, 1)[None].astype(np.float32))


def run_cut(sess, image_bgr):
    """The cut model's outputs on one image, as (cells, C) arrays."""
    name = sess.get_inputs()[0].name
    return nchw_to_cells(sess.run(OUTPUTS, {name: bgr_tensor(image_bgr)}))


def run_original(sess, image_bgr):
    """The original model's outputs on one image, already (cells, C)."""
    name = sess.get_inputs()[0].name
    return [o.reshape(o.shape[1], o.shape[2]) for o in sess.run(OUTPUTS, {name: bgr_tensor(image_bgr)})]
