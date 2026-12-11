import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "friday-acoustic-pairs-9658"))
import arm_settings  # noqa: E402
import recheck_settings as rc  # noqa: E402

ENV = b"LAMP_SIMPLE_CALL=on\0LAMP_TEST_SECRET=PRIVATE\0HOME=/root\0"
BASE = b"LAMP_SECOND_PREPARED=on\0LAMP_SECOND_STAGE_CLOCKS=on\0"
ARM = {"off": b"", "end": b"LAMP_SECOND_PAUSE_CHAT=end\0LAMP_SECOND_CHAT_HTTP_TAIL=on\0",
       "pause": b"LAMP_SECOND_PAUSE_CHAT=on\0LAMP_SECOND_CHAT_HTTP_TAIL=on\0LAMP_SECOND_EARLY_FINALIZE=on\0"}


def argv(invocation, program=b"/run/stage/lamp-voice"):
    return program + b"\0serve\0/var/lib/lampOS/voice/sessions/" + invocation.encode() + b"\0--microphone\0mic2\0"


class Recheck(unittest.TestCase):
    def run_folder(self, plays, other=None):
        """A run folder whose receipts hash as the run's arm_settings did, then."""
        folder = Path(tempfile.mkdtemp())
        (folder / "cases").mkdir()
        lines = []
        for n, (arm, invocation) in enumerate(plays, 1):
            env = ENV + BASE + ARM[arm]
            if other and arm == other:
                env = env.replace(b"mic", b"x") + b"LAMP_EXTRA=1\0"
            receipt = {"invocation": invocation, "other_config_sha256": rc.old_hash(rc.lamp_env(env), argv(invocation))}
            (folder / "cases" / f"{n:03d}-before.json").write_text(json.dumps(receipt))
            lines.append(json.dumps({"attempt": n, "arm": arm, "played": True}))
        lines.append(json.dumps({"attempt": len(plays) + 1, "arm": "off", "played": False}))
        (folder / "ledger.jsonl").write_text("\n".join(lines) + "\n")
        return folder

    def test_old_hash_is_the_runs_arm_settings_digest(self):
        # arm_settings before the sessions cut equals old_hash on any argv without one.
        env = ENV + BASE
        self.assertEqual(arm_settings.settings(env, b"voice\0x\0")[1], rc.old_hash(rc.lamp_env(env), b"voice\0x\0"))

    def test_every_block_matches_when_only_the_arm_keys_and_folder_differ(self):
        plays = [("off", "a" * 32), ("off", "a" * 32), ("end", "b" * 32), ("pause", "c" * 32), ("end", "d" * 32)]
        run = self.run_folder(plays)
        captured_env, captured_argv = ENV, argv("f" * 32, b"/opt/lampOS/voice/current/lamp-voice")
        result = rc.recheck(run, captured_env, captured_argv, ["LAMP_SECOND_PREPARED=on", "LAMP_SECOND_STAGE_CLOCKS=on"],
                            "/run/stage/lamp-voice")
        self.assertEqual(result, {"end": {"blocks": 2, "matched": 2}, "off": {"blocks": 1, "matched": 1},
                                  "pause": {"blocks": 1, "matched": 1}})

    def test_a_real_difference_in_one_arm_is_shown(self):
        plays = [("off", "a" * 32), ("end", "b" * 32), ("pause", "c" * 32)]
        run = self.run_folder(plays, other="pause")
        result = rc.recheck(run, ENV, argv("f" * 32), ["LAMP_SECOND_PREPARED=on", "LAMP_SECOND_STAGE_CLOCKS=on"])
        self.assertEqual(result["pause"], {"blocks": 1, "matched": 0})
        self.assertEqual(result["off"], {"blocks": 1, "matched": 1})

    def test_a_later_profiles_key_is_unset_before_hashing(self):
        run = self.run_folder([("off", "a" * 32), ("end", "b" * 32)])
        later = ENV + b"LAMP_NAME_WORDS_LATE=on\0"
        sets = ["LAMP_SECOND_PREPARED=on", "LAMP_SECOND_STAGE_CLOCKS=on"]
        self.assertEqual(sum(r["matched"] for r in rc.recheck(run, later, argv("f" * 32), sets).values()), 0)
        result = rc.recheck(run, later, argv("f" * 32), sets, unsets=["LAMP_NAME_WORDS_LATE"])
        self.assertEqual(result, {"end": {"blocks": 1, "matched": 1}, "off": {"blocks": 1, "matched": 1}})

    def test_without_the_runs_drop_in_keys_nothing_matches(self):
        run = self.run_folder([("off", "a" * 32), ("end", "b" * 32)])
        result = rc.recheck(run, ENV, argv("f" * 32))
        self.assertEqual(sum(r["matched"] for r in result.values()), 0)


if __name__ == "__main__":
    unittest.main()
