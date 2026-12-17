"""Synthetic driver through the real matrix coordinator. No guest or disk filler."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import guest_pressure_review as review
from guest_pressure_review import cuts, matrix

PIN = "a" * 64
SEQ = 21651


def driver(args, **kwargs):
    _, stage, case, pin, nonce, _ = args
    base, route, _, fault = dict(cuts.cases())[case]
    disk = cuts.entry.sha(case.encode())
    host = dict(event="host", stage=stage, disk=disk, offline=True, fresh=True,
                power_cut=False, snapshot=disk, before_boot=disk)
    product = dict(legacy="inactive" if stage == "retry" else "active",
                   candidate="active" if stage == "retry" else "inactive",
                   pending=stage == "cut" and route == "incomplete")
    row = dict(event=stage, baseline=base, ok=True, product=product)
    if stage == "audit":
        row.update(entries=21, tables=30, integrity=True, differing_tables=0, baseline_match=True,
                   entries_changed=1, memory_bytes_changed=True, differences={"changed": 1},
                   search_data_only=False)
    if stage == "retry":
        row.update(sequence=SEQ)
    if route == "held":
        row.update(reported=True, stopped=True, preserved=True, forgotten=True, automatic_retry=False,
                   parts=dict(voice=True, light=True, expression=True, body=True))
        if fault in cuts.EXHAUSTION:
            row.update(proof=disk, reminder=True, boot=("b" if stage == "cut" else "c") * 32,
                       rebooted=stage == "recover")
    rows = [row, host]
    if stage == "cut":
        rows.insert(0, dict(event="boundary", sequence=SEQ))
        row.update(event="held" if route == "held" else "injected", status=1, sequence=SEQ)
        if route == "incomplete":
            row.update(outcome_blocked=True)
        if route != "held":
            row.update(pressure=dict(enospc=fault, blocks=0 if fault == "full" else 8,
                                     inodes=32 if fault == "full" else 0))
        elif fault in cuts.EXHAUSTION:
            row.update(enospc=fault, receipt_under_pressure=True)
    data = "".join("PAI-CUT " + json.dumps(dict(item, **matrix.key(case, pin, nonce))) + "\n"
                   for item in rows)
    return subprocess.CompletedProcess(args, 0, data.encode())


class Review(unittest.TestCase):
    def test_published_hold_cannot_complete_a_normal_back_row(self):
        order = ["release", "held"]
        stages = []

        def isolated(args, **kwargs):
            result = driver(args, **kwargs)
            stage = args[1]
            stages.append(stage)
            rows = [json.loads(line[8:]) for line in result.stdout.splitlines()]
            if stage == "cut":
                rows[1]["outcome_order"] = order
            elif stage == "recover":
                rows[0]["ok"] = success
            else:
                self.fail("held disk advanced past recovery")
            result.stdout = "".join("PAI-CUT " + json.dumps(row) + "\n" for row in rows).encode()
            return result

        with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", isolated):
            for case in ("21233-back-reacquired-full", "21434-back-reacquired-inodes"):
                for success in (False, True):
                    stages.clear()
                    folder = Path(tmp) / str(success) / case
                    folder.parent.mkdir(exist_ok=True)
                    reason = "inconsistent reversal trace" if success else "unfinished recovery"
                    with self.assertRaisesRegex(ValueError, reason):
                        matrix.run_row(case, PIN, folder, "driver", set())
                    self.assertEqual(stages, ["cut", "recover"])
                    self.assertEqual(cuts.entry.read(folder / "cut.json")[1]["outcome_order"], order)
                    self.assertIs(cuts.entry.read(folder / "recover.json")[0]["ok"], success)

    def test_trace_can_disprove_reversal_but_cannot_prove_it(self):
        for order in ([], ["release"], ["reversed"], ["release", "reversed"], ["reversed", "release"]):
            matrix.check_reversal_trace(dict(outcome_order=order))
        for order in (None, "held", ["held"], ["held", "release"], ["release", "release"], ["other"]):
            with self.assertRaises(ValueError):
                matrix.check_reversal_trace(dict(outcome_order=order))

    def test_independent_batches_and_rejections(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(matrix.subprocess, "run", driver), \
                patch.object(matrix, "seed"):
            batches = [Path(tmp) / str(i) for i in range(2)]
            for folder in batches:
                folder.mkdir()
            for baseline in cuts.BASELINES:
                names = list(review.cases(baseline))
                for i, case in enumerate(names):
                    # Each single-row launch begins with a separate clone registry.
                    result = matrix.run_row(case, PIN, batches[i % 2] / case, "driver", set())
                    self.assertTrue(result["ok"])
                self.assertEqual(review.review(baseline, PIN, SEQ, batches)["cases"], 69)
                for folders in [batches[:1], batches + batches]:
                    with self.assertRaises(ValueError):
                        review.review(baseline, PIN, SEQ, folders)
                for pin, sequence in [(PIN, SEQ + 1), ("d" * 64, SEQ)]:
                    with self.assertRaises(ValueError):
                        review.review(baseline, pin, sequence, batches)

                def folder(suffix):
                    name = f"{baseline}-{suffix}"
                    return batches[names.index(name) % 2] / name

                full = folder("forward-programs-full")
                held = folder("held-reacquired-inodes")
                case = folder("forward-graph-full")
                first = cuts.entry.read(full / "cut.json")[-1]
                for parent, stage, index, key, value in [
                    (folder("incomplete-old-state-full"), "cut", 1, "outcome_blocked", False),
                    (folder("back-reacquired-inodes"), "cut", 1, "outcome_order", ["release", "held"]),
                    (case, "cut", -1, "disk", first["disk"]),
                    (case, "cut", -1, "nonce", first["nonce"]),
                    (case, "cut", 1, "pressure", dict(enospc="full", blocks=0, inodes=0)),
                    (case, "recover", 0, "baseline", 0),
                    (case, "audit", 0, "differing_tables", 1),
                    (case, "audit", 0, "entries", True),
                    (case, "audit", 0, "differences", {"removed": 1}),
                    (case, "audit", 0, "differences", {"changed": True}),
                    (case, "audit", 0, "differences", {"changed": 1.0}),
                    (case, "retry", -1, "before_boot", PIN),
                    (case, "retry", 0, "product", dict(legacy="inactive", candidate="active", pending=True)),
                    (held, "cut", 1, "receipt_under_pressure", False),
                    (held, "recover", 0, "boot", "b" * 32),
                    (held, "recover", 0, "proof", PIN),
                    (held, "recover", 0, "forgotten", False),
                ]:
                    with self.subTest(stage=stage, key=key):
                        path = parent / (stage + ".json")
                        original = path.read_bytes()
                        data = json.loads(original)
                        data[index][key] = value
                        path.write_text(json.dumps(data))
                        with self.assertRaises(ValueError):
                            review.check(parent, baseline, PIN, SEQ, *review.cases(baseline)[parent.name],
                                         {first["disk"]}, {first["nonce"]})
                        path.write_bytes(original)


if __name__ == "__main__":
    unittest.main()
