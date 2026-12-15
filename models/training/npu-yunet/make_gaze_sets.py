"""The ETH-XGaze ResNet-18's NPU calibration and held-out sets (convert_gaze.sh), from generated faces only (the
vision evals' data/strangers-big:
s0001-s0330 calibrate, s0341-s0410 held out, as the other conversions split them). Each face is set in a 1280x960
frame at two sizes (eyes about 80 and 40 px apart, a desk face and a far one), found by YuNet on the 320-across
picture, and normalised as run_models.py does (solvePnP of the five marks on MediaPipe's canonical face, focal 960,
0.6 m, 224x224). Writes float32 [1, 3, 224, 224] R, G, B, whole numbers 0..255 (the .nb takes the patch's bytes),
and the float model's (pitch, yaw) for each held-out patch.

Usage: make_gaze_sets.py STRANGERS_DIR YUNET.onnx CANONICAL.npy MODEL.onnx OUT_DIR
"""
import os, sys
import numpy as np, cv2, onnxruntime as ort

src, yunet, canon_path, model, out = sys.argv[1:6]
canon = np.load(canon_path)
EYE_R, EYE_L, NOSE = [33, 133], [362, 263], [240, 460]
MARK_MODEL = np.array([canon[EYE_R].mean(0), canon[EYE_L].mean(0), canon[1], canon[61], canon[291]], float)
KN = np.array([[960, 0, 112], [0, 960, 112], [0, 0, 1]], float)
K = np.array([[1000, 0, 640], [0, 1000, 480], [0, 0, 1]], float)  # a 1280x960 frame
det = cv2.FaceDetectorYN.create(yunet, '', (320, 256), 0.6, 0.3, 50)
sess = ort.InferenceSession(model, providers=['CPUExecutionProvider'])
MEAN = np.array([0.485, 0.456, 0.406], np.float32) * 255
STD = np.array([0.229, 0.224, 0.225], np.float32) * 255


def patch(img_bgr, side_px, rng):
    face = cv2.resize(img_bgr, (side_px, side_px), interpolation=cv2.INTER_AREA)
    frame = np.full((960, 1280, 3), 110, np.uint8)
    x0, y0 = rng.integers(200, 1280 - side_px - 200), rng.integers(100, 960 - side_px - 100)
    frame[y0:y0 + side_px, x0:x0 + side_px] = face
    pic = np.zeros((256, 320, 3), np.uint8)
    pic[:240] = cv2.resize(frame, (320, 240), interpolation=cv2.INTER_NEAREST)
    _, faces = det.detect(pic)
    if faces is None or not len(faces):
        return None
    f = max(faces, key=lambda f: f[3])
    marks = ((f[4:14].reshape(5, 2) + 0.5) * 4 - 0.5).astype(float)
    ok, rvec, tvec = cv2.solvePnP(MARK_MODEL, marks, K, np.zeros((1, 5)), np.zeros((3, 1)),
                                  np.array([[0], [0], [1.0]]), useExtrinsicGuess=True, flags=cv2.SOLVEPNP_ITERATIVE)
    R = cv2.Rodrigues(rvec)[0]
    centre = (canon @ R.T + tvec.reshape(3))[EYE_R + EYE_L + NOSE].mean(0)
    z = centre / np.linalg.norm(centre)
    y = np.cross(z, R[:, 0]); y /= np.linalg.norm(y)
    x = np.cross(y, z); x /= np.linalg.norm(x)
    W = KN @ np.diag([1, 1, 0.6 / np.linalg.norm(centre)]) @ np.vstack([x, y, z]) @ np.linalg.inv(K)
    p = cv2.warpPerspective(frame, W, (224, 224))[:, :, ::-1].astype(np.float32)  # RGB, 0..255
    return p.transpose(2, 0, 1)[None]


rng = np.random.default_rng(20261215)
for split, ids in (('calib', range(1, 331)), ('heldout', range(341, 411))):
    os.makedirs(os.path.join(out, split, 'bytes'), exist_ok=True)
    refs = []
    n = 0
    for i in ids:
        img = cv2.imread(os.path.join(src, f's{i:04d}.jpg'))
        if img is None:
            continue
        for tag, side in (('a', 420), ('b', 210)):
            x = patch(img, side, rng)
            if x is None:
                continue
            name = f's{i:04d}{tag}.npy'
            np.save(os.path.join(out, split, 'bytes', name), x)
            if split == 'heldout':
                y = sess.run(None, {'input': ((x[0].transpose(1, 2, 0) - MEAN) / STD).transpose(2, 0, 1)[None]})[0][0]
                refs.append((name, float(y[0]), float(y[1])))
            n += 1
    if refs:
        with open(os.path.join(out, split, 'float_outputs.tsv'), 'w') as f:
            f.writelines(f"{a}\t{b}\t{c}\n" for a, b, c in refs)
    print(split, n, 'patches')
