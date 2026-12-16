"""Voice installation contracts for #10966. No live environment or recordings."""
import hashlib
import json
from pathlib import Path
import re
import unittest

OS = Path(__file__).resolve().parents[1]
PRODUCT = OS / "deploy/product"


class AudioSettings(unittest.TestCase):
    def test_bench_settings_keep_their_values_without_becoming_product_defaults(self):
        # The two frozen units are evidence of the old spellings. Some of
        # these options have since retired and must not be reintroduced.
        names = {
            "FAINT_HOLD_MS", "MARK_WEIRD", "PROGRESS_NEWS", "ROOM_FILE",
            "SECOND_GEMINI_BASE_URL", "SECOND_KEY_TERMS", "STOP_WORDS_COUNTS",
            "STOP_WORDS_SOURCE", "TASKS_TARGET",
        }
        product = (PRODUCT / "pai-voice.service").read_text()
        for lamp in ("lamp-4ace", "lamp-52e6"):
            before = (OS / "crates/update/tests/fixtures/21233" / lamp /
                      "lamp-voice.service.fixture").read_text()
            after = (OS / "deploy" / lamp / "pai-voice.service").read_text()
            for name in names:
                with self.subTest(lamp=lamp, name=name):
                    old = re.compile(r"\bLAMP_" + name + "=(.*)")
                    new = re.compile(r"\bPAI_" + name + "=(.*)")
                    values = old.findall(before)
                    self.assertEqual(len(values), int(lamp == "lamp-4ace" or name == "FAINT_HOLD_MS"))
                    self.assertEqual(new.findall(after), [
                        value.replace("/run/lampos-voice/", "/run/pai-voice/")
                        for value in values
                    ])
                    self.assertNotRegex(after, old)
                    self.assertNotRegex(product, old)
                    self.assertNotRegex(product, new)

    def test_product_voice_defaults(self):
        unit = (PRODUCT / "pai-voice.service").read_text().splitlines()
        self.assertIn("Environment=PAI_LAMP_LINES_OWNER=on", unit)
        self.assertIn("Environment=PAI_BUS_ROOT=/run/pai-bus", unit)
        for part in ("voice", "cloud"):
            lines = (PRODUCT / f"pai-{part}.service").read_text().splitlines()
            for line in lines:
                if line.startswith("Environment="):
                    self.assertNotRegex(line, r"\b(?:LAMP|PAI)_ATTACHMENTS=")


class SpeakerUnit(unittest.TestCase):
    def test_usb_add_starts_the_installed_unit_on_every_image(self):
        hardware = OS.parent / "robots/lamp"
        rules = "/etc/udev/rules.d/99-lamp-device.rules"
        unit = "/etc/systemd/system/pai-cmedia-speaker.service"
        inventory = json.loads((OS / "deploy/image/shipped.json").read_text())
        for variant, files in inventory["variants"].items():
            with self.subTest(variant=variant):
                for path in (rules, unit):
                    override = hardware / "overrides" / variant / "rootfs" / path[1:]
                    src = override if override.exists() else hardware / "rootfs" / path[1:]
                    self.assertIn(hashlib.sha256(src.read_bytes()).hexdigest(), files[path])
                    if path == rules:
                        add = [line for line in src.read_text().splitlines()
                               if 'ACTION=="add"' in line and 'KERNEL=="controlC*"' in line
                               and '"0d8c"' in line and '"0014"' in line]
                        self.assertEqual(len(add), 1)
                        self.assertIn('ENV{SYSTEMD_WANTS}+="pai-cmedia-speaker.service"', add[0])
                    else:
                        self.assertIn("RemainAfterExit=no", src.read_text().splitlines())

    def test_factory_and_bench_select_the_same_installed_unit(self):
        # These scripts are copied individually to the bench. Never run a
        # factory script here: some can restart devices or power down a lamp.
        hardware = OS.parent / "robots/lamp/hardware/test"
        selector = """SPK_UNIT=pai-cmedia-speaker.service
if [ ! -f "/etc/systemd/system/$SPK_UNIT" ]; then
  SPK_UNIT=lamp-cmedia-speaker.service
fi"""
        scripts = [hardware / "tools/factory-run.sh", hardware / "bench/frun-origin.sh",
                   hardware / "bench/spk80.sh", *hardware.glob("bench/**/lamp-check*.sh"),
                   *hardware.glob("bench/**/lamp-okoff.sh")]
        for script in scripts:
            with self.subTest(script=script):
                source = script.read_text()
                if "speaker.service" in source or "zz-factory-speaker.conf" in source:
                    self.assertIn(selector, source)
                    self.assertIn("/etc/systemd/system/$SPK_UNIT.d", source)
                    self.assertNotIn("lamp-cmedia-speaker", source.replace(selector, ""))
