"""Run the operator's SSH command strings through a local inert shell."""
import importlib.util
import json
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
            "if '&& cat results/rows.txt' in cmd and os.environ.get('FAIL_COPY'):\n"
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
        self.patch(mock.patch.object(op, "RUN", op.RUN.replace(op.KIT, sha)))
        self.patch(mock.patch.object(op, "KIT", sha))

    def patch(self, patcher):
        patcher.start()
        self.addCleanup(patcher.stop)

    def run_probe(self, status):
        with mock.patch.dict(os.environ, FAKE_RC=str(status)):
            op.run(self.kit, self.out)
        self.stage = (self.out / "stage.txt").read_text().strip()
        self.remote = self.root / Path(self.stage).name
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def check_failed_transfer(self, status):
        self.run_probe(status)
        with mock.patch.dict(os.environ, FAIL_COPY="1"):
            with self.assertRaises(subprocess.CalledProcessError):
                op.collect(self.stage, self.out)
        self.assertTrue((self.remote / "results/rows.txt").exists())
        self.assertFalse((self.out / "verified.json").exists())
        with self.assertRaises(FileNotFoundError):
            op.finish(self.stage, self.out)
        self.assertEqual(op.collect(self.stage, self.out), status)
        self.assertTrue(self.remote.exists())
        self.assertEqual(op.finish(self.stage, self.out), status)
        self.assertFalse(self.remote.exists())
        self.assertTrue((self.out / "results/rows.txt").exists())

    def test_copy_failure_after_success(self):
        self.check_failed_transfer(0)

    def test_copy_failure_after_failed_probe(self):
        self.check_failed_transfer(2)

    def test_changed_local_copy_prevents_cleanup(self):
        self.run_probe(0)
        op.collect(self.stage, self.out)
        (self.out / "results/rows.txt").write_text("truncated")
        with self.assertRaises(ValueError):
            op.finish(self.stage, self.out)
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def test_changed_remote_copy_prevents_cleanup(self):
        self.run_probe(2)
        op.collect(self.stage, self.out)
        (self.remote / "results/rows.txt").write_text("additional rows")
        with self.assertRaises(ValueError):
            op.finish(self.stage, self.out)
        self.assertTrue((self.remote / "results/rows.txt").exists())

    def test_disconnect_before_terminal_status_preserves_partial(self):
        self.run_probe(2)
        (self.remote / "probe.exit").unlink()
        with self.assertRaises(subprocess.CalledProcessError):
            op.collect(self.stage, self.out)
        self.assertTrue((self.remote / "results/rows.txt").exists())


if __name__ == "__main__":
    unittest.main()
