import os,re,sys,subprocess,json,hashlib
from pathlib import Path as P
os.umask(0o077)
here=P(__file__).resolve().parent
def held():
    assert subprocess.check_output([P.home()/'lamp-tools/dbda-lock.sh','status'],timeout=10).startswith(b'HELD: baseline\tstop10456 1214\t')
def validate(v):
    assert set(v)=={'counts','keys','instance'}
    c=v['counts']
    assert set(c)==set('cards made installed enabled tools named cap18 trigger task run either'.split()) and all(type(n)==int and n>=0 for n in c.values())
    assert all(re.fullmatch('[a-f0-9]{64}',x) for x in v['keys']+[v['instance']])
    assert v['keys']==sorted(set(v['keys'])) and len(v['keys'])==c['made']
if __name__=='__main__':
    if not __debug__:sys.exit(7)
    name=sys.argv[1]
    assert name in ('before','after')
    manifest=here/'SHA256SUMS'
    assert hashlib.sha256(manifest.read_bytes()).hexdigest()==os.environ['STOP_SHA']
    for line in manifest.read_text().splitlines():
        h,n=line.split('  ')
        assert hashlib.sha256((here/n).read_bytes()).hexdigest()==h
    held()
    p=subprocess.run(['ssh','-T','-oBatchMode=yes','-oStrictHostKeyChecking=yes','-oConnectTimeout=8',os.environ['LAMP_SSH'],'sudo -n python3.11 -IB -'],capture_output=True,input=(here/'inventory.py').read_bytes(),timeout=25)
    held()
    assert p.returncode==0 and not p.stderr
    v=json.loads(p.stdout)
    validate(v)
    with open(name+'.json','x') as f:json.dump(v,f)
    print(v['counts'])
    if name=='after':
        assert json.loads(P('before.json').read_bytes())==v
        print('same made IDs, counts and voice instance')
