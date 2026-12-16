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

    def test_bus_root_requires_one_real_directory_and_a_product_alias(self):
        source = "os/deploy/product/lampos.conf"
        text = "d /run/lampos-bus 2770 root lampos -\n"
        rows = list(inventory(source, text))
        check = audit["check"]
        with TemporaryDirectory() as temp, patch.dict(check.__globals__, ROOT=Path(temp)):
            target = Path(temp) / mapped(source)
            target.parent.mkdir(parents=True)
            real = "d /run/lampos-bus 2770 root pai -\n"
            alias = "L /run/pai-bus - - - - /run/lampos-bus\n"
            target.write_text(real + alias)
            self.assertEqual(check(source, text, rows), [])
            for bad in (real, alias, real + real.replace("lampos", "pai"),
                        real.replace("2770", "2777") + alias, real + alias + alias):
                target.write_text(bad)
                self.assertTrue(check(source, text, rows))

    def test_old_agent_socket_must_point_to_the_current_one(self):
        source = "os/deploy/product/lampos.conf"
        text = "d /run/lampos-bus 2770 root lampos -\nd /run/lampos-agent 0755 lampos lampos -\n"
        rows = list(inventory(source, text))
        check = audit["check"]
        with TemporaryDirectory() as temp, patch.dict(check.__globals__, ROOT=Path(temp)):
            target = Path(temp) / mapped(source)
            target.parent.mkdir(parents=True)
            dirs = ("d /run/lampos-bus 2770 root pai -\nL /run/pai-bus - - - - /run/lampos-bus\n"
                    "d /run/pai-agent 0755 pai pai -\n")
            alias = "L+ /run/lampos-agent/agent.sock - - - - /run/pai-agent/agent.sock\n"
            target.write_text(dirs + alias)
            self.assertEqual(check(source, text, rows), [])
            for bad in ("", alias * 2, alias.replace("L+", "L"),
                        "L+ /run/pai-agent/agent.sock - - - - /run/lampos-agent/agent.sock\n"):
                target.write_text(dirs + bad)
                self.assertTrue(check(source, text, rows))

    def test_protected_originals_are_real_and_byte_identical(self):
        check = audit["check"]
        text = "[Unit]\nDescription=Original\n"
        for name in ("lampos.slice", "lampos-parts.slice", "lamp-update.service",
                     "lamp-update-back.timer", "lamp-update-back.service",
                     "lamp-update-apply.service"):
            with self.subTest(name=name), TemporaryDirectory() as temp, patch.dict(
                    check.__globals__, ROOT=Path(temp)):
                rows = list(inventory(name, text))
                original = Path(temp) / name
                other = Path(temp) / (mapped(name) if name.endswith(".slice") else "other")
                other.write_bytes(text.encode())
                self.assertTrue(check(name, text, rows))
                original.symlink_to(other)
                self.assertTrue(check(name, text, rows))
                original.unlink()
                original.write_bytes(text.replace("\n", "\r\n").encode())
                self.assertTrue(check(name, text, rows))
                original.write_bytes(text.encode())
                self.assertEqual(check(name, text, rows), [])

    def test_generated_links_follow_unit_and_target(self):
        check = audit["check"]
        for stem in ("hermes_gateway", "openclaw_install", "tap_install"):
            name = audit["GENERATED"][stem]
            prefix = "START_" if stem == "tap_install" else ""
            path = stem + ".rs"
            link = f"/etc/systemd/system/multi-user.target.wants/{name}"
            text = (f'pub const {prefix}UNIT: &str = "{name}";\n'
                    f'pub const {prefix}WANTS: &str =\n    "{link}";\n'
                    '[Unit]\n[Install]\nWantedBy=multi-user.target\n";\n')
            rows = list(inventory(path, text))
            with self.subTest(stem=stem), TemporaryDirectory() as temp, patch.dict(
                    check.__globals__, ROOT=Path(temp)):
                target = Path(temp) / path
                replay = text.replace(name, mapped(name))
                target.write_text(replay)
                self.assertEqual(check(path, text, rows), [])
                for bad in (link, "", mapped(link).replace("multi-user", "sockets")):
                    target.write_text(replay.replace(mapped(link), bad))
                    self.assertTrue(check(path, text, rows))
                target.write_text(replay.replace("WANTS:", "OTHER:"))
                self.assertTrue(check(path, text, rows))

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
