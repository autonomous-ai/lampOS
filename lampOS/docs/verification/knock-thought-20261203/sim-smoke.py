import os, re, signal, subprocess, sys, threading, time
from pathlib import Path
bin_dir=Path(sys.executable).parent
children=[]
def start(args, env=None):
    p=subprocess.Popen(args,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    lines=[]
    t=threading.Thread(target=lambda:lines.extend(p.stdout),daemon=True)
    t.start()
    children.append((p,t))
    return p,lines
def until(check, lines, seconds=10):
    end=time.monotonic()+seconds
    while not check():
        if time.monotonic()>end: raise AssertionError(''.join(lines))
        threading.Event().wait(.02)
def stop(p):
    if p.poll() is None:
        p.send_signal(signal.SIGINT)
        try: p.wait(5)
        except subprocess.TimeoutExpired:
            p.kill(); p.wait(5)
try:
    sim, out=start([str(bin_dir/'lm'),'sim'])
    until(lambda:any('export LAMP=' in line for line in out),out)
    addr=re.search(r'export LAMP=(\S+)', ''.join(out)).group(1)
    env=dict(os.environ,LAMP=addr)
    example, lines=start([sys.executable,'lampOS/dev/examples/knock_thought.py'],env)
    until(lambda:any('Knock once' in line for line in lines),lines)
    subprocess.run([str(bin_dir/'lm'),'pub','ears/sudden','{"short":true,"peak_db":-20,"floor_db":-60}'],env=env,check=True,capture_output=True,text=True)
    until(lambda:any('ring showed it:' in line for line in lines),lines)
    print('lm sim + knock_thought + lm pub:')
    print(''.join(lines).strip())
    stop(example)
    assert example.returncode==130, example.returncode
    assert not any('Traceback' in line for line in lines)
    print('Ctrl-C: 130; only owned child PIDs stopped')
finally:
    for p,t in reversed(children):
        stop(p); t.join(2)
