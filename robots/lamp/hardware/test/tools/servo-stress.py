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
# pitch. Only servo heat fails it (kyle-aus, 3 Dec: "i only care servo heat"):
# a servo at TEMP_MAX C at rest, confirmed by a median of four clean reads (one
# read gave lamp-2871's elbow 61 C after 12 min flat at 52 C). It also stops
# when heat can no longer be watched: a servo unread for READ_LOST s, or no
# clean rest temperature for REST_LOST s. Missed reads, load over LOAD_MAX for
# LOAD_SECS, goals not reached in MOVE_TIMEOUT s, position jumps of more than
# 400 counts in under 0.5 s and the supply are counted and recorded, never a
# stop. On a stop the arm folds slowly, then torque off; torque stays on if the
# arm did not fold, so it does not drop. Peak load, peak temperature and the
# lowest supply are recorded: lamp-dbda passed 25 min at 20/30/28/4/25 %,
# 46 C, 11.6 V; lamp-a786 failed at 23/40/40/3/29 %, 60 C, 10.6 V.
# The CPU heats at the same time (kyle-aus, 3 Dec: "stress test heat cpu while
# it move servo"): every core spins at nice 19 for the whole run, the servo
# loop at nice -10 so its reads keep their timing. A guard reads the hottest
# zone every 0.2 s and holds the SoC hot but safe on its 1 s average: the load
# pauses at 83 C, resumes at 78 C, and stops for good at 88 C (critical trip is
# 110 C). The average, not one read: lampOS alone swings lamp-66a9's SoC 74 to
# 85 C within 0.1 s, and single 89 C reads stopped the load twice in 2 min. SoC peak, time under load and a guard stop
# are recorded (SERVO_STRESS_CPU); they never fail the test.
# SERVO_STRESS_CPU=0 runs the arm alone; --cpu-only SECONDS runs the CPU load
# alone (no servo moves), to check it.
# Lamp body v2 (kyle-aus, 14 Dec, posed by hand on lamp-f76a): BODY_V2=yes cycles
# rest -> lower stand -> high stand -> rest: at each stand a 4 s hold, then base
# yaw +-250 and wrist roll +-300 (kyle-aus: servos 1 and 4 move too), in place
# of the measured stand. It cycles for BODY_V2_MOVE_MIN (5) minutes, then holds
# the lower stand, the lamp's everyday v2 stand, for the rest of MINUTES (20 of
# 25): on v2 the elbow carries almost no load, so the shoulder (servo 2) is the
# one to heat (kyle-aus, 18 Dec). Standing, torque stays on and the
# temperature register reads high at random, so every HOLD_CHECK s the lowest
# of five reads is kept; at TEMP_MAX the arm folds for a clean read
# (rest_check) and stops on a clean TEMP_MAX, as in the cycle, else stands
# again. The hold ends folded with a clean read.
# The lower stand keeps the elbow (servo 3) folded, so it does almost no work
# (many servo 3s overheat at the old stand): shoulder +431, elbow +1, head
# pitch -994 from this lamp's rest. The high stand moves servos 2, 3 and 5:
# shoulder +701, elbow +342, head pitch -810. Yaw and roll stay at home. On
# f76a (rest 2042/2049, pitch 2012): lower 2473/2050/1018, high 2743/2391/1202.
# BODY_V2_LOWER and BODY_V2_HIGH (SHOULDER,ELBOW,PITCH offsets) replace them.
# Prints RECORD KEY=value lines for factory-run.sh. Run as root, with
# lamp-body stopped (it owns the servo port otherwise).
import atexit, glob, os, re, select, signal, subprocess, sys, termios, threading, time

MINUTES = float(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1] != "--cpu-only" else 25
CPU_ON = os.environ.get("SERVO_STRESS_CPU", "1") != "0"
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
READ_LOST, REST_LOST = 30.0, 300.0
V2_MOVE_MIN, HOLD_CHECK = float(os.environ.get("BODY_V2_MOVE_MIN", "5")), 30.0
ROLL_SWING = 300
PORT = os.environ.get("SERVO_PORT", "/dev/ttyACM0")
ENV_FILE = "/etc/lampOS/body/lamp.env"
LOG = "/var/lib/lamp-test/servo-stress.log"


def record(**kv):
    for k, v in kv.items():
        print(f"RECORD SERVO_STRESS{'_' + k if k else ''}={v}", flush=True)


CPU_PAUSE_C, CPU_RESUME_C, CPU_ABORT_C, CPU_GUARD_S = 83, 78, 88, 0.2


def soc_temp():
    """Hottest thermal zone in C, or None."""
    hot = None
    for z in glob.glob("/sys/class/thermal/thermal_zone*/temp"):
        try:
            t = int(open(z).read()) / 1000
        except (OSError, ValueError):
            continue
        if 0 < t < 150:
            hot = t if hot is None else max(hot, t)
    return hot


def _soak_child():
    os.setpriority(os.PRIO_PROCESS, 0, 19)
    try:  # die with this script, even on SIGKILL (PR_SET_PDEATHSIG)
        import ctypes
        ctypes.CDLL("libc.so.6").prctl(1, signal.SIGKILL)
    except OSError:
        pass


class CpuSoak:
    """Every core busy at nice 19 under burn-in.sh's thermal guard."""

    def __init__(self, log=print):
        self.log, self.procs, self.state = log, [], "off"
        self.start_c = soc_temp(); self.peak = self.start_c; self.paused = 0.0; self.pause_t = 0.0
        self.t_on = self.t_off = None; self.recent = []; self.raw_peak = self.start_c
        self.running = False

    def start(self):
        for _ in range(os.cpu_count() or 1):
            self.procs.append(subprocess.Popen([sys.executable, "-c", "while True: pass"],
                                               preexec_fn=_soak_child))
        self.state, self.running = "on", True; self.t_on = time.time()
        threading.Thread(target=self._guard, daemon=True).start()

    def _send(self, sig):
        for p in self.procs:
            try:
                p.send_signal(sig)
            except OSError:
                pass

    def _guard(self):
        while self.running:
            raw = soc_temp()
            if raw is not None:
                self.raw_peak = raw if self.raw_peak is None else max(self.raw_peak, raw)
                self.recent = (self.recent + [raw])[-round(1 / CPU_GUARD_S):]
                t = sum(self.recent) / len(self.recent)
                self.peak = t if self.peak is None else max(self.peak, t)
                if t >= CPU_ABORT_C and self.state != "stopped":
                    self._end(); self.state = "stopped"; self.t_off = time.time()
                    self.log(f"CPU load stopped for good: SoC {t:.0f} C on its 1 s average")
                elif self.state == "on" and t >= CPU_PAUSE_C:
                    self._send(signal.SIGSTOP); self.state = "paused"; self.pause_t = time.time()
                elif self.state == "paused" and t <= CPU_RESUME_C:
                    self._send(signal.SIGCONT); self.state = "on"; self.paused += time.time() - self.pause_t
            time.sleep(CPU_GUARD_S)

    def _end(self):
        if self.state == "paused":
            self.paused += time.time() - self.pause_t
        self._send(signal.SIGCONT); self._send(signal.SIGKILL)
        for p in self.procs:
            try:
                p.wait(timeout=2)
            except Exception:
                pass

    def stop(self):
        if self.running:
            self.running = False; self.t_off = self.t_off or time.time()
            if self.state != "stopped":
                self._end(); self.state = "done"

    def summary(self):
        f = lambda t: "?" if t is None else f"{t:.0f}"
        ran = ((self.t_off or time.time()) - self.t_on) if self.t_on else 0
        load = 100 * (ran - self.paused) / ran if ran > 0 else 0
        return (f"{len(self.procs)} cores at nice 19, SoC {f(self.start_c)} to {f(self.peak)} C "
                f"(1 s average; single reads to {f(self.raw_peak)} C), "
                f"loaded {load:.0f} % of {ran / 60:.0f} min (held {CPU_RESUME_C}-{CPU_PAUSE_C} C)"
                + (f", load stopped at {CPU_ABORT_C} C" if self.state == "stopped" else ""))


if len(sys.argv) > 2 and sys.argv[1] == "--cpu-only":
    soak = CpuSoak(); soak.start(); atexit.register(soak.stop)
    end = time.time() + float(sys.argv[2])
    while time.time() < end:
        time.sleep(5); print(f"SoC {soc_temp()} C, state {soak.state}", flush=True)
    soak.stop(); record(CPU=soak.summary()); sys.exit(0)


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
BODY_V2 = os.environ.get("BODY_V2", "no") == "yes"


def v2_stand(name, default):
    """A body v2 stand: SHOULDER,ELBOW,PITCH offsets from this lamp's rest."""
    sh, el, pi = (int(x) for x in os.environ.get(name, default).split(","))
    return {1: FOLD[1], 2: FOLD[2] + sh, 3: FOLD[3] + el, 4: FOLD[4], 5: FOLD[5] + pi}


V2_STANDS = [v2_stand("BODY_V2_LOWER", "431,1,-994"), v2_stand("BODY_V2_HIGH", "701,342,-810")] if BODY_V2 else []
if any(not 0 <= g <= 4095 for p in V2_STANDS for g in p.values()):
    record(**{"": f"FAIL body v2 stand outside 0-4095: {V2_STANDS}"})
    sys.exit(2)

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
vmin = [99.0]; over = {i: 0.0 for i in range(1, 6)}; last_pos = {}; prev_pos = {}
# The supply's last read and its lowest since the last cycle line, for a
# trace of it through the run (kyle-aus 7 Dec, the first HAT v2 lamp's report).
vnow, vwin = [None], [99.0]
events = {"missed reads": 0, "s over load": 0, "goals missed": 0, "position jumps": 0}
last_read = {i: time.time() for i in range(1, 6)}; last_temp = dict(last_read)
fatal = [None]; logged = [0]
# systemctl stop: fold the arm and torque off on the way out, not left standing
signal.signal(signal.SIGTERM, lambda *_: fatal.__setitem__(0, fatal[0] or "stopped (SIGTERM)"))


def note(text):
    if logged[0] < 20:  # the first ones in the log, all of them in the counts
        say(text); logged[0] += 1


def sample(sid, dt):
    """One read of sid into the peaks and counts; its position, or None."""
    s = state(sid); now = time.time()
    if s is None:
        events["missed reads"] += 1
        if now - last_read[sid] >= READ_LOST and not fatal[0]:
            fatal[0] = f"servo {sid}: no read for {READ_LOST:g} s"
        return None
    last_read[sid] = now; pos, load, volt, _ = s
    peak_load[sid] = max(peak_load[sid], load); vmin[0] = min(vmin[0], volt)
    vnow[0] = volt; vwin[0] = min(vwin[0], volt)
    over[sid] = over[sid] + dt if load > LOAD_MAX else 0.0
    if over[sid] >= LOAD_SECS:
        events["s over load"] += 1; over[sid] = 0.0
        note(f"servo {sid}: load {load} for {LOAD_SECS:g} s")
    p, pt = prev_pos.get(sid, (None, 0.0))
    if p is not None and now - pt < 0.5 and abs(pos - p) > 400:
        events["position jumps"] += 1
        note(f"servo {sid}: position jumped {p} to {pos} in {now - pt:.2f} s (load {load})")
    prev_pos[sid] = (pos, now); last_pos[sid] = pos
    return pos


def watch(goals, timeout):
    """Wait for goals: True when reached, False when not in time (counted) or on a stop."""
    end = time.time() + timeout; last = time.time()
    while not fatal[0]:
        now = time.time(); dt = now - last; last = now; done = True
        for sid, g in goals.items():
            pos = sample(sid, dt)
            if pos is None or abs(pos - g) > NEAR[sid]:
                done = False
        if done:
            return True
        if now > end:
            events["goals missed"] += 1
            note("goal not reached: " + ", ".join(
                f"servo {sid} at {last_pos.get(sid)} for {g}" for sid, g in goals.items()
                if abs(last_pos.get(sid, -999) - g) > NEAR[sid]))
            return False
    return False


def hold(goals, secs):
    end = time.time() + secs; last = time.time()
    while time.time() < end and not fatal[0]:
        now = time.time(); dt = now - last; last = now
        for sid in goals:
            sample(sid, dt)


def temp_clean(sid):
    v = read(sid, 62, 2)
    return v[1] if v is not None and v[1] <= 100 else None


def rest_check():
    """Folded on its stops: torque off 1.5 s, temperatures read clean, torque on."""
    for sid in range(1, 6):
        write(sid, 40, [0])
    time.sleep(1.5)
    for sid in range(1, 6):
        t = temp_clean(sid)
        if t is not None and t >= TEMP_MAX:
            # confirm: the median of four clean reads, 0.2 s apart
            reads = [t]
            for _ in range(3):
                time.sleep(0.2); r = temp_clean(sid)
                if r is not None:
                    reads.append(r)
            t = sorted(reads)[len(reads) // 2]
            if t < TEMP_MAX:
                note(f"servo {sid}: one read {reads[0]} C, median {t} C of {reads}")
        if t is None:
            continue
        last_temp[sid] = time.time(); peak_temp[sid] = max(peak_temp[sid], t)
        if t >= TEMP_MAX and not fatal[0]:
            fatal[0] = f"servo {sid}: {t} C at rest"
    for sid in FOLD:
        goal(sid, FOLD[sid])
    for sid in range(1, 6):
        write(sid, 40, [1])
    stale = [sid for sid in range(1, 6) if time.time() - last_temp[sid] >= REST_LOST]
    if stale and not fatal[0]:
        fatal[0] = f"no clean temperature for {REST_LOST / 60:g} min from servo {stale[0]}"


def fold_and_release(reason):
    say(f"STOP: {reason}; folding slowly")
    for sid in FOLD:
        goal(sid, FOLD[sid], 300)
    fatal[0], why = None, fatal[0]  # let watch run while the arm folds
    folded = watch(FOLD, 15.0); fatal[0] = why
    if not folded:
        say("NOT folded: torque left on so the arm does not drop")
        return
    for sid in range(1, 6):
        write(sid, 40, [0])
    say("folded; torque off on all five")


def pct(d):
    return "/".join(str(round(d[i] / 10)) for i in range(1, 6))


for sid in range(1, 6):
    # five tries: servo 1 on a flexing base cable misses some reads (lamp-5188)
    if all(state(sid) is None for _ in range(5)):
        record(**{"": f"FAIL servo {sid} did not answer"}); sys.exit(2)
say(f"start: {MINUTES} min; fold {FOLD}; " + (f"body v2: lower stand {V2_STANDS[0]}, high stand {V2_STANDS[1]}" if BODY_V2 else f"stand {STAND}"))
if BODY_V2:
    # The v2 stands are offsets measured on one lamp, so each is checked against this lamp's own servo limits
    # (registers 9-12, as servo-calibrate.py wrote them) before anything moves: past a limit the servo would only
    # stop there and strain. A head not moved all the way up in the calibration has too short a range for them.
    out = []
    for sid in range(1, 6):
        d = read(sid, 9, 4)
        if d is None:
            record(**{"": f"FAIL servo {sid}: limits not read, body v2 stands not checked"}); sys.exit(2)
        lo, hi = d[0] | d[1] << 8, d[2] | d[3] << 8
        side = {1: YAW_SWING, 4: ROLL_SWING}.get(sid, 0)
        asked = [FOLD[sid]] + [g for p in V2_STANDS for g in (p[sid] - side, p[sid] + side)]
        if min(asked) < lo or max(asked) > hi:
            out.append(f"servo {sid} asked {min(asked)}-{max(asked)}, its limits {lo}-{hi}")
    if out:
        record(**{"": "FAIL body v2 stands outside this lamp's limits: " + "; ".join(out)}); sys.exit(2)
    record(BODY=f"v2: rest -> lower {V2_STANDS[0][2]}/{V2_STANDS[0][3]}/{V2_STANDS[0][5]} -> high {V2_STANDS[1][2]}/{V2_STANDS[1][3]}/{V2_STANDS[1][5]} (shoulder/elbow/pitch)")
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
try:
    os.setpriority(os.PRIO_PROCESS, 0, -10)  # the servo loop ahead of the CPU load
except OSError:
    pass
soak = CpuSoak(say)
if CPU_ON:
    soak.start(); atexit.register(soak.stop)


def swing(at):
    """Base yaw +-YAW_SWING, then wrist roll +-ROLL_SWING, back to where they stood."""
    for y in (at[1] + YAW_SWING, at[1] - YAW_SWING, at[1]):
        goal(1, y); watch({1: y}, MOVE_TIMEOUT)
    # wrist roll turns too (kyle-aus, 3 Dec): folded and standing share its goal,
    # so without this swing servo 4 only ever held still
    for r in (at[4] + ROLL_SWING, at[4] - ROLL_SWING, at[4]):
        goal(4, r); watch({4: r}, MOVE_TIMEOUT)


t0 = time.time(); cycles = 0
for sid in FOLD:
    goal(sid, FOLD[sid], 300)
folded = watch(FOLD, 15.0)
if folded:
    # a first rise to 30 %, as the factory stand does
    rise = V2_STANDS[0] if BODY_V2 else STAND
    part = {sid: FOLD[sid] + int(0.3 * (rise[sid] - FOLD[sid])) for sid in FOLD}
    for sid, g in part.items():
        goal(sid, g)
    watch(part, MOVE_TIMEOUT); hold(part, 2)
    for sid in FOLD:
        goal(sid, FOLD[sid])
    folded = watch(FOLD, MOVE_TIMEOUT)
MOVE_MIN = min(MINUTES, V2_MOVE_MIN) if BODY_V2 else MINUTES
while not fatal[0] and time.time() - t0 < MOVE_MIN * 60:
    if BODY_V2:
        for pose in V2_STANDS:
            for sid in FOLD:
                goal(sid, pose[sid])
            watch(pose, MOVE_TIMEOUT); hold(pose, HOLD)
            swing(pose)
    else:
        for sid in FOLD:
            goal(sid, STAND[sid])
        watch(STAND, MOVE_TIMEOUT); hold(STAND, HOLD)
        swing(STAND)
    for sid in FOLD:
        goal(sid, FOLD[sid])
    folded = watch(FOLD, MOVE_TIMEOUT)
    if folded:
        hold(FOLD, 1.0); rest_check()  # torque off only on the stops, so nothing drops
    elif not fatal[0] and any(time.time() - last_temp[sid] >= REST_LOST for sid in range(1, 6)):
        fatal[0] = f"arm not folded for {REST_LOST / 60:g} min: no clean temperature"
    cycles += 1
    if cycles % 5 == 0:  # about a minute
        say(f"cycle {cycles} at {int((time.time() - t0) / 60)} min: peak load {peak_load} "
            f"peak temp {peak_temp} min supply {vmin[0]} V; {events}; SoC {soc_temp()} C CPU {soak.state}; "
            f"supply now {vnow[0]} V, lowest since the last line {vwin[0]} V")
        vwin[0] = 99.0
held = 0.0; hold_peak = {i: 0 for i in range(1, 6)}
if BODY_V2 and folded and not fatal[0] and MINUTES > MOVE_MIN:
    lower = V2_STANDS[0]; end = t0 + MINUTES * 60
    say(f"hold: the lower stand {lower} until {MINUTES:g} min, the shoulder loaded")
    for sid in FOLD:
        goal(sid, lower[sid])
    watch(lower, MOVE_TIMEOUT); h0 = time.time(); last_say = h0
    while not fatal[0] and time.time() < end:
        hold(lower, max(0.0, min(HOLD_CHECK, end - time.time())))
        hot = []
        for sid in range(1, 6):
            reads = [r for r in (temp_clean(sid) for _ in range(5)) if r is not None]
            if reads:
                hold_peak[sid] = max(hold_peak[sid], min(reads))
                if min(reads) >= TEMP_MAX:
                    hot.append(f"servo {sid} {min(reads)} C")
        if hot and not fatal[0]:
            # standing reads can be wrong: fold and read clean, as the cycle does
            note("standing " + ", ".join(hot) + ": folding for a clean read")
            for sid in FOLD:
                goal(sid, FOLD[sid])
            if watch(FOLD, MOVE_TIMEOUT):
                hold(FOLD, 1.0); rest_check()
            if not fatal[0]:
                for sid in FOLD:
                    goal(sid, lower[sid])
                watch(lower, MOVE_TIMEOUT)
        if time.time() - last_say >= 60:
            last_say = time.time()
            say(f"hold {int((time.time() - h0) / 60)} min: peak load {peak_load} standing temp (lowest of 5) "
                f"{hold_peak} min supply {vmin[0]} V; {events}; SoC {soc_temp()} C CPU {soak.state}")
    held = time.time() - h0
    for sid in FOLD:
        goal(sid, FOLD[sid])
    folded = watch(FOLD, MOVE_TIMEOUT)
    if folded and not fatal[0]:
        hold(FOLD, 1.0); rest_check()  # the shoulder's heat after the hold, read clean
elif BODY_V2 and MINUTES > MOVE_MIN and not fatal[0]:
    # a hold left out is never a pass
    fatal[0] = "the lower stand hold did not start: the arm was not folded after the cycling"
soak.stop()
never = [sid for sid in range(1, 6) if not peak_temp[sid]]
if never and not fatal[0]:
    fatal[0] = f"servo {never[0]}: no clean temperature read in the whole run"
reason = fatal[0]
if reason or not folded:
    fold_and_release(reason or "end with the arm not folded")
else:
    for sid in range(1, 6):
        write(sid, 40, [0])
mins = int((time.time() - t0) / 60)
st = "/".join(str(start_temp[i]) for i in range(1, 6))
summary = (f"{cycles} cycles in {mins} min" + (f" ({MOVE_MIN:g} min cycling, then the lower stand held "
           f"{held / 60:.0f} min, standing temp C {'/'.join(str(hold_peak[i]) for i in range(1, 6))})" if held else "")
           + f"; peak load % {pct(peak_load)}; "
           f"temp C {st} to {'/'.join(str(peak_temp[i]) for i in range(1, 6))}; min supply {vmin[0]} V; "
           + ", ".join(f"{v} {k}" for k, v in events.items()))
say(f"RESULT: {'FAIL ' + reason if reason else 'PASS'}; {summary}")
record(**{"": f"{'FAIL ' + reason if reason else 'PASS'}; {summary} (asked {MINUTES:g} min)"})
record(CPU=soak.summary() if CPU_ON else "off (SERVO_STRESS_CPU=0)")
sys.exit(1 if reason else 0)
