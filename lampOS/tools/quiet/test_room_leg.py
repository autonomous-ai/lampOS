"""Host only. No lamp, mic, speaker or recording needed."""

import json
import tempfile
import unittest
import wave
from pathlib import Path
from unittest.mock import Mock, patch

import room_leg as leg
import room_watch as watch

BEAT = (
    "lamp-name: last minute: steps=750 rested=0 heard=0 sound_lost=0 steps_in_all=123"
)
HIT = "lamp-name: heard its name: score={} began_ms_ago=70"
VOICE = "lamp-voice second: request "


class Leg(unittest.TestCase):
    def setUp(self):
        self.counts = watch.Counts()
        for t in range(30, 1860, 60):
            self.counts.add(t, BEAT)

    def result(self):
        return self.counts.result(0, 1801)

    def test_zero(self):
        self.counts.add(1, HIT.format("0.899"))
        self.counts.add(2, VOICE + "2: its answer is held back: reason")
        self.assertTrue(self.result()["passed"])

    def test_repeated(self):
        for i in (1, 2):
            self.counts.add(i, HIT.format("0.900"))
            self.assertEqual(self.result()["hearings_per_hour"], i * 2)
            self.assertFalse(self.result()["passed"])

    def test_verdict_and_audio(self):
        for line in (
            "4: its answer is played: reason",
            "4 first answer audio 0 ms",
            "4 piece 1 handed to the speaker: 11 ms of audio",
            "4 piece 2 handed to the speaker: 37 ms of audio",
            (
                "5: said by a called name held with the look: the call's line, "
                "let out (LAMP_NAME_ALONE_LOOKS)"
            ),
        ):
            self.counts.add(1, VOICE + line)
        self.assertEqual(self.result()["played"], 2)
        self.assertEqual(self.result()["audio_requests"], 1)
        self.assertFalse(self.result()["passed"])
        self.assertNotIn("reason", json.dumps(self.result()))

    def test_audio_alone(self):
        self.counts.add(
            1,
            VOICE
            + "6 first answer audio 45 ms after the words were heard: its fixed line, x",
        )
        self.assertFalse(self.result()["passed"])

    def test_evidence(self):
        for counts, duration in [(watch.Counts(), 1800), (self.counts, 1799)]:
            with self.assertRaises(watch.Invalid):
                counts.result(0, duration)
        for at, msg in [(1901, BEAT), (1800, BEAT.replace("lost=0", "lost=5"))]:
            with self.assertRaises(watch.Invalid):
                self.counts.add(at, msg)

    @patch("room_watch.subprocess.check_output")
    def test_cursor(self, output):
        output.return_value = b'{"__CURSOR":"a"}\n{"__CURSOR":"b"}\n'
        self.assertEqual(watch.journal("a"), [{"__CURSOR": "b"}])
        with self.assertRaises(watch.Invalid):
            watch.journal("old")

    @patch("room_watch.time.monotonic_ns", return_value=1000000)
    @patch("room_watch.time.time", return_value=10)
    def test_guard(self, *_):
        head = {"at_unix_ms": 9900, "seq": 3, "boot": "a"}
        clear = {
            "physical_muted": False,
            "permitted": True,
            "observed_us": 900,
            "expires_at_us": 2000,
        }
        for patch_head, faces, patch_lease in [
            ({}, [{}], {}),
            ({"seq": 4}, [], {}),
            ({"at_unix_ms": 7000}, [], {}),
            ({}, [], {"permitted": False}),
            ({}, [], {"physical_muted": True}),
            ({}, [], {"expires_at_us": 999}),
            ({}, [], {}),
        ]:
            with patch(
                "room_watch.latest",
                side_effect=[
                    ({**head, **patch_head}, {"faces": faces}),
                    ({}, {**clear, **patch_lease}),
                ],
            ):
                if patch_head or faces or patch_lease:
                    with self.assertRaises(watch.Invalid):
                        watch.guard(("a", 2))
                else:
                    self.assertEqual(watch.guard(("a", 2)), ("a", 3))

    @patch(
        "room_leg.time.monotonic",
        side_effect=[0]
        + [i for i in range(20, 901, 20) for _ in range(2)]
        + [900, 900.1, 900.1],
    )
    @patch("room_leg.select.select", return_value=([1], [], []))
    @patch("room_leg.subprocess.Popen")
    def test_stop_on_face(self, player, *_):
        player.return_value.poll.return_value = None
        link = Mock()

        def probe(*, target, args, daemon):
            args[-1][0] = 900
            return Mock()

        with (
            patch(
                "room_leg.os.read",
                side_effect=[b"watch\n"] * 44 + [b"ready\n", b"face\n"],
            ),
            patch("room_leg.threading.Thread", side_effect=probe),
            patch("builtins.print"),
            self.assertRaisesRegex(watch.Invalid, "face"),
        ):
            leg.play(link, "unused", 70, {})
        player.return_value.kill.assert_called_once()

    @patch("room_leg.FRAMES", 16)
    def test_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp) / "leg"
            sources = []
            for i in range(3):
                path = Path(tmp) / f"{i}.wav"
                sources.append(path)
                with wave.open(str(path), "wb") as wav:
                    wav.setparams((1, 2, 16000, 0, "NONE", ""))
                    wav.writeframes(bytes([i + 1, 0]) * 16)
            with patch("builtins.print"):
                leg.prepare(Mock(folder=folder, volume=70, sources=sources))
            pin = leg.digest((folder / "manifest.json").read_bytes())
            self.assertEqual(leg.verify(folder, pin)[0]["volume"], 70)
            (folder / "leg.wav").write_bytes(b"")
            with self.assertRaises(watch.Invalid):
                leg.verify(folder, pin)
            with self.assertRaises(watch.Invalid):
                leg.verify(folder, "bad")

    def drain(self, final, *, finish=1900):
        def event(t, text):
            return {
                "__MONOTONIC_TIMESTAMP": t * 1000000,
                "__CURSOR": str(t),
                "MESSAGE": text,
            }

        rows = [
            [event(45, BEAT)],
            [event(t, BEAT) for t in range(105, 1900, 60)]
            + [event(1899, HIT.format("0.950"))],
            [
                event(1905, final),
                event(1906, VOICE + "8: its answer is played: reason"),
                event(1907, HIT.format("0.95")),
            ],
            [event(1920, VOICE + "9: its answer is played: late"), event(1965, BEAT)],
            [],
        ]
        with (
            patch("room_watch.identity", return_value=["same"]),
            patch("room_watch.journal", side_effect=rows),
            patch(
                "room_watch.time.monotonic",
                side_effect=[100, finish, finish + 10, 1966, 1990],
            ),
            patch(
                "room_watch.select.select",
                side_effect=[([1], [], [])] + [([], [], [])] * 3,
            ),
            patch("room_watch.sys.stdin", **{"readline.return_value": "done\n"}),
            patch("room_watch.send_status"),
        ):
            return watch.collect("20876")

    def test_drain(self):
        result = self.drain(BEAT)
        self.assertEqual(result["hearings"], 1)
        self.assertEqual(result["played"], 1)
        self.assertEqual(result["minutes_seen"], 31)
        with self.assertRaisesRegex(watch.Invalid, "sound-gap"):
            self.drain(BEAT.replace("lost=0", "lost=5"))
        with self.assertRaisesRegex(watch.Invalid, "detector-gap"):
            self.drain("unrelated")

    def test_report_before_player_exit_needs_another_report(self):
        self.assertEqual(self.drain(BEAT, finish=1906)["minutes_seen"], 32)

    @patch("room_leg.os.read", side_effect=[b"wat", b"ch\nfa", b"ce\n"])
    @patch("room_leg.select.select", return_value=([1], [], []))
    def test_fragmented_watch(self, *_):
        with self.assertRaisesRegex(watch.Invalid, "face"):
            leg.play(Mock(), "unused", 70, {})
