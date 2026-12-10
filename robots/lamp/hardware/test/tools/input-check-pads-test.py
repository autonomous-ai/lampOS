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


def reads(name, spans, want, dropout=None):
    t = watched(spans)
    check(f"{name}: {want}", ic.pad_reads(t)[0], want)
    if dropout is not None:
        check(f"{name}: HEAD_PAD_DROPOUT", ic.dropout_record([(37, want)], {"pad37": t}, "-"), dropout)


# A hand held on a pulsing pad: the line changes every 50-100 ms.
for ms in (50, 70, 100):
    reads(f"pulsing pad held 3 s, {ms} ms", train(1, ms / 1000, ms / 1000, 4), "pulses", "none")
# A hand held on a level pad.
reads("held 3 s", [(1, 4)], "level", "none")
reads("held to the window's end", [(8, 99)], "level", "none")
# Taps on a level pad are never pulses, however quick or many.
reads("four taps, 0.2 s on and off", train(1, 0.2, 0.2, 2.5), "level")
reads("ten taps, 0.2 s on and off", train(1, 0.2, 0.2, 5), "level")
reads("quick taps for 3 s, 0.1 s on and 0.15 s off", train(1, 0.1, 0.15, 4), "level")
reads("a burst of very quick taps for 1 s", train(1, 0.08, 0.08, 2), "level")
reads("two taps", [(1, 1.2), (3, 3.2)], "level", "37:not held")
# Taps, then a hold: the hold decides.
reads("taps, then held 3 s", train(1, 0.2, 0.2, 2) + [(5, 8)], "level")
# A pad that drops out under a held hand (lamp-7271).
reads("held 3 s, one dropout of 0.35 s", [(1, 2.5), (2.85, 4.5)], "level", "37:0.35s")
reads("held 3 s, dropouts lamp-controls bridges", [(1, 2), (2.1, 3), (3.1, 4)], "level", "none")

# Touches counted during servo calibration have no gaps: nothing is claimed.
cal = {"pulses": 40, "longest_s": 0.08, "changes": 80, "away_at_end": False}
check("no gaps: level, dropout unknown", ic.pad_reads(cal), ("level", None))
check("no gaps: HEAD_PAD_DROPOUT", ic.dropout_record([(37, "level")], {"pad37": cal}, "touches from calibration"),
      "not measured (touches from calibration)")
# The reviewer's two cases on #9272.
check("gaps of quick taps alone", ic.pad_reads({"longest_s": 0.2, "gaps": [0.2, 0.2, 0.2]})[0], "level")
check("a 3 s touch without gaps", ic.pad_reads({"longest_s": 3.0}), ("level", None))
# Two windows as one: the longer hold stands.
a, b = watched([(1, 1.2)]), watched([(1, 4)])
m = ic.merged({"p": a}, {"p": b})["p"]
check("merged keeps the longer hold", (m["run_s"], m["run_gaps"], m["pulses"]), (b["run_s"], b["run_gaps"], 2))

print("PASS" if not fails else f"{fails} FAILED")
sys.exit(1 if fails else 0)
