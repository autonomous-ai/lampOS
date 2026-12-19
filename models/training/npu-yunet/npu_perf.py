#!/usr/bin/env python3
"""The NPU driver's own performance model for an exported .nb: with NN_EXT_SHOW_PERF=1 in the export's environment,
the driver prints a "Show Perf" block per operation as it builds the graph on Vivante's simulator (target, sizes,
DDR read and write bytes, and CycleCount, its architecture model's estimate). The graph is verified more than once,
so blocks repeat: the last block of each operation id is kept.

Prints the operations and estimated cycles by target, the total, and the time at a given NPU clock. It is the
driver's estimate, not a measurement: a lamp run times it (run_on_lamp.sh).

Usage: npu_perf.py <export.log> [--mhz 1008] [--json out.json]
"""
import argparse
import collections
import json
import re


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("log")
    ap.add_argument("--mhz", type=float, default=1008.0)
    ap.add_argument("--json")
    a = ap.parse_args()
    ops, cur = {}, None
    for line in open(a.log, errors="replace"):
        line = line.strip()
        if line.startswith("**********Show Perf********"):
            cur = {}
        elif cur is None:
            continue
        elif line.startswith("**********Show Perf End"):
            if "id" in cur:
                ops[cur["id"]] = cur
            cur = None
        else:
            m = re.match(r"abs_op_id:(\d+)", line)
            if m:
                cur["id"] = int(m.group(1))
            m = re.search(r"operation_target:VXNNE_OPERATION_TARGET_(\w+)", line)
            if m:
                cur["target"] = m.group(1)
            m = re.match(r"(CycleCount|ReadBW|WriteBW):\s*(\d+)", line)
            if m:
                cur[m.group(1)] = int(m.group(2))
    by = collections.defaultdict(lambda: [0, 0, 0, 0])
    for o in ops.values():
        b = by[o.get("target", "?")]
        b[0] += 1
        b[1] += o.get("CycleCount", 0)
        b[2] += o.get("ReadBW", 0)
        b[3] += o.get("WriteBW", 0)
    total = sum(b[1] for b in by.values())
    print("%d operations; estimated cycles %d = %.1f ms at %.0f MHz" % (len(ops), total, total / a.mhz / 1e3, a.mhz))
    for t, b in sorted(by.items(), key=lambda kv: -kv[1][1]):
        print("  %-6s ops %4d  cycles %11d (%4.1f%%)  read %6.1f MB  write %6.1f MB" % (
            t, b[0], b[1], 100.0 * b[1] / max(1, total), b[2] / 1e6, b[3] / 1e6))
    if a.json:
        json.dump({"ops": len(ops), "cycles": total, "mhz": a.mhz, "ms": total / a.mhz / 1e3,
                   "by_target": {t: {"ops": b[0], "cycles": b[1], "read": b[2], "write": b[3]} for t, b in by.items()}},
                  open(a.json, "w"), indent=1)


if __name__ == "__main__":
    main()
