"""Numeric candidate inventory only. No tool, package, journal or identity content returned."""
from pathlib import Path
import json,tomllib,hashlib,subprocess
def inventory(root):
    keys=[]
    counts=dict(cards=0,made=0,installed=0,enabled=0,tools=0,named=0,cap18=0,trigger=0,task=0,run=0,either=0)
    assert root.is_dir() and not root.is_symlink()
    for d in root.iterdir():
        if d.name.startswith('.') or not d.is_dir():continue
        assert not d.is_symlink()
        card=d/'SKILL.md'
        if not card.exists():continue
        assert card.is_file() and not card.is_symlink()
        counts['cards']+=1
        text=card.read_text()
        if not text.startswith('---\n') or 'made: here' not in [x.strip() for x in text[4:].split('\n---',1)[0].splitlines()]:continue
        counts['made']+=1
        keys.append(hashlib.sha256(d.name.encode()).hexdigest())
        meta=d/'.package.json'
        if not meta.exists():continue
        assert not meta.is_symlink() and meta.is_file()
        if json.loads(meta.read_bytes()).get('from_store',False):continue
        cfg=d/'skill.toml'
        assert cfg.is_file() and not cfg.is_symlink()
        v=tomllib.loads(cfg.read_text())
        if v.get('kind','installable')!='installable':continue
        counts['installed']+=1
        if not v.get('enabled',True):continue
        counts['enabled']+=1
        steps=v.get('do',[])
        assert isinstance(steps,list) and all(isinstance(x,dict) for x in steps)
        task=any('task' in step for step in steps)
        run=any('run' in step for step in steps)
        counts['trigger']+=int(bool(v.get('trigger')))
        counts['task']+=int(task)
        counts['run']+=int(run)
        counts['either']+=int(task or run)
        if not v.get('tool'):continue
        counts['tools']+=1
        if v.get('asks'):counts['named']+=1
        if v.get('most_a_day',0)>=18:counts['cap18']+=1
    return dict(counts=counts,keys=sorted(keys))
if __name__=='__main__':
    assert Path('/run/lampos-test-lock/owner').read_text().split('\t')[:2]==['baseline','stop10456 1214']
    state=json.loads(Path('/var/lib/lampos-update/state.json').read_bytes())['installed']
    assert state['sequence']==20508 and state['commit']=='5a98947e21b2153dea2755570707ef2003799cf8'
    def show(k):
        return subprocess.check_output(['systemctl','show','lamp-voice','-p',k,'--value'],timeout=4).decode().strip()
    inv=show('InvocationID')
    pid=int(show('MainPID'))
    assert pid>1 and show('ActiveState')=='active'
    proc=Path('/proc')/str(pid)
    with (proc/'exe').open('rb') as f:
        assert hashlib.file_digest(f,'sha256').hexdigest()=='84cbbed7f4ed5e4a1c52372fca12ef33a1e1ce379e66c2664d1c6d3ef3e33dfc'
    assert b'LAMP_VOICE_ROUTE=second' in (proc/'environ').read_bytes().split(b'\0')
    result=inventory(Path('/var/lib/lampOS/skills'))
    assert show('InvocationID')==inv
    result['instance']=hashlib.sha256(Path('/proc/sys/kernel/random/boot_id').read_bytes()+inv.encode()).hexdigest()
    print(json.dumps(result))
