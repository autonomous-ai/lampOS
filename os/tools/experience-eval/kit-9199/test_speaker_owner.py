"""Synthetic players; native launchd is opt-in and never performs audio actions."""
import io
from contextlib import contextmanager
import json
import os
from pathlib import Path
import plistlib
import signal
import subprocess
import sys
import tempfile
import time
import unittest
import wave
from unittest.mock import patch
import speaker_owner as owner

HERE = Path(__file__).resolve().parent
ORIGINAL = dict(device=dict(device_id=42, uid_sha256='a'*64), volume=70, muted=False)


class FakeBackend:
    def snapshot(self):
        return ORIGINAL.copy()


class Owner(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='speaker-owner-', dir='/tmp')
        self.addCleanup(self.tmp.cleanup)
        self.home = Path(self.tmp.name)
        self.root = self.home / 'run'
        self.bundle = self.home / 'bundle'
        self.bundle.mkdir()
        for name in ('speaker_owner.py', 'speaker_state.py'):
            (self.bundle / name).write_bytes((HERE / name).read_bytes())
        (self.bundle / 'speaker_device.py').write_text('raise AssertionError("real probe forbidden in process fixtures")\n')
        with patch.object(owner, 'HERE', self.bundle):
            self.generation = owner.prepare(self.root, 18000, FakeBackend())
        self.settings = self.home / 'settings.json'
        self.settings.write_text(json.dumps(ORIGINAL))
        self.worker = self.home / 'fake-owner.py'
        self.worker.write_text('''import json, pathlib, subprocess, sys, time
sys.path.insert(0, sys.argv[1])
import speaker_owner as owner
root, settings = pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[4])
class Backend:
    def snapshot(self):
        if (root/"fixture-slow-snapshot").exists() and (root/"fixture-player-pid").exists():
            time.sleep(1.5)
        return json.loads(settings.read_text())
    def play(self, path, duration):
        player = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep('+sys.argv[5]+')'],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        (root / 'fixture-player-pid').write_text(str(player.pid))
        return player
try:
    owner.serve(root, sys.argv[3], Backend())
except Exception:
    sys.exit(9)
''')
        self.processes = []
        self.addCleanup(self.cleanup_processes)
        self.wav = self.home / 'clip.wav'
        with wave.open(str(self.wav), 'wb') as stream:
            stream.setparams((1, 2, 8000, 0, 'NONE', 'not compressed'))
            stream.writeframes(b'\0\0' * 8000)

    def cleanup_processes(self):
        for p in self.processes:
            if p.poll() is None:
                os.killpg(p.pid, signal.SIGKILL)
            p.wait(timeout=3)
            if p.stdout:
                p.stdout.close()
            if p.stderr:
                p.stderr.close()

    def wait_for(self, predicate, seconds=5):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if predicate():
                return
            time.sleep(.02)
        self.fail('fixture deadline exceeded')

    def current(self):
        return owner.read(self.root / 'state.json')

    def launch(self, play_seconds='.05', active=True):
        p = subprocess.Popen([sys.executable, str(self.worker), str(HERE), str(self.root),
             self.generation, str(self.settings), play_seconds], start_new_session=True,
             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.processes.append(p)
        if active:
            self.wait_for(lambda: self.current()['phase'] == 'active')
        return p

    def player_pid(self):
        return int((self.root / 'fixture-player-pid').read_text())

    def assert_player_gone(self, pid):
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)

    def test_plist_and_frozen_bundle(self):
        value = plistlib.loads((self.root / 'owner.plist').read_bytes())
        self.assertEqual(value['KeepAlive'], {'SuccessfulExit': False})
        self.assertFalse(value['AbandonProcessGroup'])
        self.assertEqual(value['ExitTimeOut'], 5)
        self.assertTrue(value['RunAtLoad'])
        self.assertEqual(value['LimitLoadToSessionType'], 'Background')
        self.assertEqual(value['ProgramArguments'][-1], self.generation)
        self.assertEqual((self.root / 'code/speaker_owner.py').stat().st_mode & 0o777, 0o400)
        self.assertEqual(self.root.stat().st_mode & 0o777, 0o700)
        with self.assertRaises(FileExistsError), patch.object(owner, 'HERE', self.bundle):
            owner.prepare(self.root, 18000, FakeBackend())

    def test_prepare_requires_volume_and_mute_as_found(self):
        for snapshot in [dict(ORIGINAL, volume=35), dict(ORIGINAL, muted=True)]:
            with patch.object(FakeBackend, 'snapshot', return_value=snapshot), self.assertRaises(owner.Incomplete):
                owner.prepare(self.home / 'other', 60, FakeBackend())
        self.assertFalse((self.home / 'other').exists())

    def test_normal_clip_receipt_and_close(self):
        p = self.launch()
        before = time.monotonic()
        key = owner.enqueue(self.root, self.generation, self.wav)
        self.wait_for(lambda: (self.root / 'replies' / (key+'.json')).exists())
        receipt = owner.read(self.root / 'replies' / (key+'.json'))
        self.assertEqual(receipt['status'], 'ok')
        self.assertLessEqual(receipt['t0'], receipt['t1'])
        self.assertTrue((self.root / 'requests' / (key+'.done')).exists())
        print(f'local enqueue through synthetic playback receipt: {time.monotonic()-before:.3f}s', flush=True)
        owner.close(self.root, self.generation)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assertEqual(self.current()['phase'], 'closed')
        self.assertEqual(self.current()['result'], 'unchanged')

    def test_caller_group_death_does_not_own_player_and_stale_lease_stops_it(self):
        p = self.launch('30')
        client = subprocess.Popen([sys.executable, str(HERE / 'speaker_owner.py'), 'play',
             str(self.root), self.generation, str(self.wav)], start_new_session=True,
             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.processes.append(client)
        self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
        player = self.player_pid()
        self.assertEqual(os.getpgid(player), p.pid)
        self.assertNotEqual(os.getpgid(player), client.pid)
        os.killpg(client.pid, signal.SIGKILL)
        client.wait(timeout=3)
        os.kill(player, 0)
        with owner.locked(self.root):
            config, current = owner.state(self.root, self.generation)
            current['sample'] = time.monotonic() - owner.STALE - 1
            owner.save(self.root / 'state.json', current)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assert_player_gone(player)
        self.assertEqual(self.current()['reason'], 'lease_expired')
        self.assertEqual(self.current()['phase'], 'closed')

    def test_close_stops_active_and_closes_queued_clip(self):
        p = self.launch('30')
        first = owner.enqueue(self.root, self.generation, self.wav)
        self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
        second = owner.enqueue(self.root, self.generation, self.wav)
        pid = self.player_pid()
        owner.close(self.root, self.generation)
        with self.assertRaises(owner.Incomplete):
            owner.enqueue(self.root, self.generation, self.wav)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assert_player_gone(pid)
        self.assertEqual(owner.read(self.root/'replies'/(first+'.json'))['status'], 'stopped')
        self.assertEqual(owner.read(self.root/'replies'/(second+'.json'))['status'], 'closed')

    def test_device_change_preserved_and_playback_stopped(self):
        p = self.launch('30')
        owner.enqueue(self.root, self.generation, self.wav)
        self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
        changed = dict(ORIGINAL, device=dict(device_id=43, uid_sha256='b'*64))
        self.settings.write_text(json.dumps(changed))
        self.assertEqual(p.wait(timeout=5), 0)
        self.assert_player_gone(self.player_pid())
        self.assertEqual(self.current()['result'], 'preserved')
        self.assertEqual(json.loads(self.settings.read_text()), changed)

    def test_unread_settings_are_incomplete_after_player_stops(self):
        p = self.launch('30')
        owner.enqueue(self.root, self.generation, self.wav)
        self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
        self.settings.unlink()
        self.assertEqual(p.wait(timeout=5), 9)
        self.assert_player_gone(self.player_pid())
        self.assertEqual(self.current()['phase'], 'incomplete')

    def test_delayed_start_after_close_never_plays(self):
        owner.close(self.root, self.generation)
        p = self.launch(active=False)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assertEqual(self.current()['phase'], 'closed')
        self.assertFalse((self.root / 'fixture-player-pid').exists())

    def test_renewal_uses_sample_not_arrival_and_cannot_revive_closed_or_stale(self):
        with owner.locked(self.root):
            config, current = owner.state(self.root, self.generation)
            current.update(phase='active', sample=1000)
            config['hard'] = 10000
            owner.save(self.root/'state.json', current)
            owner.save(self.root/'config.json', config)
        owner.renew(self.root, self.generation, 1100, now=1400)
        self.assertEqual(self.current()['sample'], 1100)
        owner.renew(self.root, self.generation, 1050, now=1400)
        self.assertEqual(self.current()['sample'], 1100)
        for sample, now in [(1601,1600), (1700,1700), (float('nan'),1500)]:
            with self.assertRaises(owner.Incomplete):
                owner.renew(self.root, self.generation, sample, now=now)
        owner.close(self.root, self.generation)
        with self.assertRaises(owner.Incomplete):
            owner.renew(self.root, self.generation, 1500, now=1500)

    def test_manager_group_cleanup_then_restart_closes_without_replay(self):
        first = self.launch('30')
        key = owner.enqueue(self.root, self.generation, self.wav)
        self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
        # Simulate launchd's documented group cleanup. This is not a launchd test.
        os.killpg(first.pid, signal.SIGKILL)
        first.wait(timeout=3)
        self.wait_for(lambda: not owner.group_exists(first.pid))
        restarted = self.launch(active=False)
        self.assertEqual(restarted.wait(timeout=5), 0)
        self.assertEqual(self.current()['phase'], 'closed')
        self.assertEqual(self.current()['reason'], 'owner_restart')
        self.assertEqual(owner.read(self.root/'replies'/(key+'.json'))['status'], 'closed')

    def test_unverified_old_group_is_never_signalled_or_reused(self):
        with owner.locked(self.root):
            _, current = owner.state(self.root, self.generation)
            current.update(phase='active', owner_group=os.getpgrp())
            owner.save(self.root/'state.json', current)
        p = self.launch(active=False)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assertEqual(self.current()['phase'], 'incomplete')
        self.assertFalse((self.root / 'fixture-player-pid').exists())
        self.assertTrue(owner.group_exists(os.getpgrp()))
        with patch.object(owner.subprocess, 'run') as command:
            with self.assertRaises(owner.Incomplete):
                owner.unload(self.root, self.generation)
            command.assert_not_called()

    def test_unload_requires_closed_receipt_and_names_only_its_job(self):
        with patch.object(owner.subprocess, 'run') as command:
            with self.assertRaises(owner.Incomplete):
                owner.unload(self.root, self.generation)
            command.assert_not_called()
        p = self.launch()
        owner.close(self.root, self.generation)
        self.assertEqual(p.wait(timeout=5), 0)
        with patch.object(owner.subprocess, 'run', side_effect=[subprocess.CompletedProcess([], 0),
                subprocess.CompletedProcess([], 113)]) as command:
            owner.unload(self.root, self.generation)
            target = f'user/{os.geteuid()}/ai.lampos.eval.speaker.{self.generation}'
            self.assertEqual(command.call_args_list[0].args[0], ['launchctl', 'bootout', target])
            self.assertEqual(command.call_args_list[1].args[0], ['launchctl', 'print', target])
            self.assertTrue(self.current()['job_unloaded'])

    def test_incomplete_pcm_and_caps_refused_before_queue(self):
        p = self.launch()
        self.wav.write_bytes(self.wav.read_bytes()[:-2])
        with self.assertRaises(owner.Incomplete):
            owner.enqueue(self.root, self.generation, self.wav)
        self.assertEqual(list((self.root/'requests').iterdir()), [])
        owner.close(self.root, self.generation)
        self.assertEqual(p.wait(timeout=5), 0)

    def test_native_probe_is_bounded_and_validated_without_execution(self):
        result = subprocess.CompletedProcess([], 0, json.dumps(ORIGINAL['device']), '')
        with patch.object(owner.subprocess, 'run', return_value=result) as command:
            self.assertEqual(owner.device_probe(), ORIGINAL['device'])
            self.assertEqual(command.call_args.kwargs['timeout'], 3)
        for output in ['{}', '{"device_id":0,"uid_sha256":"'+ 'a'*64 +'"}', 'not json']:
            with patch.object(owner.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, output, '')):
                with self.assertRaises((owner.Incomplete, ValueError)):
                    owner.device_probe()
        with patch.object(owner.subprocess, 'run', side_effect=subprocess.TimeoutExpired('fixture', 3)):
            with self.assertRaises(subprocess.TimeoutExpired):
                owner.device_probe()

    def test_snapshot_brackets_volume_read_with_identity(self):
        import speaker_state
        with patch.object(owner, 'device_probe', side_effect=[ORIGINAL['device'], ORIGINAL['device']]), \
                patch.object(speaker_state, 'invoke', return_value='STATE 70 false'):
            self.assertEqual(owner.Backend().snapshot(), ORIGINAL)
        with patch.object(owner, 'device_probe', side_effect=[ORIGINAL['device'], dict(device_id=43, uid_sha256='b'*64)]), \
                patch.object(speaker_state, 'invoke', return_value='STATE 70 false'), self.assertRaises(owner.Incomplete):
            owner.Backend().snapshot()

    @unittest.skipUnless(os.environ.get('LAMP_TEST_NATIVE_LAUNCHD') == '1' and sys.platform == 'darwin',
                         'explicit native launchd test; synthetic players only')
    def test_native_launchd_reaps_player_and_restart_closes(self):
        value = plistlib.loads((self.root / 'owner.plist').read_bytes())
        # Production supervision keys, but the backend only reads fixture JSON and sleeps.
        value['ProgramArguments'] = [sys.executable, str(self.worker), str(HERE), str(self.root),
                                    self.generation, str(self.settings), '30']
        with (self.root / 'native-test.plist').open('wb') as stream:
            plistlib.dump(value, stream)
        domain = f'user/{os.geteuid()}'
        target = domain + '/' + value['Label']
        try:
            reply = subprocess.run(['launchctl', 'bootstrap', domain, str(self.root/'native-test.plist')],
                                   capture_output=True, text=True, timeout=10)
            self.assertEqual(reply.returncode, 0, reply.stderr)
            self.wait_for(lambda: self.current()['phase'] == 'active', seconds=10)
            key = owner.enqueue(self.root, self.generation, self.wav)
            self.wait_for(lambda: (self.root / 'fixture-player-pid').exists())
            group = self.current()['owner_group']
            player = self.player_pid()
            self.assertEqual(os.getpgid(player), group)
            # Kill only this test job's owner. launchd must reap its player group.
            stopped_at = time.monotonic()
            os.kill(group, signal.SIGKILL)
            self.wait_for(lambda: self.current()['phase'] == 'closed', seconds=15)
            self.assert_player_gone(player)
            print(f'launchd owner exit through synthetic closed receipt: {time.monotonic() - stopped_at:.3f}s', flush=True)
            self.assertEqual(self.current()['reason'], 'owner_restart')
            self.assertEqual(owner.read(self.root/'replies'/(key+'.json'))['status'], 'closed')
        finally:
            reply = subprocess.run(['launchctl', 'bootout', target], capture_output=True, text=True, timeout=10)
            self.assertIn(reply.returncode, (0, 3), reply.stderr)
            absent = subprocess.run(['launchctl', 'print', target], capture_output=True, timeout=5)
            self.assertNotEqual(absent.returncode, 0)

    def test_snapshot_time_counts_against_lease_before_intake(self):
        tick = [owner.clock()]
        calls = [0]
        class SlowBackend(FakeBackend):
            def snapshot(inner):
                calls[0] += 1
                if calls[0] == 2:
                    tick[0] += owner.STALE
                return super().snapshot()
            def play(inner, path, duration):
                raise AssertionError('expired lease cannot start playback')
        key = 'd' * 32
        content = self.wav.read_bytes()
        (self.root/'clips'/(key+'.wav')).write_bytes(content)
        owner.save(self.root/'requests'/(key+'.json'), dict(generation=self.generation,
            key=key, sha256=owner.hashlib.sha256(content).hexdigest(), duration=1))
        with patch.object(owner, 'clock', side_effect=lambda: tick[0]), \
                patch.object(owner.os, 'getpgrp', return_value=os.getpid()):
            owner.serve(self.root, self.generation, SlowBackend())
        self.assertEqual(self.current()['phase'], 'closed')
        self.assertEqual(self.current()['reason'], 'lease_expired')
        self.assertEqual(owner.read(self.root/'replies'/(key+'.json'))['status'], 'closed')

    def test_changed_bundle_startup_has_terminal_receipt_and_successful_exit(self):
        frozen = self.root/'code/speaker_device.py'
        frozen.chmod(0o600)
        frozen.write_text('changed fixture')
        p = self.launch(active=False)
        self.assertEqual(p.wait(timeout=5), 0)
        self.assertEqual(self.current()['phase'], 'incomplete')
        self.assertEqual(self.current()['reason'], 'startup_incomplete')
        self.assertFalse((self.root/'fixture-player-pid').exists())
        with patch.object(owner.subprocess, 'run', side_effect=[subprocess.CompletedProcess([], 0),
                subprocess.CompletedProcess([], 113)]):
            owner.unload(self.root, self.generation)
        self.assertTrue(self.current()['job_unloaded'])

    def test_start_removes_exact_job_even_with_unread_state(self):
        (self.root/'state.json').write_text('invalid')
        codes = [0, 0, 113]  # bootstrap, bootout, then exact service absent
        with patch.object(owner, 'prepare', return_value=self.generation), \
                patch.object(owner.subprocess, 'run', side_effect=[
                    subprocess.CompletedProcess([], code) for code in codes]) as command:
            with self.assertRaises(Exception):
                owner.start(self.root, 18000)
        self.assertEqual([c.args[0][1] for c in command.call_args_list], ['bootstrap','bootout','print'])
        self.assertTrue(owner.read(self.root/'startup-failure.json')['job_unloaded'])

    def test_start_retains_unknown_job_removal_in_failure_receipt(self):
        with patch.object(owner, 'prepare', return_value=self.generation), \
                patch.object(owner.subprocess, 'run', side_effect=[
                    subprocess.CompletedProcess([], 5), subprocess.CompletedProcess([], 5)]), \
                self.assertRaises(owner.Incomplete):
            owner.start(self.root, 18000)
        self.assertEqual(self.current()['phase'], 'incomplete')
        self.assertFalse(self.current()['job_unloaded'])
        self.assertFalse(owner.read(self.root/'startup-failure.json')['job_unloaded'])

    def test_stop_job_keeps_unknown_results_incomplete(self):
        for codes in ([5], [0, 0], [0, 1]):
            with self.subTest(codes=codes), patch.object(owner.subprocess, 'run', side_effect=[
                    subprocess.CompletedProcess([], code) for code in codes]), self.assertRaises(owner.Incomplete):
                owner.stop_job(self.generation)
        with patch.object(owner.subprocess, 'run', side_effect=[subprocess.CompletedProcess([], 3),
                subprocess.CompletedProcess([], 113)]):
            owner.stop_job(self.generation)

    def test_renewal_checks_lease_after_lock_wait(self):
        tick = [1000.0]
        with owner.locked(self.root):
            _, current = owner.state(self.root, self.generation)
            current.update(phase='active', sample=401.0)
            owner.save(self.root/'state.json', current)
        @contextmanager
        def delayed_lock(root):
            tick[0] += 2
            yield
        with patch.object(owner, 'clock', side_effect=lambda: tick[0]), \
                patch.object(owner, 'locked', delayed_lock), self.assertRaises(owner.Incomplete):
            owner.renew(self.root, self.generation, 1000.0)
        self.assertEqual(self.current()['sample'], 401.0)

    def test_renewal_waits_for_snapshot_lock_longer_than_five_seconds(self):
        with owner.locked(self.root):
            _, current = owner.state(self.root, self.generation)
            current['phase'] = 'active'
            owner.save(self.root/'state.json', current)
        program = ('import fcntl,pathlib,sys,time; root=pathlib.Path(sys.argv[1]); '
                   'lock=(root/"lock").open("a"); fcntl.flock(lock,fcntl.LOCK_EX); '
                   '(root/"fixture-lock-held").touch(); time.sleep(5.5)')
        p = subprocess.Popen([sys.executable, '-c', program, str(self.root)], start_new_session=True)
        self.processes.append(p)
        self.wait_for(lambda: (self.root/'fixture-lock-held').exists())
        sample = owner.clock()
        owner.renew(self.root, self.generation, sample)
        elapsed = owner.clock() - sample
        print(f'renewal including synthetic 5.5-second lock: {elapsed:.3f}s', flush=True)
        self.assertLess(elapsed, 12)
        self.assertEqual(p.wait(timeout=3), 0)
        self.assertEqual(self.current()['sample'], sample)

    @unittest.skipUnless(os.environ.get('LAMP_TEST_NATIVE_LAUNCHD') == '1' and sys.platform == 'darwin',
                         'explicit native launchd test; synthetic backend only')
    def test_native_failed_start_unloads_job_with_terminal_receipt(self):
        value = plistlib.loads((self.root/'owner.plist').read_bytes())
        value['ProgramArguments'] = [sys.executable, str(self.worker), str(HERE), str(self.root),
                                    self.generation, str(self.settings), '30']
        with (self.root/'owner.plist').open('wb') as stream:
            plistlib.dump(value, stream)
        frozen = self.root/'code/speaker_device.py'
        frozen.chmod(0o600)
        frozen.write_text('changed fixture')
        target = f'user/{os.geteuid()}/' + value['Label']
        try:
            began = time.monotonic()
            with patch.object(owner, 'prepare', return_value=self.generation), self.assertRaises(owner.Incomplete):
                owner.start(self.root, 18000)
            print(f'failed native startup through absent job: {time.monotonic() - began:.3f}s', flush=True)
            self.assertEqual(self.current()['phase'], 'incomplete')
            self.assertTrue(self.current()['job_unloaded'])
            self.assertTrue(owner.read(self.root/'startup-failure.json')['job_unloaded'])
            absent = subprocess.run(['launchctl','print',target], capture_output=True, timeout=5)
            self.assertEqual(absent.returncode, 113)
            self.assertFalse((self.root/'fixture-player-pid').exists())
        finally:
            # Test cleanup remains exact even if a regression fails an assertion.
            owner.stop_job(self.generation)

    def test_exit_timestamp_is_independent_of_slow_snapshot(self):
        (self.root/'fixture-slow-snapshot').touch()
        p = self.launch('1.2')
        key = owner.enqueue(self.root, self.generation, self.wav)
        path = self.root/'replies'/(key+'.json')
        self.wait_for(path.exists, seconds=7)
        value = owner.read(path)
        self.assertEqual(value['status'], 'ok')
        self.assertLess(value['t1'], time.time()-.5)
        self.assertLess(value['t1']-value['t0'], 2)
        owner.close(self.root, self.generation)
        self.assertEqual(p.wait(timeout=5), 0)

    def test_wrong_generation_and_tampered_clip_are_incomplete(self):
        p = self.launch('30')
        with self.assertRaises(owner.Incomplete):
            owner.enqueue(self.root, 'b'*32, self.wav)
        # Hold intake while the queued clip is changed, then let the owner read it.
        with owner.locked(self.root):
            key='c'*32
            (self.root/'clips'/(key+'.wav')).write_bytes(b'not the submitted clip')
            owner.save(self.root/'requests'/(key+'.json'), dict(generation=self.generation,
                 key=key, sha256='0'*64, duration=1))
        self.assertEqual(p.wait(timeout=5), 9)
        self.assertEqual(self.current()['phase'], 'incomplete')
        self.assertFalse((self.root / 'fixture-player-pid').exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
