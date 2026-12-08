"""Compare the aggregate gap census and the original exporter on synthetic native tracks."""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verify_complete_prefix import damage, edit_payload
from verify_input_component import unpack, write_track


def added_preplay_gap(kit):
    # Play 8 is intact in the original damage fixture. Drop only native block 20,
    # preserving the header sequence of every block actually published.
    path = kit / "s0/audio1/mic1_audio.jsonl"
    out = []
    skipped = 0
    for line in path.read_text().splitlines():
        record = json.loads(line)
        h = record["header"]
        if h["at_us"] == 8 * 32_000_000 + 20 * 20_000:
            skipped += 1
            continue
        h["seq"] -= skipped
        out.append(json.dumps(record))
    assert skipped == 1
    path.write_text("\n".join(out) + "\n")


def check(scorer, previous):
    candidate = HERE / "room_marks.py"
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        _, blocks = unpack(root)
        kit = root / "kit"
        write_track(kit, blocks, False, padded=True)

        def run(script, *opts, env=None, success=True):
            result = subprocess.run(
                [sys.executable, "-IB", str(script), *opts, scorer, kit],
                capture_output=True,
                env=env,
                check=success,
            )
            if success:
                return result.stdout
            assert result.returncode and not result.stdout
            return result.stderr

        def verify(expected):
            baseline = run(previous)
            assert baseline == run(candidate)
            rows = json.loads(baseline)["answered"]
            counts = json.loads(run(candidate, "--gap-census"))
            keys = {
                "answered",
                "measured",
                "remaining_gaps",
                "full_window_gaps",
                "bins",
            }
            assert set(counts) == keys
            assert counts["answered"] == len(rows)
            assert counts["remaining_gaps"] == sum(
                r["reason"] == "capture_gap" for r in rows
            )
            assert counts["measured"] == sum(r["reason"] == "measured" for r in rows)
            assert counts["full_window_gaps"] == sum(expected.values())
            assert all(
                set(r)
                == {"last_good_wall", "search_coverage", "prefix_result", "count"}
                for r in counts["bins"]
            )
            actual = {
                (r["last_good_wall"], r["search_coverage"], r["prefix_result"]): r[
                    "count"
                ]
                for r in counts["bins"]
            }
            assert len(actual) == len(counts["bins"]) and actual == expected, actual

        verify({})
        expected = {
            ("after_play", "covers_search", "complete_answer_prefix"): 2,
            ("after_play", "covers_search", "continuous_prefix"): 1,
            (
                "after_play",
                "covers_search",
                "word_context_incomplete_or_unconfirmed",
            ): 1,
            ("after_play", "ends_within_search", "search_incomplete"): 1,
            ("during_play", "ends_before_search", "search_incomplete"): 1,
            ("unknown", "unknown", "no_compatible_prefix"): 2,
        }
        damage(kit)
        verify(expected)
        added_preplay_gap(kit)

        # The long uninterrupted prefix on play 10 covers the onset search.
        # Deliberately supply the wrong spoken words for that request.
        def wrong_said(event):
            if event["request"] == 10:
                event["text"] = "This is a different sentence entirely."

        edit_payload(kit / "s0/bus/voice_said.jsonl", wrong_said)
        del expected["after_play", "covers_search", "continuous_prefix"]
        expected["after_play", "covers_search", "unverified_answer_words"] = 1
        expected["before_play", "ends_before_search", "search_incomplete"] = 1
        verify(expected)
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in {"ANSWER_MODEL", "ANSWER_VENV"}
        }
        assert b"requires the pinned local word reader" in run(
            candidate, "--gap-census", env=env, success=False
        )
        print(
            "Three ten-play comparisons matched the original exporter byte-for-byte; all census bins matched."
        )


if __name__ == "__main__":
    check(*sys.argv[1:])
