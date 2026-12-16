#!/usr/bin/env python3
"""Build the lamp check pack for SFace's .nb from recorded sessions. It
stays on this Mac and on the lamp the frames came from. Never copy any of
it to another machine.

The crops are every recognition check of each session as the eyes made it:
`lamp-eyes-replay` (the eyes' own detection, passing ids, near face and
`who::align`), run with LAMP_REPLAY_DUMP so each check's aligned crop (f32
planes, 0..255) and the CPU's print (tract) are written beside its
checks.jsonl (a scratch patch, see README "The face print").

For each .nb given, the crop as that .nb's input takes it, read from its
tensors.json: u8 bytes (rounded), IEEE float16, or int16 fixed point at its
input fl.

Layout under <out>:
  lamp/            models/*.nb, inputs-<model>/<name>.dat, names.txt,
                   outputs.txt (1), run_on_lamp.sh: what goes to the lamp
  manifest.jsonl   name, session, look, eye distance, score, turn, tilt
  reference/cpu.jsonl  name, the CPU's print (128, of length one)
  people/<session>.json  the kept prints that session was judged against
  crops/<name>.f32 the aligned crops (only with --keep-crops; this Mac only,
                   for the emulator)

Usage: make_print_pack.py --session LABEL=DUMP_DIR,REPLAY_DIR,PEOPLE_FILE ...
       --model NB:TENSORS_JSON ... --runner run_on_lamp.sh --out DIR [--keep-crops]
       [--only MODEL=NAMES_FILE ...]
"""
import argparse
import json
import os
import shutil

import numpy as np


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--session", action="append", required=True)
    ap.add_argument("--model", action="append", default=[])
    ap.add_argument("--runner", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--keep-crops", action="store_true")
    ap.add_argument("--only", action="append", default=[],
                    help="MODEL=FILE: that model runs only the names in FILE (names-<model>.txt)")
    args = ap.parse_args()
    os.makedirs(args.out, mode=0o700, exist_ok=True)
    lamp = os.path.join(args.out, "lamp")
    os.makedirs(lamp, exist_ok=True)
    models = []
    for spec in args.model:
        nb, _, tensors = spec.partition(":")
        t = json.load(open(tensors))
        inp = t["input"]
        model = os.path.splitext(os.path.basename(nb))[0]
        kind = {"int16": "i16", "float16": "f16"}.get(inp["dtype"], "u8")
        fl = inp["quantisation"]["fl"] if kind == "i16" else None
        models.append((model, nb, kind, fl))
        os.makedirs(os.path.join(lamp, "inputs-" + model), exist_ok=True)
        os.makedirs(os.path.join(lamp, "models"), exist_ok=True)
        shutil.copy2(nb, os.path.join(lamp, "models", model + ".nb"))
    for d in ("reference", "people") + (("crops",) if args.keep_crops else ()):
        os.makedirs(os.path.join(args.out, d), exist_ok=True)
    names = []
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as man, \
            open(os.path.join(args.out, "reference", "cpu.jsonl"), "w") as ref:
        for spec in args.session:
            label, _, paths = spec.partition("=")
            dump, replay, people = paths.split(",")
            shutil.copy2(people, os.path.join(args.out, "people", label + ".json"))
            for line in open(os.path.join(replay, "checks.jsonl")):
                c = json.loads(line)
                stem = os.path.join(dump, f"{c['look']:06d}")
                if not os.path.exists(stem + ".f32"):
                    continue
                crop = np.fromfile(stem + ".f32", "<f4")
                cpu = np.fromfile(stem + ".print", "<f4")
                assert crop.size == 3 * 112 * 112 and cpu.size == 128
                name = f"{label}_{c['look']:06d}"
                for model, _, kind, fl in models:
                    path = os.path.join(lamp, "inputs-" + model, name + ".dat")
                    if kind == "f16":
                        crop.astype("<f2").tofile(path)
                    elif kind == "i16":
                        np.clip(np.round(crop.astype(np.float64) * 2.0 ** fl), -32768, 32767).astype("<i2").tofile(path)
                    else:
                        np.clip(np.round(crop), 0, 255).astype(np.uint8).tofile(path)
                if args.keep_crops:
                    shutil.copy2(stem + ".f32", os.path.join(args.out, "crops", name + ".f32"))
                ref.write(json.dumps({"name": name, "print": [round(float(v), 7) for v in cpu]}) + "\n")
                man.write(json.dumps({"name": name, "session": label, "look": c["look"],
                                      "eye_px": c.get("eyes_px"), "score": c.get("score"),
                                      "turned_deg": c.get("turned_deg"), "tilted_deg": c.get("tilted_deg"),
                                      "path": c.get("path"),
                                      "recorded_likeness": c.get("likeness")}) + "\n")
                names.append(name)
    with open(os.path.join(lamp, "names.txt"), "w") as f:
        f.write("\n".join(names) + "\n")
    with open(os.path.join(lamp, "outputs.txt"), "w") as f:
        f.write("1\n")
    for spec in args.only:
        model, _, path = spec.partition("=")
        keep = [n for n in (line.strip() for line in open(path)) if n in set(names)]
        with open(os.path.join(lamp, f"names-{model}.txt"), "w") as f:
            f.write("\n".join(keep) + "\n")
        # Its other inputs are not needed on the lamp.
        for n in set(names) - set(keep):
            os.remove(os.path.join(lamp, "inputs-" + model, n + ".dat"))
    shutil.copy2(args.runner, os.path.join(lamp, "run_on_lamp.sh"))
    for root, dirs, files in os.walk(args.out):
        for d in dirs:
            os.chmod(os.path.join(root, d), 0o700)
        for f in files:
            os.chmod(os.path.join(root, f), 0o700 if f.endswith(".sh") else 0o600)
    by = {}
    for n in names:
        by[n.rsplit("_", 1)[0]] = by.get(n.rsplit("_", 1)[0], 0) + 1
    print(json.dumps({"checks": len(names), "by_session": by,
                      "models": [(m, k, fl) for m, _, k, fl in models]}, indent=1))


if __name__ == "__main__":
    main()
