"""Checkpoints on DARK FACE's held-out crops and the held-out darkened COCO pictures with nobody, at several bars
(train_dark.py's measures), on the GPU. Numbers only.
  python -I eval_ckpt.py CUT_ONNX CROPS INDEX COCO_ZIP COCO_LIST STATE.pt ..."""
import os, sys
import torch
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from train_dark import Heldout, Negatives
from yunet_torch import YuNet
cut, crops, index, coco, names = sys.argv[1:6]
dev = torch.device("cuda")
teacher = YuNet(cut).to(dev).eval()
held = Heldout(crops, index, teacher, dev)
names = open(names).read().split()
neg = Negatives(coco, [n for i, n in enumerate(names) if i % 5 == 0], dev)
print(f"float YuNet lift: held out {held.score(held.lifted_teacher)[1]}/990, negatives {neg.count(teacher)}/{neg.n}")
for path in sys.argv[6:]:
    m = YuNet(cut).to(dev).eval()
    m.load_state_dict(torch.load(path, map_location=dev, weights_only=True))
    got = held.run(m, lifted=True)
    cells = [f"{bar}: {held.score(got, bar)[1]}/{neg.count(m, bar=bar)}" for bar in (0.6, 0.65, 0.7, 0.75, 0.8)]
    print(os.path.basename(path), " ".join(cells))
