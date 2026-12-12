"""Local process/socket checks; the independent test manager is not systemd."""
import base64
import fcntl
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest.mock import patch
from test_reminder_receipts import SOURCE, HERE


class Owner(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='owner-', dir='/tmp')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        source = SOURCE
        for old, new in [('/run/lampos-eval/timer-receipts', 'receipts'),
                         ('/var/lib/ee9784-ab/receipts', 'stage'),
                         ('/run/ee9784-ab-putback.lock', 'putback.lock'),
                         ('/run/lampos-actions/call.sock', 'actions.sock'),
                         ('/run/lampos-schedule/call.sock', 'schedule.sock')]:
            source = source.replace(old, str(self.root / new))
        self.m = types.ModuleType('owner')
        exec(compile(source, 'owner.py', 'exec'), self.m.__dict__)
        self.m.ROOT.mkdir(mode=0o700)
        self.m.begin()
        self.generation = self.m.install_owner(source)
        self.helper = self.root / 'helper.py'
        self.helper.write_text(source)
        self.items, self.calls, self.workers, self.threads, self.errors = {}, [], [], [], []
        self.committed, self.release, self.started, self.finished, self.stop = [threading.Event() for _ in range(5)]
        self.release.set()
        self.lost_reply = False
        self.worker = self.command = None
        self.worker_limit = 5
        self.env = dict(os.environ, PATH=str(self.root) + ':' + os.environ['PATH'])
        cli = self.root / 'systemd-run'
        cli.write_text(f'#!{sys.executable}\nimport json,socket,sys\n'
                       f's=socket.socket(socket.AF_UNIX);s.connect({str(self.root / "manager.sock")!r})\n'
                       's.sendall((json.dumps(sys.argv[1:])+"\\n").encode())\n'
                       'sys.exit(int(s.recv(16)))\n')
        cli.chmod(0o755)
        for name in ('actions', 'schedule', 'manager'):
            server = socket.socket(socket.AF_UNIX)
            server.bind(str(self.root / (name + '.sock')))
            server.listen(4)
            server.settimeout(.1)
            thread = threading.Thread(target=self.serve, args=(name, server), daemon=True)
            thread.start()
            self.threads.append(thread)
        self.addCleanup(self.shutdown)

    def shutdown(self):
        self.stop.set()
        self.release.set()
        for worker in self.workers:
            if worker.poll() is None:
                worker.kill()
            worker.wait(timeout=3)
        for thread in self.threads:
            thread.join(3)
        self.assertEqual(self.errors, [])

    def serve(self, name, server):
        try:
            with server:
                while not self.stop.is_set():
                    try:
                        conn, _ = server.accept()
                    except socket.timeout:
                        continue
                    with conn:
                        conn.settimeout(5)
                        raw = b''
                        while b'\n' not in raw:
                            part = conn.recv(4096)
                            if not part:
                                break
                            raw += part
                        request = json.loads(raw)
                        if name == 'manager':
                            self.command = request
                            i = request.index('/usr/bin/python3')
                            self.worker = subprocess.Popen([sys.executable, *request[i+1:]],
                                start_new_session=True, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                            self.workers.append(self.worker)
                            self.started.set()
                            try:
                                code = self.worker.wait(timeout=self.worker_limit)
                            except subprocess.TimeoutExpired:
                                self.worker.kill()
                                self.worker.wait()
                                code = 124
                            self.finished.set()
                            answer = str(code).encode()
                        else:
                            self.calls.append(request)
                            op = request['op']
                            env = dict(ok=True, store_id='a'*32, revision=1)
                            if op == 'call':
                                item = dict(id=len(self.items)+1, delivery=1, due_unix_ms=100000)
                                self.items[item['id']] = item
                                self.committed.set()
                                self.release.wait(5)
                                if self.lost_reply:
                                    continue
                                value = {'result': dict(item, status='committed')}
                            elif op == 'status':
                                value = env
                            elif op == 'get':
                                value = dict(env, item=self.items[request['id']])
                            elif op == 'cancel':
                                item = self.items.pop(request['id'])
                                value = dict(env, cancelled=True, id=item['id'], delivery=item['delivery'])
                            else:
                                raise AssertionError(request)
                            answer = json.dumps(value).encode() + b'\n'
                        try:
                            conn.sendall(answer)
                        except BrokenPipeError:
                            pass
        except Exception as error:
            self.errors.append(repr(error))

    def launch(self, generation=None):
        p = subprocess.Popen([sys.executable, str(self.helper), 'dispatch', generation or self.generation,
            json.dumps({'text':'synthetic $label %n', 'seconds':450})], env=self.env,
            start_new_session=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.addCleanup(self.finish_client, p)
        return p

    def finish_client(self, p):
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGKILL)
        p.communicate(timeout=3)

    def test_runner_group_dies_while_manager_finishes_receipt(self):
        self.release.clear()
        client = self.launch()
        self.assertTrue(self.committed.wait(3))
        self.assertEqual(self.m.records()[0]['state'], 'pending')
        with self.m.PUTBACK_LOCK.open('a') as recovery:
            with self.assertRaises(BlockingIOError):
                fcntl.flock(recovery, fcntl.LOCK_EX | fcntl.LOCK_NB)
        os.killpg(client.pid, signal.SIGKILL)
        client.communicate(timeout=3)
        self.assertIsNone(self.worker.poll())
        self.release.set()
        self.assertTrue(self.finished.wait(3))
        self.assertEqual(self.worker.returncode, 0)
        self.assertEqual(self.m.records()[0]['state'], 'owned')
        self.m.cleanup()
        self.assertEqual(self.items, {})
        self.assertEqual(self.m.records()[0]['state'], 'done')

    def test_normal_result_and_service_contract(self):
        before = time.monotonic()
        client = self.launch()
        out, err = client.communicate(timeout=5)
        elapsed = time.monotonic() - before
        print(f'local dispatch through owned receipt: {elapsed:.3f}s', flush=True)
        self.assertLess(elapsed, 5)
        self.assertEqual(client.returncode, 0, err)
        self.assertEqual(json.loads(out)['result']['status'], 'committed')
        for arg in ['--wait', '--collect', '--property=Type=exec', '--property=RuntimeMaxSec=60s',
                    '--property=TimeoutStopSec=5s', '--property=KillMode=control-group', '--property=Restart=no',
                    '--property=StandardInput=null', '--property=StandardOutput=null', '--property=StandardError=null']:
            self.assertIn(arg, self.command)
        for arg in ['--scope', '--pipe', '--pty']:
            self.assertNotIn(arg, self.command)
        self.assertNotIn('synthetic', ' '.join(self.command))
        self.assertNotIn('synthetic', next(self.m.ROOT.glob('*.json')).read_text())

    def test_queued_worker_observes_recovery_close(self):
        with self.m.PUTBACK_LOCK.open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            client = self.launch()
            self.assertTrue(self.started.wait(3))
            (self.m.STAGE / 'closed').touch()
        client.communicate(timeout=5)
        self.assertEqual(client.returncode, 9)
        self.assertEqual(self.calls, [])
        self.assertEqual(self.m.records(), [])

    def test_queued_worker_cannot_enter_replacement_generation(self):
        with self.m.PUTBACK_LOCK.open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            client = self.launch()
            self.assertTrue(self.started.wait(3))
            (self.m.STAGE / 'generation').write_text('b'*32 + '\n')
        client.communicate(timeout=5)
        self.assertEqual(client.returncode, 9)
        self.assertEqual(self.calls, [])

    def test_wrong_generation_never_reaches_manager(self):
        client = self.launch('c'*32)
        client.communicate(timeout=5)
        self.assertEqual(client.returncode, 9)
        self.assertFalse(self.started.is_set())
        self.assertEqual(self.calls, [])

    def test_lost_actions_reply_stays_incomplete(self):
        self.lost_reply = True
        client = self.launch()
        client.communicate(timeout=5)
        self.assertEqual(client.returncode, 9)
        self.assertEqual(len(self.items), 1)
        self.assertEqual(self.m.records()[0]['state'], 'pending')
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()

    def test_duplicate_operation_key_creates_once(self):
        args = base64.b64encode(json.dumps({'text':'fixture', 'seconds':450}).encode()).decode()
        self.m.RUN_DEADLINE = time.monotonic() + 10
        self.m.owned_create(self.generation, 'd'*32, args)
        with self.assertRaises(self.m.Incomplete):
            self.m.owned_create(self.generation, 'd'*32, args)
        self.assertEqual(sum(c['op'] == 'call' for c in self.calls), 1)

    def test_manager_timeout_retains_pending_intent(self):
        self.worker_limit = .3
        self.release.clear()
        client = self.launch()
        self.assertTrue(self.committed.wait(3))
        client.communicate(timeout=5)
        self.assertEqual(client.returncode, 9)
        self.assertEqual(self.m.records()[0]['state'], 'pending')

    def test_ab_runner_requires_generation_and_uses_dispatch(self):
        sys.path.insert(0, str(HERE))
        import run
        with patch.dict(os.environ, {'EVAL_RECEIPT_REQUIRED':'1', 'EVAL_RECEIPT_GENERATION':''}), \
                patch.object(run, 'lamp') as remote:
            with self.assertRaisesRegex(RuntimeError, 'generation incomplete'):
                run.actions('set_timer', {'text':'fixture', 'seconds':450})
            remote.assert_not_called()
        with patch.dict(os.environ, {'EVAL_RECEIPT_REQUIRED':'1', 'EVAL_RECEIPT_GENERATION':self.generation}), \
                patch.object(run, 'lamp', return_value='{"result":{"status":"committed"}}') as remote, patch.object(run, 'log'):
            run.actions('set_timer', {'text':'fixture', 'seconds':450})
            self.assertIn('receipt dispatch ' + self.generation, remote.call_args.kwargs['stdin'])
            self.assertEqual(remote.call_args.kwargs['timeout'], 75)


if __name__ == '__main__':
    unittest.main(verbosity=2)
