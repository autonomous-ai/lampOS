import contextlib
import hashlib
import io
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
READ_BLOCK = runpy.run_path(str(HERE / "http-tail-report.py"))["read_block"]


class HttpTailKitTest(unittest.TestCase):
    def test_missing_or_truncated_finish_invalidates_a_complete_arm(self):
        def record(index, warm, finish):
            return (
                "chat connection: kept; fixture\n"
                "chat request 9563 bytes, 3 messages, 13 tools; its answer began in 4 ms\n"
                f"http_tail_row enabled=false warm={str(warm).lower()} index={index} text=true tool=false "
                "socket=kept opens=0 open_ms=None event_ms=Some(7) content_ms=Some(7) "
                f"end_ms=8 prompt_tokens=Some(20) cached_tokens=Some(12){finish}\n"
            )

        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "1.log"
            for finish in (" finish_reason=stop", " finish_reason=length", ""):
                with self.subTest(finish=finish):
                    rows = [record(50, True, " finish_reason=stop")]
                    rows.extend(record(i, False, finish if i == 24 else " finish_reason=stop")
                                for i in range(25))
                    log.write_text("".join(rows))
                    if finish == " finish_reason=stop":
                        self.assertEqual(len(READ_BLOCK(log, False, 0)[0]), 25)
                    else:
                        with self.assertRaises(ValueError):
                            READ_BLOCK(log, False, 0)

    def test_tail_diagnostic_spanning_an_ack_keeps_the_whole_row(self):
        # The tail starts on stderr before the row; it finishes on the next
        # request, after the driver has saved that row and released the peer.
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            fixture = folder / "client"
            fixture.write_text("""#!/usr/bin/env python3
import os, sys
on = os.environ['LAMP_SECOND_CHAT_HTTP_TAIL'] == 'on'
first = True
for line in sys.stdin:
    index = int(line)
    if on and not first:
        print('eof, 0 bytes', file=sys.stderr, flush=True)
    print('chat connection: kept; fixture', file=sys.stderr, flush=True)
    print('chat request 9563 bytes, 3 messages, 13 tools; its answer began in 4 ms', file=sys.stderr, flush=True)
    if on:
        print('chat HTTP tail: ', end='', file=sys.stderr, flush=True)
    ms = 8 if not on else (6 if sys.argv[-1] == 'first' else 10)
    print(f'http_tail_row enabled={str(on).lower()} warm={str(first).lower()} index={index} '
          f'text=true tool=false socket=kept opens=0 open_ms=None event_ms=Some({ms}) '
          f'content_ms=Some({ms}) end_ms=15 prompt_tokens=Some(20) cached_tokens=Some(12) finish_reason=stop', flush=True)
    first = False
if on:
    print('eof, 0 bytes', file=sys.stderr, flush=True)
""")
            fixture.chmod(0o700)
            module = runpy.run_path(str(HERE / "http-tail-report.py"))
            module["run_pairs"](str(fixture), "synthetic", folder)
            with contextlib.redirect_stdout(io.StringIO()) as captured:
                module["report"](folder)
            output = captured.getvalue()
            self.assertIn("enabled=1 scored=50", output)
            self.assertIn("half_start=0 group=equal_cache on_minus_off_content_ms_p50_p90=-2/-2", output)
            self.assertIn("half_start=25 group=equal_cache on_minus_off_content_ms_p50_p90=2/2", output)
            for number in (1, 2, 3, 4):
                self.assertEqual((folder / f"{number}.rows").read_text().count("finish_reason=stop"), 26)
                native = (folder / f"{number}.stderr").read_text()
                self.assertNotIn("http_tail_row", native)
                self.assertEqual(native.count("chat HTTP tail: eof, 0 bytes"), 26 if number % 2 == 0 else 0)
            path = folder / "4.log"
            path.write_text(path.read_text().replace("finish_reason=stop", "finish_reason=length", 1))
            with self.assertRaises(ValueError), contextlib.redirect_stdout(io.StringIO()):
                module["report"](folder)

    def test_timeout_keeps_status_and_checks_changed_service(self):
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp)
            wrapper = kit / "http-tail-probe.sh"
            shutil.copy2(HERE / wrapper.name, wrapper)
            if shutil.which("grealpath"):
                (kit / "realpath").symlink_to(shutil.which("grealpath"))
            scripts = {
                "lamp-voice": 'test "$3" = --check',
                "timeout": "exit 124",
                "systemctl": 'if test -e "$STATE"; then echo MainPID=99; '
                             'else touch "$STATE"; echo MainPID=42; fi',
            }
            for name, command in scripts.items():
                file = kit / name
                file.write_text(f"#!/bin/sh\n{command}\n")
                file.chmod(0o755)
            digest = hashlib.sha256((kit / "lamp-voice").read_bytes()).hexdigest()
            (kit / "SHA256SUMS").write_text(f"{digest}  lamp-voice\n")
            config = kit / "config"
            config.touch()
            out = kit / "out"
            env = dict(os.environ, STATE=str(kit / "state"), PATH=f"{kit}:{os.environ['PATH']}")
            run = subprocess.run([wrapper, config, out], env=env, text=True, capture_output=True)
            self.assertEqual(run.returncode, 124, run.stderr)
            self.assertEqual((out / "service.before").read_text(), "MainPID=42\n")
            self.assertEqual((out / "service.after").read_text(), "MainPID=99\n")
            self.assertIn("+MainPID=99", run.stderr)
            self.assertFalse((out / "report.txt").exists())


if __name__ == "__main__":
    unittest.main()
