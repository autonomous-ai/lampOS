#!/usr/bin/env python3
"""SFace's NPU prints on a session pack (make_print_pack.py) against the
CPU's prints of the same crops, as the identity decision reads them:
likeness to each kept print and person, and the side of each bar
(sface_common.BARS) every check lands on, with each flip listed.

Sources of the NPU print, one per --run:
  label=lamp:<lamp out dir>:<model>:<tensors.json>
      the lamp's vpm_run outputs (run_on_lamp.sh), dequantised by the .nb's
      own output quantisation
  label=emulate:<cut .onnx>:<table .quantize>:<u8|f16|i16>
      ACUITY's int16 emulated in onnxruntime (emulate_dfp.py) on this Mac,
      from the pack's crops (--keep-crops): u8, the crop rounded to bytes
      for the u8-input cut; f16, the crop as half floats for the raw-input
      cut (its .nb's input is float16); i16, the crop at the table's input
      fl
  label=check:<print-check out dir>
      `lamp-npu print-check`'s prints (<name>.print, 128 f32): lamp-npu's own
      load, conversion, run and answer on the lamp, all but the socket
  label=float-bytes:<face_recognition_sface_2021dec.onnx>
      the float model on the crop rounded to bytes: the u8 input path alone

Judged against: each session's own kept people (pack people/<session>.json),
or with --people FILE every check against that file's people.

Usage: compare_print_lamp.py --pack DIR --run SPEC ... [--people FILE] [--min-eyes PX]
       [--json out.json] [--md out.md]
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import emulate_dfp as ed  # noqa: E402
import print_metrics as pm  # noqa: E402
import sface_common as sc  # noqa: E402


def lamp_prints(spec, names):
    out_dir, model, tensors = spec.split(":", 2)
    t = json.load(open(tensors))
    q = t["outputs"][0]["quantisation"]
    dtype = {"int16": "<i2", "uint8": "u1", "int8": "i1"}[t["outputs"][0]["dtype"]]
    got = {}
    for n in names:
        path = os.path.join(out_dir, model, "raw", n + "_o0.dat")
        if not os.path.exists(path):
            continue
        raw = np.fromfile(path, dtype).astype(np.float64)
        if q["kind"] == "dynamic_fixed_point":
            v = raw / 2.0 ** q["fl"]
        else:
            v = (raw - q["zero_point"]) * q["scale"]
        got[n] = sc.unit(v)
    return got


def input_fl(quantize, onnx_path):
    import onnx
    name = onnx.load(onnx_path).graph.input[0].name
    for acuity, fl in ed.table(quantize).items():
        base, _, part = acuity.rpartition(":")
        if part == "out0" and base.rsplit("_", 1)[0] == name:
            return fl
    raise SystemExit(f"no input entry for {name} in {quantize}")


def emulated_prints(spec, pack, names):
    onnx_path, quantize, kind = spec.split(":")
    model, quantised, _ = ed.build(onnx_path, quantize)
    sess = ed.session(model)
    name = sess.get_inputs()[0].name
    fl = input_fl(quantize, onnx_path) if kind == "i16" else None
    if kind == "f16":
        # Its first layer's int16 rounding is in the table (the Sub's out0).
        pass
    got = {}
    for n in names:
        crop = np.fromfile(os.path.join(pack, "crops", n + ".f32"), "<f4").astype(np.float64)
        if kind == "u8":
            x = (np.clip(np.round(crop), 0, 255) - sc.MEAN) * sc.SCALE
            # The .nb's input after its pre-process node, at the table's fl.
        elif kind == "f16":
            # The raw-input cut's own input, as the half floats it is given.
            x = crop.astype(np.float16).astype(np.float64)
        else:
            x = np.clip(np.round(crop * 2.0 ** fl), -32768, 32767) / 2.0 ** fl
        got[n] = sc.unit(sess.run(None, {name: x.reshape(1, 3, sc.SIDE, sc.SIDE).astype(np.float32)})[0])
    return got, len(quantised)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pack", required=True)
    ap.add_argument("--run", action="append", required=True)
    ap.add_argument("--people")
    ap.add_argument("--min-eyes", type=float, default=0.0)
    ap.add_argument("--json")
    ap.add_argument("--md")
    args = ap.parse_args()
    manifest = [json.loads(line) for line in open(os.path.join(args.pack, "manifest.jsonl"))]
    manifest = [m for m in manifest if (m.get("eye_px") or 0) >= args.min_eyes]
    cpu = {r["name"]: sc.unit(r["print"]) for r in
           (json.loads(line) for line in open(os.path.join(args.pack, "reference", "cpu.jsonl")))}
    if args.people:
        everyone = sc.people(args.people)
        people_of = {m["session"]: everyone for m in manifest}
        judged = f"every check against {os.path.basename(args.people)} ({', '.join(everyone)})"
    else:
        people_of = {s: sc.people(os.path.join(args.pack, "people", s + ".json"))
                     for s in {m["session"] for m in manifest}}
        judged = "each session against its own kept people"
    names = [m["name"] for m in manifest]
    md = [f"Pack {os.path.basename(os.path.normpath(args.pack))}: {len(names)} checks"
          f"{f' with eyes >= {args.min_eyes:g} px' if args.min_eyes else ''}; {judged}.", ""]
    report = {}
    for spec in args.run:
        label, _, src = spec.partition("=")
        kind, _, rest = src.partition(":")
        note = ""
        if kind == "lamp":
            got = lamp_prints(rest, names)
        elif kind == "emulate":
            got, rounded = emulated_prints(rest, args.pack, names)
            note = f" ({rounded} tensors rounded)"
        elif kind == "check":
            got = {}
            for n in names:
                path = os.path.join(rest, n + ".print")
                if os.path.exists(path):
                    got[n] = sc.unit(np.fromfile(path, "<f4"))
        elif kind == "float-bytes":
            sess = sc.session(rest)
            got = {n: sc.print_of(sess, np.clip(np.round(np.fromfile(
                os.path.join(args.pack, "crops", n + ".f32"), "<f4")), 0, 255)) for n in names}
        else:
            raise SystemExit(f"unknown source {kind}")
        rows = [{"name": m["name"], "session": m["session"], "look": m["look"], "eye_px": m.get("eye_px"),
                 "cpu": cpu[m["name"]], "npu": got[m["name"]], "people": people_of[m["session"]]}
                for m in manifest if m["name"] in got]
        summary, flips = pm.agreement(rows)
        by_session = {s: pm.agreement([r for r in rows if r["session"] == s])[0]
                      for s in sorted({r["session"] for r in rows})}
        report[label] = {"all": summary, "by_session": by_session, "flips": flips, "missing": len(names) - len(rows)}
        md += pm.lines(label + note, summary, flips)
        md.append("| session | checks | same-crop p5 | min | Δ person p99 | Δ max | flips |")
        md.append("|---|---|---|---|---|---|---|")
        for s, b in by_session.items():
            md.append(f"| {s} | {b['checks']} | {b['same_crop_cosine']['p5']:.4f} | {b['same_crop_cosine']['min']:.4f} | "
                      f"{b['likeness_delta_per_person']['p99']:.4f} | {b['likeness_delta_per_person']['max']:.4f} | "
                      f"{b['flips']} |")
        md.append("")
    text = "\n".join(md)
    print(text)
    if args.md:
        open(args.md, "w").write(text + "\n")
    if args.json:
        json.dump(report, open(args.json, "w"), indent=1)


if __name__ == "__main__":
    main()
