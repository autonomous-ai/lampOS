"""Asking the five-joint map (reach5.py's tables) about poses, and its report.

    uv run python query5.py            # writes lampOS/.cache/reach/report5.json

`Map5.safe(counts)` answers for any (N, 5) bus-order counts (yaw, shoulder,
elbow, roll, pitch): each table is read at its nearest grid point, and with
`careful=True` at the worst of the grid points around the pose on every axis it
uses, so a pose between grid points is refused if any neighbour is.
"""
from __future__ import annotations

import itertools
import json
import os

import numpy as np

import query
import reach

J = {"yaw": 0, "shoulder": 1, "elbow": 2, "roll": 3, "pitch": 4}
TIP_BIT, HIT_BIT, TABLE_BIT, SERVO_BIT = reach.TIP_BIT, reach.HIT_BIT, reach.TABLE_BIT, reach.SERVO_BIT


class Map5:
    def __init__(self, folder: str = reach.OUT):
        meta = json.load(open(os.path.join(folder, "map5.json")))
        z = np.load(os.path.join(folder, "map5.npz"))
        self.margin = meta["margin_mm"]
        self.tables = []
        for name, m in meta["tables"].items():
            axes = [z[f"axis_{m['grid']}_{d}"] for d in m["dims"]]
            self.tables.append((name, m["dims"], axes, z[name], m["kind"]))

    @staticmethod
    def _index(axis: np.ndarray, v: np.ndarray, careful: bool) -> list[np.ndarray]:
        step = axis[1] - axis[0]
        x = np.clip((v - axis[0]) / step, 0, len(axis) - 1)
        if not careful:
            return [np.rint(x).astype(int)]
        return [np.floor(x).astype(int), np.ceil(x).astype(int)]

    def judge(self, counts: np.ndarray, careful: bool = False) -> np.ndarray:
        """A refusal code per pose: 0 safe, else the bits of the rules broken."""
        counts = np.asarray(counts, float)
        why = np.zeros(len(counts), np.uint8)
        for j, (lo, hi) in reach.SERVO.items():
            why |= np.where((counts[:, j] < lo) | (counts[:, j] > hi), SERVO_BIT, 0).astype(np.uint8)
        for name, dims, axes, value, kind in self.tables:
            choices = [self._index(a, counts[:, J[d]], careful) for d, a in zip(dims, axes)]
            worst = None
            for combo in itertools.product(*choices):
                v = value[tuple(combo)]
                if kind == "le_22":
                    v = -v  # larger is worse; flip so the minimum is the worst
                worst = v if worst is None else np.minimum(worst, v)
            if kind == "le_22":
                why |= np.where(-worst > reach.CLIP_MM, TIP_BIT, 0).astype(np.uint8)
            else:
                bit = TABLE_BIT if name.startswith("table_") else HIT_BIT
                why |= np.where(worst < self.margin, bit, 0).astype(np.uint8)
        return why

    def safe(self, counts: np.ndarray, careful: bool = False) -> np.ndarray:
        return self.judge(counts, careful) == 0


def joint_range(m: Map5, pose: np.ndarray, joint: str, step: float, careful: bool) -> tuple[float, float] | None:
    """The safe run of one joint around `pose`, the others held, in counts from it."""
    lo, hi = reach.SERVO[J[joint]]
    vals = np.arange(lo, hi + 1, step, dtype=float)
    c = np.tile(pose, (len(vals), 1))
    c[:, J[joint]] = vals
    ok = m.safe(c, careful)
    iv = reach.interval(vals, ok, pose[J[joint]])
    return None if iv is None else (iv[0] - pose[J[joint]], iv[1] - pose[J[joint]])


STUDY_STEP = 32.0  # the study's finest grid (counts): every table is judged at least this finely


def offsets_for(step: float, fine: float = STUDY_STEP) -> np.ndarray:
    """The finer samples a `step`-count cell stands for, each side of it (a reader takes the nearest cell, so half a step): -step/2 ..
    +step/2 every `fine` counts. A step that is not an even number of study steps is refused: its cells would cover samples part way."""
    if step <= 0 or (step / 2) % fine:
        raise ValueError(f"--step {step}: must be a positive even multiple of the study's {fine:g} counts (64, 128, ...)")
    half = step / 2
    return np.arange(-half, half + 1e-9, fine)


def turn_runs(safe, axes: dict[str, np.ndarray], home: dict[str, float], fine: float = STUDY_STEP, step: float | None = None) -> dict:
    """The version 2 map's `turn` block (PR 2 of #7513): over the grid `axes` of shoulder, elbow and pitch, the safe runs of the base's
    yaw (the roll at `home["roll"]`) and of the head's roll (the yaw at `home["yaw"]`), on the `axes["yaw"]` and `axes["roll"]` values.
    `safe(counts)` answers an (N, 5) bus-order array (yaw, shoulder, elbow, roll, pitch), as `Map5.safe(..., careful=True)` does. The two
    are judged apart: the yaw and roll coupling is not in the block, and its `note` says so.

    Conservative over the finer samples each cell stands for (the Reviewer's P2 on #8997): a reader takes the NEAREST exported cell, so a
    cell at a 64-count step stands for every pose within half a step of it on each of the four joints; the study is judged every `fine`
    (32) counts, so a cell's value is safe only if the pose is safe at each of the fine offsets -fine, 0 and +fine on shoulder, elbow,
    pitch and the turned joint together (81 poses a value). An unsafe finer sample between two exported cells is never lost."""
    sh, el, pi = axes["shoulder"], axes["elbow"], axes["pitch"]
    # The coverage follows the cell spacing (the Reviewer's re-HOLD on #8997: a 128-count cell stands for +/-64, not +/-32).
    # `step`, the grid's own, when given (an axis' last gap may be shorter: see `export_v2`); else the axis' first gap.
    spacing = step if step is not None else (float(sh[1] - sh[0]) if len(sh) > 1 else 2 * fine)
    steps = tuple(offsets_for(spacing, fine)) if fine > 0 else (0.0,)
    out = {"yaw": [], "roll": []}
    for joint, other in (("yaw", "roll"), ("roll", "yaw")):
        vals = axes[joint]
        ok = np.ones((len(sh), len(el), len(pi), len(vals)), bool)
        for ds in steps:
            for de in steps:
                for dp in steps:
                    for dv in steps:
                        S, E, P, V = np.meshgrid(sh + ds, el + de, pi + dp, vals + dv, indexing="ij")
                        c = np.empty((S.size, 5))
                        c[:, J["shoulder"]], c[:, J["elbow"]], c[:, J["pitch"]] = S.ravel(), E.ravel(), P.ravel()
                        c[:, J[joint]] = V.ravel()
                        c[:, J[other]] = home[other]
                        ok &= np.asarray(safe(c), bool).reshape(S.shape)
        out[joint] = [[[[list(r) for r in query.runs(vals, ok[i, j, k])] for k in range(len(pi))] for j in range(len(el))] for i in range(len(sh))]
    return {"axes": {k: np.asarray(v, float).tolist() for k, v in axes.items()}, "home": dict(home),
            "safe_yaw_runs": out["yaw"], "safe_roll_runs": out["roll"],
            "note": "safe_yaw_runs[i][j][k] = runs of safe base yaw (counts) at shoulder[i], elbow[j], pitch[k] with the roll at home; "
                    "safe_roll_runs the same for the head's roll with the yaw at home. Each is judged with the other at home: their "
                    "coupling is not in the map. Each value is safe only if every finer study sample it stands for is (the nearest-cell "
                    "region, +/- the study's 32-count step on all four joints), each judged at every grid neighbour (careful)."}


def export_v2(m: "Map5", v1: dict, step: float = 64.0) -> dict:
    """The version 2 file: the version 1 export (`query.py --export`, the three-joint map and the lamp's frame) plus the turn block on a
    `step`-count grid of the three mapped joints within the version 1 axes, and of the yaw and the roll over their spans."""
    offsets_for(step)  # refuses a step its cells could not cover whole
    def coarse(axis):
        # Every `step` from the axis' first value, and its last value too when the steps do not land on it (the Reviewer's third
        # HOLD on #8997: arange alone cut the end off, so the last cell stood for poses it was never checked at). Each cell is
        # checked +/- step/2 about itself (`turn_runs(step=...)`), so the shorter last gap is covered twice, never not at all.
        a = np.asarray(axis, float)
        out = np.arange(a[0], a[-1] + 1e-9, step)
        return out if out[-1] >= a[-1] - 1e-9 else np.append(out, a[-1])
    axes = {k: coarse(v1["axes"][k]) for k in ("shoulder", "elbow", "pitch")}
    for joint in ("yaw", "roll"):
        lo, hi = reach.SERVO[J[joint]]
        axes[joint] = np.arange(lo, hi + 1, step, dtype=float)
    home = {"yaw": float(reach.STAND[J["yaw"]]), "roll": float(reach.STAND[J["roll"]])}
    return {**v1, "version": 2, "turn": turn_runs(lambda c: m.safe(c, careful=True), axes, home, step=step)}


def main() -> None:
    ap = __import__("argparse").ArgumentParser()
    ap.add_argument("--export", help="write the version 2 map (the version 1 file given with --v1, plus the turn block)")
    ap.add_argument("--v1", help="a version 1 export (query.py --export) to extend")
    ap.add_argument("--step", type=float, default=64.0)
    args = ap.parse_args()
    if args.export:
        if not args.v1:
            ap.error("--export needs --v1 FILE")
        m = Map5()
        v1 = json.load(open(args.v1))
        out = export_v2(m, v1, args.step)
        json.dump(out, open(args.export, "w"), separators=(",", ":"))
        print(json.dumps({"version": 2, "turn_axes": {k: len(v) for k, v in out["turn"]["axes"].items()}}))
        return
    m = Map5()
    report = {"margin_mm": m.margin, "poses": {}}
    # Over the coarse five-joint grid.
    z = np.load(os.path.join(reach.OUT, "map5.npz"))
    axes = [z[f"axis_coarse_{d}"] for d in J]
    shape = tuple(len(a) for a in axes)
    total, codes = 0, np.zeros(16, np.int64)
    for i, yaw in enumerate(axes[0]):
        mesh = np.meshgrid(*axes[1:], indexing="ij")
        c = np.column_stack([np.full(mesh[0].size, yaw)] + [g.ravel() for g in mesh])
        why = m.judge(c)
        codes += np.bincount(why, minlength=16)
        total += len(c)
    report["grid5"] = {"shape": shape, "poses": int(total), "share_safe": float(codes[0] / total),
                       "refused_by": {name: float(sum(codes[k] for k in range(16) if k & bit) / total)
                                      for name, bit in (("tip", TIP_BIT), ("self_collision", HIT_BIT), ("table", TABLE_BIT))}}
    # Each joint's range at the named poses, every joint now.
    named = {"stand": reach.STAND, "half_up": reach.FOLDED + (reach.STAND - reach.FOLDED) * 0.5}
    for name, pose in named.items():
        entry = {"counts": pose.round().tolist(), "safe": bool(m.safe(pose[None])[0]),
                 "safe_careful": bool(m.safe(pose[None], careful=True)[0])}
        for joint in J:
            step = 16.0
            iv = joint_range(m, pose, joint, step, careful=True)
            entry[joint] = None if iv is None else {"low": iv[0], "high": iv[1],
                                                    "low_deg": round(iv[0] * 360 / 4096, 1), "high_deg": round(iv[1] * 360 / 4096, 1)}
        report["poses"][name] = entry
    # Against the 3D map, where they overlap (yaw and roll at the stand's).
    z3 = np.load(os.path.join(reach.OUT, "map.npz"))
    S, E, P = np.meshgrid(z3["shoulder"], z3["elbow"], z3["pitch"], indexing="ij")
    c = np.tile(reach.STAND, (S.size, 1))
    c[:, 1], c[:, 2], c[:, 4] = S.ravel(), E.ravel(), P.ravel()
    ok5 = m.safe(c)
    ok3 = (z3["why"] == 0).ravel()
    report["vs_3d"] = {"poses": int(len(c)), "agree": float((ok5 == ok3).mean()),
                       "safe_in_3d_only": float((ok3 & ~ok5).mean()), "safe_in_5d_only": float((ok5 & ~ok3).mean())}
    json.dump(report, open(os.path.join(reach.OUT, "report5.json"), "w"), indent=1)
    print(json.dumps({k: v for k, v in report.items() if k != "poses"}, indent=1))
    for name, e in report["poses"].items():
        print(name, "safe" if e["safe"] else "REFUSED", {j: None if e[j] is None else (e[j]["low_deg"], e[j]["high_deg"]) for j in J})


if __name__ == "__main__":
    main()
