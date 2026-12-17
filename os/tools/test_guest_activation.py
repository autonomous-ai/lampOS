"""Synthetic case 9 controls. No robot, systemd or guest required."""
import io
import itertools
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

import guest_activation as activation


class Activation(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        labels = ("parent", "a", "stopped", "b", "c", "repeat", "final")
        self.paths = [Path(tmp.name) / name for name in labels]
        self.parent, self.a, self.stopped, self.b, self.c, self.repeat, self.final = self.paths
        self.base = ["pai.target", "pai-health.service"]
        self.gateway = "pai-openclaw-gateway.service"
        self.write_disk(self.parent, ["lampos.target", "lamp-health.service"])
        for disk in (self.stopped, self.final):
            self.write_disk(disk, self.base)
        self.live = [self.a, self.b, self.c, self.repeat]
        for path in self.live:
            self.capture(path, self.base)

    def write_disk(self, path, names):
        path.write_text("\n".join([*names, *activation.UPDATER]) + "\n")

    def capture(self, path, names):
        path.write_text(json.dumps({"unit_inventory": "product-paths-slices-v2", "enabled": names}))

    def test_all_live_patterns_including_change_before_a(self):
        for bits in itertools.product((False, True), repeat=4):
            for path, enabled in zip(self.live, bits):
                self.capture(path, self.base + [self.gateway] * enabled)
            changes = activation.check(*self.paths)["changes"]
            self.assertEqual(set(changes), {label for label, on in
                             zip(("A", "B", "C", "repeat"), bits) if on})
            self.assertTrue(all(d == {"added": 1, "lost": 0} for d in changes.values()))

    def test_existing_gateway_and_loss_between_samples(self):
        self.write_disk(self.parent, ["lampos.target", "lamp-health.service",
                                      "lamp-openclaw-gateway.service"])
        for path in self.live:
            self.capture(path, self.base + [self.gateway])
        self.write_disk(self.final, self.base + [self.gateway])
        self.assertEqual(activation.check(*self.paths)["changes"],
                         {"stopped_A": {"added": 0, "lost": 1}})
        self.write_disk(self.stopped, self.base + [self.gateway])
        self.assertFalse(activation.check(*self.paths)["changes"])

    def test_equal_count_substitution_and_private_diagnostic(self):
        self.write_disk(self.final, ["pai.target", self.gateway])
        output = io.StringIO()
        with redirect_stdout(output):
            self.assertEqual(activation.main(list(map(str, self.paths))), 1)
        self.assertEqual(json.loads(output.getvalue())["changes"],
                         {"stopped_final": {"added": 1, "lost": 1}})
        self.assertNotIn(self.gateway, output.getvalue())

    def test_reusing_c_as_the_repeat_is_refused(self):
        self.paths[5] = self.c
        with self.assertRaises(ValueError):
            activation.check(*self.paths)

    def test_bad_evidence(self):
        for names in (self.base + self.base, self.base + ["unknown.service"]):
            self.capture(self.b, names)
            with self.assertRaises(ValueError):
                activation.check(*self.paths)
        self.capture(self.b, self.base)
        self.stopped.write_text("\n".join(self.base))
        with self.assertRaises(ValueError):
            activation.check(*self.paths)


if __name__ == "__main__":
    unittest.main()
