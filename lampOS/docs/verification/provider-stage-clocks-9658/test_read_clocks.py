import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from read_clocks import HEADER, PARTS, extract

ROW = {
    "play": 15,
    "request": 2,
    "verdict_seq": 17,
    "session": "0123456789abcdef0123456789abcdef",
    "boot": "fixture-boot",
    "warnings": [],
    "marks_us": {"endpoint": 1000},
}
LEDGER = {"room_export_present": True, "replies": [ROW]}


def event(marks=None, identity="turn=2 decided_at_us=1000", at=2000):
    f = identity.split()
    for key, value in (marks or {}).items():
        f.append(f"provider_clocks.{key}={value}")
    return dict(
        zip(
            HEADER,
            ["K", "01234567", "0", str(at), "101.400", "answer_stages", " ".join(f)],
            strict=True,
        )
    )


def marks(final=1300, post=1100, headers=1400, text=1500):
    return {
        "http_posts": 1,
        "stt_final_ready_us": final,
        "post_poll_us": post,
        "success_headers_us": headers,
        "first_text_delta_us": text,
    }


class ClockTest(unittest.TestCase):
    def row(self, data, ledger=LEDGER):
        return extract(data, ledger)["rows"][0]

    def test_order_and_overlap(self):
        for post, headers, text, parts in [
            (1350, 1400, 1500, [50, 50, 100]),
            (1100, 1400, 1500, [0, 100, 100]),
            (950, 1100, 1500, [0, 0, 200]),
            (1000, 1150, 1250, [0, 0, 0]),
            (1300, 1300, 1300, [0, 0, 0]),
        ]:
            with self.subTest(post=post, headers=headers, text=text):
                r = self.row([event(marks(1300, post, headers, text))])
                self.assertEqual(r["reason"], "observed")
                self.assertEqual([r[k] for k in PARTS], parts)
                self.assertEqual(r["post_minus_final_us"], post - 1300)
                self.assertEqual(r["text_minus_final_us"], text - 1300)
                self.assertEqual(r["post_to_headers_us"], headers - post)
                self.assertEqual(r["headers_to_text_us"], text - headers)

    def test_retry_and_partial(self):
        for n, reason in [(0, "no_observed_post"), (2, "multiple_posts")]:
            r = self.row([event({"http_posts": n, "stt_final_ready_us": 1375})])
            self.assertEqual(r["reason"], reason)
            self.assertEqual(r["decision_to_final_us"], 375)
            self.assertFalse(any(k in r for k in PARTS))
        r = self.row(
            [event({"http_posts": 1, "post_poll_us": 1100, "success_headers_us": 1200})]
        )
        self.assertEqual(r["post_to_headers_us"], 100)
        self.assertNotIn("text_minus_final_us", r)
        self.assertFalse(any(k in r for k in PARTS))

    def test_violations(self):
        for data, reason in [
            ({}, "missing_provider_clocks"),
            ({"post_poll_us": 1100}, "invalid_attempt_count"),
            (dict(marks(), http_posts=0), "inconsistent_attempts"),
            (dict(marks(), http_posts=2), "inconsistent_attempts"),
            (marks(900), "final_before_decision"),
            (marks(post=1400, headers=1350), "invalid_http_order"),
            (marks(text=1399), "invalid_http_order"),
            (marks(text=2001), "clock_outside_summary"),
            ({"http_posts": 1, "first_text_delta_us": 1250}, "invalid_http_order"),
        ]:
            with self.subTest(data=data):
                self.assertEqual(self.row([event(data)])["reason"], reason)
        for f in [
            "turn=2 at_us=1999 decided_at_us=1000",
            "turn=2 request=3 decided_at_us=1000",
        ]:
            self.assertEqual(
                self.row([event(marks(), f)])["reason"], "ambiguous_snapshot"
            )
        self.assertEqual(
            self.row([event(marks(), "turn=2 decided_at_us=1001")])["reason"],
            "unverified_decision",
        )
        self.assertEqual(
            self.row([event(marks(), "owner.turn=2")])["reason"], "missing_snapshot"
        )

    def test_ambiguous_identity(self):
        self.assertEqual(
            self.row([event(marks()), event(marks())])["reason"], "ambiguous_snapshot"
        )
        for changes, reason in [
            ({"session": None}, "unverified_identity"),
            ({"session": "01234567bbbbbbbbbbbbbbbbbbbbbbbb"}, "ambiguous_identity"),
            ({"boot": "other-boot"}, "ambiguous_identity"),
            ({"verdict_seq": 18}, "ambiguous_identity"),
        ]:
            ledger = copy.deepcopy(LEDGER)
            ledger["replies"].append(dict(ROW, **changes))
            result = extract([event(marks())], ledger)
            self.assertEqual(result["answered"], 2)
            self.assertEqual(result["coverage"], {reason: 2})
            self.assertEqual(result["intervals_us"]["text_minus_final_us"]["n"], 0)
        with self.assertRaises(ValueError):
            self.row([event(marks(), "turn=2 turn=2")])

    def test_cli_numeric_output(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ledger = root / "ledger.json"
            ledger.write_text(json.dumps(LEDGER))
            tsv = root / "kinds.tsv"
            real = event(marks(), "turn=2 at_us=2000 decided_at_us=1000 words_ms=812")
            tsv.write_text(
                "# synthetic\n"
                + "\t".join(HEADER)
                + "\n"
                + "\t".join(real.values())
                + "\n"
            )
            script = Path(__file__).with_name("read_clocks.py")
            output = subprocess.check_output(
                [sys.executable, "-I", str(script), str(tsv), str(ledger)], text=True
            )
            self.assertNotIn(ROW["boot"], output)
            self.assertNotIn(ROW["session"], output)
            self.assertEqual(
                json.loads(output)["intervals_us"]["headers_after_final_us"],
                {"n": 1, "p50": 100, "p90": 100},
            )
            tsv.write_text("wrong\n")
            self.assertNotEqual(
                subprocess.run(
                    [sys.executable, "-I", str(script), str(tsv), str(ledger)],
                    capture_output=True,
                    check=False,
                ).returncode,
                0,
            )


if __name__ == "__main__":
    unittest.main()
