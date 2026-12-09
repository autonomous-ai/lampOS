"""Run the operator's SSH command strings through a local inert shell."""
from dataclasses import replace
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("operate", HERE / "operate.py")
op = importlib.util.module_from_spec(spec)
spec.loader.exec_module(op)


class OperatorTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.out = self.root / "operator-copy"
        ssh = self.root / "fake-ssh.py"
        ssh.write_text(
            "import os, subprocess, sys\n"
            "assert sys.argv[1] == 'lamp-dbda'\n"
            "cmd = sys.argv[2].replace('/var/lib/', os.environ['FAKE_ROOT'] + '/')\n"
            "cmd=cmd.replace('/proc/$pid/exe', os.environ['FAKE_ROOT'] + '/installed-voice')\n"
            "if any(x in cmd for x in ('&& cat results/rows.txt','&& cat results/2.rows')) and os.environ.get('FAIL_COPY'):\n"
            "    print('partial')\n    sys.exit(2)\n"
            "p = subprocess.run(['sh', '-c', cmd], stdout=subprocess.PIPE)\n"
            "data=p.stdout\n"
            "if 'mktemp -d ' in cmd: data=data.replace(os.fsencode(os.environ['FAKE_ROOT']), b'/var/lib')\n"
            "sys.stdout.buffer.write(data)\nsys.exit(p.returncode)\n"
        )
        self.patch(mock.patch.object(op, "SSH", (sys.executable, str(ssh), "lamp-dbda")))
        self.patch(mock.patch.dict(os.environ, {"FAKE_ROOT": str(self.root)}))
        holder = self.root / "holder.py"
        holder.write_text(
            "import json, os, sys\nfrom pathlib import Path\n"
            "p=Path('results');p.mkdir()\n(p/'before.json').write_text('{}')\n"
            "(p/'rows.txt').write_text('0 0 0 0 3 4 2\\n' * 42)\n"
            "(p/'after.json').write_text('{}')\n"
            "code=int(os.environ.get('FAKE_RC','0'))\n"
            "if not code:(p/'report.json').write_text(json.dumps({'pairs':20,'excluded_warmup_pairs':1}))\n"
            "sys.exit(code)\n"
        )
        self.kit = self.root / "kit.tar"
        with tarfile.open(self.kit, "w") as tar:
            tar.add(holder, arcname="holder.py")
        sha = op.digest(self.kit.read_bytes())
        self.probe = replace(op.SPEECH, digest=sha)

    def patch(self, patcher):
        patcher.start()
        self.addCleanup(patcher.stop)

    def run_probe(self, status):
        with mock.patch.dict(os.environ, FAKE_RC=str(status)):
            op.run(self.kit, self.out, self.probe)
        self.stage = (self.out / "stage.txt").read_text().strip()
        self.remote = self.root / Path(self.stage).name
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def check_failed_transfer(self, status):
        self.run_probe(status)
        with mock.patch.dict(os.environ, FAIL_COPY="1"):
            with self.assertRaises(subprocess.CalledProcessError):
                op.collect(self.stage, self.out, self.probe)
        self.assertTrue((self.remote / "results/rows.txt").exists())
        self.assertFalse((self.out / "verified.json").exists())
        with self.assertRaises(FileNotFoundError):
            op.finish(self.stage, self.out, self.probe)
        self.assertEqual(op.collect(self.stage, self.out, self.probe), status)
        self.assertTrue(self.remote.exists())
        self.assertEqual(op.finish(self.stage, self.out, self.probe), status)
        self.assertFalse(self.remote.exists())
        self.assertTrue((self.out / "results/rows.txt").exists())

    def test_copy_failure_after_success(self):
        self.check_failed_transfer(0)

    def test_copy_failure_after_failed_probe(self):
        self.check_failed_transfer(2)

    def test_changed_local_copy_prevents_cleanup(self):
        self.run_probe(0)
        op.collect(self.stage, self.out, self.probe)
        (self.out / "results/rows.txt").write_text("truncated")
        with self.assertRaises(ValueError):
            op.finish(self.stage, self.out, self.probe)
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def test_changed_remote_copy_prevents_cleanup(self):
        self.run_probe(2)
        op.collect(self.stage, self.out, self.probe)
        (self.remote / "results/rows.txt").write_text("additional rows")
        with self.assertRaises(ValueError):
            op.finish(self.stage, self.out, self.probe)
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def test_disconnect_before_terminal_status_preserves_partial(self):
        self.run_probe(2)
        (self.remote / "probe.exit").unlink()
        with self.assertRaises(subprocess.CalledProcessError):
            op.collect(self.stage, self.out, self.probe)
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def test_prepared_partial_is_collectable_only_with_its_profile(self):
        self.probe = replace(op.PREPARED, digest=self.probe.digest)
        self.run_probe(2)
        with self.assertRaises(ValueError):
            op.collect(self.stage, self.out, op.SPEECH)
        self.assertEqual(op.collect(self.stage, self.out, self.probe), 2)
        self.assertEqual(op.finish(self.stage, self.out, self.probe), 2)

    def test_prepared_accepts_only_the_extended_success_ledger(self):
        self.probe = replace(op.PREPARED, digest=self.probe.digest)
        self.run_probe(0)
        with self.assertRaises(ValueError):
            op.collect(self.stage, self.out, self.probe)
        self.assertTrue((self.remote / "results/rows.txt").exists())
        # A separately collected, extended success receipt can be verified.
        other = self.root / "second-copy"
        other.mkdir()
        rows = []
        for pair in range(21):
            for pos in range(2):
                arm = (pair + pos) % 2
                clocks = "100000 20000 20010" if arm else "0 0 0"
                rows.append(f"{pair} {pos} {arm} 0 500000 550000 200 400100 {clocks}")
        (self.remote / "results/rows.txt").write_text("\n".join(rows) + "\n")
        (self.remote / "results/report.json").write_text(
            '{"pairs":20,"excluded_warmup_pairs":1,"dialogue_opening":{"transport":{},"upgrade":{},"after_ready":{}}}'
        )
        self.assertEqual(op.collect(self.stage, other, self.probe), 0)
        self.assertEqual(op.finish(self.stage, other, self.probe), 0)

    def setup_chat(self):
        # Exercise the exact chat invocation and cleanup command. Only the
        # stand-in kit, systemctl and the installed-executable path are local.
        wrapper = self.root / "http-tail-probe.sh"
        wrapper.write_text("""#!/bin/sh
set -eu
test "$1" = /etc/lampOS/voice/second.json
mkdir "$2"
cd "$2"
echo active > service.before
cp service.before service.after
for n in 1 2 3 4; do
  : > "$n.stderr"; : > "$n.log"
  i=0; while test "$i" -lt 26; do echo 'http_tail_row fixture'; i=$((i+1)); done > "$n.rows"
done
test "${FAKE_RC:-0}" = 0 || exit "$FAKE_RC"
printf 'enabled=0 scored=50 done\nenabled=1 scored=50 done\n' > report.txt
""")
        wrapper.chmod(0o700)
        ctl = self.root / "systemctl"
        ctl.write_text("#!/bin/sh\necho 99\n")
        ctl.chmod(0o700)
        self.patch(mock.patch.dict(os.environ, PATH=str(self.root) + ":" + os.environ["PATH"]))
        (self.root / "installed-voice").write_bytes(b"installed")
        with tarfile.open(self.kit, "w") as tar:
            tar.add(wrapper, arcname=wrapper.name)
        self.probe = replace(op.CHAT, digest=op.digest(self.kit.read_bytes()))

    def test_chat_transfer_failure_does_not_repeat_requests_or_clear_results(self):
        self.setup_chat()
        op.run(self.kit, self.out, self.probe)
        stage = (self.out / "stage.txt").read_text().strip()
        with mock.patch.dict(os.environ, FAIL_COPY="1"), self.assertRaises(subprocess.CalledProcessError):
            op.collect(stage, self.out, self.probe)
        self.assertTrue((self.root / Path(stage).name / "results/2.rows").is_file())
        self.assertEqual(op.collect(stage, self.out, self.probe), 0)
        self.assertEqual(op.finish(stage, self.out, self.probe), 0)
        self.assertTrue((self.out / "results/installed-voice.sha256").is_file())

    def test_chat_partial_retains_diagnostics_and_refuses_wrong_profile(self):
        self.setup_chat()
        with mock.patch.dict(os.environ, FAKE_RC="2"):
            op.run(self.kit, self.out, self.probe)
        stage = (self.out / "stage.txt").read_text().strip()
        with self.assertRaises(ValueError):
            op.collect(stage, self.out, op.SPEECH)
        self.assertEqual(op.collect(stage, self.out, self.probe), 2)
        self.assertFalse((self.out / "results/report.txt").exists())
        self.assertTrue((self.out / "results/2.stderr").exists())
        self.assertEqual(op.finish(stage, self.out, self.probe), 2)


if __name__ == "__main__":
    unittest.main()
