"""three_arm_post reads a run folder with the SEALED kit's own readers and renders the post.

Needs FRIDAY_KIT: the sealed kit folder (second/9658-friday-kit at 1b10d291e5); skipped without it."""
import json
import os
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
KIT = os.environ.get("FRIDAY_KIT")
sys.path.insert(0, str(HERE))
if KIT:
    sys.path.insert(0, KIT)
    import three_arm_post as t  # noqa: E402
    from test_event_playout import MONO  # noqa: E402
    from test_friday_cases import Cases  # noqa: E402
else:
    Cases = unittest.TestCase


@unittest.skipUnless(KIT, "set FRIDAY_KIT to the sealed kit folder")
class Post(Cases):
    def test_a_run_folder_renders_the_post_on_the_answers_first_sound(self):
        stage = lambda r: [dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=None, first_answer_audio_ms=1400)]
        self.without_exchange(stage)
        (self.run_dir / "summary.json").write_text(json.dumps(dict(
            outcome="complete", product="PRODUCT RESTORED", played={"off": 1, "end": 1, "pause": 1}, near_route=[])))
        text = t.post(KIT, self.run_dir)
        self.assertIn("MISSED", text.splitlines()[0])  # one reply an arm, under 30
        self.assertIn("the answer's first sound, a wait sound skipped", text)
        self.assertTrue((self.run_dir / "friday-cases.json").exists())

    def test_a_kit_other_than_the_sealed_one_is_refused(self):
        with self.assertRaises(SystemExit):
            t.sealed_kit(HERE)

    def test_a_fork_is_taken_only_by_its_own_named_sums(self):
        import hashlib, shutil, tempfile
        fork = Path(tempfile.mkdtemp()) / "kit"
        shutil.copytree(KIT, fork)
        sums = fork / "SHA256SUMS"
        sums.write_bytes(sums.read_bytes() + b"0" * 64 + b"  run_day.py\n")
        os.environ.pop("KIT_SUMS", None)
        with self.assertRaises(SystemExit):
            t.sealed_kit(fork)
        os.environ["KIT_SUMS"] = hashlib.sha256(sums.read_bytes()).hexdigest()
        try:
            self.assertEqual(t.sealed_kit(fork)[0], fork.resolve())
            with self.assertRaises(SystemExit):
                t.sealed_kit(KIT)
        finally:
            del os.environ["KIT_SUMS"]
            shutil.rmtree(fork.parent)


if __name__ == "__main__":
    unittest.main(defaultTest="Post")
