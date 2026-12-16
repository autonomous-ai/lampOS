"""An explicit-execute, voice-only arm. Import/construction never contacts a lamp.

The caller owns finally: transition('baseline'), then verify('baseline',
'after_restore'). Restoration uses the pinned ownership token even if the local
receipt or candidate disappears. Foreign runtime configuration is never removed.
"""
import copy
import hashlib
import json
from pathlib import Path
import secrets
import subprocess

import build_guard
import run as runner

Refusal = build_guard.Refusal
REPO = build_guard.REPO
NAMES = ('lamp-voice', 'lamp-policy', 'lamp-skills', 'lamp-world', 'lamp-name')
FLAGS = ('LAMP_ENDPOINT_CALLED_QUESTION', 'LAMP_WORLD', 'LAMP_VOICE_WORLD_CONTEXT',
         'LAMP_HEARD_CALL_TAKES_NEXT_LINE', 'LAMP_REMINDER_WAITS_FOR_POLICY',
         'LAMP_VOICE_ASK_POLICY', 'LAMP_VOICE_GOALS', 'LAMP_SECOND_PREPARED', 'LAMP_SKILLS_ASK')
SWITCH_SETS = ({'LAMP_ENDPOINT_CALLED_QUESTION': 'on'},
               {'LAMP_WORLD': 'on', 'LAMP_VOICE_WORLD_CONTEXT': 'on'})


def receipt(value):
    """Validate an attestation, not its GitHub provenance; no network or shell."""
    fields = {'schema', 'repo', 'pr', 'commit', 'artifact_id', 'base', 'sha256', 'switches'}
    if (not isinstance(value, dict) or set(value) != fields
            or value.get('schema') != 'voice-arm/1'
            or value.get('repo') not in ('autonomous-ai/physical-ai', 'autonomous-ai/lampOS')
            or any(type(value.get(k)) is not int or value[k] <= 0 for k in ('pr', 'artifact_id'))
            or not build_guard.digest(value.get('commit'), 40)):
        raise Refusal('invalid_voice_arm_receipt')
    if not isinstance(value['base'], dict) or set(value['base']) != {'sequence', 'commit'}:
        raise Refusal('invalid_voice_arm_base')
    base = build_guard.build(value['base'])
    hashes = value['sha256']
    if (not isinstance(hashes, dict) or set(hashes) != {'lamp-voice'}
            or not build_guard.digest(hashes['lamp-voice'], 64)):
        raise Refusal('one_voice_hash_required')
    if value['switches'] not in SWITCH_SETS:
        raise Refusal('unsupported_voice_arm_switches')
    return {**copy.deepcopy(value), 'base': base}


def ancestry(candidate, repo):
    result = subprocess.run(['git', '-C', str(repo), 'merge-base', '--is-ancestor',
                             candidate['base']['commit'], candidate['commit']],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15)
    if result.returncode:
        raise Refusal('voice_arm_ancestry_unverified')


def _unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError('duplicate receipt key')
        result[key] = value
    return result


# Static Python, transmitted on stdin. Only the small validated JSON request is
# prepended; no command, unit text, process environment, or stderr is printed.
REMOTE = r'''
import hashlib,json,os,stat,subprocess
from pathlib import Path
NAMES = ('lamp-voice','lamp-policy','lamp-skills','lamp-world','lamp-name')
FLAGS = ('LAMP_ENDPOINT_CALLED_QUESTION','LAMP_WORLD','LAMP_VOICE_WORLD_CONTEXT',
         'LAMP_HEARD_CALL_TAKES_NEXT_LINE','LAMP_REMINDER_WAITS_FOR_POLICY',
         'LAMP_VOICE_ASK_POLICY','LAMP_VOICE_GOALS','LAMP_SECOND_PREPARED','LAMP_SKILLS_ASK')
ROOT = Path('/run/systemd/system')
TAG = 'zzzz-eval-voice.conf'
marker = '# voice-arm/1 '+request['token']+'\n'
candidate = request['candidate']
world = 'LAMP_WORLD' in candidate['switches']
staged = '/var/lib/lampos-eval-voice/'+candidate['sha256']['lamp-voice']+'/lamp-voice'
own_names = ('lamp-voice','lamp-world') if world else ('lamp-voice',)
def call(*args):
    return subprocess.run(list(args),capture_output=True,text=True,timeout=25,check=True).stdout
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for block in iter(lambda:f.read(1048576),b''): h.update(block)
    return h.hexdigest()
def installed():
    item=json.loads(Path('/var/lib/lampos-update/state.json').read_text())['installed']
    return {k:item[k] for k in ('sequence','commit')}
def show(name):
    keys=('LoadState','ActiveState','MainPID','FragmentPath','SourcePath','DropInPaths',
          'Transient','NeedDaemonReload')
    reply=subprocess.run(['systemctl','show',name+'.service',*['--property='+k for k in keys]],
                         capture_output=True,text=True,timeout=25)
    result=dict(line.split('=',1) for line in reply.stdout.splitlines() if '=' in line)
    if name=='lamp-world' and result.get('LoadState')=='not-found':
        result={**dict.fromkeys(keys,''),'LoadState':'not-found','ActiveState':'inactive','MainPID':'0',
                'Transient':'no','NeedDaemonReload':'no',**result}
    elif reply.returncode: raise RuntimeError('unit query failed')
    if set(result)!=set(keys): raise RuntimeError('unit properties missing')
    return result
def in_run(path):
    return path.startswith('/run/') or os.path.realpath(path).startswith('/run/')
def own_path(name):
    return ROOT/(name+'.service.d')/TAG
def disk_runtime(name):
    paths=set()
    for root in (ROOT,Path('/run/systemd/system.control')):
        direct=root/(name+'.service')
        if os.path.lexists(direct): paths.add(str(direct))
        for directory in (root/(name+'.service.d'),root/'lamp-.service.d',root/'service.d'):
            if directory.is_symlink(): paths.add(str(directory))
            if directory.exists(): paths.update(str(p) for p in directory.glob('*.conf'))
    return paths
def installed_path(name):
    return '/opt/lampOS/'+name.removeprefix('lamp-')+'/current/'+name
def executable(text):
    # Parse just Service/ExecStart, preserving its systemd quoting, variables and
    # credential specifiers. Unknown/ambiguous syntax fails before mutation.
    section=''; commands=[]; pending=''
    for line in text.splitlines():
        stripped=line.strip()
        if not stripped or stripped.startswith(('#',';')): continue
        if stripped.endswith('\\'):
            pending+=stripped[:-1]+' '; continue
        line=pending+stripped; pending=''
        if line.startswith('['): section=line; continue
        key,separator,value=line.partition('=')
        if section=='[Service]' and separator and key.strip()=='ExecStart':
            value=value.lstrip()
            if value: commands.append(value)
            else: commands=[]
    if pending or len(commands)!=1: raise RuntimeError('unsupported ExecStart')
    command=commands[0]
    head=command.split(None,1)[0]
    if not head.startswith('/opt/lampOS/') or os.path.realpath(head)!=os.path.realpath(installed_path('lamp-voice')):
        raise RuntimeError('voice ExecStart not installed')
    return staged+command[len(head):]
def process(name,unit):
    pid=int(unit['MainPID'])
    item={'pid':pid,'active':unit['ActiveState']=='active','source':'none','sha256':None,
          'starttime':None,'flags':{k:'unset' for k in FLAGS}}
    if pid:
        proc=Path('/proc')/str(pid)
        # stat's comm may contain spaces or parentheses; starttime is field 22.
        item['starttime']=int((proc/'stat').read_text().rsplit(')',1)[1].split()[19])
        target=os.readlink(proc/'exe')
        item['source']=('candidate' if target==staged else
                        'installed' if target==os.path.realpath(installed_path(name)) else 'other')
        item['sha256']=sha(proc/'exe')
        env=(proc/'environ').read_bytes().split(b'\0')
        for key in FLAGS:
            values=[v.split(b'=',1)[1] for v in env if v.startswith(key.encode()+b'=')]
            item['flags'][key]=('unset' if not values else
                                values[0].decode() if len(values)==1 and values[0] in (b'on',b'off',b'policy') else 'other')
    return item
def snapshot(cleanup=False):
    result={'installed':None if cleanup else installed(),'installed_sha256':{},'running':{},'units':{},
            'foreign_runtime':False,'own':{},'expected_own':{},'staged_sha256':None,'staged_arm64':False}
    contents={}; first={}; baseline_text={}; disk_seen={}; config_files={}; own_files={}
    for name in NAMES:
        unit=show(name); first[name]=unit
        paths=unit['DropInPaths'].split()
        fragment=unit['FragmentPath']
        runtime=[p for p in [fragment,unit['SourcePath'],*paths] if p and in_run(p)]
        # Include pending/unloaded unit overrides and shared service drop-ins.
        disk_seen[name]=disk_runtime(name)
        runtime.extend(disk_seen[name])
        ours=str(own_path(name)) if name in own_names else None
        for path in set(runtime):
            if path!=ours: result['foreign_runtime']=True
        if unit['Transient']!='no': result['foreign_runtime']=True
        own=own_path(name)
        if name in own_names and os.path.lexists(own):
            data=own.read_bytes() if own.is_file() and not own.is_symlink() else b''
            owned=data.startswith(marker.encode())
            own_files[str(own)]=data
            result['own'][name]={'owned':owned,'sha256':hashlib.sha256(data).hexdigest()}
            if not owned: result['foreign_runtime']=True
        if cleanup: continue
        installed_unit=(unit['LoadState']=='loaded' and bool(fragment) and not in_run(fragment)
                        and fragment.startswith(('/etc/systemd/system/','/usr/lib/systemd/system/','/lib/systemd/system/')))
        texts=[]
        if installed_unit:
            for path in [fragment,*paths]:
                if path==ours: continue
                if in_run(path): continue
                config_files[path]=Path(path).read_text()
                texts.append(config_files[path])
        text='\n'.join(texts); baseline_text[name]=text
        result['units'][name]={'installed':installed_unit,'reload_needed':unit['NeedDaemonReload']!='no',
                               'config_sha256':hashlib.sha256(text.encode()).hexdigest()}
        path=installed_path(name)
        result['installed_sha256'][name]=sha(path) if os.path.isfile(path) else None
        result['running'][name]=process(name,unit)
    if cleanup: return result,contents
    # Unsupported voice units can still be inspected/restored, but not armed.
    try:
        voice_exec=executable(baseline_text['lamp-voice'])
        voice_flags={k:v for k,v in candidate['switches'].items() if k!='LAMP_WORLD'}
        contents['lamp-voice']=marker+'[Service]\nExecStart=\nExecStart='+voice_exec+'\n'
        contents['lamp-voice']+=''.join('Environment='+k+'='+v+'\n' for k,v in sorted(voice_flags.items()))
        if world: contents['lamp-world']=marker+'[Service]\nEnvironment=LAMP_WORLD=on\n'
        result['expected_own']={n:hashlib.sha256(v.encode()).hexdigest() for n,v in contents.items()}
    except Exception:
        pass
    if os.path.isfile(staged):
        # No symlinked candidate or parent: /proc must name this fixed file.
        if os.path.realpath(staged)==staged and os.access(staged,os.X_OK):
            with open(staged,'rb') as f: header=f.read(64)
            result['staged_arm64']=(len(header)==64 and header[:7]==b'\x7fELF\x02\x01\x01'
                                    and int.from_bytes(header[18:20],'little')==183
                                    and int.from_bytes(header[16:18],'little') in (2,3))
            result['staged_sha256']=sha(staged)
    for name in NAMES:
        after=show(name)
        if (after!=first[name] or process(name,after)!=result['running'][name]
                or disk_runtime(name)!=disk_seen[name]):
            raise RuntimeError('process or unit changed during probe')
        path=installed_path(name)
        if (sha(path) if os.path.isfile(path) else None)!=result['installed_sha256'][name]:
            raise RuntimeError('installed binary changed during probe')
    if any(Path(p).read_text()!=text for p,text in config_files.items()):
        raise RuntimeError('installed unit changed during probe')
    if any(Path(p).read_bytes()!=data for p,data in own_files.items()):
        raise RuntimeError('own dropin changed during probe')
    if installed()!=result['installed']: raise RuntimeError('installed build changed during probe')
    return result,contents
def mutate():
    state,contents=snapshot(cleanup=request['action']=='restore')
    if state['foreign_runtime']: raise RuntimeError('foreign runtime override')
    if request['action']=='new':
        if state!=request['approved'] or state['own']: raise RuntimeError('preflight changed')
        if set(contents)!=set(own_names): raise RuntimeError('missing installed command')
        for name in own_names:
            path=own_path(name); path.parent.mkdir(mode=0o755,exist_ok=True)
            if path.parent.is_symlink() or not stat.S_ISDIR(path.parent.stat().st_mode):
                raise RuntimeError('unsafe dropin directory')
            # Exclusive creation is essential: never overwrite another session.
            fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o644)
            with os.fdopen(fd,'w') as f:
                f.write(contents[name]); f.flush(); os.fsync(f.fileno())
        call('systemctl','daemon-reload')
        if world: call('systemctl','restart','lamp-world.service')
        call('systemctl','restart','lamp-voice.service')
    else:
        # Do not depend on candidate bytes, receipt validity, or a healthy process
        # for cleanup. Only this session's marker authorizes unlinking its file.
        for name in own_names:
            path=own_path(name)
            if name in state['own']:
                if not state['own'][name]['owned']: raise RuntimeError('ownership lost')
                path.unlink()
        call('systemctl','daemon-reload')
        if world:
            call('systemctl','restart' if request['world_active'] else 'stop','lamp-world.service')
        call('systemctl','restart','lamp-voice.service')
try:
    if request['action']!='probe': mutate()
    result,_=snapshot()
    print(json.dumps(result))
except Exception:
    print(json.dumps({'probe_error':True}))
'''


def verify_snapshot(snapshot, candidate, arm, phase, *, initial=None, own=False,
                    require_candidate=False):
    """Pure validation; the probe contains only hashes, booleans and fixed enums."""
    evidence = {'status': 'refused', 'installed': None, 'candidate': candidate,
                'arm': arm, 'phase': phase}
    try:
        if arm not in ('baseline', 'new'):
            raise Refusal('invalid_arm')
        if not isinstance(snapshot, dict) or snapshot.get('probe_error'):
            raise Refusal('voice_arm_probe_failed')
        evidence['installed'] = build_guard.build(snapshot.get('installed'))
        if evidence['installed'] != candidate['base']:
            raise Refusal('installed_build_does_not_equal_voice_arm_base')
        if snapshot.get('foreign_runtime') is not False:
            raise Refusal('foreign_runtime_override')
        expected_names = {'lamp-voice', 'lamp-world'} if 'LAMP_WORLD' in candidate['switches'] else {'lamp-voice'}
        actual_own = snapshot.get('own')
        expected_own = snapshot.get('expected_own')
        if not isinstance(actual_own, dict) or not isinstance(expected_own, dict):
            raise Refusal('runtime_overrides_unverified')
        if own:
            if set(actual_own) != expected_names or set(expected_own) != expected_names:
                raise Refusal('voice_arm_dropins_missing')
            for name in expected_names:
                if (not isinstance(actual_own[name], dict) or actual_own[name].get('owned') is not True
                        or not build_guard.digest(expected_own[name], 64)
                        or actual_own[name].get('sha256') != expected_own[name]):
                    raise Refusal('voice_arm_dropin_changed')
        elif actual_own:
            raise Refusal('unexpected_voice_arm_dropin')
        if require_candidate or arm == 'new':
            evidence['staged_sha256'] = (snapshot.get('staged_sha256')
                                         if build_guard.digest(snapshot.get('staged_sha256'), 64) else None)
            if evidence['staged_sha256'] != candidate['sha256']['lamp-voice']:
                raise Refusal('voice_arm_staged_sha256_mismatch')
            if snapshot.get('staged_arm64') is not True:
                raise Refusal('voice_arm_artifact_not_arm64_elf')
            if set(expected_own) != expected_names:
                raise Refusal('installed_voice_execstart_unsupported')
        evidence['running'] = {}
        for name in NAMES:
            unit = snapshot.get('units', {}).get(name)
            item = snapshot.get('running', {}).get(name)
            installed_hash = snapshot.get('installed_sha256', {}).get(name)
            if (not isinstance(item, dict) or not isinstance(unit, dict)
                    or type(item.get('pid')) is not int or type(item.get('active')) is not bool
                    or not isinstance(item.get('flags'), dict)
                    or set(item['flags']) != set(FLAGS)
                    or any(v not in ('on', 'off', 'unset', 'policy', 'other') for v in item['flags'].values())):
                raise Refusal('running_binaries_unverified')
            if not build_guard.digest(unit.get('config_sha256'), 64):
                raise Refusal('installed_unit_unverified')
            if (name == 'lamp-world' and initial is not None
                    and (arm == 'baseline' or 'LAMP_WORLD' not in candidate['switches'])
                    and item['active'] != initial['running'][name]['active']):
                raise Refusal('world_baseline_state_changed')
            inactive_world = name == 'lamp-world' and item['pid'] == 0 and not item['active']
            need_world = 'LAMP_WORLD' in candidate['switches'] and (arm == 'new' or require_candidate)
            if unit.get('reload_needed') is not False:
                raise Refusal('unit_reload_pending')
            if not inactive_world or need_world:
                if unit.get('installed') is not True or not build_guard.digest(installed_hash, 64):
                    raise Refusal(name+'_installed_unit_or_binary_missing')
            if initial is not None:
                if installed_hash != initial['installed_sha256'][name] or unit != initial['units'][name]:
                    raise Refusal('installed_product_changed_during_session')
            if inactive_world and not (arm == 'new' and 'LAMP_WORLD' in candidate['switches']):
                if initial is not None and initial['running'][name]['active']:
                    raise Refusal('world_baseline_state_changed')
                if item.get('source') != 'none' or item.get('sha256') is not None:
                    raise Refusal('inactive_world_process_inconsistent')
                evidence['running'][name] = {'pid': 0, 'active': False, 'sha256': None, 'source': 'none'}
                continue
            if item['pid'] <= 0 or not item['active'] or type(item.get('starttime')) is not int:
                raise Refusal(name+'_not_running')
            want_source = 'candidate' if arm == 'new' and name == 'lamp-voice' else 'installed'
            want_hash = candidate['sha256']['lamp-voice'] if want_source == 'candidate' else installed_hash
            if item.get('source') != want_source:
                raise Refusal(name+'_running_from_wrong_source')
            if not build_guard.digest(want_hash, 64) or item.get('sha256') != want_hash:
                raise Refusal(name+'_running_sha256_mismatch')
            if name == 'lamp-world' and arm == 'baseline' and initial is not None and not initial['running'][name]['active']:
                raise Refusal('world_baseline_state_changed')
            expected_flags = dict(initial['running'][name]['flags']) if initial else dict(item['flags'])
            for key in candidate['switches']:
                target = 'lamp-world' if key == 'LAMP_WORLD' else 'lamp-voice'
                if name != target:
                    continue
                if arm == 'new':
                    expected_flags[key] = 'on'
                elif expected_flags[key] not in ('unset', 'off'):
                    raise Refusal('baseline_candidate_switch_enabled')
            if item['flags'] != expected_flags:
                raise Refusal(name+'_process_switches_mismatch')
            evidence['running'][name] = {k: item[k] for k in ('pid', 'active', 'sha256', 'source', 'flags')}
        evidence['status'] = 'verified'
        return evidence
    except (AttributeError, KeyError, TypeError, ValueError):
        error = Refusal('invalid_voice_arm_snapshot')
    except Refusal as caught:
        error = caught
    evidence['reason'] = error.reason
    error.evidence = evidence
    raise error


class Session:
    def __init__(self, receipt_path, *, repo=REPO):
        self.path = Path(receipt_path)
        self._candidate = None
        self._initial = None
        self._snapshot = None
        self._current = 'baseline'
        self._may_own = False
        self._token = secrets.token_hex(16)
        try:
            data = self.path.read_bytes()
            self._candidate = receipt(json.loads(data, object_pairs_hook=_unique_keys))
            ancestry(self._candidate, repo)
            self._receipt_hash = hashlib.sha256(data).hexdigest()
        except Refusal as error:
            self._refuse(error.reason, 'baseline', 'load_receipt')
        except (OSError, ValueError, subprocess.SubprocessError):
            self._refuse('voice_arm_receipt_unavailable', 'baseline', 'load_receipt')

    @property
    def candidate(self):
        return copy.deepcopy(self._candidate)

    def _refuse(self, reason, arm, phase):
        raise Refusal(reason, {'status': 'refused', 'installed': None, 'candidate': self.candidate,
                               'arm': arm, 'phase': phase, 'reason': reason}) from None

    def _check_receipt(self, arm, phase):
        try:
            same = hashlib.sha256(self.path.read_bytes()).hexdigest() == self._receipt_hash
        except OSError:
            same = False
        if not same:
            self._refuse('voice_arm_receipt_changed_during_session', arm, phase)

    def _remote(self, action, *, approved=None):
        request = {'action': action, 'candidate': self.candidate, 'token': self._token,
                   'approved': approved,
                   'world_active': self._initial['running']['lamp-world']['active'] if self._initial else False}
        payload = 'request = '+repr(request)+'\n'+REMOTE
        try:
            result = subprocess.run(runner.SSH+['sudo -n python3 -'], input=payload,
                                    capture_output=True, text=True, timeout=180, check=True)
            value = json.loads(result.stdout)
            if not isinstance(value, dict) or value.get('probe_error'):
                raise ValueError('remote operation failed')
            return value
        except (OSError, ValueError, subprocess.SubprocessError):
            self._refuse('voice_arm_remote_failed', 'baseline' if action == 'restore' else self._current,
                         'transition' if action != 'probe' else 'probe')

    def verify(self, arm, phase):
        if phase != 'after_restore':
            self._check_receipt(arm, phase)
        if arm not in ('baseline', 'new'):
            self._refuse('invalid_arm', arm, phase)
        observed_arm = self._current if phase == 'before_transition' else arm
        try:
            state = self._remote('probe')
            evidence = verify_snapshot(state, self.candidate, observed_arm, phase,
                                       initial=self._initial, own=observed_arm == 'new',
                                       require_candidate=arm == 'new')
        except Refusal as error:
            error.evidence.update(arm=arm, phase=phase, observed_arm=observed_arm)
            raise
        evidence['arm'] = arm
        evidence['observed_arm'] = observed_arm
        try:
            self._check_receipt(arm, phase)
        except Refusal as error:
            error.evidence = {**evidence, 'status': 'refused', 'reason': error.reason,
                              'baseline_verified': observed_arm == 'baseline'}
            raise
        if self._initial is None:
            if observed_arm != 'baseline':
                self._refuse('plain_baseline_not_established', arm, phase)
            self._initial = copy.deepcopy(state)
        self._snapshot = state
        return evidence

    def transition(self, arm):
        if arm not in ('baseline', 'new'):
            self._refuse('invalid_arm', arm, 'transition')
        if arm == 'baseline' and self._may_own:
            # Cleanup remains possible after receipt/candidate drift or a failed
            # apply. Remote ownership and foreign-override checks still apply.
            self._remote('restore')
            self._current = 'baseline'
            self._may_own = False
            return self.verify('baseline', 'after_restore')
        self.verify(arm, 'before_transition')
        if arm == self._current:
            return self.verify(arm, 'after_transition')
        self._may_own = True  # Set before SSH: a timeout may follow partial writes.
        self._remote('new', approved=self._snapshot)
        self._current = 'new'
        return self.verify('new', 'after_transition')
