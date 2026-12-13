"""Host bundle and row admission controls; never contact a lamp."""
import base64
import hashlib
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import recovery_assets as assets
from test_recovery_state import snapshot
import test_deadman_bound as row


class RecoveryAssets(unittest.TestCase):
    def setUp(self):
        self.root=Path(tempfile.mkdtemp(prefix='core-assets-'))
        self.timer=self.root/'timer';self.timer.write_bytes(b'synthetic timer')
        self.voice=self.root/'voice';self.voice.write_bytes(b'synthetic voice')
        self.baseline=self.root/'baseline';self.baseline.write_text(snapshot())
        self.output=self.root/'upload.sh'
        self.pins=patch.dict(assets.ARTIFACTS, {name:(len(path.read_bytes()),hashlib.sha256(path.read_bytes()).hexdigest())
            for name,path in [('recovery-timer',self.timer),('recovery-voice',self.voice)]},clear=True)
        self.pins.start();self.addCleanup(self.pins.stop)

    def freeze(self):
        return assets.freeze(self.timer,self.voice,self.baseline,self.output)

    def test_exact_inputs_are_frozen_and_private(self):
        generation=self.freeze()
        self.assertTrue(assets.timer_client.token(generation))
        self.assertEqual(self.output.stat().st_mode & 0o777,0o600)
        source=self.output.read_text()
        self.assertNotIn(str(self.root),source)
        self.assertIn('RECOVERY_GENERATION='+generation,source)
        self.assertIn(base64.b64encode(self.timer.read_bytes()).decode(),source)
        self.assertIn(base64.b64encode(snapshot().encode()).decode(),source)
        result=subprocess.run(['bash','-n',str(self.output)],capture_output=True,text=True)
        self.assertEqual(result.returncode,0,result.stderr)

    def test_bad_size_or_pin_never_emits_upload(self):
        self.timer.write_bytes(b'bad')
        with self.assertRaises(ValueError):self.freeze()
        self.assertFalse(self.output.exists())
        self.timer.write_bytes(b'X'*len(b'synthetic timer'))
        with self.assertRaises(ValueError):self.freeze()
        self.assertFalse(self.output.exists())

    def test_source_alias_refused_without_upload(self):
        self.timer.rename(self.root/'retained-timer')
        self.timer.symlink_to(self.root/'retained-timer')
        with self.assertRaises(OSError):self.freeze()
        self.assertFalse(self.output.exists())

    def test_incomplete_baseline_keeps_evidence_but_no_upload(self):
        self.baseline.write_text('build 19817\nSTATE-READ\n')
        with self.assertRaises(ValueError):self.freeze()
        self.assertFalse(self.output.exists())
        self.assertTrue(Path(str(self.output)+'.state').exists())

    def test_existing_output_is_never_overwritten(self):
        self.output.write_text('preserve')
        with self.assertRaises(FileExistsError):self.freeze()
        self.assertEqual(self.output.read_text(),'preserve')

    def test_upload_bytes_and_modes_on_private_host_directory(self):
        self.freeze()
        stage=self.root/'stage';stage.mkdir(mode=0o700)
        helper=self.root/'stat'
        helper.write_text('#!/bin/sh\necho 0:700:1\n');helper.chmod(0o700)
        sums=self.root/'sha256sum'
        sums.write_text(f'#!{sys.executable}\nimport hashlib,pathlib,sys\n'
                        'for line in sys.stdin:\n'
                        ' pin,path=line.rstrip("\\n").split("  ",1)\n'
                        ' assert hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()==pin\n')
        sums.chmod(0o700)
        source=self.output.read_text().replace(assets.STAGE,str(stage))
        source=source.replace('for p in / /var /var/lib '+str(stage), 'for p in '+str(stage))
        source=source.replace('/usr/bin/stat',str(helper)).replace('/usr/bin/sha256sum',str(sums))
        source=source.replace('/usr/bin/base64 --decode','/usr/bin/base64 -D')
        result=subprocess.run(['bash','-c','set -eu\n'+source],capture_output=True,text=True,timeout=5)
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertEqual((stage/'incoming/recovery-timer').read_bytes(),self.timer.read_bytes())
        self.assertEqual((stage/'incoming/recovery-voice').read_bytes(),self.voice.read_bytes())
        self.assertEqual((stage/'state-before.txt').read_text(),snapshot())
        self.assertEqual((stage/'incoming').stat().st_mode & 0o777,0o700)
        self.assertEqual((stage/'state-before.txt').stat().st_mode & 0o777,0o400)

    def test_row_export_requires_completed_stage_and_one_generation(self):
        setup='HERE='+shlex.quote(str(assets.HERE))+'; AB_B=(); RECOVERY_UPLOAD=synthetic; STAGED=; RES=\n'
        generation='9'*32
        for reply,success in [('RECOVERY-STAGED '+generation+'\ndead-man: active\nSTAGED-OK',True),
                              ('RECOVERY-STAGED '+generation+'\ndead-man: active',False),
                              ('dead-man: active\nSTAGED-OK',False),
                              ('RECOVERY-STAGED '+generation+'\nRECOVERY-STAGED '+generation+'\ndead-man: active\nSTAGED-OK',False)]:
            script=setup+row.FUNCTIONS+'\nstage_sh() { echo synthetic; }; log() { :; }; q() { cat >/dev/null; printf "%s\\n" '+shlex.quote(reply)+'; }\n'
            script+='EVAL_TIMER_GENERATION=stale; export EVAL_TIMER_GENERATION\nab_stage; status=$?\nprintf "RESULT %s %s\\n" "$status" "${EVAL_TIMER_GENERATION-unset}"\n'
            result=subprocess.run(['bash','-c',script],capture_output=True,text=True,timeout=3)
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertIn('RESULT 0 '+generation if success else 'RESULT 1 unset',result.stdout)

    def test_generated_stage_orders_watchdog_preparation_and_baseline_before_changes(self):
        self.freeze()
        setup=('HERE='+shlex.quote(str(assets.HERE))+'; RECOVERY_UPLOAD='+shlex.quote(str(self.output))+
               '; SD=/var/lib/ee9784-ab; CONF=zzzz-ee9784-ab.conf; DMU=ee9784-ab-deadman; '
               'DM_MIN=200; DM_STALE_S=600; DM_RESTORE_S=120; AB0=synthetic; AB_UNITS=lamp-voice; AB_B=(); LAMP=test; LAMP_USER=test\n')
        result=subprocess.run(['bash','-c',setup+row.FUNCTIONS+'\nstage_sh'],capture_output=True,text=True,timeout=5)
        self.assertEqual(result.returncode,0,result.stderr)
        code=result.stdout
        self.assertIn(self.output.read_text()+'umask 022\n',code)
        self.assertNotIn('receipt stage "$RECEIPT_PY"',code)
        self.assertLess(code.index('test "$(systemctl is-active'),code.index('timeout --signal=KILL 60s'))
        self.assertLess(code.index('timeout --signal=KILL 60s'),code.index('>$SD/voice-baseline.json'.replace('$SD',assets.STAGE)))
        self.assertLess(code.index('/voice-baseline.json'),code.index('install -d -m 0755 /run/systemd/system/lamp-update.service.d'))
        syntax=subprocess.run(['bash','-n'],input=code,capture_output=True,text=True)
        self.assertEqual(syntax.returncode,0,syntax.stderr)


if __name__=='__main__':unittest.main()
