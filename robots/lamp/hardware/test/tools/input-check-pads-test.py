#!/usr/bin/env python3
# Host test for how input-check.py reads a head pad (#1700): "pulses" or
# "level", and its dropout under a held hand. Each waveform goes through
# watch() on a stand-in line and clock, then pad_reads(). No lamp, no GPIO.
#
#   python3 input-check-pads-test.py
import importlib.util, os, sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("input_check", os.path.join(HERE, "input-check.py"))
ic = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ic)


class Clock:
    now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, s):
        self.now += s


class Pad:
    """A line at rest 1, touched (0) during each (from, to) of spans."""

    def __init__(self, clock, spans):
        self.clock, self.spans = clock, spans

    def value(self):
        return 0 if any(a <= self.clock.now < b for a, b in self.spans) else 1


def watched(spans, seconds=10.0):
    clock = Clock()
    ic.time = clock
    return ic.watch({"pad37": (Pad(clock, spans), 1)}, seconds)["pad37"]


def watched_twice(spans, seconds=10.0, between=0.03):
    """The touch window, then the one that waits for hands off, as main() does."""
    clock = Clock()
    ic.time = clock
    pad = {"pad37": (Pad(clock, spans), 1)}
    first = ic.watch(pad, seconds)
    clock.sleep(between)
    return ic.merged(first, ic.watch(pad, 60, settle=3.0))["pad37"]


def train(start, on, off, until):
    out = []
    while start < until:
        out.append((start, start + on))
        start += on + off
    return out


fails = 0


def check(name, got, want):
    global fails
    fails += got != want
    print(f"{'ok  ' if got == want else 'FAIL'} {name}" + ("" if got == want else f": got {got}, wanted {want}"))


def reads(name, spans, want, dropout=None, how=watched):
    t = how(spans)
    check(f"{name}: {want}", ic.pad_reads(t)[0], want)
    if dropout is not None:
        check(f"{name}: HEAD_PAD_DROPOUT", ic.dropout_record([(37, want)], {"pad37": t}, "-"), dropout)


# A hand held on a pulsing pad: the line changes every 50-100 ms.
for ms in (50, 70, 100):
    reads(f"pulsing pad held 3 s, {ms} ms", train(1, ms / 1000, ms / 1000, 4), "pulses", "none")
# A hand held on a level pad.
reads("held 3 s", [(1, 4)], "level", "none")
reads("held to the window's end", [(8, 99)], "level", "none")
# Taps on a level pad are not pulses, slower than about 4 a second or for less
# than 1.5 s; faster for longer, they look like a pulsing pad. Nor are the gaps
# between taps dropouts: the pad was not held. (Touches 0.15 s apart or less
# are one hand to lamp-controls, so here too.)
reads("three taps, 0.2 s on and 0.4 s off", train(1, 0.2, 0.4, 2.5), "level", "37:not held")
reads("five taps, 0.15 s on and 0.5 s off", train(1, 0.15, 0.5, 4), "level", "37:not held")
reads("four taps, 0.2 s on and off", train(1, 0.2, 0.2, 2.5), "level", "37:not held")
reads("ten taps, 0.2 s on and off", train(1, 0.2, 0.2, 5), "level", "37:not held")
reads("quick taps for 3 s, 0.1 s on and 0.15 s off", train(1, 0.1, 0.15, 4), "level")
reads("quick taps for 3 s, 0.1 s on and 0.2 s off", train(1, 0.1, 0.2, 4), "level", "37:not held")
reads("a burst of very quick taps for 1 s", train(1, 0.08, 0.08, 2), "level", "37:not held")
reads("two taps", [(1, 1.2), (3, 3.2)], "level", "37:not held")
# Taps, then a hold: the hold decides, however soon after them.
reads("taps, then held 3 s", train(1, 0.2, 0.2, 2) + [(5, 8)], "level", "none")
reads("taps 0.3 s apart, then at once held 3 s", train(1, 0.2, 0.3, 2.5) + [(2.5, 5.5)], "level", "none")
# A pad that drops out under a held hand (lamp-7271).
reads("held 3 s, one dropout of 0.35 s", [(1, 2.5), (2.85, 4.5)], "level", "37:0.35s")
reads("held 3 s, dropouts lamp-controls bridges", [(1, 2), (2.1, 3), (3.1, 4)], "level", "none")
reads("held 3 s, dropouts of 0.2 s (one polled 10 ms long)", [(1, 2), (2.2, 3), (3.2, 4)], "level", "37:0.21s")
reads("held 3 s, dropouts of 0.3 s every second", train(1, 0.7, 0.3, 4), "level", "37:0.30s")
reads("held 3 s, two dropouts and a short touch between", [(1, 2.2), (2.55, 2.75), (3.15, 4.2)], "level", "37:0.40s")
reads("taps, then held 3 s with a dropout", train(1, 0.2, 0.2, 2) + [(5, 6.5), (6.85, 8)], "level", "37:0.35s")
# A hold across the "hands off" cue is one hold.
reads("held 2.4 s across hands off", [(8.8, 11.2)], "level", "none", watched_twice)
reads("a tap in each window", [(9, 9.2), (11, 11.2)], "level", "37:not held", watched_twice)

# Touches counted during servo calibration have no gaps: nothing is claimed.
cal = {"pulses": 40, "longest_s": 0.08, "changes": 80, "away_at_end": False}
check("no gaps: level, dropout unknown", ic.pad_reads(cal), ("level", None))
check("no gaps: HEAD_PAD_DROPOUT", ic.dropout_record([(37, "level")], {"pad37": cal}, "touches from calibration"),
      "not measured (touches from calibration)")
check("a 3 s touch without its times", ic.pad_reads({"longest_s": 3.0}), ("level", None))
# Two windows as one: every touch counts, and the longer hold stands.
for name, spans in (("second", [(1, 1.2), (11, 14)]), ("first", [(1, 4), (11, 11.2)])):
    m = {"pad37": watched_twice(spans)}
    check(f"two windows, held in the {name}", (m["pad37"]["pulses"], ic.dropout_record([(37, "level")], m, "-")), (2, "none"))

print("PASS" if not fails else f"{fails} FAILED")
sys.exit(1 if fails else 0)
