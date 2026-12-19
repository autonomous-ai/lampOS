"""Exercise the snapshot without reaching any daemon or hardware."""
import json
import subprocess
import unittest
from unittest.mock import call, patch

import inventory


class Snapshot(unittest.TestCase):
    @patch("inventory.http.client.HTTPConnection")
    @patch("inventory.Path.read_text", return_value="13.1\n")
    @patch("inventory.shutil.disk_usage")
    @patch("inventory.command")
    def test_only_fixed_facts_and_status_reads(self, run, disk, read, connection):
        disk.return_value.free = 2048 * 1024 * 1024
        run.side_effect = ["arm64", "active", "inactive", "failed", "enabled",
                           "card 2: Audio [private], device 0: private",
                           "card 0: Audio [private], device 1: private"]
        client = connection.return_value
        response = client.getresponse.return_value
        response.status = 200
        response.read.side_effect = [
            b'{"available":true,"released":false,"no_media":"private","name":"private"}',
            b'{"mode":"gravity_compensation","extra":"private"}']
        snapshot = inventory.inventory()
        self.assertEqual(client.request.call_args_list, [
            call("GET", "/api/media/status"), call("GET", "/api/motors/status")])
        self.assertEqual(client.close.call_count, 2)
        self.assertEqual(snapshot["debian"], "13.1")
        self.assertEqual(snapshot["opt_free_mib"], 2048)
        self.assertEqual(snapshot["active"]["pai.target"], "inactive")
        self.assertEqual(snapshot["audio_card_device_zero"], {"capture": True, "playback": False})
        self.assertEqual(snapshot["media"], {"available": True, "released": False, "no_media": None})
        self.assertEqual(snapshot["motor_mode"], "gravity_compensation")
        self.assertNotIn("private", json.dumps(snapshot))

    @patch("inventory.command", return_value="private")
    @patch("inventory.status", return_value={"mode": ["private"], "available": 1})
    @patch("inventory.shutil.disk_usage", side_effect=OSError)
    @patch("inventory.Path.read_text", return_value="private")
    def test_unknown_values_are_not_copied(self, *_):
        snapshot = inventory.inventory()
        for key in ("debian", "opt_free_mib", "architecture", "daemon_startup", "motor_mode"):
            self.assertIsNone(snapshot[key])
        self.assertIsNone(snapshot["media"]["available"])
        self.assertNotIn("private", json.dumps(snapshot))

    @patch("inventory.http.client.HTTPConnection")
    def test_offline_and_invalid_status(self, connection):
        client = connection.return_value
        response = client.getresponse.return_value
        response.status = 503
        self.assertEqual(inventory.status("media"), {})
        response.status = 200
        response.read.side_effect = [b"[]", b"invalid", TimeoutError()]
        for _ in range(3):
            self.assertEqual(inventory.status("media"), {})
        self.assertEqual(client.close.call_count, 4)

    @patch("inventory.subprocess.run")
    def test_missing_or_stalled_tools(self, run):
        run.side_effect = [FileNotFoundError(), subprocess.TimeoutExpired("aplay", 4)]
        self.assertIsNone(inventory.pcm("arecord"))
        self.assertIsNone(inventory.pcm("aplay"))
