#!/usr/bin/env python3
"""ACUITY's input meta for the cut palm detector (192) or hand landmarks
(224), as make_inputmeta.py's `--mesh` `interleaved-u8` mode is for the mesh.

The cut graph's input is planes, NCHW [1, 3, S, S], red, green, blue, 0..1.
An IMAGE_RGB pre-process node is added, with a u8 (scale 1, zero point 0)
converter, mean 0 and scale 1/255: the exported .nb's one input is the
crop's u8 bytes interleaved (HWC), as hands.py makes them, and the node
divides by 255 and makes the planes. The calibration and check inputs are
float32 .npy [1, 3, S, S] of whole numbers 0..255, listed one per line in a
TEXT database.

Usage: make_inputmeta_hands.py <side> <lid> <dataset.txt> <out.yml>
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
        - 0
        - 0
        - 0
        scale:
        - {scale}
        - {scale}
        - {scale}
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


def main():
    side, lid, dataset, out = sys.argv[1:5]
    with open(out, "w") as f:
        f.write(TEMPLATE.format(side=int(side), lid=lid, dataset=dataset, scale=repr(1 / 255)))


if __name__ == "__main__":
    main()
