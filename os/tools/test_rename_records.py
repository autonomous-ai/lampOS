"""Run with python3 os/tools/test_rename_records.py."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

from rename_records import BASE, IMAGE, IMAGE_BLOB, ROOT, STABLE, changed, is_record, records


class RenameRecords(unittest.TestCase):
    def test_historical_inputs(self):
        frozen = records(ROOT, BASE)
        self.assertEqual(sum(p.startswith(STABLE) and p.endswith(".fixture") for p in frozen), 244)
        self.assertEqual(sum("/units-19-oct/" in p for p in frozen), 22)
        self.assertEqual(sum("/pr2948-before/" in p for p in frozen), 6)
        for path in (
            "os/crates/update/tests/fixtures/reset-plan-4de8ebe1c.json",
            "os/crates/update/src/tap_install/claude-21365.sh",
            "os/crates/update/src/tap_install/codex-21365.sh",
            "os/crates/body/tests/fixtures/stores/lamp-env-06c1-by-hand-2026-10-16",
            "os/crates/agent-gateway/tests/fixtures/claude-2.1.293/failed.jsonl",
            "os/crates/voice/tests/replay/read-back-yes.json",
            "os/tools/guide-parity/real/py07.json",
            "sdk/tests/phonon-sim-run-2026-12-10/container_check.py",
            "sdk/guide/tutorials/evidence/yaw-sim-20261202.json",
        ):
            self.assertIn(path, frozen)

    def test_current_inputs_are_not_frozen(self):
        for path in (
            "skills/comfort-break/tests/a-break-after-an-hour/voice_state.jsonl",
            "os/crates/setup/fixtures/reset-plan-product.json",
            "os/crates/voice-eval/tests/data/waiting-cuts/journal.txt",
            "os/crates/update/tests/stable_writes.rs",
            "os/crates/update/src/claude_install.rs",
            "os/deploy/units/lamp-body.service",
            "os/tools/guide-parity/run.py",
            "os/tools/fleet-health/fixtures/scorecard.js",
            "sdk/tests/test_coverage.py",
        ):
            self.assertFalse(is_record(Path(path)), path)
        self.assertFalse(is_record("os/docs/verification-tools/check.py"))
        with self.assertRaises(ValueError):
            is_record("../os/docs/verification/x")

    def test_image_pin_preserves_all_shipped_hashes(self):
        def variants(obj):
            return json.loads(subprocess.check_output(["git", "show", obj], cwd=ROOT))["variants"]

        approved = variants(IMAGE_BLOB)
        for variant, files in variants(f"{BASE}:{IMAGE}").items():
            for path, hashes in files.items():
                self.assertEqual(approved[variant][path][:len(hashes)], hashes, (variant, path))

    def test_changes_in_index_worktree_and_commit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)

            def git(*args):
                return subprocess.check_output(
                    ["git", "-c", "user.name=Test", "-c", "user.email=test@example.org",
                     "-c", "commit.gpgsign=false", *args], cwd=root
                ).decode().strip()

            git("init", "-q")
            paths = [root / STABLE / f"{name}.fixture" for name in ("edit", "stage", "move", "delete")]
            paths[0].parent.mkdir(parents=True)
            live = root / "current.py"
            for path in [live, *paths]:
                path.write_bytes(b"before\x00")
            git("add", ".")
            git("commit", "-qm", "baseline")
            base = git("rev-parse", "HEAD")
            frozen = records(root, base)
            self.assertEqual(len(frozen), 4)
            image = root / IMAGE
            image.parent.mkdir(parents=True)
            approved = subprocess.check_output(["git", "show", IMAGE_BLOB], cwd=ROOT)
            image.write_bytes(approved)
            git("add", IMAGE)
            self.assertFalse(changed(root, base, {IMAGE}))
            image.write_bytes(approved + b" ")
            self.assertEqual(changed(root, base, {IMAGE}), {IMAGE})
            git("add", IMAGE)
            image.write_bytes(approved)
            self.assertEqual(changed(root, base, {IMAGE}), {IMAGE})
            live.write_text("after")
            self.assertFalse(changed(root, base, frozen))
            edit, stage, move, delete = paths
            edit.write_bytes(b"after\x00")
            stage.write_bytes(b"after\x00")
            git("add", str(stage))
            stage.write_bytes(b"before\x00")
            move.rename(root / "moved")
            delete.unlink()
            self.assertEqual(changed(root, base, frozen), frozen)
            git("commit", "-qm", "staged change")
            self.assertIn(stage.relative_to(root).as_posix(), changed(root, base, frozen))


if __name__ == "__main__":
    unittest.main()
