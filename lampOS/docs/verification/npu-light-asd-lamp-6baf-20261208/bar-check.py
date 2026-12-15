"""Per frame: the pinned files' NPU scores against the Mac's ONNX scores at bar 0 and bar 0.4 (the lamp's raw outputs)."""
import sys, os, json
import numpy as np, torch
TA = sys.argv[2]
sys.path.insert(0, TA)
import asd_ami  # noqa: E402
D = sys.argv[1]
ref = np.load(f"{D}/ref.npz")
NB = os.environ["ASD_NB_DIR"]
mv = json.load(open(f"{NB}/asd_visual_conv3d_int16.nbg_meta.json"))
fl_v = list(mv["Outputs"].values())[0]["quantize"]["fl"]
names = [l.strip() for l in open(f"{D}/pack/names.txt") if l.strip()]
model, fc = asd_ami.load_model(os.environ["ASD_MODEL"])
npu, onnx = [], []
for n in names:
    v = np.fromfile(f"{D}/out/asd_visual_conv3d_int16/raw/{n}_o0.dat", dtype="<i2").astype(np.float32).reshape(1, 25, 128) / 2 ** fl_v
    a = np.fromfile(f"{D}/out/asd_audio_int16/raw/{n}_o0.dat", dtype="<f2").astype(np.float32).reshape(1, 25, 128)
    with torch.no_grad():
        sc = fc(model.forward_audio_visual_backend(torch.from_numpy(a), torch.from_numpy(v)))[:, 1].numpy()
    npu.append(sc); onnx.append(ref[f"{n}_score"])
npu = np.concatenate(npu); onnx = np.concatenate(onnx)
print(f"frames {len(npu)}; score max|npu-onnx| {np.abs(npu - onnx).max():.4f}")
for bar in (0.0, 0.4):
    flipped = int(((npu > bar) != (onnx > bar)).sum())
    print(f"bar {bar}: frames on the other side {flipped} of {len(npu)}; nearest NPU score to the bar {np.abs(npu - bar).min():.3f}, nearest ONNX score {np.abs(onnx - bar).min():.3f}")
