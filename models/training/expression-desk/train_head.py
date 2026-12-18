"""The expression model's desk-size last layer (#1671): HSEmotion B0's classifier (1280 -> 8, the same eight
expressions in the same order) learned again on desk-size faces (`desk_faces.py`), starting from the original layer
and held near it (an L2 pull of LAMBDA toward it), with class weights balancing the eight. Everything before the layer
is HSEmotion's, unchanged. Deterministic (seed 0, CPU).

  python3 -I train_head.py ENET_B0_ONNX OUT_NPZ FACES_NPZ... [--lam 1e-3] [--epochs 15]

The 18 Dec model: FACES_NPZ RAF-DB train (52 px) then AffectNet-short train (64 px), --lam 1e-3 --epochs 15.
OUT_NPZ holds W [8, 1280] and b [8]; `write_head.py` puts them into the ONNX.
"""
import sys

import numpy as np
import onnx
import torch
from onnx import numpy_helper

CLASSES = ["anger", "contempt", "disgust", "fear", "happiness", "neutral", "sadness", "surprise"]
INDEX = {c: i for i, c in enumerate(CLASSES)}


def main():
    args = sys.argv[1:]
    lam = float(args[args.index("--lam") + 1]) if "--lam" in args else 1e-3
    epochs = int(args[args.index("--epochs") + 1]) if "--epochs" in args else 15
    files = [a for i, a in enumerate(args[2:], start=2) if not a.startswith("--") and args[i - 1] not in ("--lam", "--epochs")]
    model, out = args[0], args[1]
    init = {i.name: numpy_helper.to_array(i) for i in onnx.load(model).graph.initializer}
    w0 = init["classifier.0.weight"].astype(np.float32)
    b0 = init["classifier.0.bias"].astype(np.float32)
    xs, ys = [], []
    for path in files:
        z = np.load(path)
        xs.append(z["feats"].astype(np.float32))
        ys += [INDEX[label] for label in z["labels"]]
    x, y = np.concatenate(xs), np.array(ys)
    counts = np.bincount(y, minlength=8)
    weights = torch.tensor(len(y) / (8 * np.maximum(counts, 1)), dtype=torch.float32)
    print("faces", len(y), dict(zip(CLASSES, counts.tolist())), "lambda", lam, "epochs", epochs)
    torch.manual_seed(0)
    w = torch.tensor(w0.copy(), requires_grad=True)
    b = torch.tensor(b0.copy(), requires_grad=True)
    w_start, b_start = torch.tensor(w0), torch.tensor(b0)
    xt, yt = torch.tensor(x), torch.tensor(y)
    opt = torch.optim.Adam([w, b], lr=1e-3)
    g = torch.Generator().manual_seed(0)
    for _ in range(epochs):
        order = torch.randperm(len(x), generator=g)
        for i in range(0, len(x), 512):
            k = order[i:i + 512]
            loss = torch.nn.functional.cross_entropy(xt[k] @ w.T + b, yt[k], weight=weights)
            loss = loss + lam * (((w - w_start) ** 2).sum() + ((b - b_start) ** 2).sum())
            opt.zero_grad()
            loss.backward()
            opt.step()
    np.savez(out, W=w.detach().numpy(), b=b.detach().numpy())
    print(out)


if __name__ == "__main__":
    main()
