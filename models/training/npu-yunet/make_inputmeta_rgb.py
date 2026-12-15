#!/usr/bin/env python3
"""ACUITY's input meta for a cut RGB image model whose input is planes,
NCHW [1, 3, S, S], R, G, B, normalised per channel: (byte - mean) * scale.
As make_inputmeta_hands.py does for the hands, an IMAGE_RGB pre-process
node is added, with a u8 (scale 1, zero point 0) converter: the exported
.nb's one input is the picture's u8 bytes interleaved (HWC, R, G, B), and
the node normalises and makes the planes.

  HSEmotion (EfficientNet-B0): mean 255 * (0.485, 0.456, 0.406),
    scale 1 / (255 * (0.229, 0.224, 0.225)), ImageNet's.
  MobileCLIP-S0: mean 0, scale 1/255 (its pixels are 0..1, not normalised).

The calibration and check inputs are float32 .npy [1, 3, S, S] of whole
numbers 0..255 (hands_npu_io.py prep), listed one per line in a TEXT database.

Usage: make_inputmeta_rgb.py <side> <lid> <dataset.txt> <out.yml> --mean a,b,c --scale a,b,c
"""
import sys

TEMPLATE = """# !!!This file disallow TABs!!!
input_meta:
  databases:
  - path: {dataset}
    type: TEXT
    ports:
    - lid: {lid}
      category: image
      dtype: float32
      sparse: false
      tensor_name:
      layout: nchw
      shape:
      - 1
      - 3
      - {side}
      - {side}
      fitting: scale
      preprocess:
        reverse_channel: false
        mean:
{mean}
        scale:
{scale}
        preproc_node_params:
          add_preproc_node: true
          preproc_type: IMAGE_RGB
          preproc_dtype_converter:
            quantizer: asymmetric_affine
            qtype: uint8
            scale: 1.0
            zero_point: 0
          preproc_image_size:
          - {side}
          - {side}
          preproc_crop:
            enable_preproc_crop: false
            crop_rect:
            - 0
            - 0
            - {side}
            - {side}
          preproc_perm:
          - 0
          - 1
          - 2
          - 3
      redirect_to_output: false
"""


def values(text):
    vals = [float(v) for v in text.split(",")]
    assert len(vals) == 3, text
    return "\n".join(f"        - {v!r}" for v in vals)


def main():
    args = [a for a in sys.argv[1:]]
    side, lid, dataset, out = args[:4]
    mean = values(args[args.index("--mean") + 1])
    scale = values(args[args.index("--scale") + 1])
    with open(out, "w") as f:
        f.write(TEMPLATE.format(side=int(side), lid=lid, dataset=dataset, mean=mean, scale=scale))


if __name__ == "__main__":
    main()
