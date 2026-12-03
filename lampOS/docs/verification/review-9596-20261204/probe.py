from pathlib import Path
import os,re,selectors,signal,subprocess,sys,time
import lamp
root=Path('/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/review-9596/lampOS/dev')
out=Path('/private/tmp/fourth-9596')
children=[]
def start(args,**kwargs):
    p=subprocess.Popen(args,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,**kwargs);children.append(p);return p

def line(p,timeout=10):
    poll=selectors.DefaultSelector();poll.register(p.stdout,selectors.EVENT_READ)
    try:
        assert poll.select(timeout),'no line in time'
        return p.stdout.readline().strip()
    finally:poll.close()

sim=start([sys.executable,'-m','lamp','sim'])
try:
    first=line(sim);assert first.startswith('export LAMP=')
    at=first.split('=',1)[1]
    env={**os.environ,'LAMP':at,'PATH':str(Path(sys.executable).parent)+':'+os.environ['PATH'],'PYTHONUNBUFFERED':'1'}
    card=(root/'showcase/clap-light/README.md').read_text()
    code=re.search(r'## The code\n\n```python\n(.*?)```',card,re.S).group(1)
    (out/'main.py').write_text(code)
    blocks=re.findall(r'```sh\n(.*?)```',card,re.S)
    assert blocks[0].strip()=='python main.py'
    program=start(['/bin/sh','-c','exec '+blocks[0].strip()],env=env,cwd=out)
    first=line(program);assert first=='this lamp has no ears/level: it hears loud claps and knocks only',first
    print('Saved code startup:',first,flush=True)
    sent=subprocess.run(['/bin/sh','-c',blocks[1]],env=env,text=True,capture_output=True,timeout=10)
    assert sent.returncode==0,(sent.stdout,sent.stderr)
    result=line(program,6);assert result=='light off',result
    print('Exact two-clap shell block:',result,flush=True)
    program.send_signal(signal.SIGINT);program.wait(5);assert program.returncode==0
    with lamp.connect(at) as desk:
        assert 'room/stood_up' in {row['topic'] for row in desk.topics()}
        assert desk.latest('light/state')['on'] is True
        text='A little break can make the next hour feel easier.'
        for n in range(2):
            before=time.monotonic();reply=desk.say(text);elapsed=time.monotonic()-before
            expected=1+.06*len(text)
            assert reply['outcome']=='spoken' and expected-.1<=elapsed<=expected+1,(reply,elapsed)
            print(f'Say {n+1}: {len(text)} characters, expected {expected:.2f}s, measured {elapsed:.3f}s',flush=True)
    gesture=start([sys.executable,str(root/'examples/new_gesture.py')],env=env,cwd=out)
    said,_=gesture.communicate(timeout=15);assert gesture.returncode==0,said
    print('Gesture kept existing LAMP:',said.strip(),flush=True)
finally:
    for p in reversed(children):
        if p.poll() is None:p.terminate()
        try:p.wait(8)
        except subprocess.TimeoutExpired:p.kill();p.wait(5)
    print('Only owned PIDs stopped',flush=True)
