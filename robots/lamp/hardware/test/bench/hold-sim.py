#!/usr/bin/env python3
"""Hold simulation: stand and hold still (as lamp-body does when idle standing)
until shoulder or elbow reads TARGET C, or MAX_MIN minutes pass. Then fold slowly,
torque off, read clean temps. Run as root with lamp-body stopped.
  hold-sim.py [MAX_MIN=90] [TARGET=62]
Safety: stops at SAFE C on any servo, load > 500 for 1 s, supply < 10.5 V,
3 missed reads, or the arm sagging > 120 counts from its stand goal."""
import os, re, select, sys, termios, time, statistics

MAX_MIN = float(sys.argv[1]) if len(sys.argv) > 1 else 90
TARGET = int(sys.argv[2]) if len(sys.argv) > 2 else 62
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
    out = {}; volt = None  # None until read: a missing read must never pass as a healthy supply
    for sid in range(1, 6):
        v = [read(sid, 62, 2) for _ in range(7)]
        v = [x for x in v if x and x[1] <= 100 and 50 <= x[0] <= 160]
        if not v: out[sid] = (None, 0); continue
        ts = [x[1] for x in v]; vs = min(x[0] for x in v) / 10; volt = vs if volt is None else min(volt, vs)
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

# clean start temps: arm folded, torque off
for s in range(1, 6): write(s, 40, [0])
time.sleep(1.5); t0c, v0 = temps()
say(f"start (torque off, folded): temps {{{', '.join(f'{s}: {t0c[s][0]}' for s in t0c)}}} supply {v0} V; target {TARGET} C on shoulder/elbow, max {MAX_MIN:g} min")
for s in FOLD: goal(s, FOLD[s])
for s in range(1, 6): write(s, 40, [1])
wait(FOLD, 10)
for s in STAND: goal(s, STAND[s])
reason = None if wait(STAND, 15) else "stand not reached"
t0 = time.time(); over = {s: 0 for s in range(1, 6)}; nxt = 0
# consecutive missed reads per servo (position/load, temperature); a good read resets
miss = {s: 0 for s in range(1, 6)}; tmiss = {s: 0 for s in range(1, 6)}
while not reason:
    el = time.time() - t0
    if el > MAX_MIN * 60: reason = f"time limit {MAX_MIN:g} min"; break
    for s in range(1, 6):
        r = pl(s)
        if r is None:
            miss[s] += 1
            if miss[s] >= 3: reason = f"servo {s}: 3 missed position/load reads"
            continue
        miss[s] = 0
        over[s] = over[s] + 1 if r[1] > 500 else 0
        if over[s] >= 5: reason = f"servo {s} load {r[1]}"
        if s in (2, 3) and abs(r[0] - STAND[s]) > 120: reason = f"servo {s} sagged to {r[0]} (goal {STAND[s]})"
    if el >= nxt:
        tm, volt = temps(); nxt += 60
        loads = {s: (pl(s) or (None, None))[1] for s in range(1, 6)}
        pos = {s: (pl(s) or (None,))[0] for s in (2, 3)}
        say(f"{int(el/60):3d} min: temp {{{', '.join(f'{s}: {tm[s][0]}±{tm[s][1]}' for s in tm)}}} load {loads} arm pos {pos} supply {volt} V")
        for s in tm:
            tmiss[s] = tmiss[s] + 1 if tm[s][0] is None else 0
            if tmiss[s] >= 3: reason = f"servo {s}: 3 missed temperature reads"
        # volt None means no servo gave a temperature frame, so every servo counted a miss above
        if volt is not None and volt < 10.5: reason = f"supply {volt} V"
        hot = [s for s in tm if tm[s][0] is not None and tm[s][0] >= SAFE]
        if hot: reason = f"servo {hot[0]} at {tm[hot[0]][0]} C (safety {SAFE})"
        reached = [s for s in (2, 3) if tm[s][0] is not None and tm[s][0] >= TARGET]
        if reached and not reason: reason = f"REACHED: servo {reached[0]} at {tm[reached[0]][0]} C after {el/60:.1f} min"
    time.sleep(0.5)
say(f"stop: {reason}; folding slowly")
for s in FOLD: goal(s, FOLD[s])
if not wait(FOLD, 15):
    say("NOT folded: torque left on"); sys.exit(1)
time.sleep(1)
for s in range(1, 6): write(s, 40, [0])
time.sleep(1.5); tc, vc = temps()
say(f"folded, torque off: clean temps {{{', '.join(f'{s}: {tc[s][0]}' for s in tc)}}} supply {vc} V")
