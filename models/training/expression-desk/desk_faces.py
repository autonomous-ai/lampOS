"""Desk-size training faces for the expression model's last layer (#1671): each labelled 320x240 frame (a dataset
photo set in a mid-grey frame with the face 52 or 64 px tall, as lamp-vision-evals `tools/mood/make_frames.py` makes
them), YuNet's largest face (OpenCV's FaceDetectorYN on the eyes' own YuNet), its box cut square on its longer side
and enlarged to 224 as the eyes cut it (`expression::cut`, `Cut::bytes`), then HSEmotion B0's pooled 1280 features.
Numbers only; no picture is shown or kept.

  python3 -I desk_faces.py ENET_B0_ONNX YUNET_ONNX FRAMES_DIR LABELS_TSV OUT_NPZ

LABELS_TSV lines: `<n>\t<label>\t<split>`, the frame `FRAMES_DIR/<n>.jpg`. OUT_NPZ holds stems, labels and the
features (float16).
"""
import os
import sys

import cv2
import numpy as np
import onnx
import onnxruntime as ort
from PIL import Image

MEAN = np.array([0.485, 0.456, 0.406], np.float32)
STD = np.array([0.229, 0.224, 0.225], np.float32)


def crop(picture, box, side=224):
    """The box square on its longer side around its middle, enlarged to `side` (bilinear), normalised."""
    x, y, w, h = box
    size = max(w, h)
    cx, cy = x + w / 2.0, y + h / 2.0
    left, top = cx - size / 2.0, cy - size / 2.0
    face = picture.crop((int(round(left)), int(round(top)), int(round(left + size)), int(round(top + size))))
    face = face.resize((side, side), Image.BILINEAR)
    return ((np.asarray(face, np.float32) / 255.0 - MEAN) / STD).transpose(2, 0, 1)


def features_session(model):
    """B0 with its last layer's input (the pooled features) as a second output."""
    m = onnx.load(model)
    gemm = [n for n in m.graph.node if n.op_type == "Gemm"][-1]
    m.graph.output.append(onnx.helper.make_tensor_value_info(gemm.input[0], onnx.TensorProto.FLOAT, None))
    return ort.InferenceSession(m.SerializeToString(), providers=["CPUExecutionProvider"])


def main():
    model, yunet, frames, labels, out = sys.argv[1:6]
    det = cv2.FaceDetectorYN.create(yunet, "", (320, 240), 0.3, 0.3, 50)
    session = features_session(model)
    name = session.get_inputs()[0].name
    stems, labs, feats, batch, meta = [], [], [], [], []

    def flush():
        if batch:
            _, fe = session.run(None, {name: np.stack(batch)})
            feats.append(fe.reshape(len(batch), -1).astype(np.float16))
            for s, lab in meta:
                stems.append(s)
                labs.append(lab)
            batch.clear()
            meta.clear()

    for line in open(labels):
        n, label = line.rstrip("\n").split("\t")[:2]
        path = os.path.join(frames, n + ".jpg")
        img = cv2.imread(path)
        if img is None:
            continue
        _, faces = det.detect(img)
        if faces is None or len(faces) == 0:
            continue
        face = max(faces, key=lambda f: f[2] * f[3])
        batch.append(crop(Image.open(path).convert("RGB"), [float(v) for v in face[:4]]))
        meta.append((n, label))
        if len(batch) == 64:
            flush()
    flush()
    np.savez(out, stems=np.array(stems), labels=np.array(labs), feats=np.concatenate(feats))
    print(out, len(stems), "faces")


if __name__ == "__main__":
    main()
