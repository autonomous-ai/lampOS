#!/usr/bin/env python3
"""Create an offline PR voice receipt from a downloaded artifact and GitHub metadata."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

import build_guard


def write_receipt(binary,artifact_json,pr_json,base_sequence,base_commit,switches,output,*,repo=build_guard.REPO):
    import voice_arm
    try:
        artifact=json.loads(Path(artifact_json).read_text())
        pr=json.loads(Path(pr_json).read_text())
        ident=artifact['id']; number=pr['number']; commit=pr['headRefOid']
        if (type(ident) is not int or ident<=0 or type(number) is not int or number<=0
                or not build_guard.digest(commit,40) or artifact.get('expired') is not False
                or artifact['workflow_run']['head_sha']!=commit
                or artifact.get('archive_download_url')!=f'https://api.github.com/repos/autonomous-ai/physical-ai/actions/artifacts/{ident}/zip'):
            raise ValueError
        with Path(binary).open('rb') as stream:
            header=stream.read(64)
            if (len(header)!=64 or header[:7]!=b'\x7fELF\x02\x01\x01'
                    or int.from_bytes(header[16:18],'little') not in (2,3)
                    or int.from_bytes(header[18:20],'little')!=183):
                raise build_guard.Refusal('artifact_not_elf64_little_endian_aarch64')
            stream.seek(0)
            digest=hashlib.file_digest(stream,'sha256').hexdigest()
        value=voice_arm.receipt({'schema':'voice-arm/1','repo':'autonomous-ai/physical-ai',
            'pr':number,'artifact_id':ident,'commit':commit,
            'base':{'sequence':base_sequence,'commit':base_commit},
            'sha256':{'lamp-voice':digest},'switches':switches})
        checked=subprocess.run(['git','-C',str(repo),'merge-base','--is-ancestor',base_commit,commit],
                               stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=15)
        if checked.returncode:
            raise build_guard.Refusal('candidate_base_ancestry_unverified')
    except build_guard.Refusal:
        raise
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        raise build_guard.Refusal('artifact_or_pr_metadata_unverified') from None
    # Never replace an existing receipt, including a symlink. The operator keeps
    # downloaded metadata and extracted artifact as the provenance evidence.
    with Path(output).open('x') as stream:
        json.dump(value,stream,indent=2,sort_keys=True);stream.write('\n')
    return value


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--artifact-json',type=Path,required=True)
    parser.add_argument('--pr-json',type=Path,required=True)
    parser.add_argument('--base-sequence',type=int,required=True)
    parser.add_argument('--base-commit',required=True)
    parser.add_argument('--switch',action='append',default=[],help='NAME=on; only supported named experiments are accepted')
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args(argv)
    switches={}
    for entry in args.switch:
        if entry.count('=')!=1: parser.error('switch requires NAME=value')
        key,value=entry.split('=')
        if key in switches: parser.error('duplicate switch')
        switches[key]=value
    try:
        value=write_receipt(args.binary,args.artifact_json,args.pr_json,args.base_sequence,args.base_commit,switches,args.output)
    except (build_guard.Refusal,FileExistsError,OSError) as error:
        parser.error(error.reason if isinstance(error,build_guard.Refusal) else 'receipt_not_written')
    print(json.dumps(value,sort_keys=True))
    return 0


if __name__=='__main__': raise SystemExit(main())
