"""Regression tests for the installed unit graph audit."""
from pathlib import Path
import runpy
import unittest
from tempfile import TemporaryDirectory
from unittest.mock import patch

audit = runpy.run_path(str(Path(__file__).with_name("rename-units.py")))
inventory = audit["inventory"]
mapped = audit["mapped"]


class UnitReferences(unittest.TestCase):
    def test_fixed_updater_and_product_callers(self):
        text = """[Unit]
OnFailure=lamp-update-back.service
After=lamp-control.service
[Service]
ExecStart=/opt/lampOS/update/current/lamp-update region
ReadWritePaths=-/var/lib/lampos-update /var/lib/lampos-control
Slice=lampos-parts.slice
"""
        fixed = list(inventory("lamp-update.service", text))
        self.assertTrue(all(row["action"] == "keep" for row in fixed))
        pairs = {r["old"]: r["new"] for r in inventory("lamp-region.service", text)}
        self.assertEqual(pairs, {
            "lamp-region.service": "pai-region.service",
            "lamp-update-back.service": "lamp-update-back.service",
            "lamp-control.service": "pai-control.service",
            "/opt/lampOS/update/current/lamp-update": "/opt/lampOS/update/current/lamp-update",
            "/var/lib/lampos-update": "/var/lib/lampos-update",
            "/var/lib/lampos-control": "/var/lib/pai-control",
            "lampos-parts.slice": "pai-parts.slice",
        })

    def test_protected_filenames(self):
        for name in ("lamp-update.service", "lamp-update-apply.service",
                     "lamp-update-back.service", "lamp-update-back.timer"):
            path = "os/deploy/product/" + name
            self.assertEqual(mapped(path), path)

    def test_device_and_template_boundaries(self):
        self.assertEqual(mapped("lamp-4ace"), "lamp-4ace")
        self.assertEqual(mapped("lamp-app-net@%i.service"), "pai-app-net@%i.service")
        self.assertEqual(mapped("lampos.target"), "pai.target")
        self.assertEqual(mapped("lampOS/voice/own"), "pai/voice/own")
        self.assertEqual(mapped("%S/lampos-eyes"), "%S/pai-eyes")
        self.assertEqual(mapped("/usr/local/lib/lampos/lamp-update-back"),
                         "/usr/local/lib/lampos/lamp-update-back")
        self.assertEqual(mapped("/usr/local/lib/lampos/hermes-gateway-ns"),
                         "/usr/local/lib/pai/hermes-gateway-ns")

    def test_replayed_tree_and_bad_edges(self):
        source = "os/deploy/product/lamp-setup-keys.socket"
        text = ("PartOf=lampos.target\nListenStream=/run/lampos-setup-keys/keys.sock\n"
                "SocketUser=root\nSocketGroup=lampos\nWantedBy=lampos.target\n")
        rows = list(inventory(source, text))
        check = audit["check"]
        with TemporaryDirectory() as temp, patch.dict(check.__globals__, ROOT=Path(temp)):
            dest = Path(temp) / mapped(source)
            dest.parent.mkdir(parents=True)
            replay = text.replace("lampos", "pai")
            dest.write_text(replay)
            self.assertEqual(check(source, text, rows), [])
            for bad in ("PartOf=pai.target", "SocketGroup=pai", "/run/pai-setup-keys"):
                dest.write_text(replay.replace(bad, bad.replace("pai", "lampos")))
                self.assertTrue(check(source, text, rows))
            dest.write_text(replay)
            (Path(temp) / source).write_text(text)
            self.assertTrue(check(source, text, rows))

    def test_generated_gateway_and_systemd_expansions(self):
        text = '''pub const UNIT: &str = "lamp-openclaw-gateway.service";
[Unit]
After=lamp-cloud.service
[Service]
User=lampos
Environment=LAMP_CONTROL_RUN_SOCKET_USER=lampos
ExecStart=/opt/lampOS/voice/current/lamp-voice /var/lib/lampOS/voice/${INVOCATION_ID}
";
pub const CONTROL_LINES: &str = "After=lamp-control.service\\n\\
    Wants=lamp-control.service\\n\\
    PartOf=lamp-control.service\\n";
'''
        rows = list(inventory("openclaw_install.rs", text))
        self.assertEqual([r["kind"] for r in rows if r["new"] == "pai-control.service"],
                         ["After", "Wants", "PartOf"])
        self.assertEqual([r["kind"] for r in rows if r["new"] == "pai"],
                         ["User", "Environment"])
        self.assertIn("/var/lib/pai/voice/${INVOCATION_ID}", [r["new"] for r in rows])


if __name__ == "__main__":
    unittest.main()
