"""Host retained-key and transport controls; no SSH or timer creation."""
import hashlib
import json
from pathlib import Path
import shlex
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import timer_client as client

GOOD = dict(code=0, delivery=1, due_unix_ms=450000, id=1, revision=1, state=1, version=1)
GEN = '9' * 32


def reply(command, value=GOOD):
    generation, key = shlex.split(command)[-2:]
    return 'TIMER-CREATED '+generation+' '+key+'\n'+json.dumps(value)+'\n'


class TimerClient(unittest.TestCase):
    def setUp(self):
        # A developer's configured lamp must never affect these host controls.
        environment = patch.dict(client.os.environ, {}, clear=True)
        environment.start()
        self.addCleanup(environment.stop)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.log = self.root/'block.log'
        self.calls = []

    def transport(self, command, timeout):
        self.calls.append((command, timeout))
        intent, = self.root.glob('*.intent.json')
        record = json.loads(intent.read_text())
        args = shlex.split(command)
        self.assertEqual(record['key'], args[-1])
        self.assertEqual(record['generation'], args[-2])
        self.assertEqual(record['source'], client.SOURCE)
        self.assertEqual(intent.stat().st_mode & 0o777, 0o600)
        return 0, reply(command), ''

    def test_intent_precedes_transport_and_reply_is_retained(self):
        result = json.loads(client.dispatch(GEN, self.log, self.transport))
        self.assertEqual(result['result'], dict(status='committed',id=1,delivery=1,due_unix_ms=450000))
        record, = self.root.glob('*.receipt.json')
        self.assertEqual(json.loads(record.read_text())['receipt'], GOOD)
        self.assertEqual(record.stat().st_mode & 0o777, 0o600)
        command, timeout = self.calls[0]
        self.assertEqual(timeout,80)
        self.assertEqual(shlex.split(command)[:6],['sudo','-n','/usr/bin/timeout','--signal=KILL','75s','/bin/sh'])
        self.assertEqual(shlex.split(command)[6:-2],[client.STAGE+'/timer-dispatch.sh',
                         client.STAGE+'/timer-generation.sh',client.WRAPPER_SHA,
                         client.STAGE+'/recovery-timer',client.BINARY_SHA])

    def test_invalid_generation_or_missing_output_makes_no_transport_call(self):
        for generation, log in [('',self.log),('A'*32,self.log),(GEN,None)]:
            with self.assertRaises(RuntimeError):
                client.dispatch(generation,log,self.transport)
        self.assertFalse(self.calls)
        self.assertEqual(list(self.root.iterdir()),[])

    def test_intent_sync_failure_makes_no_transport_call(self):
        with patch.object(client.os,'fsync',side_effect=OSError('synthetic')):
            with self.assertRaisesRegex(RuntimeError,'intent incomplete'):
                client.dispatch(GEN,self.log,self.transport)
        self.assertFalse(self.calls)

    def test_intent_directory_sync_failure_makes_no_transport_call(self):
        with patch.object(client.os, 'fsync', side_effect=[None, OSError('synthetic')]):
            with self.assertRaisesRegex(RuntimeError, 'intent incomplete'):
                client.dispatch(GEN, self.log, self.transport)
        self.assertFalse(self.calls)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))), 1)

    def test_receipt_persistence_failure_keeps_intent_without_retry(self):
        for operation in ('write', 'file_sync', 'directory_sync'):
            with self.subTest(operation=operation):
                calls = []
                def transport(command, timeout):
                    calls.append(command)
                    return 0, reply(command), ''
                if operation == 'write':
                    original = client.durable_new
                    def persist(path, value):
                        if value['state'] == 'owned':
                            raise OSError('synthetic')
                        original(path, value)
                    fault = patch.object(client, 'durable_new', side_effect=persist)
                else:
                    syncs = [None, None]  # Intent file, then its directory.
                    if operation == 'directory_sync':
                        syncs.append(None)
                    fault = patch.object(client.os, 'fsync', side_effect=syncs + [OSError('synthetic')])
                with fault, self.assertRaisesRegex(RuntimeError, 'receipt persistence incomplete'):
                    client.dispatch(GEN, self.log, transport)
                self.assertEqual(len(calls), 1)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))), 3)

    def test_nonzero_exit_even_with_valid_json_keeps_only_intent(self):
        def transport(command,timeout):
            self.calls.append(command)
            return 255,json.dumps(GOOD),''
        with self.assertRaisesRegex(RuntimeError,'transport incomplete'):
            client.dispatch(GEN,self.log,transport)
        self.assertEqual(len(self.calls),1)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))),1)
        self.assertEqual(list(self.root.glob('*.receipt.json')),[])

    def test_transport_exception_or_stderr_is_incomplete_without_retry(self):
        for fault in [TimeoutError(), OSError(), UnicodeError(), None]:
            calls = []
            def transport(command,timeout):
                calls.append(command)
                if fault is not None:
                    raise fault
                return 0,json.dumps(GOOD),'synthetic error'
            with self.assertRaises(RuntimeError):
                client.dispatch(GEN,self.log,transport)
            self.assertEqual(len(calls),1)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))),4)
        self.assertEqual(list(self.root.glob('*.receipt.json')),[])

    def test_numeric_identity_and_operation_are_checked(self):
        for receipt in [dict(GOOD,state=2),dict(GOOD,state=3),dict(GOOD,code=7),dict(GOOD,delivery=2),
                        dict(GOOD,id=True),dict(GOOD,id=0),dict(GOOD,revision=2**64),
                        dict(GOOD,due_unix_ms=-1),dict(GOOD,extra=0)]:
            with self.assertRaisesRegex(RuntimeError,'receipt incomplete'):
                client.owned_receipt(json.dumps(receipt))
        for raw in ['', '{}','null',json.dumps(GOOD)+'\n'+json.dumps(GOOD)]:
            with self.assertRaises(RuntimeError):
                client.owned_receipt(raw)
        maximum=dict(GOOD,id=2**64-1,revision=2**64-1,due_unix_ms=2**64-1)
        self.assertEqual(client.owned_receipt(json.dumps(maximum,separators=(',',':'))),maximum)

    def test_duplicate_fields_and_non_numeric_json_are_incomplete(self):
        raw = json.dumps(GOOD, separators=(',', ':'))
        for receipt in [raw[:-1] + ',"id":1}', raw.replace('"id":1', '"id":1.0'),
                        raw.replace('"id":1', '"id":NaN'), raw + ' ' * 180,
                        raw.encode(), None, []]:
            with self.subTest(receipt=receipt), self.assertRaisesRegex(RuntimeError, 'receipt incomplete'):
                client.owned_receipt(receipt)

    def test_bad_reply_never_creates_an_owned_receipt(self):
        calls = []
        def transport(command, timeout):
            calls.append(command)
            return 0, reply(command, dict(GOOD, state=2)), ''
        with self.assertRaisesRegex(RuntimeError, 'receipt incomplete'):
            client.dispatch(GEN, self.log, transport)
        self.assertEqual(len(calls), 1)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))), 1)
        self.assertEqual(list(self.root.glob('*.receipt.json')), [])

    def test_existing_key_file_is_not_replaced_or_dispatched(self):
        with patch.object(client.uuid,'uuid4') as uuid:
            uuid.return_value.hex='1'*32
            client.dispatch(GEN,self.log,self.transport)
            intent, = self.root.glob('*.intent.json')
            before=intent.read_bytes()
            with self.assertRaisesRegex(RuntimeError,'intent incomplete'):
                client.dispatch(GEN,self.log,self.transport)
            self.assertEqual(intent.read_bytes(),before)
            self.assertEqual(len(self.calls),1)

    def test_pins_match_the_frozen_scripts(self):
        root=Path(client.__file__).resolve().parent
        self.assertEqual(hashlib.sha256((root/'lamp/timer-generation.sh').read_bytes()).hexdigest(),client.WRAPPER_SHA)
        self.assertEqual(hashlib.sha256((root/'lamp/timer-dispatch.sh').read_bytes()).hexdigest(),client.DISPATCH_SHA)

    def test_reply_must_echo_this_generation_and_key(self):
        for corrupt in ('generation', 'key', 'missing', 'extra'):
            calls=[]
            def transport(command, timeout):
                calls.append(command)
                value=reply(command)
                if corrupt=='generation': value=value.replace(GEN, '8'*32, 1)
                elif corrupt=='key': value=value.replace(shlex.split(command)[-1], '7'*32, 1)
                elif corrupt=='missing': value=json.dumps(GOOD)
                else: value+='extra\n'
                return 0,value,''
            with self.assertRaisesRegex(RuntimeError,'correlation incomplete'):
                client.dispatch(GEN,self.log,transport)
            self.assertEqual(len(calls),1)
        self.assertEqual(len(list(self.root.glob('*.intent.json'))),4)
        self.assertEqual(list(self.root.glob('*.receipt.json')),[])

    def test_runner_routes_only_the_fixed_fixture(self):
        import run
        with patch.dict(run.os.environ,{'EVAL_TIMER_GENERATION':GEN}), \
             patch.object(run.timer_client,'dispatch',return_value='numeric') as dispatch, \
             patch.object(run,'log'),patch.object(run,'lamp') as legacy:
            self.assertEqual(run.actions('set_timer',dict(text=run.scenes.REMINDER_TEXT,seconds=450)),'numeric')
            dispatch.assert_called_once_with(GEN,run.LOG,run.timer_transport)
            legacy.assert_not_called()
            with self.assertRaisesRegex(RuntimeError,'arguments incomplete'):
                run.actions('set_timer',dict(text='synthetic other fixture',seconds=450))
            self.assertEqual(dispatch.call_count,1)

    def test_runner_and_client_retain_the_fixed_fixture_receipt(self):
        import run
        with patch.dict(run.os.environ, {'EVAL_TIMER_GENERATION': GEN}), \
             patch.object(run, 'LOG', self.log), patch.object(run, 'log'), \
             patch.object(run, 'timer_transport', side_effect=self.transport), \
             patch.object(run, 'lamp') as legacy:
            result = json.loads(run.actions('set_timer', dict(text=run.scenes.REMINDER_TEXT, seconds=450)))
            self.assertEqual(result['result'], dict(status='committed', id=1, delivery=1, due_unix_ms=450000))
            self.assertEqual(len(list(self.root.glob('*.receipt.json'))), 1)
            self.assertEqual(len(self.calls), 1)
            legacy.assert_not_called()

    def test_runner_retains_legacy_route_without_direct_generation(self):
        import run
        for environment in [{}, {'EVAL_RECEIPT_REQUIRED': '1', 'EVAL_RECEIPT_GENERATION': GEN}]:
            with patch.dict(run.os.environ, environment, clear=True), \
                 patch.object(run.timer_client, 'dispatch') as dispatch, \
                 patch.object(run, 'log'), patch.object(run, 'lamp', return_value='{"result":{"status":"committed"}}') as legacy:
                run.actions('set_timer', dict(text=run.scenes.REMINDER_TEXT, seconds=450))
                dispatch.assert_not_called()
                prefix = 'receipt dispatch ' + GEN if environment else 'receipt create '
                self.assertTrue(legacy.call_args.kwargs['stdin'].endswith('\n'))
                self.assertIn(prefix, legacy.call_args.kwargs['stdin'])

    def test_other_actions_do_not_use_direct_timer_transport(self):
        import run
        with patch.dict(run.os.environ, {'EVAL_TIMER_GENERATION': GEN}), \
             patch.object(run.timer_client, 'dispatch') as dispatch, \
             patch.object(run, 'log'), patch.object(run, 'lamp', return_value='numeric') as legacy:
            self.assertEqual(run.actions('status', {}), 'numeric')
            dispatch.assert_not_called()
            self.assertIn('call status ', legacy.call_args.kwargs['stdin'])

    def test_invalid_direct_generation_never_falls_back(self):
        import run
        with patch.dict(run.os.environ, {'EVAL_TIMER_GENERATION': ''}), \
             patch.object(run, 'log'), patch.object(run, 'lamp') as legacy, \
             patch.object(run, 'timer_transport') as transport:
            with self.assertRaisesRegex(RuntimeError, 'generation or output incomplete'):
                run.actions('set_timer', dict(text=run.scenes.REMINDER_TEXT, seconds=450))
            legacy.assert_not_called()
            transport.assert_not_called()

    def test_runner_transport_passes_status_without_claiming_remote_completion(self):
        import run
        with patch.object(run.subprocess, 'run', return_value=SimpleNamespace(
                returncode=255, stdout='numeric', stderr='synthetic')) as execute:
            self.assertEqual(run.timer_transport('synthetic-command', 80), (255, 'numeric', 'synthetic'))
            execute.assert_called_once_with(run.SSH + ['synthetic-command'],
                stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=80)
        with patch.object(run.subprocess, 'run', side_effect=subprocess.TimeoutExpired('synthetic', 80)):
            with self.assertRaises(TimeoutError):
                run.timer_transport('synthetic-command', 80)


if __name__ == '__main__':
    unittest.main()
