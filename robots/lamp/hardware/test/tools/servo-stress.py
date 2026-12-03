#!/usr/bin/env python3
# servo-stress.py — the factory run's arm stress test (kyle-aus, 30 Nov: lamp-74ff's
# elbow jumped under load on 27 Nov; lamp-a786's shoulder reached 60 C at rest
# after 16 min). The arm cycles between folded and its measured stand for
# MINUTES (default 25): stand, hold 4 s, base yaw +-250, wrist roll +-300, fold, hold 1 s, then
# torque off 1.5 s to read every servo's temperature clean (with torque on the
# temperature register reads 60-99 C at random) and torque back on.
#
#   servo-stress.py [MINUTES]    exit 0 pass, 1 fail, 2 could not start
#
# Poses come from /etc/lampOS/body/lamp.env (BODY_POSES --home, --folded-arm,
# --stand). Servo IDs: 1 base yaw, 2 shoulder, 3 elbow, 4 wrist roll, 5 head
# pitch. It stops (the arm folded slowly, then torque off; torque left on if
# the arm did not fold, so it does not drop) on: a servo at TEMP_MAX C at rest,
# load over LOAD_MAX for LOAD_SECS, a joint not at its goal in MOVE_TIMEOUT s,
# 3 missed reads in a row, supply under VOLT_MIN, or a position jumping more
# than 400 counts in under 0.5 s (a bad encoder read or a slipped joint, as
# lamp-74ff's elbow read 2050 then 461). Peak load, peak temperature and the
# lowest supply are recorded: lamp-dbda passed 25 min at 20/30/28/4/25 %,
# 46 C, 11.6 V; lamp-a786 failed at 23/40/40/3/29 %, 60 C, 10.6 V.
# Prints RECORD KEY=value lines for factory-run.sh. Run as root, with
# lamp-body stopped (it owns the servo port otherwise).
import os, re, select, sys, termios, time

MINUTES = float(sys.argv[1]) if len(sys.argv) > 1 else 25
# Supply is recorded, not a stop (kyle-aus, 3 Dec): lamp-ac2d ran 25 min clean at
# 10.4 V, and several arms on one bench pull it there together.
TEMP_MAX, LOAD_MAX, LOAD_SECS, MOVE_TIMEOUT, VOLT_MIN = 60, 500, 1.0, 12.0, 0.0
SPEED, ACCEL, HOLD = 600, 40, 4.0
# How near its goal a joint counts as there: the shoulder and elbow carry the
# arm and sag under gravity, most at the 30 % rise (lamp-6baf, 30 Nov: 32 and
# 33 counts short at 28 % load, a healthy arm); 20 short is usual standing.
# Head pitch holds the head up against gravity at the stand goal (1772):
# lamp-340d and lamp-ac2d stop 31 short at 28 % load, cool and healthy.
NEAR = {1: 30, 2: 60, 3: 60, 4: 30, 5: 60}
YAW_SWING = 250
ROLL_SWING = 300
PORT = os.environ.get("SERVO_PORT", "/dev/ttyACM0")
ENV_FILE = "/etc/lampOS/body/lamp.env"
LOG = "/var/lib/lamp-test/servo-stress.log"


def record(**kv):
    for k, v in kv.items():
        print(f"RECORD SERVO_STRESS{'_' + k if k else ''}={v}", flush=True)


env = open(ENV_FILE).read() if os.path.exists(ENV_FILE) else ""


def arg(name):
    m = re.search(r"--%s ([0-9,]+)" % name, env)
    return [int(x) for x in m.group(1).split(",")] if m else None


home, folded, stand = arg("home"), arg("folded-arm"), arg("stand")
if not (home and folded and stand and len(home) == 3 and len(folded) == 2 and len(stand) == 5):
    record(**{"": "FAIL no --home, --folded-arm and --stand in " + ENV_FILE})
    sys.exit(2)
# per servo id: goal folded, goal standing
FOLD = {1: home[2], 2: folded[0], 3: folded[1], 4: home[1], 5: home[0]}
STAND = {1: stand[2], 2: stand[3], 3: stand[4], 4: stand[1], 5: stand[0]}

fd = os.open(PORT, os.O_RDWR | os.O_NOCTTY)
t = termios.tcgetattr(fd)
t[0] = 0; t[1] = 0; t[2] = termios.CS8 | termios.CREAD | termios.CLOCAL; t[3] = 0
t[4] = t[5] = termios.B1000000
termios.tcsetattr(fd, termios.TCSANOW, t)


def tx(sid, ins, params):
    p = [0xFF, 0xFF, sid, len(params) + 2, ins] + params
    p.append((~sum(p[2:])) & 0xFF)
    termios.tcflush(fd, termios.TCIOFLUSH)
    os.write(fd, bytes(p))


def rx(sid, n):
    b = b""; end = time.time() + 0.05
    while len(b) < 6 + n and time.time() < end:
        if select.select([fd], [], [], 0.01)[0]:
            b += os.read(fd, 64)
    k = b.find(b"\xff\xff")
    if k < 0 or len(b) < k + 6 + n:
        return None
    f = b[k:k + 6 + n]
    # only this servo's own, complete, checksummed reply
    if f[2] != sid or f[3] != n + 2 or ((~sum(f[2:-1])) & 0xFF) != f[-1]:
        return None
    return f[5:5 + n]


def write(sid, addr, data):
    tx(sid, 3, [addr] + data); rx(sid, 0)


def read(sid, addr, n):
    for _ in range(3):
        tx(sid, 2, [addr, n]); d = rx(sid, n)
        if d is not None:
            return d
    return None


def state(sid):
    d = read(sid, 56, 6)  # position, speed, load
    v = read(sid, 62, 2)  # volt, temp: on its own, the 8-byte read gave garbage temps mid-move
    if d is None or v is None or v[1] > 100 or not 50 <= v[0] <= 160:
        return None
    return d[0] | d[1] << 8, (d[4] | d[5] << 8) & 0x3FF, v[0] / 10, v[1]


def goal(sid, pos, speed=SPEED):
    write(sid, 41, [ACCEL]); write(sid, 42, [pos & 0xFF, pos >> 8, 0, 0, speed & 0xFF, speed >> 8])


log = open(LOG, "a")


def say(s):
    line = time.strftime("%H:%M:%S ") + s
    print(line, flush=True); log.write(line + "\n"); log.flush()


peak_load = {i: 0 for i in range(1, 6)}; peak_temp = {i: 0 for i in range(1, 6)}
vmin = [99.0]; missed = [0]; over = {i: 0.0 for i in range(1, 6)}; last_pos = {}; prev_pos = {}


def watch(goals, timeout):
    """Wait for goals; None when reached, else why it stopped."""
    end = time.time() + timeout; last = time.time()
    while True:
        now = time.time(); dt = now - last; last = now; done = True
        for sid, g in goals.items():
            s = state(sid)
            if s is None:
                missed[0] += 1
                if missed[0] >= 3:
                    return f"servo {sid}: 3 missed reads"
                done = False; continue
            missed[0] = 0; pos, load, volt, _ = s
            peak_load[sid] = max(peak_load[sid], load); vmin[0] = min(vmin[0], volt)
            if volt < VOLT_MIN:
                return f"supply {volt} V"
            over[sid] = over[sid] + dt if load > LOAD_MAX else 0.0
            if over[sid] >= LOAD_SECS:
                return f"servo {sid}: load {load} for {LOAD_SECS} s"
            p, pt = prev_pos.get(sid, (None, 0.0))
            if p is not None and now - pt < 0.5 and abs(pos - p) > 400:
                return f"servo {sid}: position jumped {p} to {pos} in {now - pt:.2f} s (load {load})"
            prev_pos[sid] = (pos, now); last_pos[sid] = pos
            if abs(pos - g) > NEAR[sid]:
                done = False
        if done:
            return None
        if now > end:
            return "goal not reached: " + ", ".join(
                f"servo {sid} at {last_pos.get(sid)} for {g}" for sid, g in goals.items()
                if abs(last_pos.get(sid, -999) - g) > NEAR[sid])


def hold(goals, secs):
    end = time.time() + secs
    while time.time() < end:
        r = watch(goals, 1.0)
        if r and not r.startswith("goal not reached"):
            return r
    return None


def rest_check():
    """Folded on its stops: torque off 1.5 s, temperatures read clean, torque on."""
    for sid in range(1, 6):
        write(sid, 40, [0])
    time.sleep(1.5); hot = None
    for sid in range(1, 6):
        v = read(sid, 62, 2)
        if v is None or v[1] > 100:
            continue
        peak_temp[sid] = max(peak_temp[sid], v[1])
        if v[1] >= TEMP_MAX and not hot:
            hot = f"servo {sid}: {v[1]} C at rest"
    for sid in FOLD:
        goal(sid, FOLD[sid])
    for sid in range(1, 6):
        write(sid, 40, [1])
    return hot


def fold_and_release(reason):
    say(f"STOP: {reason}; folding slowly")
    for sid in FOLD:
        goal(sid, FOLD[sid], 300)
    r = watch(FOLD, 15.0)
    if r and r.startswith("goal not reached"):
        say(f"NOT folded ({r}): torque left on so the arm does not drop")
        return
    for sid in range(1, 6):
        write(sid, 40, [0])
    say("folded; torque off on all five")


def pct(d):
    return "/".join(str(round(d[i] / 10)) for i in range(1, 6))


for sid in range(1, 6):
    if state(sid) is None:
        record(**{"": f"FAIL servo {sid} did not answer"}); sys.exit(2)
say(f"start: {MINUTES} min; fold {FOLD}; stand {STAND}")
# Temperatures at the start, read clean (torque off) only when the arm already
# rests folded, so nothing drops; a lamp already warm (lamp-a786 started at
# 48-53 C) shows here.
start_temp = {sid: None for sid in range(1, 6)}
now_pos = {sid: (state(sid) or (None,))[0] for sid in (2, 3)}
if all(p is not None and abs(p - FOLD[sid]) <= 60 for sid, p in now_pos.items()):
    for sid in range(1, 6):
        write(sid, 40, [0])
    time.sleep(1.5)
    for sid in range(1, 6):
        v = read(sid, 62, 2); start_temp[sid] = v[1] if v and v[1] <= 100 else None
for sid in range(1, 6):
    write(sid, 40, [1])
t0 = time.time(); cycles = 0
for sid in FOLD:
    goal(sid, FOLD[sid], 300)
reason = watch(FOLD, 15.0)
if not reason:
    # a first rise to 30 %, as the factory stand does
    part = {sid: FOLD[sid] + int(0.3 * (STAND[sid] - FOLD[sid])) for sid in FOLD}
    for sid, g in part.items():
        goal(sid, g)
    reason = watch(part, MOVE_TIMEOUT) or hold(part, 2)
    if not reason:
        for sid in FOLD:
            goal(sid, FOLD[sid])
        reason = watch(FOLD, MOVE_TIMEOUT)
while not reason and time.time() - t0 < MINUTES * 60:
    for sid in FOLD:
        goal(sid, STAND[sid])
    reason = watch(STAND, MOVE_TIMEOUT) or hold(STAND, HOLD)
    if reason:
        break
    for y in (STAND[1] + YAW_SWING, STAND[1] - YAW_SWING, STAND[1]):
        goal(1, y); reason = watch({1: y}, MOVE_TIMEOUT)
        if reason:
            break
    if reason:
        break
    # wrist roll turns too (kyle-aus, 3 Dec): folded and standing share its goal,
    # so without this swing servo 4 only ever held still
    for r in (STAND[4] + ROLL_SWING, STAND[4] - ROLL_SWING, STAND[4]):
        goal(4, r); reason = watch({4: r}, MOVE_TIMEOUT)
        if reason:
            break
    if reason:
        break
    for sid in FOLD:
        goal(sid, FOLD[sid])
    reason = watch(FOLD, MOVE_TIMEOUT) or hold(FOLD, 1.0) or rest_check()
    cycles += 1
    if cycles % 10 == 0:
        say(f"cycle {cycles} at {int((time.time() - t0) / 60)} min: peak load {peak_load} "
            f"peak temp {peak_temp} min supply {vmin[0]} V")
if reason:
    fold_and_release(reason)
else:
    for sid in range(1, 6):
        write(sid, 40, [0])
mins = int((time.time() - t0) / 60)
st = "/".join(str(start_temp[i]) for i in range(1, 6))
summary = (f"{cycles} cycles in {mins} min; peak load % {pct(peak_load)}; "
           f"temp C {st} to {'/'.join(str(peak_temp[i]) for i in range(1, 6))}; min supply {vmin[0]} V")
say(f"RESULT: {'FAIL ' + reason if reason else 'PASS'}; {summary}")
record(**{"": f"{'FAIL ' + reason if reason else 'PASS'}; {summary} (asked {MINUTES:g} min)"})
sys.exit(1 if reason else 0)
