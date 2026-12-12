"""Execute the embedded receipt helper against a numeric local schedule stand-in."""
import os
import json
from pathlib import Path
import subprocess
import socket
import threading
import time
import sys
import tempfile
import types
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
SOURCE = (HERE / 'lamp/call.sh').read_text().split("<<'EVAL_RECEIPTS_PY'\n", 1)[1].split('\nEVAL_RECEIPTS_PY', 1)[0]


class Receipts(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.m = types.ModuleType('receipts')
        exec(compile(SOURCE, 'call.sh/receipts', 'exec'), self.m.__dict__)
        self.m.ROOT = Path(self.tmp.name) / 'receipts'
        self.m.ROOT.mkdir(mode=0o700)
        self.m.begin()
        self.store = 'a' * 32
        self.revision = 1
        self.items = {}
        self.calls = []
        self.fail_create = False
        self.fail_cancel = False
        self.conflict = False
        self.m.rpc = self.rpc

    def envelope(self, **kw):
        return dict(ok=True, store_id=self.store, revision=self.revision, **kw)

    def rpc(self, path, request):
        self.calls.append(request)
        op = request['op']
        if op == 'call':
            self.assertEqual(request['name'], 'set_timer')
            # Intent must already be on disk before the first mutation.
            self.assertTrue(any(r['state'] == 'pending' for r in self.m.records()))
            item = dict(id=len(self.items) + 1, delivery=1, due_unix_ms=100000)
            self.items[item['id']] = dict(item, text='synthetic fixture')
            self.revision += 1
            if self.fail_create:
                raise OSError('reply lost after commit')
            return {'result': dict(item, status='committed')}
        if op == 'status':
            return self.envelope()
        if op == 'get':
            item = self.items.get(request['id'])
            return self.envelope(item=dict(item)) if item else dict(ok=False, error='not_found')
        if op == 'cancel':
            guard = request['guard']
            if self.conflict:
                self.conflict = False
                self.items[request['id']]['delivery'] += 1
                self.revision += 1
                return dict(ok=False, error='conflict')
            self.assertEqual(guard['store_id'], self.store)
            self.assertEqual(guard['revision'], self.revision)
            item = self.items.pop(request['id'])
            self.revision += 1
            if self.fail_cancel:
                raise OSError('reply lost after cancellation')
            return self.envelope(cancelled=True, id=item['id'], delivery=item['delivery'])
        raise AssertionError(request)

    def create(self):
        return self.m.create({'text': 'synthetic fixture', 'seconds': 450})

    def test_own_timer_cancelled_other_later_id_preserved_and_idempotent(self):
        self.create()
        self.items[99] = dict(id=99, delivery=1, due_unix_ms=200000, text='unrelated fixture')
        self.m.cleanup()
        self.assertEqual(list(self.items), [99])
        self.assertEqual([c['id'] for c in self.calls if c['op'] == 'cancel'], [1])
        before = len(self.calls)
        self.m.cleanup()
        self.assertEqual(len(self.calls), before)
        self.m.begin()

    def test_receipt_contains_no_text(self):
        self.create()
        raw = next(self.m.ROOT.glob('*.json')).read_text()
        self.assertNotIn('synthetic fixture', raw)
        self.assertNotIn('text', json.loads(raw))

    def test_lost_creation_reply_retains_intent_and_refuses_cleanup_or_repeat(self):
        self.fail_create = True
        with self.assertRaises(OSError):
            self.create()
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()
        with self.assertRaises(self.m.Incomplete):
            self.create()
        with self.assertRaises(self.m.Incomplete):
            self.m.begin()
        self.assertEqual(len(self.items), 1)
        self.assertFalse(any(c['op'] == 'cancel' for c in self.calls))

    def test_lost_cancel_reply_is_reconciled_by_exact_id(self):
        self.create()
        self.fail_cancel = True
        with self.assertRaises(OSError):
            self.m.cleanup()
        self.assertEqual(self.m.records()[0]['state'], 'owned')
        self.m.cleanup()
        self.assertEqual(self.m.records()[0]['state'], 'done')
        self.assertEqual(sum(c['op'] == 'cancel' for c in self.calls), 1)

    def test_changed_delivery_is_retained(self):
        self.create()
        self.items[1]['delivery'] = 2
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()
        self.assertIn(1, self.items)
        self.assertFalse(any(c['op'] == 'cancel' for c in self.calls))

    def test_changed_due_time_is_retained(self):
        self.create()
        self.items[1]['due_unix_ms'] += 10
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()
        self.assertIn(1, self.items)

    def test_change_between_get_and_cancel_rechecks_identity(self):
        self.create()
        self.conflict = True
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()
        self.assertEqual(self.items[1]['delivery'], 2)
        self.assertEqual(sum(c['op'] == 'cancel' for c in self.calls), 1)

    def test_changed_store_is_retained(self):
        self.create()
        self.store = 'b' * 32
        with self.assertRaises(self.m.Incomplete):
            self.m.cleanup()
        self.assertIn(1, self.items)

    def test_already_delivered_item_needs_no_cancel(self):
        self.create()
        self.items.clear()
        self.m.cleanup()
        self.assertEqual(self.m.records()[0]['state'], 'done')
        self.assertFalse(any(c['op'] == 'cancel' for c in self.calls))

    def test_legacy_marker_requires_explicit_preparation(self):
        (self.m.ROOT / 'format').unlink()
        (self.m.ROOT.parent / 'start-max-id').write_text('0')
        with self.assertRaises(self.m.Incomplete):
            self.m.begin()

    def test_partial_or_malformed_receipt_refuses_cleanup(self):
        for name, body in [('incomplete.part', ''), ('bad.json', '{}')]:
            with self.subTest(name=name):
                p = self.m.ROOT / name
                p.write_text(body)
                with self.assertRaises(self.m.Incomplete):
                    self.m.cleanup()
                p.unlink()
        self.assertEqual(self.calls, [])

    def test_no_more_than_64_receipts(self):
        self.m.LIMIT = 1
        self.create()
        with self.assertRaises(self.m.Incomplete):
            self.create()
        self.assertEqual(sum(c['op'] == 'call' for c in self.calls), 1)

    def rpc_peer(self, payload, delay=0):
        path = str(Path(self.tmp.name) / 'rpc.sock')
        server = socket.socket(socket.AF_UNIX)
        server.bind(path)
        server.listen(1)
        def serve():
            with server:
                connection, _ = server.accept()
                with connection:
                    connection.recv(8192)
                    time.sleep(delay)
                    try:
                        connection.sendall(payload)
                    except BrokenPipeError:
                        pass
        thread = threading.Thread(target=serve, daemon=True)
        thread.start()
        self.addCleanup(thread.join, 1)
        return path

    def test_socket_eof_is_incomplete(self):
        # Restore the actual transport, independently of the schedule stand-in.
        transport = types.ModuleType('transport')
        exec(compile(SOURCE, 'call.sh/receipts', 'exec'), transport.__dict__)
        path = self.rpc_peer(b'{"ok":true}')
        with self.assertRaises(transport.Incomplete):
            transport.rpc(path, {'op': 'status'})

    def test_socket_reply_is_capped(self):
        transport = types.ModuleType('transport')
        exec(compile(SOURCE, 'call.sh/receipts', 'exec'), transport.__dict__)
        path = self.rpc_peer(b'x' * 65536)
        with self.assertRaises(transport.Incomplete):
            transport.rpc(path, {'op': 'status'})

    def test_socket_wait_respects_remaining_command_budget(self):
        transport = types.ModuleType('transport')
        exec(compile(SOURCE, 'call.sh/receipts', 'exec'), transport.__dict__)
        path = self.rpc_peer(b'{}\n', delay=.2)
        transport.RUN_DEADLINE = time.monotonic() + .05
        started = time.monotonic()
        with self.assertRaises((OSError, transport.Incomplete)):
            transport.rpc(path, {'op': 'status'})
        self.assertLess(time.monotonic() - started, .5)

    @unittest.skipUnless(os.environ.get('LAMP_SCHEDULE_TEST_BIN'), 'optional local Schedule binary')
    def test_cleanup_against_local_schedule_binary(self):
        transport = types.ModuleType('native_receipts')
        exec(compile(SOURCE, 'call.sh/receipts', 'exec'), transport.__dict__)
        root = Path(self.tmp.name)
        transport.ROOT = root / 'native-receipts'
        transport.ROOT.mkdir(mode=0o700)
        transport.begin()
        transport.SCHEDULE = str(root / 'socket/call.sock')
        log = (root / 'schedule.log').open('w')
        process = subprocess.Popen([os.environ['LAMP_SCHEDULE_TEST_BIN'], 'serve',
            '--dir', str(root / 'state'), '--socket', transport.SCHEDULE,
            '--zone', 'UTC', '--bus-root', str(root / 'bus'), '--boot-id', 'receipt-local-test',
            '--trust-clock', '--run-for-ms', '15000', '--enable'], stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 5
            while not Path(transport.SCHEDULE).exists() and time.monotonic() < deadline:
                if process.poll() is not None:
                    break
                time.sleep(.01)
            self.assertTrue(Path(transport.SCHEDULE).exists(), (root / 'schedule.log').read_text())
            wire = transport.rpc
            def set_timer(text):
                status = wire(transport.SCHEDULE, {'op': 'status'})
                return wire(transport.SCHEDULE, {'op': 'set', 'text': text,
                    'when': {'kind': 'after', 'seconds': 450}, 'guard': {
                        'store_id': status['store_id'], 'revision': status['revision'],
                        'request_id': transport.uuid.uuid4().hex}})
            # Actions is a stand-in; Schedule's Get/Cancel and revision guard are real.
            def route(path, request):
                if path == transport.ACTIONS:
                    result = set_timer(request['args']['text'])
                    self.assertTrue(result['ok'])
                    return {'result': dict(result, status='committed')}
                return wire(path, request)
            transport.rpc = route
            ours = transport.create({'text': 'synthetic timer', 'seconds': 450})['result']['id']
            other = set_timer('separate synthetic timer')['id']
            transport.cleanup()
            self.assertEqual(wire(transport.SCHEDULE, {'op': 'get', 'id': ours})['error'], 'not_found')
            self.assertTrue(wire(transport.SCHEDULE, {'op': 'get', 'id': other})['ok'])
            transport.cleanup()
        finally:
            process.terminate()
            process.wait(timeout=3)
            log.close()

    def test_restore_shell_propagates_receipt_failure(self):
        source = (HERE / 'lamp/restore.sh').read_text().replace('U=/run/lampos-eval', f'U={self.tmp.name}')
        header = 'call() { :; }; sudo() { return 1; }; receipt() { return 9; };\n'
        result = subprocess.run(['bash'], input=header + source, text=True, capture_output=True, timeout=3)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('RESTORE-INCOMPLETE', result.stdout)
        self.assertNotIn('RESTORE-DONE', result.stdout)
        self.assertNotIn('TEST-MADE-LEFT 0', result.stdout)

    def test_runner_uses_receipt_and_stops_on_uncertain_create(self):
        sys.path.insert(0, str(HERE))
        import run
        with patch.object(run, 'lamp', return_value='TIMER-RECEIPTS-INCOMPLETE') as remote, patch.object(run, 'log'):
            with self.assertRaisesRegex(RuntimeError, 'receipt incomplete'):
                run.actions('set_timer', {'text': 'synthetic fixture', 'seconds': 450})
            self.assertIn('receipt create ', remote.call_args.kwargs['stdin'])


if __name__ == '__main__':
    unittest.main(verbosity=2)
