#!/usr/bin/env python3
# input-check.py — every input a person touches, in one window: the head pads,
# the button, the reset button and the privacy switch. 30 s to touch and press
# everything in any order, then 30 s hands off. The head pads are written into
# the pins file as steps.sh step 2 writes them (head_pads and head_rest, which
# lamp-controls reads, #711); every input's result is printed as RECORD lines.
#
# The main board decides the lines (kyle-aus, 7 Dec): HAT v1 or HAT v2
# (PCB_Lamp_Main_v2, robots/lamp/hardware/hat-v2), told apart by v2's slide
# switch (detect_hat below; HAT=v1|v2 in the environment sets it).
# - v1: the head pads on two (or more) of chip 0's lines 37, 96, 97 and 98,
#   which ones differs by unit: a hardware limitation (#1798, #2182). The
#   button, the reset and the privacy switch are where the pins file says.
# - v2: fixed lines (hat-v2/pinmap.md). Touch 1 and Touch 2 on chip 0 lines 99
#   and 98, LOW when touched, held with a pull-up; BT_2 (PL12) the main button
#   and BT_3 (PL5), LOW when pressed; the slide switch's two ends PL9 and PL4.
#   BT_3 has no role in the product yet: here it is pressed as v1's reset is,
#   and it ends a calibration. Never claimed on v2: line 37 (MUTE_AMP, an
#   output), 96 (the fan's tacho), 97 (ENA_PWR, wired to 3V3: never driven),
#   100 (unused) and PK24 (chip 0 line 344, 1.8 V). The pins file is left as
#   it is: lamp-controls reads v1's lines and cannot read a button on
#   gpiochip1, so a v2 lamp's pins wait for lampOS.
#   Every v2 input is read through the hardware team's filter (handoff of
#   8 Dec, code/drivers/hat_inputs.py and hat_test.py): a pad counts as
#   touched after 80 ms LOW and as released after 100 ms high, and a new touch
#   waits 250 ms after a release; the buttons and the slide take 30 ms each
#   way. The lit LED ring makes the touch chips blink LOW for a few ms; those
#   blinks are dropped and counted.
#
# Run on the lamp, as root:
#
#   input-check.py            30 s touch and press, 30 s hands off, write the pins
#   input-check.py --dry-run  the same reading, nothing written
#   input-check.py --touch-from FILE   the touches and presses already counted
#                             (servo-calibrate.py, while the joints were moved:
#                             kyle-aus 10 Nov), so only the quiet window is read
#   input-check.py --detect   print HAT=v1|v2 (why) and exit: 0 known, 1 not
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
# Each touch of a pad in the touch window is answered with its number, "one" or
# "two" (Voice.pad; servo-calibrate.py does the same), so a person hears at
# once which pad the lamp felt.
# A pad: a driven candidate touched twice or held 0.5 s, still when quiet, as
# steps.sh judges. Its head_rest "reads" (#1700, lamp-7271 against lamp-340d,
# 1 Dec): "pulses" only when its touches came as fast pulses, every gap
# between them inside lamp-controls' 0.25 s (PULSE_GAP_US); otherwise "level".
# Choosing from the longest touch alone wrote "pulses" whenever the person
# tapped quickly, and a pad that drops out 0.3-0.4 s under a held hand then
# reads as taps: no stroke, no 3 s hold to sleep. A pad whose touches drop out
# longer than lamp-controls bridges (0.15 s, HEAD_GAP_US) is recorded as
# HEAD_PAD_DROPOUT: hold and sleep will be weak on it. Hold one pad still for
# 3 s in the touch window so the dropout shows. Pass: two or more pads, the button and the reset each
# pressed, nothing stuck. The privacy switch is recorded, moved or not. On v2
# both pads, BT_2 and BT_3 must pass; the slide switch is recorded (SLIDE_SWITCH)
# and fails only with both ends low at once (a short).
#
# lamp-controls is stopped while the lines are read (lamp-voice and lamp-ears
# before it, as steps.sh does), so a reset held here resets nothing; all are
# started again after, however this ends. The profile is kept as
# PINS.before-input-check-STAMP and the new pins renamed over it.
#
# Exit 0 pass (pins written, or left as they are on v2), 1 fail (nothing
# written), 2 could not run.
# Python 3 standard library only.

import argparse, fcntl, json, os, struct, subprocess, sys, time

CANDIDATES = [37, 96, 97, 98]
INPUT, PULL_UP, PULL_DOWN = 1 << 2, 1 << 8, 1 << 9
CHIP1 = "/dev/gpiochip1"
# v2's slide switch holds PL4 (chip 1 line 4) at a level in either position:
# the HAT's 10k pull-up, or the switch's ground. v1 wires nothing to PL4, and
# it follows each pull (lamp-74ff, 7 Dec; its PL12 is held low, so PL12 tells
# nothing). PL5 (BT_3, pulled up on v2 where PK24 is bridged to it) is read
# beside it for the record. Each is read as an input, never driven.
HAT_PROBE = [("PL4", 4), ("PL5", 5)]
V2_PADS = {99: "Touch 1", 98: "Touch 2"}
# (key, chip, line, pull, rest): rest None is a slide's end, at rest where it is.
V2_SWITCHES = [("BUTTON_PRIMARY", CHIP1, 12, "up", 1), ("BUTTON_BT3", CHIP1, 5, "up", 1),
               ("SLIDE_PL9", CHIP1, 9, "up", None), ("SLIDE_PL4", CHIP1, 4, "up", None)]
# The press that ends a calibration (servo-calibrate.py).
END_PRESS = {"v1": "RESET_BUTTON", "v2": "BUTTON_BT3"}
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


# HAT v2's filter, (away, back, lock) in seconds, as the hardware team's
# handoff of 8 Dec sets it (hat_inputs.py TOUCH_FILTER, hat_test.py DEBOUNCE).
V2_PAD_FILTER = (0.08, 0.10, 0.25)
V2_SWITCH_FILTER = (0.03, 0.03, 0.0)


class Filtered:
    """A line read through a filter: value() is the filtered level. A change
    counts once the line has held it for `away` s (leaving rest) or `back` s
    (returning to rest); leaving rest again waits `lock` s after a return. A
    change that flips back sooner is a glitch: counted, never reported."""

    def __init__(self, line, rest, times, clock=time.monotonic):
        self.line, self.rest, self.clock = line, rest, clock
        self.away_s, self.back_s, self.lock_s = times
        self.raw = self.level = line.value()
        self.edge_at = None                     # when the raw level last changed
        self.back_at = -9.0                     # when the level last returned to rest
        self.glitches, self.glitch_max_ms = 0, 0.0

    def value(self):
        now, v = self.clock(), self.line.value()
        if v != self.raw:
            if v == self.level and self.edge_at is not None:
                self.glitches += 1
                self.glitch_max_ms = max(self.glitch_max_ms, round((now - self.edge_at) * 1000, 1))
            self.raw, self.edge_at = v, now
        elif v != self.level and self.edge_at is not None:
            leaving = v != self.rest
            if now - self.edge_at >= (self.away_s if leaving else self.back_s) and \
                    not (leaving and now - self.back_at < self.lock_s):
                self.level, self.edge_at = v, None
                if not leaving:
                    self.back_at = now
        return self.level

    def close(self):
        self.line.close()


def detect_hat(env=os.environ):
    """("v1" | "v2" | "unknown", why): HAT=v1|v2 in env, else PL4 read with
    each pull: wired (the same both ways) is v2, floating is v1."""
    if env.get("HAT") in ("v1", "v2"):
        return env["HAT"], "HAT set"
    seen = {}
    for name, line in HAT_PROBE:
        try:
            up, down = read_once(CHIP1, line, "up"), read_once(CHIP1, line, "down")
            seen[name] = "wired" if up == down else "floating"
        except OSError as e:
            seen[name] = f"unread ({e.strerror or e})"
    why = ", ".join(f"{name} {state}" for name, state in seen.items())
    return {"wired": "v2", "floating": "v1"}.get(seen["PL4"], "unknown"), why


def board_inputs(hat, profile):
    """(chip 0, pad candidates, switches) for the board. Switches are (key,
    chip, line, pull, rest); v1's come from the pins file, v2's are fixed."""
    chip0 = profile.get("chip") or "/dev/gpiochip0"
    if hat == "v2":
        return chip0, list(V2_PADS), list(V2_SWITCHES)
    switches = []
    for b in profile.get("buttons", []):
        switches.append((f"BUTTON_{b['name'].upper()}", chip0, b["line"], b.get("pull", "up"),
                         1 if b.get("active_low", True) else 0))
    if profile.get("reset"):
        r = profile["reset"]
        switches.append(("RESET_BUTTON", chip0, r["line"], r.get("pull", "up"), 1 if r.get("active_low", True) else 0))
    if profile.get("privacy"):
        p = profile["privacy"]
        switches.append(("PRIVACY_SWITCH", p.get("chip", CHIP1), p["line"], p.get("pull", "up"), None))
    return chip0, CANDIDATES, switches


def open_inputs(hat, profile):
    """Every input held as (Line, rest) by name, the pads' rests by line, the
    switches, and a line said per input. v1's pads: the candidates that read
    the same with each pull (driven by a pad's chip, resting at that level).
    v2's two pads rest high, LOW when touched."""
    chip0, candidates, switches = board_inputs(hat, profile)
    rest, said, held = {}, [], {}
    try:
        for n in candidates:
            up, down = read_once(chip0, n, "up"), read_once(chip0, n, "down")
            if hat == "v2":
                rest[n] = 1
                said.append(f"pad line {n}: {V2_PADS[n]}, reads {'high' if up else 'LOW (touched)'} "
                            f"with a pull-up, {'high' if down else 'low'} with a pull-down")
            else:
                said.append(f"pad line {n}: {'driven, rests ' + ('high' if up else 'low') if up == down else 'floating (no pad)'}")
                if up == down:
                    rest[n] = up
        for n in rest:
            l = Line(chip0, n, "up" if rest[n] else "down")
            held[f"pad{n}"] = (Filtered(l, rest[n], V2_PAD_FILTER) if hat == "v2" else l, rest[n])
        for key, chip, line, pull, idle in switches:
            l = Line(chip, line, pull)
            # A slide's end: its rest is wherever it is now.
            r = l.value() if idle is None else idle
            held[key] = (Filtered(l, r, V2_SWITCH_FILTER) if hat == "v2" else l, r)
            said.append(f"{key.lower()}: {chip} line {line}, now {'at rest' if l.value() == r else 'PRESSED'}")
    except OSError:
        for l, _ in held.values():
            l.close()
        raise
    return held, rest, switches, said


def slide_state(pl9, pl4):
    """v2's slide switch from its two ends' levels (hat-v2/docs/03 3.9)."""
    return {(0, 1): "position 1", (1, 0): "position 2", (1, 1): "between positions",
            (0, 0): "SHORT (both ends low)"}[(pl9, pl4)]


def pad_numbers(names):
    """Each head pad's number as it is said when touched, by its input's name:
    1, 2 in the order they are held (v2: Touch 1, Touch 2; v1: by line)."""
    return {k: i for i, k in enumerate((k for k in names if k.startswith("pad")), 1)}


class Voice:
    """The lamp's prompts, one at a time: the speaker is held by whichever
    plays, and a second player would find it busy and stay silent."""

    def __init__(self, args):
        self.args = args
        self.player, self.number = None, None

    def playing(self):
        return self.player is not None and self.player.poll() is None

    def say(self, key, wait=False):
        path = os.path.join(self.args.prompts, key + ".wav")
        if self.args.no_voice or not os.path.exists(path):
            return
        if self.playing():
            self.player.terminate()
            self.player.wait(timeout=5)
        self.number = None
        self.player = subprocess.Popen([APLAY, "-q", "-D", self.args.speaker, path],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if wait:
            self.player.wait(timeout=20)

    def pad(self, n):
        """A head pad's number ("one", "two") as it is touched (kyle-aus, 10 Dec).
        It cuts a prompt short, so no touch is silent; the same pad again
        waits for its own number to end, as a flickering pad would stutter."""
        if self.playing() and self.number == n:
            return
        self.say(f"factory_number_{n}")
        self.number = n


# lamp-controls' touch.rs: a pulse pad stays touched PULSE_GAP_US after its
# last change; a level pad's hand ends after a release longer than HEAD_GAP_US.
PULSE_GAP_S = 0.25
HEAD_GAP_S = 0.15
# A release shorter than this, then a touch again, is the same hand still there.
GAP_SAME_HAND_S = 1.0


def pad_reads(t):
    """A pad's head_rest "reads" and its longest dropout under a hand (s, or 0).
    pulses: three or more fast gaps, all inside PULSE_GAP_S, never held 0.5 s."""
    gaps = t.get("gaps", [])
    dropout = max(gaps, default=0.0)
    pulses = t["longest_s"] < 0.5 and len(gaps) >= 3 and dropout <= PULSE_GAP_S
    return ("pulses" if pulses else "level"), dropout


# v2's slide switch shorted (both ends low) at any poll of any window, not
# only where it started: (window, s into it) of the first, and the polls seen.
SLIDE_SHORT = {"first": None, "polls": 0}


def note_short(values, window, at):
    """Count a poll whose two slide ends both read low (v2 only)."""
    if values.get("SLIDE_PL9") == 0 and values.get("SLIDE_PL4") == 0:
        SLIDE_SHORT["polls"] += 1
        if SLIDE_SHORT["first"] is None:
            SLIDE_SHORT["first"] = (window, round(at, 2))


def watch(inputs, seconds, every=0.01, cue=None, settle=None, window="watch", on_touch=None):
    """Poll every input for seconds. inputs: name -> (Line, rest level).
    Per input: completed pulses away from rest, the longest, every change,
    and whether it is away from rest at the end. cue: (at s, callable) once.
    settle: end early once every input has been at rest that many seconds.
    on_touch: called with an input's name as it leaves its rest.
    Every poll also checks v2's slide for a short (SLIDE_SHORT)."""
    out = {k: {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False, "gaps": []} for k in inputs}
    away = {k: None for k in inputs}
    back = {k: None for k in inputs}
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
                    if on_touch:
                        on_touch(k)
                    # The gap since its last release, when short enough to be
                    # the same hand still there.
                    if back[k] is not None and now - back[k] < GAP_SAME_HAND_S:
                        out[k]["gaps"].append(round(now - back[k], 3))
                elif away[k] is not None:
                    back[k] = now
                    out[k]["pulses"] += 1
                    out[k]["longest_s"] = max(out[k]["longest_s"], now - away[k])
                    away[k] = None
                prev[k] = v
        note_short(prev, window, now - start)
        time.sleep(every)
    for k in inputs:
        if away[k] is not None:
            out[k]["away_at_end"] = True
            out[k]["pulses"] += 1
            out[k]["longest_s"] = max(out[k]["longest_s"], time.monotonic() - away[k])
    return out


def merged(a, b):
    """Two watches of the same inputs as one."""
    return {k: {"pulses": a[k]["pulses"] + b[k]["pulses"], "longest_s": max(a[k]["longest_s"], b[k]["longest_s"]),
                "changes": a[k]["changes"] + b[k]["changes"], "away_at_end": b[k]["away_at_end"],
                "gaps": a[k].get("gaps", []) + b[k].get("gaps", [])} for k in a}


def first_touch(inputs, seconds, every=0.01):
    """Wait for any input to leave its rest; True when one does. Every poll
    also checks v2's slide for a short (SLIDE_SHORT)."""
    start = time.monotonic()
    while time.monotonic() < start + seconds:
        values = {k: l.value() for k, (l, _) in inputs.items()}
        note_short(values, "waiting", time.monotonic() - start)
        if any(values[k] != rest for k, (_, rest) in inputs.items()):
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
    ap.add_argument("--detect", action="store_true", help="print HAT=v1|v2 (why) and exit")
    args = ap.parse_args()
    hat, why = detect_hat()
    if args.detect:
        print(f"HAT={hat} ({why})")
        return 0 if hat in ("v1", "v2") else 1
    voice = Voice(args)
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    record = []
    if hat not in ("v1", "v2"):
        print(f"input-check: the main board is neither v1 nor v2 ({why}): HAT=v1|v2 sets it", file=sys.stderr)
        return 2
    print(f"board: HAT {hat} ({why})", flush=True)

    try:
        profile = json.load(open(args.pins))
    except (OSError, ValueError) as e:
        print(f"input-check: cannot read {args.pins}: {e}", file=sys.stderr)
        return 2

    stopped = [u for u in ("lamp-voice", "lamp-ears", "lamp-controls")
               if subprocess.run([SYSTEMCTL, "is-active", "--quiet", u]).returncode == 0]
    for u in stopped:
        subprocess.run([SYSTEMCTL, "stop", u], check=False)
    held = {}
    try:
        SLIDE_SHORT.update(first=None, polls=0)     # this run's windows only
        held, rest, switches, said = open_inputs(hat, profile)
        for s in said:
            print(s)
        # v2's slide switch where it starts, before any hand moves it.
        slide_start = (slide_state(held["SLIDE_PL9"][1], held["SLIDE_PL4"][1])
                       if "SLIDE_PL9" in held and "SLIDE_PL4" in held else None)

        started = True
        if args.touch_from:
            counted = json.load(open(args.touch_from))
            zero = {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False}
            touch = {k: counted.get(k, zero) for k in held}
            print(f"touch: counted while calibrating ({args.touch_from})", flush=True)
            voice.say("factory_padcheck_rest")
            time.sleep(args.settle_seconds)
            print(f"quiet: {args.quiet_seconds:g} s, hands off", flush=True)
            quiet = watch(held, args.quiet_seconds, window="quiet")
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
            print(f"touch: {args.touch_seconds:g} s from the first touch, touch each head pad, press the button "
                  f"and the reset briefly, any order", flush=True)
        if started is None:
            pass
        elif started:
            # The first touch is still under the hand: watch() starts from rest, so it counts.
            # The prompt just started answers it; each later touch of a pad says its number.
            numbers, opened = pad_numbers(held), time.monotonic()

            def touched(k):
                if k in numbers and time.monotonic() - opened > 0.3:
                    voice.pad(numbers[k])

            touch = watch(held, args.touch_seconds, window="touch", on_touch=touched,
                          cue=(args.touch_seconds - 10, lambda: voice.say("factory_padcheck_10")))
            voice.say("factory_padcheck_rest")
            # Touches finishing after "hands off" are touches: the quiet window
            # waits for nothing to be touched for --settle-seconds (at most 60 s).
            late = watch(held, 60, settle=args.settle_seconds, window="touch")
            touch = merged(touch, late)
            print(f"quiet: {args.quiet_seconds:g} s, hands off (opened after {args.settle_seconds:g} s untouched)", flush=True)
            quiet = watch(held, args.quiet_seconds, window="quiet")
        else:
            touch = quiet = {k: {"pulses": 0, "longest_s": 0.0, "changes": 0, "away_at_end": False} for k in held}
            print(f"nobody touched the lamp within {args.wait_seconds:g} s", flush=True)
    finally:
        # v2: the blinks the filter dropped, per input, before the lines close.
        glitches = {k: (l.glitches, l.glitch_max_ms) for k, (l, _) in held.items() if isinstance(l, Filtered)}
        for l, _ in held.values():
            l.close()
        for u in reversed(stopped):
            subprocess.run([SYSTEMCTL, "start", u], check=False)

    path = f"/var/tmp/factory-input-check-{stamp}.json"
    try:
        json.dump({"stamp": stamp, "pad_rest": {str(n): rest[n] for n in rest},
                   "touch": touch, "quiet": quiet,
                   "glitches": {k: {"count": c, "longest_ms": m} for k, (c, m) in glitches.items()}},
                  open(path, "w"), indent=1)
    except OSError:
        path = "(not kept)"
    if glitches:
        dropped = [f"{k} {c} (longest {m:g} ms)" for k, (c, m) in glitches.items() if c]
        print("HAT v2 filter: pads 80 ms to touch, 100 ms to release, 250 ms lock; buttons and slide 30 ms; "
              f"blinks dropped: {', '.join(dropped) or 'none'}", flush=True)

    pads, restless, problems, dropouts = [], [], [], []
    for n in rest:
        t, q = touch[f"pad{n}"], quiet[f"pad{n}"]
        reads, dropout = pad_reads(t)
        print(f"pad line {n}: touch {t['pulses']} pulses, longest {t['longest_s']:.1f} s, "
              f"longest gap under a hand {dropout:.2f} s, reads {reads}; quiet {q['changes']} changes")
        if t["pulses"] >= 2 or t["longest_s"] >= 0.5:
            if q["changes"]:
                restless.append(n)
            else:
                pads.append({"line": n, "active_low": bool(rest[n]), "pull": "up" if rest[n] else "down",
                             "reads": reads})
                if reads == "level" and dropout > HEAD_GAP_S:
                    dropouts.append(f"{n}:{dropout:.2f}s")
    slide = {}                                  # v2: each end's changes, by name
    for key, _, line, _, idle in switches:
        t, q = touch[key], quiet[key]
        stuck = q["away_at_end"]
        if key.startswith("SLIDE_"):
            slide[key[len("SLIDE_"):]] = t["changes"]
            continue
        if idle is None:                        # v1's privacy slide: recorded, moved or not
            state = f"moved {t['changes']}x" if t["changes"] else "not moved"
        else:
            state = "STUCK" if stuck else (f"ok ({t['pulses']} presses)" if t["pulses"] else "NOT PRESSED")
            if stuck or not t["pulses"]:
                problems.append(f"{key.lower()} {state.lower()}")
        print(f"{key.lower()} (line {line}): {state}")
        record.append(f"{key}={state}")
    if slide:
        # Both ends change when it slides; one end alone is an end not wired.
        moved = {end: n for end, n in slide.items() if n}
        if slide_start.startswith("SHORT"):
            state = slide_start
            problems.append("slide switch: PL9 and PL4 both low, a short")
        elif SLIDE_SHORT["first"]:
            window, at = SLIDE_SHORT["first"]
            state = (f"SHORT (both ends low) in the {window} window at {at:g} s, "
                     f"{SLIDE_SHORT['polls']} polls (from {slide_start})")
            problems.append(f"slide switch: PL9 and PL4 both low in the {window} window, a short")
        elif not moved:
            state = f"not moved ({slide_start})"
        elif len(moved) == len(slide):
            state = f"moved {max(moved.values())}x, both ends (from {slide_start})"
        else:
            still = ", ".join(end for end in slide if end not in moved)
            state = (", ".join(f"{end} moved {n}x" for end, n in moved.items())
                     + f", {still} not: one end not wired (from {slide_start})")
        print(f"slide_switch (PL9, PL4): {state}")
        record.append(f"SLIDE_SWITCH={state}")
    if restless:
        problems.append(f"pad lines {restless} changed with hands off (#1764)")
    if len(pads) < 2:
        problems.append(f"head pads on {[p['line'] for p in pads]}, not two or more touched twice or held")
    lines = ",".join(str(p["line"]) for p in pads)
    record.insert(0, f"HEAD_PAD_LINES={lines or 'none'}")
    record.insert(1, "HEAD_PADS=" + ",".join(f"head-{i + 1}:{p['line']}:"
                  f"{'active-low' if p['active_low'] else 'active-high'}:{p['reads']}" for i, p in enumerate(pads)))
    if dropouts:
        print(f"head pads drop out under a held hand longer than lamp-controls bridges ({HEAD_GAP_S} s): "
              f"{', '.join(dropouts)}; a hold reads as taps, a 3 s hold may not sleep (#1700)")
    record.append(f"HEAD_PAD_DROPOUT={','.join(dropouts) or 'none'}")
    record.append("BASE_STRIP=not read on this image (LAMP_CONTROLS_STRIP unset)")
    if hat == "v2":
        record.append("PINS_FILE=not written (HAT v2: lamp-controls reads v1's lines)")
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
    if hat == "v2":
        # lamp-controls reads its buttons and reset on the pins file's one chip
        # and its pads as v1 wires them: a v2 profile waits for lampOS.
        print(f"HAT v2: {args.pins} left as it is (report: {path})")
        voice.say("factory_inputs_done", wait=True)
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
