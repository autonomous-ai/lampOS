#!/usr/bin/env python3
"""Inside the virtual-lamp container started with LAMP_PHONON=on and no key: the stand-in voice says a line and the page's audio socket gets it.
usage (from outside): docker exec NAME python3 - < container_check.py"""
import json, os, socket, struct, subprocess, sys, threading, time
def out(*a): print(*a, flush=True)
def one(pattern, wait=600):
    """The first file named like `pattern` (a file name, e.g. say.sock) under /home/lamp/run, hidden folders too."""
    name = pattern.rsplit("/", 1)[-1]; end = time.time() + wait
    while time.time() < end:
        for root, _, files in os.walk("/home/lamp/run"):
            if name in files and "kit-run" not in root: return os.path.join(root, name)
        time.sleep(1)
    sys.exit("no " + name)
t0 = time.time()
psock = one("/home/lamp/run/**/phonon/phonon.sock")
out("phonon socket is up")
D = os.path.dirname(one("/home/lamp/run/**/say.sock")); page_path = one("/home/lamp/run/**/page-audio.sock")
time.sleep(5)  # let the robot settle
pid = [int(d) for d in os.listdir("/proc") if d.isdigit() and open(f"/proc/{d}/comm").read().strip() == "lamp-phonon"][0]
def status(key): return [int(l.split()[1]) for l in open(f"/proc/{pid}/status") if l.startswith(key)][0]
page = socket.socket(socket.AF_UNIX); page.connect(page_path)
blocks = []
def read_page():
    def exact(n):
        d = b""
        while len(d) < n:
            r = page.recv(n - len(d))
            if not r: raise EOFError
            d += r
        return d
    try:
        while True:
            hd = exact(5); p = exact(struct.unpack("<I", hd[1:])[0])
            if hd[0] == 2: blocks.append((time.time(), len(p), any(p)))
    except Exception: pass
threading.Thread(target=read_page, daemon=True).start()
time.sleep(0.5)
for label, text in (("short", "Hello from a robot with no key."), ("long", "Hello there, I am the robot, and I can talk with you with no key at all, and no cloud.")):
    blocks.clear()
    sy = socket.socket(socket.AF_UNIX); sy.connect(D + "/say.sock"); sy.settimeout(40)
    s = time.time(); sy.sendall((json.dumps({"text": text, "exact": True}) + "\n").encode())
    reply = b""
    while b"outcome" not in reply:
        r = sy.recv(4096)
        if not r: break
        reply += r
    done = time.time() - s; time.sleep(0.5)
    loud = [t for t, n, nz in blocks if nz]
    out(f"{label} line via the stand-in voice: say finished after {done:.2f} s; page got {len(blocks)} blocks, {len(loud)} non-silent = {sum(n for t,n,nz in blocks if nz)/2/24000:.2f} s of speech, first sound {loud and round(loud[0]-s,3)} s after the ask, last {loud and round(loud[-1]-s,2)} s; last reply line {reply.decode().strip().splitlines()[-1]}")
out(f"lamp-phonon RSS {status('VmRSS')} kB, peak {status('VmHWM')} kB (limit 614400 kB)")
