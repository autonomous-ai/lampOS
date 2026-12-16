import hashlib
import json
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import build_guard
import make_voice_arm_receipt as writer


class ReceiptWriterTests(unittest.TestCase):
    def setup_files(self,root):
        binary=root/'lamp-voice';header=bytearray(64);header[:7]=b'\x7fELF\x02\x01\x01'
        header[16:18]=(3).to_bytes(2,'little');header[18:20]=(183).to_bytes(2,'little')
        binary.write_bytes(header+b'synthetic artifact')
        metadata={'id':123,'expired':False,'workflow_run':{'head_sha':'b'*40},
                  'archive_download_url':'https://api.github.com/repos/autonomous-ai/physical-ai/actions/artifacts/123/zip'}
        (root/'artifact.json').write_text(json.dumps(metadata))
        (root/'pr.json').write_text(json.dumps({'number':9216,'headRefOid':'b'*40}))
        return binary,metadata

    def write(self,root):
        return writer.write_receipt(root/'lamp-voice',root/'artifact.json',root/'pr.json',17097,'a'*40,
                                    {'LAMP_ENDPOINT_CALLED_QUESTION':'on'},root/'receipt.json')

    def test_receipt_pins_elf_hash_and_metadata_and_never_overwrites(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary,_=self.setup_files(root)
            with patch.object(writer.subprocess,'run',return_value=SimpleNamespace(returncode=0)) as run:
                value=self.write(root)
                self.assertEqual(value['sha256']['lamp-voice'],hashlib.sha256(binary.read_bytes()).hexdigest())
                self.assertEqual(value['artifact_id'],123);self.assertEqual(value['pr'],9216)
                original=(root/'receipt.json').read_bytes()
                self.assertEqual(json.loads(original)['repo'], 'autonomous-ai/physical-ai')
                with self.assertRaises(FileExistsError):self.write(root)
                self.assertEqual((root/'receipt.json').read_bytes(),original)
            self.assertTrue(all(c.args[0][0]=='git' for c in run.call_args_list))

    def test_rejects_wrong_pr_expired_artifact_and_other_repository(self):
        for mutation in ('sha','expired','repo'):
            with tempfile.TemporaryDirectory() as directory:
                root=Path(directory);_,metadata=self.setup_files(root)
                if mutation=='sha':metadata['workflow_run']['head_sha']='c'*40
                elif mutation=='expired':metadata['expired']=True
                else:metadata['archive_download_url']='https://api.github.com/repos/other/repo/actions/artifacts/123/zip'
                (root/'artifact.json').write_text(json.dumps(metadata))
                with self.assertRaises(build_guard.Refusal),patch.object(writer.subprocess,'run') as run:self.write(root)
                run.assert_not_called();self.assertFalse((root/'receipt.json').exists())

    def test_rejects_non_arm64_or_wrong_elf_class_without_output(self):
        for data in (b'text', b'\x7fELF'+bytes(100)):
            with tempfile.TemporaryDirectory() as directory:
                root=Path(directory);binary,_=self.setup_files(root);binary.write_bytes(data)
                with self.assertRaisesRegex(build_guard.Refusal,'not_elf64'),patch.object(writer.subprocess,'run') as run:self.write(root)
                run.assert_not_called();self.assertFalse((root/'receipt.json').exists())

    def test_unverified_base_never_writes_receipt(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);self.setup_files(root)
            with patch.object(writer.subprocess,'run',return_value=SimpleNamespace(returncode=1)), \
                 self.assertRaisesRegex(build_guard.Refusal,'ancestry_unverified'):self.write(root)
            self.assertFalse((root/'receipt.json').exists())


if __name__=='__main__':unittest.main()
