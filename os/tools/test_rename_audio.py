"""Voice installation contracts for #10966. No live environment or recordings."""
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
