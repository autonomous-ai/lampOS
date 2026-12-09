import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from block_settings import ONE_HOP, crossover
from arm_settings import settings


class BlockSettings(unittest.TestCase):
    def setUp(self):
        self.binary = "8" * 64
        self.rows = []
        for i, (pid, enabled) in enumerate(((20, False), (30, True), (30, True), (40, False))):
            env = b"LAMP_SIMPLE_CALL=on\0LAMP_TEST_PRIVATE=private\0"
            if enabled:
                env += b"LAMP_VOICE_ONE_HOP=on\0"
            flags, digest = settings(env, b"voice\0", ONE_HOP)
            for tick in (i * 100 + 5, i * 100 + 95):
                self.rows.append(dict(device="lamp-dbda", system_boot="12345678-1234-1234-1234-123456789abc",
                                      pid=pid, invocation=f"{pid:032x}", voice_sha256=self.binary,
                                      other_config_sha256=digest, flags=flags, begin_ns=tick, end_ns=tick + 1))

    def test_chronological_receipts_allow_one_continuous_candidate_invocation(self):
        blocks = crossover(self.binary, self.rows)["blocks"]
        self.assertEqual([b["arm"] for b in blocks], ["off", "on", "on", "off"])
        self.assertEqual([b["bracket_ns"] for b in blocks], [[6, 95], [106, 195], [206, 295], [306, 395]])
        for row in self.rows[4:6]:
            row.update(pid=35, invocation=f"{35:032x}")
        self.assertEqual(crossover(self.binary, self.rows)["blocks"][2]["pid"], 35)

    def test_pairs_that_pass_alone_must_agree_across_the_crossover(self):
        cases = [
            (slice(4, 8), {"other_config_sha256": "d" * 64}),
            (slice(4, 8), {"system_boot": "87654321-1234-1234-1234-123456789abc"}),
            (slice(4, 6), {"pid": 35}),
            (slice(6, 8), {"pid": 20, "invocation": f"{20:032x}"}),
        ]
        for span, values in cases:
            with self.subTest(values=values):
                rows = copy.deepcopy(self.rows)
                for row in rows[span]:
                    row.update(values)
                with self.assertRaises(ValueError):
                    crossover(self.binary, rows)
        for idx in (4, 5, 6, 7):
            self.rows[idx]["begin_ns"] -= 50
            self.rows[idx]["end_ns"] -= 50
        with self.assertRaises(ValueError):
            crossover(self.binary, self.rows)

    def test_exact_cli_refuses_duplicate_fields(self):
        with tempfile.TemporaryDirectory() as directory:
            paths = [Path(directory) / str(i) for i in range(8)]
            for path, row in zip(paths, self.rows, strict=True):
                path.write_text(json.dumps(row))
            cmd = [sys.executable, "-I", str(HERE / "block_settings.py"), self.binary, *paths]
            valid = subprocess.run(cmd, capture_output=True, check=True)
            self.assertNotIn(b"private", valid.stdout)
            self.assertEqual(len(json.loads(valid.stdout)["blocks"]), 4)
            paths[0].write_text('{"pid":99,' + paths[0].read_text()[1:])
            invalid = subprocess.run(cmd, capture_output=True)
            self.assertNotEqual(invalid.returncode, 0)
            self.assertEqual(invalid.stdout, b"")


if __name__ == "__main__":
    unittest.main()
