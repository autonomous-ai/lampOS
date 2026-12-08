"""Build receipt and read-only lamp verification for the paired experience run."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

import run as runner

PARTS = ('voice', 'policy', 'skills', 'world')
NAMES = tuple('lamp-'+p for p in PARTS)
MINIMUM_SEQUENCE = 17097
MINIMUM_COMMIT = '77ca969ffbafaed8368eb557424d69b5eb0f887d'
BRANCH = 'first/core-loop-int-1201'
MANIFEST = Path(__file__).resolve().parent.parent/'core-loop-ab-1201/build-manifest.json'
# #9784: a literal '~' was never expanded, so the ancestry check refused on every host; the kit's own checkout
# (any folder inside it serves git -C), or EXPERIENCE_EVAL_REPO
REPO = Path(os.environ.get('EXPERIENCE_EVAL_REPO', str(Path(__file__).resolve().parent))).expanduser()

# Executed only by the explicit live interleave path, never by unit tests or plan mode.
# The subprocess retains no environment, argv, journal, or user content.
PROBE = '''import hashlib,json,os,subprocess
from pathlib import Path
parts=('voice','policy','skills','world')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for block in iter(lambda:f.read(1048576),b''): h.update(block)
    return h.hexdigest()
def installed():
    value=json.loads(Path('/var/lib/lampos-update/state.json').read_text())['installed']
    return {'sequence':value['sequence'],'commit':value['commit']}
def main_pid(name,command):
    reply=subprocess.run(command,capture_output=True,text=True,timeout=10)
    if reply.returncode:
        load=subprocess.run(['systemctl','show',name,'-p','LoadState','--value'],capture_output=True,text=True,timeout=10)
        if name=='lamp-world' and load.stdout.strip()=='not-found': return 0
        raise RuntimeError('unit query failed')
    return int(reply.stdout.strip() or '0')
result={'installed':None,'staged':{},'installed_sha256':{},'running':{}}
try:
    before=installed()
    result['installed']=before
    for part in parts:
        name='lamp-'+part
        staged='/var/lib/lampos-core-loop-1201/'+part+'/'+name
        result['staged'][name]=sha(staged) if os.path.isfile(staged) else None
        path='/opt/lampOS/'+part+'/current/'+name
        result['installed_sha256'][name]=sha(path) if os.path.isfile(path) else None
        command=['systemctl','show',name,'-p','MainPID','--value']
        pid=main_pid(name,command)
        active=subprocess.run(['systemctl','is-active','--quiet',name],timeout=10).returncode==0
        running={'pid':pid,'active':active,'sha256':None,'source':'none'}
        if pid>0:
            exe='/proc/'+str(pid)+'/exe'
            target=os.readlink(exe)
            running['source']='integration' if target==os.path.realpath(staged) else 'installed' if target==os.path.realpath(path) else 'other'
            running['sha256']=sha(exe)
        after_pid=main_pid(name,command)
        if after_pid!=pid: raise RuntimeError('process changed')
        result['running'][name]=running
    if installed()!=before: raise RuntimeError('installed build changed')
except Exception:
    result['probe_error']='lamp_build_probe_failed'
print(json.dumps(result))
'''


class Refusal(RuntimeError):
    def __init__(self, reason, evidence=None):
        super().__init__(reason)
        self.reason = reason
        self.evidence = evidence or {}


def digest(value, length):
    return isinstance(value, str) and re.fullmatch('[0-9a-f]{'+str(length)+'}', value) is not None


def build(value):
    if (not isinstance(value, dict) or type(value.get('sequence')) is not int
            or value['sequence'] <= 0 or not digest(value.get('commit'), 40)):
        raise Refusal('invalid_build_identity')
    return {key: value[key] for key in ('sequence', 'commit')}


def receipt(value):
    if not isinstance(value, dict) or value.get('schema') != 'core-loop-build/1' or value.get('branch') != BRANCH:
        raise Refusal('invalid_integration_receipt')
    if not digest(value.get('commit'), 40):
        raise Refusal('invalid_integration_commit')
    hashes = value.get('sha256')
    if not isinstance(hashes, dict) or set(hashes) != set(NAMES) or any(not digest(hashes[n],64) for n in NAMES):
        raise Refusal('four_integration_hashes_required')
    base = build(value.get('base'))
    if base['sequence'] < MINIMUM_SEQUENCE:
        raise Refusal('integration_base_older_than_17097')
    return {'schema': value['schema'], 'branch': BRANCH, 'commit': value['commit'],
            'base': base, 'sha256': {n: hashes[n] for n in NAMES}}


def ancestry(value, repo):
    for ancestor in (MINIMUM_COMMIT, value['base']['commit']):
        result = subprocess.run(['git','-C',str(repo),'merge-base','--is-ancestor',ancestor,value['commit']],
                                stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=15)
        if result.returncode:
            raise Refusal('integration_ancestry_unverified')


def load_receipt(path, repo):
    try:
        value = receipt(json.loads(Path(path).read_text()))
        ancestry(value, repo)
        return value
    except Refusal:
        raise
    except (OSError, ValueError, subprocess.SubprocessError):
        raise Refusal('integration_receipt_unavailable') from None


def verify_snapshot(snapshot, integration, arm, phase, expected=None):
    evidence = {'arm': arm, 'phase': phase, 'integration': integration, 'installed': None,
                'status': 'refused'}
    try:
        if arm not in ('baseline','new','R0','R'):
            raise Refusal('invalid_arm')
        if not isinstance(snapshot, dict):
            raise Refusal('invalid_lamp_probe')
        evidence['installed'] = build(snapshot.get('installed'))
        partial_staged=snapshot.get('staged')
        evidence['staged_sha256']={n:partial_staged.get(n) if isinstance(partial_staged,dict)
                                  and digest(partial_staged.get(n),64) else None for n in NAMES}
        partial_running=snapshot.get('running')
        evidence['observed_running_sha256']={n: item.get('sha256') if isinstance(item,dict)
                                             and digest(item.get('sha256'),64) else None
            for n in NAMES for item in [partial_running.get(n) if isinstance(partial_running,dict) else None]}
        if snapshot.get('probe_error'):
            raise Refusal('lamp_build_probe_failed')
        if expected is not None and integration != expected:
            raise Refusal('integration_receipt_changed_during_session')
        if evidence['installed']['sequence'] < MINIMUM_SEQUENCE:
            raise Refusal('installed_build_older_than_17097')
        if evidence['installed'] != integration['base']:
            raise Refusal('installed_build_does_not_equal_integration_base')
        staged = snapshot.get('staged')
        if not isinstance(staged, dict):
            raise Refusal('integration_binaries_missing')
        evidence['staged_sha256'] = {n: staged.get(n) if digest(staged.get(n),64) else None for n in NAMES}
        for name in NAMES:
            if evidence['staged_sha256'][name] != integration['sha256'][name]:
                raise Refusal(name+'_staged_sha256_mismatch')
        if phase != 'before_transition':
            active = snapshot.get('running')
            installed_hashes = snapshot.get('installed_sha256')
            if not isinstance(active, dict) or not isinstance(installed_hashes, dict):
                raise Refusal('running_binaries_unverified')
            evidence['running'] = {}
            for name in NAMES:
                item = active.get(name)
                if not isinstance(item,dict) or type(item.get('pid')) is not int or type(item.get('active')) is not bool:
                    raise Refusal('running_binaries_unverified')
                clean = {'pid': item['pid'], 'active': item['active'],
                         'sha256': item.get('sha256') if digest(item.get('sha256'),64) else None,
                         'source': item.get('source') if item.get('source') in ('installed','integration','none') else 'other'}
                evidence['running'][name] = clean
                if arm == 'R0' and name == 'lamp-world':
                    if clean != {'pid': 0, 'active': False, 'sha256': None, 'source': 'none'}:
                        raise Refusal('lamp-world_not_stopped')
                    continue
                if arm == 'baseline' and name == 'lamp-world' and not clean['active'] and clean['pid'] == 0:
                    continue
                if not clean['active'] or clean['pid'] <= 0:
                    raise Refusal(name+'_not_running')
                wanted = integration['sha256'][name] if arm in ('new','R0','R') else installed_hashes.get(name)
                if not digest(wanted,64) or clean['sha256'] != wanted:
                    raise Refusal(name+'_running_sha256_mismatch')
                if clean['source'] != ('integration' if arm in ('new','R0','R') else 'installed'):
                    raise Refusal(name+'_running_from_wrong_source')
        evidence['status'] = 'verified'
        return evidence
    except Refusal as error:
        evidence['reason'] = error.reason
        error.evidence = evidence
        raise


def verify(arm, phase, expected=None, *, manifest=MANIFEST, repo=REPO):
    integration = None
    try:
        integration = load_receipt(manifest, repo)
        remote = subprocess.run(runner.SSH+['sudo -n python3 -'],input=PROBE,capture_output=True,
                                text=True,timeout=90,check=True)
        return verify_snapshot(json.loads(remote.stdout),integration,arm,phase,expected)
    except Refusal as error:
        if not error.evidence:
            error.evidence = {'arm':arm,'phase':phase,'integration':integration,'installed':None,
                              'status':'refused','reason':error.reason}
        raise
    except (OSError,ValueError,subprocess.SubprocessError):
        raise Refusal('lamp_build_probe_failed', {'arm':arm,'phase':phase,'integration':integration,
                      'installed':None,'status':'refused','reason':'lamp_build_probe_failed'}) from None


def refusal_line(evidence):
    installed = evidence.get('installed') or {}
    base = (evidence.get('integration') or {}).get('base',{})
    return (f"REFUSE mixed or unverified build: {evidence['reason']}; "
            f"installed={installed.get('sequence','unknown')}; integration_base={base.get('sequence','unknown')}")


def write_receipt(repo, binaries, base_sequence, base_commit, output):
    """Build owner attests these completed artifacts came from this clean checkout."""
    def git(*args):
        return subprocess.run(['git','-C',str(repo),*args],capture_output=True,text=True,
                              timeout=15,check=True).stdout.strip()
    if git('branch','--show-current') != BRANCH or git('status','--porcelain'):
        raise Refusal('receipt_requires_clean_integration_checkout')
    value = {'schema':'core-loop-build/1','branch':BRANCH,'commit':git('rev-parse','HEAD'),
             'base':{'sequence':base_sequence,'commit':base_commit},'sha256':{}}
    for name in NAMES:
        path = Path(binaries)/name
        if not path.is_file() or path.stat().st_size == 0:
            raise Refusal('build_artifact_missing')
        with path.open('rb') as stream:
            value['sha256'][name] = hashlib.file_digest(stream,'sha256').hexdigest()
    value = receipt(value)
    ancestry(value,repo)
    with Path(output).open('x') as stream:
        json.dump(value,stream,indent=2)
        stream.write('\n')
    return value


def main(argv=None):
    parser = argparse.ArgumentParser(description='Write a local receipt for completed integration artifacts; never contacts a lamp.')
    parser.add_argument('--source',required=True,type=Path)
    parser.add_argument('--binaries',required=True,type=Path)
    parser.add_argument('--base-sequence',required=True,type=int)
    parser.add_argument('--base-commit',required=True)
    parser.add_argument('--output',type=Path,default=MANIFEST)
    args = parser.parse_args(argv)
    try:
        write_receipt(args.source,args.binaries,args.base_sequence,args.base_commit,args.output)
    except (Refusal,OSError,subprocess.SubprocessError):
        parser.error('receipt not written: verify clean source, base ancestry, four completed artifacts, and a new output path')
    print('Integration receipt written; no lamp contacted.')


if __name__ == '__main__':
    main()
