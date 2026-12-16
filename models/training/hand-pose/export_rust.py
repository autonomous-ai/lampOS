"""Writes classifier.py's net into lampOS for pai-eyes (crates/eyes/src/hands/pose_net/weights.rs)
and the fixture its test reads (crates/eyes/tests/fixtures/hands/pose_net.json): HaGRID test-split
hands' landmarks (numbers only, in the picture's pixels) with what this net, in float64, gives them.

usage: export_rust.py --model MODEL.npz --hagrid-test TEST_CROP.jsonl --lampos LAMPOS_DIR [--per-class 3]

The weights are written as f32 literals, each the shortest that reads back as the same f32.
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import classifier  # noqa: E402

TRUTH_CLASS = {"thumbs_up": 1, "point": 2, "raised_hand": 3}


def f32(v):
    s = np.format_float_scientific(np.float32(v), unique=True, trim="-")
    # Rust reads 1.5e-3 and 2e0, not 1.5e-03 or 2.e+00.
    mant, exp = s.split("e")
    mant = mant.rstrip(".")
    if "." not in mant:
        mant += ".0"
    return f"{mant}e{int(exp)}"


def weights_rs(model, name):
    W, b = model
    lines = [
        "//! The hand pose net's weights (`super`), generated: do not edit by hand.",
        f"//! `models/training/hand-pose/export_rust.py` from `{name}`, which",
        "//! `classifier.py train` made (`docs/eyes.md`, \"Gestures\";",
        "//! `models/hand-pose/SOURCE.md`). Licensed CC BY-SA 4.0, adapted from",
        "//! HaGRID: `models/hand-pose/LICENSE.md`.",
        "",
    ]
    for k, (w, bb) in enumerate(zip(W, b), start=1):
        i, o = w.shape
        lines.append(f"pub const W{k}: [[f32; {o}]; {i}] = [")
        for row in w:
            lines.append("    [" + ", ".join(f32(v) for v in row) + "],")
        lines.append("];")
        lines.append(f"pub const B{k}: [f32; {o}] = [" + ", ".join(f32(v) for v in bb) + "];")
        lines.append("")
    return "\n".join(lines)


def fixture(model, rows, per_class, bar=0.97):
    """Per class (thumbs-up, index up, raised hand's palm, and other gestures), the first
    `per_class` test hands the net reads right at `bar` (pose_net.rs LEAST_SURE), and as many it
    reads as nothing."""
    picked = {k: [] for k in range(4)}
    for r in rows:
        if r["split"] != "test":
            continue
        want = TRUTH_CLASS.get(r["truth"], 0)
        for h in classifier.lamp_hands(r):
            if h["lm"] is None or (h.get("conf") or 0) < 0.5:
                continue
            lm = np.array(h["lm"]) * [r["w"], r["h"], r["w"]]
            f = classifier.features(lm)
            if f is None:
                continue
            p = classifier.predict(model, f)
            k = int(np.argmax(p))
            if k != want or (k != 0 and p[k] < bar) or len(picked[want]) >= per_class:
                continue
            picked[want].append({"id": r["id"], "truth": r["truth"], "landmarks": np.round(lm, 3).tolist(),
                                 "chances": [round(float(x), 6) for x in p]})
            break
    return [c for k in range(4) for c in picked[k]]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True)
    ap.add_argument("--hagrid-test", required=True)
    ap.add_argument("--lampos", help="the lampOS folder (with crates/); or --crates")
    ap.add_argument("--per-class", type=int, default=3)
    ap.add_argument("--bar", type=float, default=0.97, help="the net's bar in pose_net.rs (LEAST_SURE)")
    ap.add_argument("--crates", help="the crates folder itself (os/crates on the new layout), in place of LAMPOS/crates")
    a = ap.parse_args()
    model = classifier.load(a.model)
    eyes = os.path.join(a.crates or os.path.join(a.lampos, "crates"), "eyes")
    out = os.path.join(eyes, "src", "hands", "pose_net", "weights.rs")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w") as f:
        f.write(weights_rs(model, os.path.basename(a.model)))
    rows = [json.loads(x) for x in open(a.hagrid_test)]
    cases = fixture(model, rows, a.per_class, a.bar)
    fx = os.path.join(eyes, "tests", "fixtures", "hands", "pose_net.json")
    with open(fx, "w") as f:
        json.dump({"licence": "HaGRID test-split hands' landmarks and the pose net's chances: adapted from HaGRID (its "
                   "licensor's reworking of CC BY-SA 4.0), offered under CC BY-SA 4.0 with HaGRID's attribution: "
                   "models/hand-pose/LICENSE.md, SOURCE.md, HAGRID-LICENSE.txt",
                   "made_by": f"models/training/hand-pose/export_rust.py on {os.path.basename(a.model)}: "
                   "HaGRID test-split hands (the lamp's palm and landmark path, float64), their landmarks in "
                   "the picture's pixels and the net's chances (other, thumbs_up, index_up, open_palm)",
                   "cases": cases}, f, indent=1)
    print(f"wrote {out} and {fx}: {len(cases)} cases, "
          + ", ".join(f"{t} {sum(c['truth'] == t for c in cases)}" for t in sorted({c['truth'] for c in cases})))


if __name__ == "__main__":
    main()
