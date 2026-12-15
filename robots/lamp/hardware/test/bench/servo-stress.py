#!/usr/bin/env python3
"""Servo stress: cycle the arm between folded and its measured stand for N minutes.

Poses come from /etc/lampOS/body/lamp.env (BODY_POSES --home, --folded-arm, --stand).
Servo IDs: 1 base yaw, 2 shoulder, 3 elbow, 4 wrist roll, 5 head pitch.
Stops (folds the arm slowly, then torque off) on: any servo >= TEMP_MAX C, load over LOAD_MAX
for LOAD_SECS, a joint not reaching its goal in MOVE_TIMEOUT, 3 missed reads in a row,
or supply under VOLT_MIN. Run as root with lamp-body stopped.
"""
import os, re, select, sys, termios, time

MINUTES = float(sys.argv[1]) if len(sys.argv) > 1 else 25
TEMP_MAX, LOAD_MAX, LOAD_SECS, MOVE_TIMEOUT, VOLT_MIN = 60, 500, 1.0, 12.0, 10.5
SPEED, ACCEL, HOLD = 600, 40, 4.0
YAW_SWING = 250  # base yaw swings +/- this while standing

env = open("/etc/lampOS/body/lamp.env").read()
def arg(name):
    m = re.search(r"--%s ([0-9,]+)" % name, env)
    return [int(x) for x in m.group(1).split(",")]
home = arg("home")            # pitch, roll, yaw
folded = arg("folded-arm")    # shoulder, elbow
stand = arg("stand")          # pitch, roll, yaw, shoulder, elbow
# per servo id: goal when folded, goal when standing
FOLD = {1: home[2], 2: folded[0], 3: folded[1], 4: home[1], 5: home[0]}
STAND = {1: stand[2], 2: stand[3], 3: stand[4], 4: stand[1], 5: stand[0]}

fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
t = termios.tcgetattr(fd); t[0] = 0; t[1] = 0; t[2] = termios.CS8 | termios.CREAD | termios.CLOCAL; t[3] = 0
t[4] = t[5] = termios.B1000000; termios.tcsetattr(fd, termios.TCSANOW, t)

def tx(sid, ins, params):
    p = [0xFF, 0xFF, sid, len(params) + 2, ins] + params
    p.append((~sum(p[2:])) & 0xFF)
    termios.tcflush(fd, termios.TCIOFLUSH); os.write(fd, bytes(p))

def rx(n):
    b = b""; e = time.time() + 0.05
    while len(b) < 6 + n and time.time() < e:
        if select.select([fd], [], [], 0.01)[0]: b += os.read(fd, 64)
    k = b.find(b"\xff\xff")
    if k < 0 or len(b) < k + 6 + n: return None
    f = b[k:k + 6 + n]
    # reject anything but this servo's own, complete, checksummed reply
    if f[2] != rx.sid or f[3] != n + 2 or ((~sum(f[2:-1])) & 0xFF) != f[-1]: return None
    return f[5:5 + n]

def write(sid, addr, data): tx(sid, 3, [addr] + data); rx.sid = sid; rx(0)
def read(sid, addr, n):
    for _ in range(3):
        tx(sid, 2, [addr, n]); rx.sid = sid; d = rx(n)
        if d is not None: return d
    return None

def state(sid):
    d = read(sid, 56, 6)  # pos(2) speed(2) load(2)
    v = read(sid, 62, 2)  # volt(1) temp(1), read on its own: the 8-byte read gave garbage temps mid-move
    if d is None or v is None: return None
    if v[1] > 100 or v[0] < 50 or v[0] > 160: return None  # out-of-range frame: count as a missed read
    pos = d[0] | d[1] << 8; load = (d[4] | d[5] << 8) & 0x3FF
    return pos, load, v[0] / 10, v[1]

def goal(sid, pos, speed=SPEED):
    write(sid, 41, [ACCEL]); write(sid, 42, [pos & 0xFF, pos >> 8, 0, 0, speed & 0xFF, speed >> 8])

log = open("/var/tmp/servo-stress.log", "a")
def say(s):
    line = time.strftime("%H:%M:%S ") + s; print(line, flush=True); log.write(line + "\n"); log.flush()

peak_load = {i: 0 for i in range(1, 6)}; peak_temp = {i: 0 for i in range(1, 6)}; vmin = [99.0]
missed = [0]; over = {i: 0.0 for i in range(1, 6)}; hist = {i: [] for i in range(1, 6)}; odd = [0]; last_pos = {}; prev_pos = {}

def watch(goals, timeout):
    """Wait for goals; return None when reached, or a stop reason."""
    end = time.time() + timeout; last = time.time()
    while True:
        now = time.time(); dt = now - last; last = now; done = True
        for sid, g in goals.items():
            s = state(sid)
            if s is None:
                missed[0] += 1
                if missed[0] >= 3: return f"servo {sid}: 3 missed reads"
                done = False; continue
            missed[0] = 0; pos, load, volt, temp = s
            peak_load[sid] = max(peak_load[sid], load); vmin[0] = min(vmin[0], volt)
            if volt < VOLT_MIN: return f"supply {volt} V"
            over[sid] = over[sid] + dt if load > LOAD_MAX else 0.0
            if over[sid] >= LOAD_SECS: return f"servo {sid}: load {load} for {LOAD_SECS}s"
            # A position that leaps far faster than the servo can move (lamp-74ff, 27 Nov:
            # elbow read 2050 then 461 under load) is a bad encoder read or a slipped joint.
            p, pt = prev_pos.get(sid, (None, 0.0))
            if p is not None and now - pt < 0.5 and abs(pos - p) > 400:
                return f"servo {sid}: position jumped {p} -> {pos} in {now - pt:.2f}s (load {load})"
            prev_pos[sid] = (pos, now)
            last_pos[sid] = pos
            if abs(pos - g) > 30: done = False
        if done: return None
        if now > end: return "goal not reached: " + ", ".join(f"{sid} at {last_pos.get(sid)} for {g}" for sid, g in goals.items() if abs(last_pos.get(sid, -999) - g) > 30)

def hold(goals, secs):
    end = time.time() + secs
    while time.time() < end:
        r = watch(goals, 1.0)
        if r and not r.startswith("goal not reached"): return r
    return None

def rest_check():
    """Arm folded on its stops: torque off 1.5 s, read temps clean, torque back on."""
    for sid in range(1, 6): write(sid, 40, [0])
    time.sleep(1.5); hot = None
    for sid in range(1, 6):
        v = read(sid, 62, 2)
        if v is None: continue
        peak_temp[sid] = max(peak_temp[sid], v[1])
        if v[1] >= TEMP_MAX: hot = f"servo {sid}: {v[1]} C at rest"
    for sid in FOLD: goal(sid, FOLD[sid])
    for sid in range(1, 6): write(sid, 40, [1])
    return hot

def fold_and_release(reason):
    say(f"STOP: {reason}; folding slowly")
    for sid in (1, 4, 5): goal(sid, FOLD[sid], 300)
    goal(2, FOLD[2], 300); goal(3, FOLD[3], 300)
    r = watch(FOLD, 15.0)
    # only a confirmed fold (None) releases torque; overload, low supply or missed reads are not a fold
    if r:
        say(f"NOT folded ({r}): torque left ON so the arm does not drop")
        return
    for sid in range(1, 6): write(sid, 40, [0])
    say("folded; torque off on all five")

for sid in range(1, 6):
    if state(sid) is None: say(f"servo {sid}: no answer, not starting"); sys.exit(2)
say(f"start: {MINUTES} min; fold {FOLD}; stand {STAND}")
for sid in range(1, 6): write(sid, 40, [1])
t0 = time.time(); cycles = 0; reason = None
for sid in FOLD: goal(sid, FOLD[sid], 300)
reason = watch(FOLD, 15.0)
if not reason:
    # first rise to 30% like the factory, then full cycles
    part = {sid: FOLD[sid] + int(0.3 * (STAND[sid] - FOLD[sid])) for sid in FOLD}
    for sid, g in part.items(): goal(sid, g)
    reason = watch(part, MOVE_TIMEOUT) or hold(part, 2)
    if not reason:
        for sid in FOLD: goal(sid, FOLD[sid])
        reason = watch(FOLD, MOVE_TIMEOUT)
while not reason and time.time() - t0 < MINUTES * 60:
    for sid in FOLD: goal(sid, STAND[sid])
    reason = watch(STAND, MOVE_TIMEOUT) or hold(STAND, HOLD)
    if reason: break
    for y in (STAND[1] + YAW_SWING, STAND[1] - YAW_SWING, STAND[1]):
        goal(1, y); reason = watch({1: y}, MOVE_TIMEOUT)
        if reason: break
    if reason: break
    for sid in FOLD: goal(sid, FOLD[sid])
    reason = watch(FOLD, MOVE_TIMEOUT) or hold(FOLD, 1.0) or rest_check()
    cycles += 1
    if cycles % 10 == 0:
        say(f"cycle {cycles} at {int((time.time()-t0)/60)} min: peak load {peak_load} peak temp {peak_temp} min supply {vmin[0]} V")
if reason: fold_and_release(reason)
else:
    for sid in range(1, 6): write(sid, 40, [0])
say(f"RESULT: {'FAIL ' + reason if reason else 'PASS'}; {cycles} cycles in {int((time.time()-t0)/60)} min; "
    f"peak load {peak_load}; peak temp {peak_temp}; min supply {vmin[0]} V")
