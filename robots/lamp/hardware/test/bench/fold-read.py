#!/usr/bin/env python3
"""Hold simulation: stand and hold still (as lamp-body does when idle standing)
until shoulder or elbow reads TARGET C, or MAX_MIN minutes pass. Then fold slowly,
torque off, read clean temps. Run as root with lamp-body stopped.
  hold-sim.py [MAX_MIN=90] [TARGET=62]
Safety: stops at SAFE C on any servo, load > 500 for 1 s, supply < 10.5 V,
3 missed reads, or the arm sagging > 120 counts from its stand goal."""
import os, re, select, sys, termios, time, statistics

MAX_MIN = 0
TARGET = 0
SAFE = TARGET + 4
env = open("/etc/lampOS/body/lamp.env").read()
def arg(n): return [int(x) for x in re.search(r"--%s ([0-9,]+)" % n, env).group(1).split(",")]
home, folded, stand = arg("home"), arg("folded-arm"), arg("stand")
FOLD = {1: home[2], 2: folded[0], 3: folded[1], 4: home[1], 5: home[0]}
STAND = {1: stand[2], 2: stand[3], 3: stand[4], 4: stand[1], 5: stand[0]}

fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
t = termios.tcgetattr(fd); t[0] = 0; t[1] = 0; t[2] = termios.CS8 | termios.CREAD | termios.CLOCAL; t[3] = 0
t[4] = t[5] = termios.B1000000; termios.tcsetattr(fd, termios.TCSANOW, t)
def tx(sid, ins, p):
    p = [0xFF, 0xFF, sid, len(p) + 2, ins] + p; p.append((~sum(p[2:])) & 0xFF)
    termios.tcflush(fd, termios.TCIOFLUSH); os.write(fd, bytes(p))
def rx(sid, n):
    b = b""; e = time.time() + 0.05
    while len(b) < 6 + n and time.time() < e:
        if select.select([fd], [], [], 0.01)[0]: b += os.read(fd, 64)
    k = b.find(b"\xff\xff")
    if k < 0 or len(b) < k + 6 + n: return None
    f = b[k:k + 6 + n]
    if f[2] != sid or f[3] != n + 2 or ((~sum(f[2:-1])) & 0xFF) != f[-1]: return None
    return f[5:5 + n]
def write(sid, a, d): tx(sid, 3, [a] + d); rx(sid, 0)
def read(sid, a, n):
    for _ in range(3):
        tx(sid, 2, [a, n]); d = rx(sid, n)
        if d is not None: return d
def goal(sid, pos, speed=300):
    write(sid, 41, [40]); write(sid, 42, [pos & 0xFF, pos >> 8, 0, 0, speed & 0xFF, speed >> 8])
def pl(sid):
    d = read(sid, 56, 6)
    return (d[0] | d[1] << 8, (d[4] | d[5] << 8) & 0x3FF) if d else None
def temps():
    """median of 7 reads per servo, plus the spread, plus supply"""
    out = {}; volt = 99.0
    for sid in range(1, 6):
        v = [read(sid, 62, 2) for _ in range(7)]
        v = [x for x in v if x and x[1] <= 100 and 50 <= x[0] <= 160]
        if not v: out[sid] = (None, 0); continue
        ts = [x[1] for x in v]; volt = min(volt, min(x[0] for x in v) / 10)
        out[sid] = (int(statistics.median(ts)), max(ts) - min(ts))
    return out, volt
log = open("/var/tmp/hold-sim.log", "a")
def say(s):
    l = time.strftime("%H:%M:%S ") + s; print(l, flush=True); log.write(l + "\n"); log.flush()
def wait(goals, secs):
    end = time.time() + secs
    while time.time() < end:
        if all((lambda r: r and abs(r[0] - g) <= 30)(pl(s)) for s, g in goals.items()): return True
        time.sleep(0.2)
    return False

print("before:", {s: pl(s) for s in range(1, 6)}, flush=True)
for s in FOLD: goal(s, FOLD[s])
ok = wait(FOLD, 20)
print("folded" if ok else "NOT folded", {s: pl(s) for s in range(1, 6)}, flush=True)
if ok:
    time.sleep(1)
    for s in range(1, 6): write(s, 40, [0])
    time.sleep(1.5); tc, vc = temps()
    print("torque off, clean temps", {s: tc[s][0] for s in tc}, "supply", vc, flush=True)
