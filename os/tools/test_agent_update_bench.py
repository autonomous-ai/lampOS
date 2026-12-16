import json
from pathlib import Path
import tempfile
import unittest

from agent_update_bench import RECORDS, TREES, check_confirmation, differences, require_baseline, snapshot


class AgentUpdateBench(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for folder in (*TREES[:-1], RECORDS):
            (self.root / folder).mkdir(parents=True)
        self.units = self.root / TREES[0]
        (self.units / "lampos.target").write_text("legacy")
        for name in ("hermes", "openclaw"):
            launcher = self.root / "usr/local/bin" / name
            launcher.write_text("launcher")
            launcher.chmod(0o755)
            (self.root / RECORDS / f"{name}-install.json").write_text(
                json.dumps({"install": "installed"})
            )

    def test_requires_both_installs_and_executable_launchers(self):
        require_baseline(self.root)
        record = self.root / RECORDS / "hermes-install.json"
        record.write_text('{"install":"failed"}')
        with self.assertRaisesRegex(ValueError, "hermes"):
            require_baseline(self.root)
        record.write_text('{"install":"installed"}')
        (self.root / "usr/local/bin/openclaw").chmod(0o644)
        with self.assertRaisesRegex(ValueError, "openclaw"):
            require_baseline(self.root)

    def test_reports_damage_even_if_product_sequence_did_not_move(self):
        link = self.units / "alias"
        link.symlink_to("missing")
        before = snapshot(self.root)
        (self.root / RECORDS / "self.json").write_text("pending")
        self.assertEqual(before, snapshot(self.root))
        link.unlink()
        link.symlink_to("elsewhere")
        (self.units / "lamp-update-writer.service").touch()
        (self.root / "usr/local/bin/hermes").chmod(0o700)
        (self.root / "usr/local/bin/openclaw").unlink()
        (self.root / RECORDS / "openclaw-install.json").write_text('{"install":"failed"}')
        self.assertEqual(list(differences(before, snapshot(self.root))), [
            "changed /etc/systemd/system/alias",
            "added /etc/systemd/system/lamp-update-writer.service",
            "changed /usr/local/bin/hermes",
            "removed /usr/local/bin/openclaw",
            "changed /var/lib/lampos-update/openclaw-install.json",
        ])

    def test_unchanged_files_do_not_prove_confirmation(self):
        before = snapshot(self.root)
        records = self.root / RECORDS
        receipt = records / "self-confirmed-sequence"
        with self.assertRaises(FileNotFoundError):
            check_confirmation(self.root, 21525)
        for bad in (b"0", b"21524", b"21525\n"):
            receipt.write_bytes(bad)
            with self.assertRaises(ValueError):
                check_confirmation(self.root, 21525)
        receipt.write_bytes(b"21525")
        check_confirmation(self.root, 21525)
        (records / "self.json").symlink_to("missing")
        with self.assertRaisesRegex(ValueError, "pending"):
            check_confirmation(self.root, 21525)
        self.assertEqual(before, snapshot(self.root))
