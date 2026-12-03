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
    sim,out=start([str(bin_dir/'lm'),'sim'])
    until(lambda:any('export LAMP=' in line for line in out),out)
    addr=re.search(r'export LAMP=(\S+)', ''.join(out)).group(1)
    env=dict(os.environ,LAMP=addr,PYTHONUNBUFFERED='1',PATH=str(bin_dir)+os.pathsep+os.environ['PATH'])
    app,lines=start([sys.executable,'lampOS/dev/showcase/clap-light/main.py'],env)
    until(lambda:any('ears/level' in line for line in lines),lines)
    threading.Event().wait(1)
    page=Path('lampOS/dev/showcase/clap-light/README.md').read_text()
    command=next(x for x in re.findall(r'^```sh\n(.*?)^```',page,re.M|re.S) if x.startswith('for i'))
    result=subprocess.run(['sh','-c',command],env=env,capture_output=True,text=True,timeout=10)
    assert result.returncode==0,result.stderr
    until(lambda:any('light off' in line for line in lines),lines,5)
    print('Exact added shell block: PASS, light off printed')
    print(''.join(lines).strip())
finally:
    for p,t in reversed(children):
        stop(p);t.join(2)
