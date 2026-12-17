"""A Perception Encoder Core image tower exported to ONNX for the NPU conversion (#10529's B16 step): timm's model at
the given size, classifier off (the pooled embedding out), its fused attention off (ACUITY imports the plain ops),
checked against torch on random inputs (cosine and the largest difference). Numbers only.

  python export_pe.py MODEL SIDE OUT.onnx
e.g. vit_pe_core_base_patch16_224.fb 256 pe_core_b16_image_256.onnx
"""
import sys

import numpy as np
import onnxruntime as ort
import timm
import torch


def main():
    name, side, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    torch.set_num_threads(4)
    model = timm.create_model(name, pretrained=True, num_classes=0, img_size=side).eval()
    for m in model.modules():
        if hasattr(m, "fused_attn"):
            m.fused_attn = False
    x = torch.zeros(1, 3, side, side)
    torch.onnx.export(model, x, out, input_names=["pixel_values"], output_names=["image_embeds"], opset_version=17,
                      dynamo=False)
    s = ort.InferenceSession(out, providers=["CPUExecutionProvider"])
    worst, cos = 0.0, []
    rng = np.random.default_rng(0)
    for _ in range(4):
        v = rng.uniform(-1, 1, (1, 3, side, side)).astype(np.float32)
        with torch.no_grad():
            a = model(torch.from_numpy(v)).numpy().reshape(-1)
        b = s.run(None, {"pixel_values": v})[0].reshape(-1)
        worst = max(worst, float(np.abs(a - b).max() / np.abs(a).max()))
        cos.append(float(a @ b / np.linalg.norm(a) / np.linalg.norm(b)))
    print("%s at %d -> %s: %.1f M parameters, largest difference %.2e of the largest output, cosine min %.6f" % (
        name, side, out, sum(p.numel() for p in model.parameters()) / 1e6, worst, min(cos)))


if __name__ == "__main__":
    main()
