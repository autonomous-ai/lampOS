"""Checks for the reach tools (run: python3 -m unittest test_reach, from this folder). No CAD pass: a few seconds."""
import json
import os
import tempfile
import unittest

import numpy as np

import body
import query
import reach


class Lean(unittest.TestCase):
    def test_the_bodys_own_numbers_for_lamp_4ace(self):
        # README.md's table for lamp-4ace's poses (cog.rs's own tests give 17.851 and 1.553 mm at their counts).
        lean = body.Lean()
        off = lean.off_axis_mm(np.array([reach.FOLDED, reach.STAND]))
        self.assertAlmostEqual(off[0], 18.0, delta=0.2)
        self.assertAlmostEqual(off[1], 2.7, delta=0.2)

    def test_heavier_masses_move_the_centre_the_same_way_for_every_pose(self):
        text = json.load(open(body.LEAN_JSON))
        text["base"]["mass_kg"] *= 2
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "lean.json")
            json.dump(text, open(path, "w"))
            heavy = body.Lean(path)
        poses = np.array([reach.FOLDED, reach.STAND])
        self.assertTrue((heavy.off_axis_mm(poses) < body.Lean().off_axis_mm(poses)).all())


class Query(unittest.TestCase):
    axes = {"shoulder": np.array([0.0, 10.0, 20.0]), "elbow": np.array([0.0, 10.0]), "pitch": np.array([0.0, 10.0, 20.0, 30.0])}

    def grid(self, ok):
        why = np.ones((3, 2, 4), np.uint8)
        for (i, j, k) in ok:
            why[i, j, k] = 0
        return {**self.axes, "why": why}

    def test_runs_are_the_maximal_safe_stretches(self):
        self.assertEqual(query.runs(np.array([0.0, 1, 2, 3, 4]), np.array([1, 1, 0, 1, 1], bool)), [(0.0, 1.0), (3.0, 4.0)])
        self.assertEqual(query.runs(np.array([0.0, 1]), np.array([0, 0], bool)), [])

    def test_a_range_is_the_run_that_holds_the_pose_and_an_unsafe_pose_has_none(self):
        grid = self.grid([(1, 0, 1), (1, 0, 2), (1, 0, 3), (0, 0, 2), (2, 0, 2)])
        self.assertEqual(query.range_at(grid, (10, 0, 20)), {"shoulder": (0.0, 20.0), "elbow": (0.0, 0.0), "pitch": (10.0, 30.0)})
        self.assertEqual(query.range_at(grid, (10, 0, 20), shrink=5)["pitch"], (15.0, 25.0))
        self.assertEqual(query.range_at(grid, (10, 10, 20)), {"shoulder": None, "elbow": None, "pitch": None})

    def test_the_turn_block_holds_the_yaw_and_roll_runs_per_cell_each_with_the_other_at_home(self):
        import query5
        axes = {"shoulder": np.array([0.0, 10.0]), "elbow": np.array([0.0]), "pitch": np.array([0.0, 10.0]),
                "yaw": np.array([0.0, 10.0, 20.0, 30.0]), "roll": np.array([100.0, 110.0, 120.0])}
        home = {"yaw": 10.0, "roll": 110.0}
        seen = []
        def safe(c):
            seen.append(np.array(c))
            # bus order yaw, shoulder, elbow, roll, pitch: the yaw is unsafe at 20 when the pitch is 10; the roll unsafe at 120 when the shoulder is 10.
            yaw_bad = (c[:, 0] == 20) & (c[:, 4] == 10)
            roll_bad = (c[:, 3] == 120) & (c[:, 1] == 10)
            return ~(yaw_bad | roll_bad)
        t = query5.turn_runs(safe, axes, home, fine=0.0)  # each cell alone here; the finer samples have their own test
        self.assertEqual(t["safe_yaw_runs"][0][0][0], [[0.0, 30.0]])
        self.assertEqual(t["safe_yaw_runs"][0][0][1], [[0.0, 10.0], [30.0, 30.0]])
        self.assertEqual(t["safe_roll_runs"][0][0][0], [[100.0, 120.0]])
        self.assertEqual(t["safe_roll_runs"][1][0][1], [[100.0, 110.0]])
        self.assertEqual(t["home"], home)
        # The yaw was judged with the roll at its home, and the roll with the yaw at its home, every time.
        half = len(seen) // 2  # the yaw's passes, then the roll's
        self.assertTrue(all((c[:, 3] == 110.0).all() for c in seen[:half]) and all((c[:, 0] == 10.0).all() for c in seen[half:]))
        self.assertIn("coupling is not in the map", t["note"])

    def test_a_cell_is_unsafe_where_any_finer_sample_it_stands_for_is(self):
        """The Reviewer's P2 on #8997, as a synthetic case against a fine-grid oracle: the export keeps 64-count cells (shoulder 2640 and
        2704) while the study is judged every 32 counts; at shoulder 2672, between them, a yaw near 3023 is unsafe. Every fine pose the
        oracle refuses must read outside through the nearest-cell lookup all three readers make."""
        import query5
        axes = {"shoulder": np.array([2640.0, 2704.0]), "elbow": np.array([2602.0]), "pitch": np.array([1772.0]),
                "yaw": np.arange(2015.0, 3216.0, 64.0), "roll": np.array([1979.0, 2043.0, 2107.0])}
        home = {"yaw": 2015.0, "roll": 2043.0}

        def oracle(c):  # bus order yaw, shoulder, elbow, roll, pitch
            return ~((np.abs(c[:, 1] - 2672.0) <= 16) & (np.abs(c[:, 0] - 3023.0) <= 16))

        t = query5.turn_runs(oracle, axes, home)
        nearest = lambda axis, v: min(range(len(axis)), key=lambda i: abs(axis[i] - v))
        missed = []
        for sh in np.arange(2608.0, 2737.0, 32.0):
            for yaw in np.arange(1983.0, 3248.0, 32.0):
                if oracle(np.array([[yaw, sh, 2602.0, 2043.0, 1772.0]]))[0]:
                    continue
                runs = t["safe_yaw_runs"][nearest(axes["shoulder"], sh)][0][0]
                if any(lo <= yaw <= hi for lo, hi in runs):
                    missed.append((sh, yaw))
        self.assertEqual(missed, [], "fine poses the oracle refuses that the exported cells call inside")
        # Nothing else is lost: at home the yaw stays safe in both cells.
        for i in range(2):
            self.assertTrue(any(lo <= 2015.0 <= hi for lo, hi in t["safe_yaw_runs"][i][0][0]))

    def test_a_coarser_cell_covers_all_the_finer_samples_it_stands_for(self):
        """The Reviewer's re-HOLD on #8997: at --step 128 a cell stands for +/-64 counts, so +/-32 checks alone still lose an unsafe fine
        sample (here shoulder 2704, between cells 2640 and 2768). The coverage follows the cell spacing."""
        import query5
        axes = {"shoulder": np.array([2640.0, 2768.0]), "elbow": np.array([2602.0]), "pitch": np.array([1772.0]),
                "yaw": np.arange(2015.0, 3216.0, 128.0), "roll": np.array([1915.0, 2043.0, 2171.0])}
        home = {"yaw": 2015.0, "roll": 2043.0}

        def oracle(c):
            return ~((np.abs(c[:, 1] - 2704.0) <= 16) & (np.abs(c[:, 0] - 3039.0) <= 16))

        t = query5.turn_runs(oracle, axes, home)
        nearest = lambda axis, v: min(range(len(axis)), key=lambda i: abs(axis[i] - v))
        missed = [(sh, yaw) for sh in np.arange(2576.0, 2833.0, 32.0) for yaw in np.arange(1951.0, 3280.0, 32.0)
                  if not oracle(np.array([[yaw, sh, 2602.0, 2043.0, 1772.0]]))[0]
                  and any(lo <= yaw <= hi for lo, hi in t["safe_yaw_runs"][nearest(axes["shoulder"], sh)][0][0])]
        self.assertEqual(missed, [], "fine poses the oracle refuses that 128-count cells call inside")

    def test_a_step_that_is_not_a_whole_number_of_study_steps_is_refused(self):
        import query5
        with self.assertRaises(ValueError):
            query5.offsets_for(96.0)
        self.assertEqual(list(query5.offsets_for(64.0)), [-32.0, 0.0, 32.0])
        self.assertEqual(list(query5.offsets_for(128.0)), [-64.0, -32.0, 0.0, 32.0, 64.0])

    def test_every_allowed_step_keeps_every_unsafe_fine_sample_through_the_axis_ends(self):
        """The Reviewer's third HOLD on #8997: the coarse axis was cut with arange, so at --step 256 the last cell stood for poses up
        to the source axis' end (3088) but was checked only to 3024. A sweep over every allowed step, through `export_v2` itself, with
        unsafe fine samples at the axis' far end, its near end and between cells: each must read outside through the nearest-cell
        lookup the readers make."""
        import query5

        class Fake:
            def safe(self, c, careful=True):  # bus order yaw, shoulder, elbow, roll, pitch
                bad = np.zeros(len(c), bool)
                for sh in (3120.0, 1808.0, 2448.0):
                    bad |= (np.abs(c[:, 1] - sh) <= 16) & (np.abs(c[:, 0] - 3039.0) <= 16)
                return ~bad

        fake = Fake()
        v1 = {"axes": {"shoulder": list(np.arange(1808.0, 3121.0, 32.0)), "elbow": [2602.0], "pitch": [1772.0]}}
        nearest = lambda axis, v: min(range(len(axis)), key=lambda i: abs(axis[i] - v))
        for step in (64.0, 128.0, 256.0, 512.0):
            t = query5.export_v2(fake, v1, step)["turn"]
            ax = t["axes"]["shoulder"]
            self.assertEqual((ax[0], ax[-1]), (1808.0, 3120.0), f"step {step}: the cells do not reach the axis' ends")
            missed = [(sh, yaw) for sh in v1["axes"]["shoulder"] for yaw in np.arange(2015.0, 3216.0, 32.0)
                      if not fake.safe(np.array([[yaw, sh, 2602.0, 2043.0, 1772.0]]))[0]
                      and any(lo <= yaw <= hi for lo, hi in t["safe_yaw_runs"][nearest(ax, sh)][0][0])]
            self.assertEqual(missed, [], f"step {step}: fine poses the oracle refuses that the cells call inside")

    def test_the_export_holds_the_runs_for_each_shoulder_and_elbow(self):
        grid = self.grid([(1, 0, 1), (1, 0, 2)])
        out = query.export(grid, 0.0)
        self.assertEqual(out["safe_pitch_runs"][1][0], [[10.0, 20.0]])
        self.assertEqual(out["safe_pitch_runs"][0][0], [])


class Rules(unittest.TestCase):
    def test_a_refusal_has_its_own_bit_and_the_bits_do_not_overlap(self):
        bits = [reach.SERVO_BIT, reach.TIP_BIT, reach.HIT_BIT, reach.TABLE_BIT]
        self.assertEqual(len(set(bits)), 4)
        self.assertEqual(sum(bits), 15)

    def test_the_head_pitch_sign_is_the_models_own(self):
        self.assertEqual(body.SIGN_FIX, {})
        model = json.load(open(body.MODEL_JSON))
        self.assertEqual(next(j for j in model["joints"] if j["name"] == "pitch")["sign"], -1)


class SharedTable(unittest.TestCase):
    """pose-table.json is the answers every reader of reach-map-4ace.json must give. This is the Python port, written apart from the page guard's."""

    HERE = os.path.dirname(os.path.abspath(__file__))
    table = json.load(open(os.path.join(HERE, "pose-table.json")))
    map = json.load(open(os.path.join(HERE, "..", "..", "sdk", "js", "examples", "twin", "reach-map-4ace.json")))

    @classmethod
    def nearest(cls, axis, value):
        return min(range(len(axis)), key=lambda i: abs(axis[i] - value))

    @classmethod
    def safe_at(cls, pose):
        a = cls.map["axes"]
        pitch = pose["pitch"]
        if pitch < a["pitch"][0] or pitch > a["pitch"][-1]:
            return False
        runs = cls.map["safe_pitch_runs"][cls.nearest(a["shoulder"], pose["shoulder"])][cls.nearest(a["elbow"], pose["elbow"])]
        return any(lo <= pitch <= hi for lo, hi in runs)

    @classmethod
    def safe(cls, pose, shrink):
        around = [pose] + [{**pose, j: pose[j] + sign * shrink} for j in pose if shrink > 0 for sign in (-1, 1)]
        return all(cls.safe_at(p) for p in around)

    @classmethod
    def range_of(cls, pose, joint, shrink):
        if not cls.safe(pose, 0):
            return None
        if joint == "pitch":
            a = cls.map["axes"]
            runs = cls.map["safe_pitch_runs"][cls.nearest(a["shoulder"], pose["shoulder"])][cls.nearest(a["elbow"], pose["elbow"])]
            low, high = next((lo, hi) for lo, hi in runs if lo <= pose["pitch"] <= hi)
        else:
            axis = cls.map["axes"][joint]
            at = lambda i: cls.safe_at({**pose, joint: axis[i]})
            i = cls.nearest(axis, pose[joint])
            if not at(i):
                return [pose[joint], pose[joint]]
            lo = hi = i
            while lo > 0 and at(lo - 1):
                lo -= 1
            while hi < len(axis) - 1 and at(hi + 1):
                hi += 1
            low, high = min(axis[lo], pose[joint]), max(axis[hi], pose[joint])
        return [min(pose[joint], low + shrink), max(pose[joint], high - shrink)]

    # The page guard's restrict, ported on its own terms (degrees in, degrees out) for the table's restrict cases.
    DEG = 360 / 4096
    FOLDED = {"shoulder": 2048, "elbow": 2047}
    HEAD_HOME = 1772

    @classmethod
    def counts(cls, deg):
        return {"shoulder": cls.FOLDED["shoulder"] + deg["shoulder"] / cls.DEG, "elbow": cls.FOLDED["elbow"] + deg["elbow"] / cls.DEG,
                "pitch": cls.HEAD_HOME - deg["pitch"] / cls.DEG}

    @classmethod
    def deg_of(cls, joint, c):
        return (cls.HEAD_HOME - c) * cls.DEG if joint == "pitch" else (c - cls.FOLDED[joint]) * cls.DEG

    @classmethod
    def line_distance(cls, pose, joint):
        if cls.safe(pose, 0):
            return 0
        a = cls.map["axes"]
        if joint == "pitch":
            runs = cls.map["safe_pitch_runs"][cls.nearest(a["shoulder"], pose["shoulder"])][cls.nearest(a["elbow"], pose["elbow"])]
            return min([float("inf")] + [(lo - pose["pitch"]) if pose["pitch"] < lo else pose["pitch"] - hi for lo, hi in runs])
        return min([float("inf")] + [abs(v - pose[joint]) for v in a[joint] if cls.safe({**pose, joint: v}, 0)])

    @classmethod
    def distance(cls, pose):
        if cls.safe(pose, 0):
            return 0
        a = cls.map["axes"]
        best = float("inf")
        for i, sh in enumerate(a["shoulder"]):
            for j, el in enumerate(a["elbow"]):
                base = max(abs(sh - pose["shoulder"]), abs(el - pose["elbow"]))
                if base >= best:
                    continue
                for lo, hi in cls.map["safe_pitch_runs"][i][j]:
                    best = min(best, max(base, lo - pose["pitch"] if pose["pitch"] < lo else pose["pitch"] - hi if pose["pitch"] > hi else 0))
        return best

    @classmethod
    def restrict(cls, joints, joint, deg, shrink=48):
        if joint not in ("shoulder", "elbow", "pitch"):
            return deg, None
        here = {n: joints[n]["deg"] for n in ("shoulder", "elbow", "pitch")}
        goals = {n: joints[n].get("goal_deg", joints[n]["deg"]) for n in here}
        now, held, goal = cls.counts(here), cls.counts({**goals, joint: here[joint]}), cls.counts({**goals, joint: deg})
        if cls.safe(held, 0):
            lo, hi = cls.range_of(held, joint, shrink)
            a, b = sorted((cls.deg_of(joint, lo), cls.deg_of(joint, hi)))
            if a <= deg <= b:
                return deg, None
            import math
            return (math.floor(b * 10) / 10 if deg > b else math.ceil(a * 10) / 10), "held_at_edge"
        fg, fh = cls.line_distance(goal, joint), cls.line_distance({**held, joint: now[joint]}, joint)
        closer = fg <= fh if fg != float("inf") and fh != float("inf") else cls.distance(goal) <= cls.distance(now)
        return (deg, None) if closer else (round(here[joint] * 10) / 10, "refused_further")

    def test_the_port_gives_the_tables_restrict_answers(self):
        for c in self.table["restrict_cases"]:
            joints = {n: {"deg": v} for n, v in c["pose_deg"].items()}
            got, kind = self.restrict(joints, c["joint"], c["goal_deg"])
            self.assertAlmostEqual(got, c["deg"], places=6, msg=c["name"])
            self.assertEqual(kind, c["kind"], c["name"])
        for c in self.table["restrict_all_cases"]:
            asked = {n: {"deg": v, "goal_deg": c["targets"].get(n, v)} for n, v in c["pose_deg"].items()}
            out, notes = {}, []
            for joint, deg in c["targets"].items():
                got, kind = self.restrict(asked, joint, deg) if joint in asked else (deg, None)
                out[joint] = got
                if kind:
                    notes.append(kind)
                if joint in asked:
                    asked[joint] = {**asked[joint], "goal_deg": got}
            self.assertEqual(notes, c["notes"], c["name"])
            for k, v in c["out"].items():
                self.assertAlmostEqual(out[k], v, places=6, msg=c["name"])

    def test_a_pose_at_the_runs_edge_is_safe_and_not_safe_with_the_margin(self):
        edge = next(c for c in self.table["cases"] if c["name"] == "stand_head_at_edge")
        self.assertTrue(self.safe(edge["pose"], 0))
        self.assertFalse(self.safe(edge["pose"], 48))
        self.assertTrue(edge["safe"] and not edge["safe_with_margin_48"])

    @classmethod
    def turn_runs(cls, pose, joint):
        t = cls.map["turn"]
        cells = t["safe_yaw_runs" if joint == "yaw" else "safe_roll_runs"]
        return cells[cls.nearest(t["axes"]["shoulder"], pose["shoulder"])][cls.nearest(t["axes"]["elbow"], pose["elbow"])][cls.nearest(t["axes"]["pitch"], pose["pitch"])]

    def test_the_port_gives_the_tables_turn_answers(self):
        v2 = json.load(open(os.path.join(self.HERE, "..", "..", "sdk", "js", "examples", "twin", "reach-map-4ace-v2.json")))
        self.assertIn("turn", v2, "reach-map-4ace-v2.json is a version 2 map (query5.py --export)")
        # The v1 answers are the same file's; only the turn block is new.
        self.assertEqual(v2["safe_pitch_runs"], self.map["safe_pitch_runs"])
        v1 = type(self).map
        type(self).map = v2
        try:
            self._turn_cases()
        finally:
            type(self).map = v1

    def _turn_cases(self):
        cases = self.table.get("turn_cases", [])
        self.assertGreaterEqual(len(cases), 20, "pose-table.json has its turn_cases (turn_table.py)")
        for c in cases:
            pose, turn = c["pose"], c["turn"]
            ok = self.safe(pose, 0)
            for shrink in (0, 48):
                outside = (not ok) or not all(any(lo + shrink <= turn[j] <= hi - shrink for lo, hi in self.turn_runs(pose, j)) for j in ("yaw", "roll"))
                self.assertEqual(outside, c[f"outside_{shrink}"], f"{c['name']}: outside at {shrink}")
                for j in ("yaw", "roll"):
                    want = c[f"{j}_{shrink}"]
                    got = None
                    if ok:
                        run = next(((lo, hi) for lo, hi in self.turn_runs(pose, j) if lo <= turn[j] <= hi), None)
                        if run:
                            got = [min(turn[j], run[0] + shrink), max(turn[j], run[1] - shrink)]
                    self.assertEqual(got, want, f"{c['name']}: {j} at {shrink}")

    def test_the_port_gives_the_tables_answers(self):
        self.assertGreaterEqual(len(self.table["cases"]), 12)
        for c in self.table["cases"]:
            self.assertEqual(self.safe(c["pose"], 0), c["safe"], c["name"])
            self.assertEqual(self.safe(c["pose"], self.table["margin_counts"]), c["safe_with_margin_48"], c["name"])
            for joint in ("shoulder", "elbow", "pitch"):
                for shrink in (0, 48):
                    got = self.range_of(c["pose"], joint, shrink)
                    want = c[f"ranges_shrink_{shrink}"][joint]
                    if want is None:
                        self.assertIsNone(got, f"{c['name']} {joint} {shrink}")
                    else:
                        self.assertEqual([round(v, 3) for v in got], want, f"{c['name']} {joint} {shrink}")

    def test_a_per_lamp_export_names_its_lamp_and_lays_its_counts_on_the_maps(self):
        axes = {"shoulder": np.array([0.0, 10, 20]), "elbow": np.array([0.0, 10]), "pitch": np.array([0.0, 10, 20, 30])}
        grid = {**axes, "why": np.zeros((3, 2, 4), np.uint8)}
        out = query.export(grid, 48.0, "label", "lamp-75c9", (2076, 2045), 1772)
        self.assertEqual(out["unit"], "lamp-75c9")
        self.assertEqual(out["frame"]["offset"], {"shoulder": 28.0, "elbow": -2.0, "pitch": 0.0})
        self.assertTrue(query.for_unit(out, "lamp-75c9"))
        self.assertFalse(query.for_unit(out, "lamp-4ace"))
        self.assertFalse(query.for_unit(query.export(grid, 48.0), "lamp-75c9"))
        for f in self.table["frame_cases"]:
            frame = query.frame_of(f["unit"], tuple(f["folded"]), f["head_home"])
            self.assertEqual(query.to_map_counts(frame, f["lamp"]), {k: float(v) for k, v in f["map"].items()}, f["unit"])
        self.assertEqual(query.to_map_counts(None, {"shoulder": 1.0, "elbow": 2.0, "pitch": 3.0}), {"shoulder": 1.0, "elbow": 2.0, "pitch": 3.0})
        with self.assertRaises(ValueError):
            query.export(grid, 0.0, "", "lamp-75c9")


if __name__ == "__main__":
    unittest.main()
