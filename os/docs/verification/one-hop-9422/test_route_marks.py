import json
from pathlib import Path
import runpy
import unittest

api = runpy.run_path(str(Path(__file__).with_name("route_marks.py")))
project, claim, ordinary = api["project"], api["CLAIM"], api["NO_SOCKET"]
boot, unit = "1" * 32, "2" * 32
head = " chat round 1: 800 bytes, 3 messages, 2 tools; its answer began in 480 ms, HTTP 200"
piece = " piece 1: the relay's speech, its first audio 40 ms after it was asked, 800 ms after the words"


def end(rounds, relay, regular):
    return f": {rounds} chat round(s) on the socket; {relay} piece(s) in the relay's speech, {regular} as before"


def row(suffix, at, **updates):
    fields = {"_SYSTEMD_UNIT": "lamp-voice.service", "_SYSTEMD_INVOCATION_ID": unit,
              "_BOOT_ID": boot, "_PID": "204", "__MONOTONIC_TIMESTAMP": str(at),
              "MESSAGE": "lamp-voice second: request 31 one hop" + suffix}
    return json.dumps(dict(fields, **updates))


def group(*suffixes):
    return project([row(s, i + 1) for i, s in enumerate(suffixes)], boot, unit)["rows"][0]


class RouteMarksTest(unittest.TestCase):
    def test_socket_then_regular_preparation_or_relay(self):
        r = group(claim, head, piece, end(1, 1, 0))
        self.assertEqual((r["basis"], r["rounds"], r["relay_pieces"]), ("all_relay", 1, 1))
        self.assertEqual(group(claim, end(0, 0, 1))["basis"], "ordinary_speech")
        self.assertEqual(group(claim, head, piece, end(1, 1, 1))["basis"], "mixed_speech")
        self.assertEqual(group(ordinary)["basis"], "no_line_socket")

    def test_native_speech_fallbacks_agree_with_the_terminal_counts(self):
        for why in ("no audio in time", "the relay could not make it", "the socket ended", "no audio"):
            fallback = f" piece: said as before ({why})"
            with self.subTest(why=why):
                self.assertEqual(group(claim, head, fallback, end(1, 0, 1))["basis"], "ordinary_speech")
                self.assertEqual(group(claim, head, piece, fallback, end(1, 1, 1))["basis"], "mixed_speech")
                self.assertEqual(group(claim, head, piece, fallback, end(1, 1, 0))["basis"], "unresolved")
                self.assertEqual(group(claim, head, fallback, fallback, end(1, 0, 1))["basis"], "unresolved")
        unknown = " piece: said as before (unexpected detail)"
        projected = group(claim, head, unknown, end(1, 0, 1))
        self.assertEqual(projected["basis"], "unresolved")
        self.assertNotIn("unexpected detail", json.dumps(projected))

    def test_incomplete_contested_or_fallback_is_unresolved(self):
        for marks in ((claim, head), (claim, piece, end(1, 1, 0)), (head, piece, end(1, 1, 0)),
                      (claim, head, piece, end(1, 2, 0)), (claim, head, head, piece, end(2, 1, 0)),
                      (claim, head.replace("200", "429"), piece, end(1, 1, 0)),
                      (claim, head, piece, piece, end(1, 2, 0)), (ordinary, claim, end(0, 0, 1)),
                      (claim, head, ": private provider details", piece, end(1, 1, 0))):
            with self.subTest(marks=marks):
                r = group(*marks)
                self.assertEqual(r["basis"], "unresolved")
                self.assertNotIn("private", json.dumps(r))

    def test_native_ownership_and_order(self):
        base = [row(claim, 10), row(head, 20), row(piece, 30), row(end(1, 1, 0), 40)]
        foreign = [row(claim, 10, **{k: v}) for k, v in (("_BOOT_ID", unit),
                        ("_SYSTEMD_INVOCATION_ID", boot), ("_SYSTEMD_UNIT", "other.service"))]
        rows = project(foreign + base + [row(ordinary, 1, _PID="205")], boot, unit)["rows"]
        self.assertEqual([(r["pid"], r["basis"]) for r in rows], [(204, "all_relay"), (205, "no_line_socket")])
        for at in (20, 19):
            with self.subTest(at=at):
                base[2] = row(piece, at)
                self.assertEqual(project(base, boot, unit)["rows"][0]["basis"], "unresolved")

    def test_malformed_identity_refuses(self):
        for line in (row(claim, 1, _PID="1"), row(claim, 1, __MONOTONIC_TIMESTAMP=""),
                     row(claim, 1).replace('"_PID": "204"', '"_PID":"203","_PID":"204"')):
            with self.assertRaises(ValueError):
                project([line], boot, unit)


if __name__ == "__main__":
    unittest.main()
