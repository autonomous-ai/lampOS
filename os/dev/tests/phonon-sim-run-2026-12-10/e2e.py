#!/usr/bin/env python3
"""Real-model check of Phonon in the virtual lamp (x86, no key).
usage: e2e.py WORKDIR RELEASE_DIR PHONON_RS
Fresh state dir -> first-run model fetch checked against the pins -> direct lines (the stand-in voice and the page are checked inside the container by container_check.py)."""
import hashlib, json, os, re, socket, struct, subprocess, sys, time
B, T, RS = sys.argv[1:4]
src = open(RS).read()
def out(*a):
    print(*a, flush=True)
def rss(pid, key):
    return [int(l.split()[1]) for l in open(f"/proc/{pid}/status") if l.startswith(key)][0]
cred = f"{B}/cred"; os.makedirs(cred, exist_ok=True)
open(f"{cred}/own_phonon.voice", "w").write("Freya\n"); os.chmod(f"{cred}/own_phonon.voice", 0o600)
sock = f"{B}/p.sock"; state = f"{B}/state"; os.makedirs(state, mode=0o700, exist_ok=True)
env = dict(os.environ, CREDENTIALS_DIRECTORY=cred, LAMP_PHONON_THREADS="1", LAMP_PHONON_PIN="all")
ph = subprocess.Popen([f"{T}/lamp-phonon", "serve", "--socket", sock, "--state", state], env=env,
                      stdout=subprocess.DEVNULL, stderr=open(f"{B}/phonon.log", "w"))
t0 = time.time()
while not os.path.exists(sock) and time.time() - t0 < 300 and ph.poll() is None:
    time.sleep(0.5)
out(f"1 first run: socket up after {time.time()-t0:.1f} s with an empty state dir (model fetch included), alive={ph.poll() is None}")
# fetched files against the pins in lamp_msgs::phonon
mdir = f"{state}/phonon-31m-en"
for name in ("config.json", "tokenizer.json", "model.q8.gguf"):
    p = f"{mdir}/{name}"; data = open(p, "rb").read()
    m = re.search(r'name:\s*"%s",\s*source:\s*"[^"]*",\s*size:\s*([\d_]+),\s*sha256:\s*"([0-9a-f]{64})"' % re.escape(name), src, re.S)
    size = int(m.group(1).replace("_", "")); sha = m.group(2)
    ok = len(data) == size and hashlib.sha256(data).hexdigest() == sha
    out(f"1 fetched {name}: {len(data)} bytes (pin {size}), sha256 {hashlib.sha256(data).hexdigest()[:16]}... {'matches' if ok else 'DIFFERS from'} the pin")
for line in open(f"{B}/phonon.log"):
    out("  phonon.log:", line.rstrip()[:160])
# 2 direct: first sound and real-time factor for short and longer lines
def ask(text):
    c = socket.socket(socket.AF_UNIX); c.connect(sock); s = time.time()
    c.sendall((json.dumps({"say": text, "voice": "Freya"}) + "\n").encode())
    first = None; n = 0
    while True:
        v = struct.unpack("<I", c.recv(4, socket.MSG_WAITALL))[0]
        if v == 0: break
        if v == 0xFFFFFFFF: return None
        d = b""
        while len(d) < v * 2: d += c.recv(v * 2 - len(d))
        first = first or time.time() - s; n += v
    return first, n / 24000, time.time() - s
for label, text in (("short", "Hello from a robot with no key."), ("long", "Hello there, I am the robot, and I can talk with you with no key at all, and no cloud.")):
    for rep in (1, 2, 3):
        r = ask(text)
        out(f"2 direct {label} line try {rep}: first sound {r[0]*1000:.0f} ms, {r[1]:.2f} s of speech in {r[2]:.2f} s (real-time factor {r[2]/r[1]:.2f})")
out(f"2 phonon RSS now {rss(ph.pid,'VmRSS')} kB, peak (VmHWM) {rss(ph.pid,'VmHWM')} kB; the robot's MemoryMax=600M is 614400 kB")
ph.terminate(); time.sleep(1)
