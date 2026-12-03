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
import lamp
try:
    sim, out=start([str(bin_dir/'lm'),'sim'])
    until(lambda:any('export LAMP=' in line for line in out),out)
    addr=re.search(r'export LAMP=(\S+)', ''.join(out)).group(1)
    env=dict(os.environ,LAMP=addr,PYTHONUNBUFFERED="1")
    connection=lamp.connect(addr)
    def pub(topic, value):
        lamp.publish(topic,value,latest=topic == "room/presence")
        lamp.flush()
    hello, lines=start([sys.executable,'lampOS/dev/showcase/hello-nod/main.py'],env)
    threading.Event().wait(1)
    pub('room/presence',{'someone':False,'nobody_s':90})
    threading.Event().wait(.3)
    pub('room/presence',{'someone':True,'nobody_s':0,'by':'face'})
    until(lambda:any('welcome back' in line for line in lines),lines,15)
    print('hello-nod: simulator absence then face return gives welcome',flush=True)
    stop(hello)
    focus, lines=start([sys.executable,'lampOS/dev/showcase/focus-buddy/main.py'],env)
    until(lambda:any('away' in line or 'settling' in line for line in lines),lines)
    pub('focus/start',{'minutes':.1})
    until(lambda:any('break time' in line for line in lines),lines,25)
    pub('room/presence',{'someone':False})
    until(lambda:any('on break' in line for line in lines),lines,140)
    pub('room/presence',{'someone':True})
    until(lambda:any('back_from_break=True' in line for line in lines),lines,20)
    print('focus-buddy: six-second round, two-minute absence, one retained return starts next round',flush=True)
    stop(focus)
finally:
    lamp.close()
    for p,t in reversed(children):
        stop(p); t.join(2)
