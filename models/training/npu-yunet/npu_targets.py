#!/usr/bin/env python3
"""Where each operation of an exported .nb runs, from its export log.

`pegasus export ovxlib --pack-nbg-unify` builds the network on Vivante's
simulator to write the NBG; with VIV_VX_DEBUG_LEVEL=1 in its environment the
driver prints its operation table ("Final Groups Info"), one line an
operation: index, target, input -> output sizes (W H C N), kernel. Targets:
NN (the convolution engine), TP (tensor processor), SP (the stream
processor: elementwise ops and reductions), SH (the shader core: here the
pre-process node), NT (the NPU's data mover: permutes, reshapes, concats;
the driver's VIV_VX_NT_PERMUTE_OPT_LEVEL and its DMA events), GEMM (the
NPU's matrix products, attention's Q K^T and A V; the driver's
vx_nn_sp gemm path), NNSP (an NN op merged with the SP op after it, the
driver's isNNSPMergedOperation: here 8-bit convolutions with their
activation), SC (scaler), and SW, the driver's own CPU code: an op
there is a fallback off the NPU (and the driver cannot save one in a
binary graph: "not implement this SW layer in binary graph").

Prints the count by target, each op not on NN or TP with its sizes, and any
kernel the driver said does not exist; `--json` writes the same.

Usage: npu_targets.py <export.log> [--json out.json]
"""
import collections
import json
import re
import sys

ROW = re.compile(r"^\s*(\d+)\s+([A-Z]+)\s+\[\(\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+),.*?->\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+),")
ON_NPU = {"NN", "TP", "SP", "SH", "NT", "GEMM", "NNSP", "SC"}


def main():
    path = sys.argv[1]
    lines = open(path, errors="replace").read().splitlines()
    start = next((i for i, l in enumerate(lines) if "Final Groups Info" in l and "End" not in l), None)
    if start is None:
        sys.exit(f"{path}: no operation table (was VIV_VX_DEBUG_LEVEL=1 set for the export?)")
    ops = {}
    for line in lines[start + 1:]:
        if "End Final Groups Info" in line:
            break
        m = ROW.match(line)
        if m:
            i, target = int(m.group(1)), m.group(2)
            ops[i] = {"op": i, "target": target, "in_whcn": [int(m.group(k)) for k in range(3, 7)],
                      "out_whcn": [int(m.group(k)) for k in range(7, 11)]}
    missing = sorted({l.strip() for l in lines if "does not exist" in l})
    count = collections.Counter(o["target"] for o in ops.values())
    off = [o for o in ops.values() if o["target"] not in ON_NPU]
    print(f"{len(ops)} operations: " + ", ".join(f"{t} {n}" for t, n in count.most_common()))
    print("off the NPU (SW, or a target not named above): " + (", ".join(f"op {o['op']} {o['target']}" for o in off) if off else "none"))
    for o in ops.values():
        if o["target"] not in ("NN", "TP", "NNSP"):
            print(f"  op {o['op']:3d} {o['target']}: {o['in_whcn']} -> {o['out_whcn']}")
    for m in missing:
        print(f"  driver: {m}")
    if "--json" in sys.argv:
        with open(sys.argv[sys.argv.index("--json") + 1], "w") as f:
            json.dump({"operations": len(ops), "by_target": dict(count), "off_npu": off,
                       "driver_missing_kernels": missing, "ops": list(ops.values())}, f, indent=1)


if __name__ == "__main__":
    main()
