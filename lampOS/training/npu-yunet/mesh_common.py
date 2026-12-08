"""The eyes' Face Mesh V2 path, ported for the NPU work (lampOS
crates/eyes/src/mesh.rs, origin/lamp-voice).

- `crop`: `mesh::crop`, the face's box widened by 0.25 a side, turned so the
  eyes are level, 256 square, bilinear, red, green, blue, each value / 255,
  NHWC; outside the frame black. The picture is the eyes' 320x256 working
  picture (B, G, R planes), its frame `filled` (320x240 for a 640x480 or
  1280x960 camera frame).
- `mouth_open`: the inner lips' gap (points 13 and 14) over the face's
  height (10 to 152), what the speaking read takes.
"""
import numpy as np

SIDE = 256
MARGIN = 0.25
POINTS = 478
UPPER_LIP, LOWER_LIP, BROW, CHIN = 13, 14, 10, 152


def eye_line(face):
    (ex, ey), (ox, oy) = face["marks"][0], face["marks"][1]
    dx, dy = ox - ex, oy - ey
    if not (np.isfinite(dx) and np.isfinite(dy)) or np.hypot(dx, dy) < 1e-3:
        return None
    angle = np.arctan2(np.float32(dy), np.float32(dx))
    return float(np.sin(angle)), float(np.cos(angle))


def crop(image_bgr, face, filled):
    """The crop as `mesh::crop` makes it, values 0..255 (not yet / 255),
    float32 [256, 256, 3] RGB; and the mask of pixels inside the frame."""
    line = eye_line(face)
    if line is None:
        return None
    sin, cos = (np.float32(v) for v in line)
    f = np.float32
    cx = f(face["x"]) + f(face["w"]) / f(2)
    cy = f(face["y"]) + f(face["h"]) / f(2)
    side = max(f(face["w"]), f(face["h"])) * f(1 + 2 * MARGIN)
    step = side / f(SIDE)
    idx = (np.arange(SIDE, dtype=np.float32) + f(0.5)) * step - side / f(2)
    p = idx[None, :]
    q = idx[:, None]
    u = cx + p * cos - q * sin
    v = cy + p * sin + q * cos
    fx, fy = filled
    inside = (u >= 0) & (v >= 0) & (u <= f(fx - 1)) & (v <= f(fy - 1))
    u0 = np.floor(np.where(inside, u, 0)).astype(np.int64)
    v0 = np.floor(np.where(inside, v, 0)).astype(np.int64)
    u1 = np.minimum(u0 + 1, fx - 1)
    v1 = np.minimum(v0 + 1, fy - 1)
    du = (np.where(inside, u, 0) - u0).astype(np.float32)[..., None]
    dv = (np.where(inside, v, 0) - v0).astype(np.float32)[..., None]
    rgb = image_bgr[..., ::-1].astype(np.float32)
    value = (rgb[v0, u0] * (1 - du) * (1 - dv) + rgb[v0, u1] * du * (1 - dv)
             + rgb[v1, u0] * (1 - du) * dv + rgb[v1, u1] * du * dv)
    value[~inside] = 0
    return value.astype(np.float32)


def mouth_open(landmarks):
    pts = np.asarray(landmarks, dtype=np.float64).reshape(POINTS, 3)

    def apart(a, b):
        return float(np.hypot(pts[b, 0] - pts[a, 0], pts[b, 1] - pts[a, 1]))

    tall = apart(BROW, CHIN)
    gap = apart(UPPER_LIP, LOWER_LIP)
    return gap / tall if tall > 1e-3 else None


def session(model_path):
    import onnxruntime as ort
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 4
    opts.log_severity_level = 3
    return ort.InferenceSession(model_path, opts, providers=["CPUExecutionProvider"])


def landmarks(sess, crop01):
    """The model's 1434 numbers for one crop, values 0..1, [256, 256, 3]
    (HWC, as the eyes cut it): given in planes to the cut model, whose input
    is [1, 3, 256, 256], or as it is to the original."""
    first = sess.get_inputs()[0]
    x = np.asarray(crop01, np.float32).reshape(1, SIDE, SIDE, 3)
    if first.shape[1] == 3:
        x = x.transpose(0, 3, 1, 2).copy()
    return sess.run(None, {first.name: x})[0].reshape(-1)
