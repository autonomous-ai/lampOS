from pathlib import Path
import importlib.metadata, json, os, selectors, signal, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import lamp

root = Path('/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kit-ideas-sim/lampOS/dev')
out = Path('/private/tmp/fourth-kit-recovery/ideas-sim')
print('Released wheel:', importlib.metadata.version('lampos-kit'), lamp.__file__, flush=True)
assert importlib.metadata.version('lampos-kit') == '0.1.51'
children=[]
api=None

def line(process, timeout=10):
    ready=selectors.DefaultSelector(); ready.register(process.stdout, selectors.EVENT_READ)
    try:
        assert ready.select(timeout), 'no stdout in time'
        return process.stdout.readline().strip()
    finally: ready.close()

def start(args, **kwargs):
    p=subprocess.Popen([sys.executable,*args],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,**kwargs)
    children.append(p);return p

sim=start(['-m','lamp','sim'])
try:
    first=line(sim); assert first.startswith('export LAMP='),first
    at=first.split('=',1)[1];env={**os.environ,'LAMP':at,'PYTHONUNBUFFERED':'1'}
    def run(*args, timeout=35):
        p=start(list(args),env=env)
        output,_=p.communicate(timeout=timeout)
        print('$ python',' '.join(args),'\n'+output,flush=True)
        assert p.returncode==0,p.returncode
        return output
    with lamp.connect(at) as desk:
        topics={x['topic'] for x in desk.topics()};services=set(desk.services())
        print('TOPICS:',json.dumps(sorted(topics)),flush=True)
        print('SERVICES:',json.dumps(sorted(services)),flush=True)
        missing={'ears/level','humans/faces/tracked','body/hand','room/activity','controls/pet','camera/jpeg'}
        assert not topics & missing,topics & missing
        assert not any(name.startswith('skills/') for name in services)
        for topic in sorted(missing):
            try: desk.subscribe(topic,lambda m: None,timeout=.15)
            except lamp.UnknownTopic: print('Unavailable input:',topic,flush=True)
            else: raise AssertionError(topic)
        assert {'ears/sudden','room/presence','room/stood_up','body/gesture'}<=topics
        assert {'body/mood','voice/say','think/fast','think/slow','apps/deploy'}<=services
        run(str(root/'examples/new_gesture.py'))
        print('IDEA 12: linked custom move completes',flush=True)
        wrapper = out/'see_you_ready.py'
        wrapper.write_text("import lamp, runpy\noriginal=lamp.listen\ndef listen(*args,**kwargs):\n    result=original(*args,**kwargs)\n    print('subscribed',flush=True)\n    return result\nlamp.listen=listen\nrunpy.run_path("+repr(str(root/'showcase/see-you/main.py'))+",run_name='__main__')\n")
        departure=start([str(wrapper)],env=env)
        assert line(departure)=='subscribed'
        desk.publish('room/stood_up',{'sitting_s':3000,'side':'left'});desk.flush()
        said=line(departure,15);print('Departure starter:',said,flush=True)
        assert 'Time for a short walk.' in said and "'outcome': 'spoken'" in said,said
        departure.send_signal(signal.SIGINT);departure.wait(8);assert departure.returncode==0
        print('IDEA 14: real event path in See you runs on .51; no --now bypass',flush=True)
        clap=start([str(root/'showcase/clap-light/main.py')],env=env)
        ready=line(clap,10);print('Clap starter:',ready,flush=True)
        assert 'no ears/level' in ready
        before=desk.latest('light/state')['on']
        for n in range(2):
            desk.publish('ears/sudden',{'short':True,'peak_db':-20,'floor_db':-60});desk.flush()
            if n==0: time.sleep(.35)
        result=line(clap,5);print('Clap starter:',result,flush=True)
        assert result=='light '+('off' if before else 'on'),result
        clap.send_signal(signal.SIGINT);clap.wait(5);assert clap.returncode==0
        text=desk.think_fast('Ask a true-or-false question.');assert text=='Time for a short walk.'
        with desk.light('purple',3) as glow:
            assert glow.shown is True
            assert desk.say(text)['outcome']=='spoken'
            assert desk.gesture('nod')['state']=='over'
            assert desk.gesture('headshake')['state']=='over'
        print('IDEAS 15/16: double-knock starter, fixed fast text, light/say/nod/headshake pass; no real trivia generation',flush=True)
        with desk.listen('room/presence',timeout=3) as presence:
            desk.publish('room/presence',{'someone':True,'nobody_s':0,'by':'face'},latest=True);desk.flush()
            assert next(presence)['someone'] is True
        answer=run(str(root/'showcase/plan-evening/main.py'),"Give me tomorrow's weather in one sentence")
        assert 'Sunny tomorrow, 24 C.' in answer and "'outcome': 'spoken'" in answer
        with desk.light('yellow',3) as glow: assert glow.shown is True
        print('IDEA 17: presence and linked slow/weather flow pass; weather answer is made up',flush=True)
        class API(BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers()
                self.wfile.write(json.dumps({'passed':self.path=='/pass'}).encode())
            def log_message(self,*args):pass
        api=ThreadingHTTPServer(('127.0.0.1',0),API)
        threading.Thread(target=api.serve_forever,daemon=True).start()
        program=out/'build_light.py'
        program.write_text('''import json, urllib.request\nimport lamp\nwith lamp.connect():\n    for state in ("fail", "pass"):\n        with urllib.request.urlopen("http://127.0.0.1:PORT/" + state, timeout=3) as response:\n            passed = json.load(response)["passed"]\n        with lamp.light("green" if passed else "red", 3) as glow:\n            assert glow.shown is True\n            result = lamp.move([[0,0,0,0,0],[3,0,5 if passed else -5,0,0],[0,0,0,0,0]],step_ms=800,name="build-light")\n            assert result["state"] == "over"\n            print(state, "shown", flush=True)\n'''.replace('PORT',str(api.server_port)))
        deployed=desk.deploy(program);print('Deployed build probe:',deployed['started']['state'],flush=True)
        with desk.logs('build-light',follow=True,timeout=15) as logs:
            seen=[]
            for item in logs:
                print('Build probe:',item['line'],flush=True);seen.append(item['line'])
                if 'pass shown' in item['line']:break
        assert 'fail shown' in seen and 'pass shown' in seen,seen
        desk.call('apps/stop',{'name':'build-light'});desk.call('apps/remove',{'name':'build-light'})
        print('IDEA 18: deployed stdlib urllib probe handles fail/pass HTTP responses with red/green and moves',flush=True)
finally:
    if api:api.shutdown();api.server_close()
    for p in reversed(children):
        if p.poll() is None:p.terminate()
        try:p.wait(8)
        except subprocess.TimeoutExpired:p.kill();p.wait(5)
    print('Only owned child PIDs stopped',flush=True)
