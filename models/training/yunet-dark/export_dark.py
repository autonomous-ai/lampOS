"""A trained state dict (train_dark.py's .pt) written into YuNet's graphs: the cut one (cut_yunet.py's, for ACUITY
and the offline checks) and, if given, the original (for tract, as dim_score loads it).
  python -I export_dark.py STATE.pt CUT_ONNX OUT_CUT_ONNX [ORIG_ONNX OUT_ORIG_ONNX]"""
import hashlib
import os
import sys

import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from yunet_torch import YuNet, check_against_onnx  # noqa: E402

a = sys.argv[1:]
m = YuNet(a[1])
m.load_state_dict(torch.load(a[0], map_location="cpu", weights_only=True))
m.write_onnx(a[1], a[2])
print(a[2], os.path.getsize(a[2]), hashlib.sha256(open(a[2], "rb").read()).hexdigest(),
      "check", check_against_onnx(a[2]))
if len(a) > 3:
    m.write_onnx(a[3], a[4])
    print(a[4], os.path.getsize(a[4]), hashlib.sha256(open(a[4], "rb").read()).hexdigest())
