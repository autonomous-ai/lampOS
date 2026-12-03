import os,signal,subprocess,tempfile,time,pathlib,select,json
BOOT="import os, runpy, signal, sys\napp, lib, entry = sys.argv[1:4]\nif os.getpid() == 1:\n    child = os.fork()\n    if child:\n        def forward(sig, frame):\n            try:\n                os.kill(child, sig)\n            except ProcessLookupError:\n                pass\n        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT, signal.SIGUSR1, signal.SIGUSR2):\n            signal.signal(sig, forward)\n        while True:\n            pid, status = os.wait()\n            if pid == child:\n                code = os.waitstatus_to_exitcode(status)\n                os._exit(code if code >= 0 else 128 - code)\nsys.argv = [entry]\nsys.path[:0] = [app, lib]\nrunpy.run_path(entry, run_name='__main__')\n"
flags=['--map-current-user','--mount','--pid','--fork','--kill-child','--mount-proc','--propagation','private']
print('unshare',subprocess.run(['unshare','--version'],capture_output=True,text=True).stdout.strip(),flush=True)
for attempt in range(10):
 with tempfile.TemporaryDirectory() as d:
  pathlib.Path(d,'main.py').write_text('import os,signal,time\nsignal.signal(signal.SIGTERM,signal.SIG_DFL)\nprint("ready",os.getpid(),flush=True)\nwhile True: time.sleep(.1)\n')
  p=subprocess.Popen(['unshare',*flags,'--','python3','-I','-u','-c',BOOT,d,d,'main.py'],cwd=d,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,preexec_fn=os.setpgrp)
  try:
   ready=select.select([p.stdout],[],[],5)[0]
   line=p.stdout.readline().strip() if ready else 'timeout'
   if not line.startswith('ready'):
    print('start failed',p.poll(),line,p.stderr.read(),flush=True);raise SystemExit(1)
   began=time.monotonic();os.killpg(p.pid,signal.SIGTERM)
   while time.monotonic()-began<2:
    p.poll()
    try:os.killpg(p.pid,0)
    except ProcessLookupError:break
    time.sleep(.02)
   elapsed=time.monotonic()-began
   remaining=[]
   for f in pathlib.Path('/proc').glob('[0-9]*/stat'):
    try:
     stat=f.read_text();fields=stat[stat.rfind(')')+1:].split()
     if int(fields[2])==p.pid:remaining.append({'pid':f.parent.name,'state':fields[0],'ppid':fields[1]})
    except (OSError,ValueError):pass
   print(json.dumps({'attempt':attempt,'ms':round(elapsed*1000,2),'status':p.poll(),'group':remaining}),flush=True)
   assert elapsed < 1.5 and p.returncode == 143 and not remaining
  finally:
   try:os.killpg(p.pid,signal.SIGKILL)
   except ProcessLookupError:pass
   p.wait(timeout=5)
