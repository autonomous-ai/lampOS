"""The planned hand path of pai-eyes (#5385's hands_bench models), run on this Mac
with onnxruntime: MediaPipe's palm detector (192x192) and hand landmarks (224x224),
OpenCV Zoo's 2023feb ONNX conversions, the same bytes hands_bench pins.

Pre- and post-processing follow OpenCV Zoo's mp_palmdet.py / mp_handpose.py
(Apache-2.0), rewritten here. Nothing is shown or written: numbers only.
"""
import hashlib
import os

import cv2 as cv
import numpy as np
import onnxruntime as ort

PALM_SHA = "78ff51c38496b7fc8b8ebdb6cc8c1abb02fa6c38427c6848254cdaba57fcce7c"
HAND_SHA = "db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c"


def _session(path, sha):
    with open(path, "rb") as f:
        data = f.read()
    if hashlib.sha256(data).hexdigest() != sha:
        raise SystemExit(f"{path}: not the pinned model")
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 1
    opts.inter_op_num_threads = 1
    return ort.InferenceSession(data, opts, providers=["CPUExecutionProvider"])


def palm_anchors():
    """MediaPipe's SSD anchors for the 192x192 palm detector: stride 8 (24x24,
    2 a cell) then stride 16 (12x12, 6 a cell: three layers of 2), centres only
    (fixed anchor size)."""
    out = []
    for grid, per in ((24, 2), (12, 6)):
        for y in range(grid):
            for x in range(grid):
                for _ in range(per):
                    out.append(((x + 0.5) / grid, (y + 0.5) / grid))
    return np.array(out, dtype=np.float32)


class Palms:
    SIDE = 192

    def __init__(self, model_dir, score=0.5, nms=0.3):
        self.net = _session(os.path.join(model_dir, "palm_detection_mediapipe_2023feb.onnx"), PALM_SHA)
        self.anchors = palm_anchors()
        self.score, self.nms = score, nms

    def __call__(self, bgr):
        h, w = bgr.shape[:2]
        ratio = min(self.SIDE / h, self.SIDE / w)
        nh, nw = int(h * ratio), int(w * ratio)
        img = cv.resize(bgr, (nw, nh))
        top, left = (self.SIDE - nh) // 2, (self.SIDE - nw) // 2
        img = cv.copyMakeBorder(img, top, self.SIDE - nh - top, left, self.SIDE - nw - left,
                                cv.BORDER_CONSTANT, value=(0, 0, 0))
        blob = cv.cvtColor(img, cv.COLOR_BGR2RGB).astype(np.float32)[None] / 255.0
        pad = (np.array([left, top]) / ratio).astype(np.int32)
        raw, score = self.net.run(None, {"input_1": blob})
        score = 1 / (1 + np.exp(-score[0, :, 0].astype(np.float64)))
        scale = max(w, h)
        d = raw[0]
        cxy = d[:, :2] / self.SIDE
        wh = d[:, 2:4] / self.SIDE
        xy1 = (cxy - wh / 2 + self.anchors) * scale - pad
        xy2 = (cxy + wh / 2 + self.anchors) * scale - pad
        boxes = np.concatenate([xy1, xy2], 1)
        keep = cv.dnn.NMSBoxes(boxes.tolist(), score.tolist(), self.score, self.nms)
        keep = np.array(keep, dtype=np.int64).reshape(-1)
        out = []
        for i in keep:
            lm = (d[i, 4:].reshape(7, 2) / self.SIDE + self.anchors[i]) * scale - pad
            out.append({"box": boxes[i], "lm": lm, "score": float(score[i])})
        out.sort(key=lambda p: -p["score"])
        return out


def _crop_pad(image, box, enlarge, shift, rotation):
    wh = box[1] - box[0]
    box = box + np.array(shift) * wh
    c = box.sum(0) / 2
    wh = box[1] - box[0]
    half = wh * enlarge / 2
    box = np.array([c - half, c + half]).astype(np.int32)
    box[:, 0] = np.clip(box[:, 0], 0, image.shape[1])
    box[:, 1] = np.clip(box[:, 1], 0, image.shape[0])
    crop = image[box[0][1]:box[1][1], box[0][0]:box[1][0]]
    if crop.size == 0:
        return None, box, None
    side = int(np.linalg.norm(crop.shape[:2])) if rotation else int(max(crop.shape[:2]))
    ph, pw = side - crop.shape[0], side - crop.shape[1]
    left, top = pw // 2, ph // 2
    crop = cv.copyMakeBorder(crop, top, ph - top, left, pw - left, cv.BORDER_CONSTANT, value=(0, 0, 0))
    return crop, box, box[0] - [left, top]


class Landmarks:
    SIDE = 224

    def __init__(self, model_dir, conf=0.5):
        self.net = _session(os.path.join(model_dir, "handpose_estimation_mediapipe_2023feb.onnx"), HAND_SHA)
        self.conf = conf

    def __call__(self, bgr, palm):
        """21 landmarks (x, y in the picture's pixels, z) for one palm, or None."""
        box = palm["box"].reshape(2, 2)
        if np.any(box[1] - box[0] <= 1):
            return None
        image, box, bias = _crop_pad(bgr, box, 4, [0, 0], True)
        if image is None:
            return None
        image = cv.cvtColor(image, cv.COLOR_BGR2RGB)
        lm7 = palm["lm"] - bias
        p1, p2 = lm7[0], lm7[2]
        rad = np.pi / 2 - np.arctan2(-(p2[1] - p1[1]), p2[0] - p1[0])
        rad = rad - 2 * np.pi * np.floor((rad + np.pi) / (2 * np.pi))
        angle = np.rad2deg(rad)
        centre = (box - bias).sum(0) / 2
        rot = cv.getRotationMatrix2D((float(centre[0]), float(centre[1])), float(angle), 1.0)
        rotated = cv.warpAffine(image, rot, (image.shape[1], image.shape[0]))
        hom = np.c_[lm7, np.ones(7)]
        rlm = np.array([hom @ rot[0], hom @ rot[1]])
        rbox = np.array([rlm.min(1), rlm.max(1)])
        crop, rbox, _ = _crop_pad(rotated, rbox, 3, [0, -0.4], False)
        if crop is None:
            return None
        blob = cv.resize(crop, (self.SIDE, self.SIDE), interpolation=cv.INTER_AREA).astype(np.float32)[None] / 255.0
        lms, conf, handed, _world = self.net.run(None, {"input_1": blob})
        conf = float(conf[0][0])
        if conf < self.conf:
            return None
        lms = lms[0].reshape(21, 3).copy()
        scale = max((rbox[1] - rbox[0]) / self.SIDE)
        lms[:, :2] = (lms[:, :2] - self.SIDE / 2) * scale
        lms[:, 2] *= scale
        crot = cv.getRotationMatrix2D((0, 0), float(angle), 1.0)
        xy = lms[:, :2] @ crot[:, :2]
        rc = np.array([[rot[0][0], rot[1][0]], [rot[0][1], rot[1][1]]])
        t = np.array([rot[0][2], rot[1][2]])
        inv = np.c_[rc, [-(rc[0] @ t), -(rc[1] @ t)]]
        c = np.append(rbox.sum(0) / 2, 1)
        orig = np.array([c @ inv[0], c @ inv[1]])
        lms[:, :2] = xy + orig + bias
        return {"lm": lms, "conf": conf, "right": float(handed[0][0])}


class MoveNet:
    """MoveNet SinglePose Lightning (float, Xenova's ONNX of the v4 model the lamp
    ships as int16 on the NPU). Whole picture letterboxed on black, as pai-npu's
    first frame of a client is. 17 COCO keypoints (x, y in pixels, score)."""

    SIDE = 192

    def __init__(self, model_dir):
        path = os.path.join(model_dir, "movenet_singlepose_lightning_xenova.onnx")
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = 1
        self.net = ort.InferenceSession(path, opts, providers=["CPUExecutionProvider"])

    def __call__(self, bgr):
        h, w = bgr.shape[:2]
        s = max(h, w)
        top, left = (s - h) // 2, (s - w) // 2
        sq = cv.copyMakeBorder(bgr, top, s - h - top, left, s - w - left, cv.BORDER_CONSTANT, value=(0, 0, 0))
        img = cv.resize(sq, (self.SIDE, self.SIDE))
        img = cv.cvtColor(img, cv.COLOR_BGR2RGB).astype(np.int32)[None]
        out = self.net.run(None, {"input": img})[0][0, 0]
        kp = np.zeros((17, 3), np.float32)
        kp[:, 0] = out[:, 1] * s - left
        kp[:, 1] = out[:, 0] * s - top
        kp[:, 2] = out[:, 2]
        return kp
