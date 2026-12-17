"""The mean of several train_dark.py state dicts (the last checkpoints of a run), as one.
  python -I average.py OUT.pt IN.pt ..."""
import sys
import torch
dicts = [torch.load(p, map_location="cpu", weights_only=True) for p in sys.argv[2:]]
out = {k: sum(d[k] for d in dicts) / len(dicts) for k in dicts[0]}
torch.save(out, sys.argv[1])
print(f"{len(dicts)} averaged into {sys.argv[1]}")
