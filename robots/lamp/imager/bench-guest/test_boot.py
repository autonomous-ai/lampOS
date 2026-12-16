"""Exercise the wrapper's exit status without a hypervisor."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class Boot(unittest.TestCase):
    def test_markers(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            for name, script in [
                ("uname", 'echo "Darwin arm64"'),
                ("vfkit", '[[ $1 == --cpus && $2 == 8 ]] || exit 2; last=${!#}; printf "%s" "$LOG" > "${last#*=}"'),
            ]:
                tool = folder / name
                tool.write_text("#!/bin/bash\n" + script + "\n")
                tool.chmod(0o700)
            common = "BENCH:started\r\nBENCH:bookworm-252-ext4\r\n"
            control = "BENCH:control-20876\r\n"
            end = "BENCH:completed\r\n"
            for index, (mode, tail, ok) in enumerate([
                ("control", end, False),
                ("control", control + end, True),
                ("normal", end, True),
                ("normal", "", False),
                ("control", end + control, False),
                ("control", "BENCH:control-208760\n" + end, False),
            ]):
                with self.subTest(mode=mode, tail=tail):
                    result = subprocess.run(
                        [Path(__file__).resolve().with_name("boot.sh"), mode,
                         *["vfkit"] * 4, str(index)],
                        cwd=folder,
                        env=dict(os.environ, PATH=f"{folder}:/bin:/usr/bin", LOG=common + tail),
                    )
                    self.assertEqual(result.returncode == 0, ok)


if __name__ == "__main__":
    unittest.main()
