#!/usr/bin/env python3
# input-check.py — every input a person touches, in one window: the head pads,
# the button, the reset button and the privacy switch. 30 s to touch and press
# everything in any order, then 30 s hands off. The head pads are written into
# the pins file as steps.sh step 2 writes them (head_pads and head_rest, which
# lamp-controls reads, #711); every input's result is printed as RECORD lines.
#
# Every lamp has its head pads on two (or more) of chip 0's lines 37, 96, 97
# and 98, and which ones differs by unit: a hardware limitation (#1798, #2182).
# The button, the reset and the privacy switch are where the pins file says.
#
# Run on the lamp, as root:
#
#   input-check.py            30 s touch and press, 30 s hands off, write the pins
#   input-check.py --dry-run  the same reading, nothing written
#   input-check.py --touch-from FILE   the touches and presses already counted
#                             (servo-calibrate.py, while the joints were moved:
#                             kyle-aus 10 Nov), so only the quiet window is read
#
# 1. Each pad candidate is read with a pull-up and with a pull-down: a line
#    that reads the same both ways is driven (a pad's chip), its level its
#    rest and so its polarity; a floating line follows the pull and is no pad.
# 2. Touch window: it opens at the person's first touch or press (the lamp
#    asks for one and waits up to --wait-seconds), so nobody races a clock;
#    each line's changes away from its rest are counted, with the longest held.
# 3. Quiet window: it opens once nothing has been touched for --settle-seconds
#    after the lamp says hands off (touches finishing late count as touches);
#    then any change on a pad is counted against it, and an input still
#    pressed at the end is stuck.
# A pad: a driven candidate touched twice or held 0.5 s, still when quiet, as
# steps.sh judges. Its head_rest "reads" (#1700, lamp-7271 against lamp-340d,
# 1 Dec): "pulses" only when a held hand came as fast pulses, for 1.5 s or
# more with every gap inside lamp-controls' 0.25 s (PULSE_GAP_US) and the line
# changing as fast as a pulsing pad's does (every 50-100 ms); otherwise
# "level". Choosing from the touches alone wrote "pulses" whenever the person
# tapped quickly, and a pad that drops out 0.3-0.4 s under a held hand then
# reads as taps: no stroke, no 3 s hold to sleep. A pad that drops out under a
# held hand longer than lamp-controls bridges (0.15 s, HEAD_GAP_US) is recorded
# as HEAD_PAD_DROPOUT: hold and sleep will be weak on it. Only a pad already
# held 0.5 s can drop out; the gaps between taps are not dropouts. Hold each
# pad still for 3 s in the touch window so this shows; a pad not held 1.5 s is
# recorded as not held. With --touch-from there is no touch window: nothing is
# known of the gaps, so every pad reads "level" and HEAD_PAD_DROPOUT is not
# measured.
# Pass: two or more pads, the button and the reset each pressed, nothing
# stuck. The privacy switch is recorded, moved or not.
#
# lamp-controls is stopped while the lines are read (lamp-voice and lamp-ears
# before it, as steps.sh does), so a reset held here resets nothing; all are
# started again after, however this ends. The profile is kept as
# PINS.before-input-check-STAMP and the new pins renamed over it.
#
# Exit 0 pass (pins written), 1 fail (nothing written), 2 could not run.
# Python 3 standard library only.

import argparse, fcntl, json, os, re, struct, subprocess, sys, time

CANDIDATES = [37, 96, 97, 98]
INPUT, PULL_UP, PULL_DOWN = 1 << 2, 1 << 8, 1 << 9
SYSTEMCTL = os.environ.get("SYSTEMCTL", "systemctl")
APLAY = os.environ.get("APLAY", "aplay")


def iowr(nr, size):
    return (3 << 30) | (size << 16) | (0xB4 << 8) | nr


class Line:
    """One GPIO line as an input with a bias (kernel GPIO v2 chardev uAPI)."""

    def __init__(self, chip, line, pull):
        req = bytearray(592)
        struct.pack_into("<I", req, 0, line)
        req[256:256 + 12] = b"input-check\0"
        struct.pack_into("<Q", req, 288, INPUT | (PULL_UP if pull == "up" else PULL_DOWN))
        struct.pack_into("<I", req, 560, 1)
        self.chip = os.open(chip, os.O_RDWR)
        try:
            fcntl.ioctl(self.chip, iowr(0x07, 592), req)
        except OSError:
            os.close(self.chip)
            raise
        self.fd = struct.unpack_from("<i", req, 588)[0]

    def value(self):
        vals = bytearray(struct.pack("<QQ", 0, 1))
        fcntl.ioctl(self.fd, iowr(0x0E, 16), vals)
        return struct.unpack_from("<Q", vals, 0)[0] & 1

    def close(self):
        os.close(self.fd)
        os.close(self.chip)


def read_once(chip, line, pull):
    l = Line(chip, line, pull)
    try:
        time.sleep(0.005)
        return l.value()
    finally:
        l.close()


class Voice:
    def __init__(self, args):
        self.args = args

    def say(self, key, wait=False):
        path = os.path.join(self.args.prompts, key + ".wav")
        if self.args.no_voice or not os.path.exists(path):
            return
        p = subprocess.Popen([APLAY, "-q", "-D", self.args.speaker, path],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if wait:
            p.wait(timeout=20)


# lamp-controls' touch.rs: a pulse pad stays touched PULSE_GAP_US after its
# last change; a level pad's hand ends after a release longer than HEAD_GAP_US.
PULSE_GAP_S = 0.25
HEAD_GAP_S = 0.15
# A release shorter than this, then a touch again, is the same hand still there.
GAP_SAME_HAND_S = 1.0
# A run of touches this long, none more than PULSE_GAP_S apart, is a hand held
# on the pad. Quick taps can run that long too, so a pulsing pad is told by how
# fast its line changes: every 50-100 ms (docs/controls.md); taps are slower,
# up to about 4 a second.
HELD_S = 1.5
PULSE_CHANGE_S = 0.12
# A hand still on the pad after this long is no tap.
HAND_S = 0.5


def joined(touches, gap):
    """Touches [from, to] no more than gap apart as one: [from, to, how many]."""
    out = []
    for a, b in touches:
        if out and round(a - out[-1][1], 3) <= gap:
            out[-1] = [out[-1][0], b, out[-1][2] + 1]
        else:
            out.append([a, b, 1])
    return out


def under_hand(touches):
    """The longest a hand was held on a pad and the pad's longest dropout under
    one (s), as lamp-controls takes its touches: those no more than HEAD_GAP_S
    apart are one hand. A gap is a dropout only once the hand has been held
    HAND_S: taps, and the taps before a hold, have none."""
    held = dropout = 0.0
    end, on = None, False
    for a, b, _ in joined(touches, HEAD_GAP_S):
        if end is None or a - end >= GAP_SAME_HAND_S:
            on = False
        elif on:
            dropout = max(dropout, round(a - end, 3))
        on = on or round(b - a, 3) >= HAND_S
        held, end = max(held, round(b - a, 3)), b
    return held, dropout


def pad_reads(t):
    """A pad's head_rest "reads" and its longest dropout under a hand (s; None
    when its touches were counted without their times). pulses: a held hand that
    came as fast pulses, every gap inside PULSE_GAP_S, never held 0.5 s. Any
    doubt is level: a level pad written "pulses" loses a resting hand (no
    stroke, no sleep) and nothing says so, while a pulsing pad written "level"
    is recorded as not held unless lamp-controls bridges its pulses."""
    if "touches" not in t:
        return "level", None
    touches = t["touches"]
    between = [round(b[0] - a[1], 3) for a, b in zip(touches, touches[1:])]
    run_s, run_gaps = max(((round(b - a, 3), n - 1) for a, b, n in joined(touches, PULSE_GAP_S)), default=(0.0, 0))
    pulses = (t["longest_s"] < HAND_S and all(g <= PULSE_GAP_S for g in between if g < GAP_SAME_HAND_S)
              and run_gaps >= 3 and run_s >= HELD_S and run_s / (2 * run_gaps + 1) <= PULSE_CHANGE_S)
    return ("pulses" if pulses else "level"), under_hand(touches)[1]


def dropout_record(pads, touch, why):
    """HEAD_PAD_DROPOUT's value, from the pads found (line, reads) and their touches.
    why: what to say when the gaps were not measured."""
    out = []
    for n, reads in pads:
        t = touch[f"pad{n}"]
        _, dropout = pad_reads(t)
        if dropout is None:
            return f"not measured ({why})"
        if reads == "pulses":
            continue        # only a held hand reads so
        if dropout > HEAD_GAP_S:
            out.append(f"{n}:{dropout:.2f}s")
        elif under_hand(t["touches"])[0] < HELD_S:
            out.append(f"{n}:not held")
    return ",".join(out) or ("none" if pads else "not measured (no pads)")


def watch(inputs, seconds, every=0.01, cue=None, settle=None):
    """Poll every input for seconds. inputs: name -> (Line, rest level).
    Per input: completed pulses away from rest, the longest, every change,
    whether it is away from rest at the end, and each touch's [from, to] on
    the monotonic clock. cue: (at s, callable) once.
    settle: end early once every input has been at rest that many seconds."""
    out = {k: {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False, "touches": []} for k in inputs}
    away = {k: None for k in inputs}
    prev = {k: r for k, (_, r) in inputs.items()}
    start = last = time.monotonic()
    while time.monotonic() < start + seconds:
        now = time.monotonic()
        if settle and now - last >= settle and all(a is None for a in away.values()):
            break
        if cue and now - start >= cue[0]:
            cue[1]()
            cue = None
        for k, (l, rest) in inputs.items():
            v = l.value()
            if v != prev[k]:
                last = now
                out[k]["changes"] += 1
                if v != rest:
                    away[k] = now
                elif away[k] is not None:
                    out[k]["pulses"] += 1
                    out[k]["longest_s"] = max(out[k]["longest_s"], now - away[k])
                    out[k]["touches"].append([round(away[k], 3), round(now, 3)])
                    away[k] = None
                prev[k] = v
        time.sleep(every)
    for k in inputs:
        if away[k] is not None:
            end = time.monotonic()
            out[k]["away_at_end"] = True
            out[k]["pulses"] += 1
            out[k]["longest_s"] = max(out[k]["longest_s"], end - away[k])
            out[k]["touches"].append([round(away[k], 3), round(end, 3)])
    return out


def merged(a, b):
    """Two watches of the same inputs, the second straight after the first, as
    one: a hand held across the two is one touch, its halves HEAD_GAP_S apart
    at most."""
    touches = {}
    for k in a:
        one, two = [list(t) for t in a[k]["touches"]], [list(t) for t in b[k]["touches"]]
        if a[k]["away_at_end"] and two and two[0][0] - one[-1][1] <= HEAD_GAP_S:
            two[0][0] = one.pop()[0]
        touches[k] = one + two
    return {k: {"pulses": a[k]["pulses"] + b[k]["pulses"], "longest_s": max([a[k]["longest_s"], b[k]["longest_s"]] + [t - f for f, t in touches[k]]),
                "changes": a[k]["changes"] + b[k]["changes"], "away_at_end": b[k]["away_at_end"],
                "touches": touches[k]} for k in a}


def first_touch(inputs, seconds, every=0.01):
    """Wait for any input to leave its rest; True when one does."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        for l, rest in inputs.values():
            if l.value() != rest:
                return True
        time.sleep(every)
    return False


def main():
    ap = argparse.ArgumentParser(description="Every input in one window (see the header).")
    ap.add_argument("--pins", default="/etc/lampOS/controls/controls-pins.json")
    ap.add_argument("--wait-seconds", type=float, default=300.0,
                    help="how long the lamp waits for the first touch that opens the touch window")
    ap.add_argument("--touch-seconds", type=float, default=30.0)
    ap.add_argument("--quiet-seconds", type=float, default=30.0)
    ap.add_argument("--settle-seconds", type=float, default=3.0,
                    help="after hands off, how long nothing is touched before the quiet window opens")
    ap.add_argument("--prompts", default="/var/lib/lamp-test/prompts")
    ap.add_argument("--speaker", default="device_speaker")
    ap.add_argument("--no-voice", action="store_true")
    ap.add_argument("--dry-run", action="store_true", help="read and judge, write nothing")
    ap.add_argument("--touch-from", default="",
                    help="JSON of touches already counted (servo-calibrate.py): skip the touch window")
    args = ap.parse_args()
    voice = Voice(args)
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    record = []

    try:
        profile = json.load(open(args.pins))
    except (OSError, ValueError) as e:
        print(f"input-check: cannot read {args.pins}: {e}", file=sys.stderr)
        return 2
    chip0 = profile.get("chip") or "/dev/gpiochip0"
    # The switches as the pins file names them: (key, chip, line, pull, rest).
    switches = []
    for b in profile.get("buttons", []):
        switches.append((f"BUTTON_{b['name'].upper()}", chip0, b["line"], b.get("pull", "up"),
                         1 if b.get("active_low", True) else 0))
    if profile.get("reset"):
        r = profile["reset"]
        switches.append(("RESET_BUTTON", chip0, r["line"], r.get("pull", "up"), 1 if r.get("active_low", True) else 0))
    if profile.get("privacy"):
        p = profile["privacy"]
        switches.append(("PRIVACY_SWITCH", p.get("chip", "/dev/gpiochip1"), p["line"], p.get("pull", "up"), None))

    stopped = [u for u in ("lamp-voice", "lamp-ears", "lamp-controls")
               if subprocess.run([SYSTEMCTL, "is-active", "--quiet", u]).returncode == 0]
    for u in stopped:
        subprocess.run([SYSTEMCTL, "stop", u], check=False)
    held = {}
    try:
        rest = {}
        for n in CANDIDATES:
            up, down = read_once(chip0, n, "up"), read_once(chip0, n, "down")
            print(f"pad line {n}: {'driven, rests ' + ('high' if up else 'low') if up == down else 'floating (no pad)'}")
            if up == down:
                rest[n] = up
        for n in rest:
            held[f"pad{n}"] = (Line(chip0, n, "up" if rest[n] else "down"), rest[n])
        for key, chip, line, pull, idle in switches:
            l = Line(chip, line, pull)
            # The privacy switch is a slide: its rest is wherever it is now.
            held[key] = (l, l.value() if idle is None else idle)
            print(f"{key.lower()}: {chip} line {line}, now {'at rest' if l.value() == held[key][1] else 'PRESSED'}")

        started = True
        if args.touch_from:
            counted = json.load(open(args.touch_from))
            zero = {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False}
            touch = {k: counted.get(k, zero) for k in held}
            print(f"touch: counted while calibrating ({args.touch_from})", flush=True)
            voice.say("factory_padcheck_rest")
            time.sleep(args.settle_seconds)
            print(f"quiet: {args.quiet_seconds:g} s, hands off", flush=True)
            quiet = watch(held, args.quiet_seconds)
            started = None
        else:
            voice.say("factory_inputs_wait")
            print(f"waiting up to {args.wait_seconds:g} s for the first touch or press", flush=True)
        if started is None:
            pass
        elif not first_touch(held, args.wait_seconds):
            started = False
        else:
            started = True
            voice.say("factory_inputs_touch")
            print(f"touch: {args.touch_seconds:g} s from the first touch, hold each head pad 3 s, press the button "
                  f"and the reset briefly, any order", flush=True)
        if started is None:
            pass
        elif started:
            # The first touch is still under the hand: watch() starts from rest, so it counts.
            touch = watch(held, args.touch_seconds,
                          cue=(args.touch_seconds - 10, lambda: voice.say("factory_padcheck_10")))
            voice.say("factory_padcheck_rest")
            # Touches finishing after "hands off" are touches: the quiet window
            # waits for nothing to be touched for --settle-seconds (at most 60 s).
            late = watch(held, 60, settle=args.settle_seconds)
            touch = merged(touch, late)
            print(f"quiet: {args.quiet_seconds:g} s, hands off (opened after {args.settle_seconds:g} s untouched)", flush=True)
            quiet = watch(held, args.quiet_seconds)
        else:
            touch = quiet = {k: {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False} for k in held}
            print(f"nobody touched the lamp within {args.wait_seconds:g} s", flush=True)
    finally:
        for l, _ in held.values():
            l.close()
        for u in reversed(stopped):
            subprocess.run([SYSTEMCTL, "start", u], check=False)

    path = f"/var/tmp/factory-input-check-{stamp}.json"
    try:
        json.dump({"stamp": stamp, "pad_rest": {str(n): rest[n] for n in rest},
                   "touch": touch, "quiet": quiet}, open(path, "w"), indent=1)
    except OSError:
        path = "(not kept)"

    pads, restless, problems = [], [], []
    for n in rest:
        t, q = touch[f"pad{n}"], quiet[f"pad{n}"]
        reads, dropout = pad_reads(t)
        gap = "not measured" if dropout is None else f"{dropout:.2f} s"
        print(f"pad line {n}: touch {t['pulses']} pulses, longest {t['longest_s']:.1f} s, "
              f"longest gap under a hand {gap}, reads {reads}; quiet {q['changes']} changes")
        if t["pulses"] >= 2 or t["longest_s"] >= 0.5:
            if q["changes"]:
                restless.append(n)
            else:
                pads.append({"line": n, "active_low": bool(rest[n]), "pull": "up" if rest[n] else "down",
                             "reads": reads})
    for key, _, line, _, idle in switches:
        t, q = touch[key], quiet[key]
        stuck = q["away_at_end"]
        if key == "PRIVACY_SWITCH":
            state = f"moved {t['changes']}x" if t["changes"] else "not moved"
        else:
            state = "STUCK" if stuck else (f"ok ({t['pulses']} presses)" if t["pulses"] else "NOT PRESSED")
            if stuck or not t["pulses"]:
                problems.append(f"{key.lower()} {state.lower()}")
        print(f"{key.lower()} (line {line}): {state}")
        record.append(f"{key}={state}")
    if restless:
        problems.append(f"pad lines {restless} changed with hands off (#1764)")
    if len(pads) < 2:
        problems.append(f"head pads on {[p['line'] for p in pads]}, not two or more touched twice or held")
    lines = ",".join(str(p["line"]) for p in pads)
    record.insert(0, f"HEAD_PAD_LINES={lines or 'none'}")
    record.insert(1, "HEAD_PADS=" + ",".join(f"head-{i + 1}:{p['line']}:"
                  f"{'active-low' if p['active_low'] else 'active-high'}:{p['reads']}" for i, p in enumerate(pads)))
    dropped = dropout_record([(p["line"], p["reads"]) for p in pads], touch,
                             "touches from calibration" if args.touch_from else "nobody touched the lamp")
    if re.search(r":\d", dropped):
        print(f"head pads drop out under a held hand longer than lamp-controls bridges ({HEAD_GAP_S} s): "
              f"{dropped}; a hold reads as taps, a 3 s hold may not sleep (#1700)")
    record.append(f"HEAD_PAD_DROPOUT={dropped}")
    record.append("BASE_STRIP=not read on this image (LAMP_CONTROLS_STRIP unset)")
    record.append(f"INPUTS={'PASS' if not problems else 'FAIL: ' + '; '.join(problems)}")
    for r in record:
        print(f"RECORD {r}")
    if problems:
        print(f"input-check: FAILED: {'; '.join(problems)}: nothing written (report: {path})", file=sys.stderr)
        voice.say("factory_inputs_fail", wait=True)
        return 1
    if args.dry_run:
        print(f"dry run: {args.pins} not written")
        return 0
    new = dict(profile)
    new["head_pads"] = [{"name": f"head-{i + 1}", "line": p["line"], "active_low": p["active_low"],
                         "pull": p["pull"]} for i, p in enumerate(pads)]
    new["head_rest"] = [{"name": f"head-{i + 1}", "rest": "high" if p["active_low"] else "low",
                         "reads": p["reads"]} for i, p in enumerate(pads)]
    tmp = f"{args.pins}.input-check-{stamp}"
    with open(tmp, "w") as f:
        json.dump(new, f, indent=2)
        f.write("\n")
    os.chmod(tmp, os.stat(args.pins).st_mode & 0o777)
    keep = f"{args.pins}.before-input-check-{stamp}"
    subprocess.run(["cp", "-p", args.pins, keep], check=True)
    os.replace(tmp, args.pins)
    subprocess.run([SYSTEMCTL, "restart", "lamp-controls"], check=False)
    print(f"head pads in {args.pins}; the profile's kept as {keep} (report: {path})")
    voice.say("factory_inputs_done", wait=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
