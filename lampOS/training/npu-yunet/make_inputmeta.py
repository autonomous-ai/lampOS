#!/usr/bin/env python3
"""Write ACUITY's input meta for the cut YuNet.

The port takes the eyes' tensor as it is: NCHW 1x3x256x320, BGR, 0..255, no
mean, scale 1, no channel swap. Calibration and check pictures are BGR
float32 .npy files of that shape, listed one per line in a TEXT database.

Modes:
  plain     no pre-process node. Used for the uint8 (asymmetric affine)
            model, whose input is already u8 with scale 1.0 and zero point 0.
  planar-u8 adds a pre-process node, preproc_type IMAGE_RGB888_PLANAR with
            reverse_channel false, mean 0, scale 1 (a pass-through: the planes
            stay B, G, R), so the exported .nb's one input is u8 planar bytes
            whatever the network's own quantisation (int16 or int8 dynamic
            fixed point). The lamp's npu crate takes only a u8 input
            (crates/npu/src/vip.rs `frame_shape`). Without this node an int16
            network's input is int16 fixed point (fl 7).

Usage: make_inputmeta.py <mode> <lid> <dataset.txt> <out.yml> [--mesh]
"""
import sys

TEMPLATE = """# !!!This file disallow TABs!!!
input_meta:
  databases:
  - path: {dataset}
    type: TEXT
    ports:
    - lid: {lid}
      category: {category}
      dtype: float32
      sparse: false
      tensor_name:
      layout: {layout}
      shape:
{shape}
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
          add_preproc_node: {add}
          preproc_type: {ptype}
{converter}          preproc_image_size:
          - {width}
          - {height}
          preproc_crop:
            enable_preproc_crop: false
            crop_rect:
            - 0
            - 0
            - {width}
            - {height}
          preproc_perm:
          - 0
          - 1
          - 2
          - 3
      redirect_to_output: false
"""

CONVERTER = """          preproc_dtype_converter:
            quantizer: asymmetric_affine
            qtype: uint8
            scale: 1.0
            zero_point: 0
"""


def main():
    """`--mesh`: the cut Face Mesh V2's input instead, NCHW [1, 3, 256,
    256], red, green, blue, scaled by 1/255 (the eyes' crop is value / 255);
    its `interleaved-u8` mode adds an IMAGE_RGB pre-process node, so the .nb
    takes the crop's bytes interleaved (HWC) and makes the planes itself."""
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    mesh = "--mesh" in sys.argv[1:]
    mode, lid, dataset, out = args[:4]
    if mesh:
        shape = dict(layout="nchw", shape="      - 1\n      - 3\n      - 256\n      - 256",
                     scale=repr(1 / 255), width=256, height=256)
    else:
        shape = dict(layout="nchw", shape="      - 1\n      - 3\n      - 256\n      - 320",
                     scale="1.0", width=320, height=256)
    if mode == "plain":
        fields = dict(category="undefined", add="false", ptype="TENSOR", converter="")
    elif mode == "planar-u8":
        fields = dict(category="image", add="true", ptype="IMAGE_RGB888_PLANAR", converter=CONVERTER)
    elif mode == "interleaved-u8":
        fields = dict(category="image", add="true", ptype="IMAGE_RGB", converter=CONVERTER)
    else:
        sys.exit(f"unknown mode {mode}")
    with open(out, "w") as f:
        f.write(TEMPLATE.format(lid=lid, dataset=dataset, **fields, **shape))


if __name__ == "__main__":
    main()
