#!/usr/bin/env python3
# Host test for input-check.py's two boards, HAT v1 and HAT v2, on stand-in
# GPIO lines: no lamp, no gpiochip. Checks that the board is told by PL4 (wired
# on v2 in either slide position, floating on v1, HAT= over both, a busy line
# unknown); that v2 reads only its own lines (pads 99/98 with a pull-up, BT_2,
# BT_3 and the slide's two ends on chip 1) and never 37, 96, 97, 100 or PK24;
# that a touched pad says its number; that a v2 run passes with both pads, BT_2 and BT_3 and leaves the pins file
# as it is, fails on a BT_3 never pressed and on a shorted slide, and names a
# slide end that never moved; that a v1 run still writes the head pads; and
# that servo-calibrate.py ends a v2 calibration on BT_3.
#
#   python3 input-check-test.py
import argparse, ast, contextlib, errno, importlib.util, io, json, os, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, file))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


ic = load("input_check", "input-check.py")
ic.SYSTEMCTL = "true"
CHIP0, CHIP1 = "/dev/gpiochip0", "/dev/gpiochip1"
FORBIDDEN = {(CHIP0, 37), (CHIP0, 96), (CHIP0, 97), (CHIP0, 100), (CHIP0, 344)}


class Board:
    """Stand-in lines: (chip, line) -> a level, "float" (follows the pull) or
    "busy". Every line ever claimed is kept."""

    def __init__(self, levels):
        self.levels = levels
        self.claimed = []

    def level(self, chip, line, pull):
        v = self.levels.get((chip, line), "float")
        if v == "busy":
            raise OSError(errno.EBUSY, "Device or resource busy")
        return (1 if pull == "up" else 0) if v == "float" else v

    def install(self):
        board = self

        class Line:
            def __init__(self, chip, line, pull):
                board.claimed.append((chip, line))
                self.v = board.level(chip, line, pull)

            def value(self):
                return self.v

            def close(self):
                pass

        ic.Line = Line
        ic.read_once = lambda chip, line, pull: Line(chip, line, pull).value()
        return self


V1_PINS = {"chip": CHIP0, "every_ms": 5,
           "buttons": [{"name": "primary", "line": 99, "active_low": True, "pull": "up"}],
           "head_pads": [], "reset": {"name": "reset", "line": 100, "active_low": True, "pull": "up"},
           "privacy": {"chip": CHIP1, "line": 9, "active_low": True, "pull": "up"}}
# v2 at rest: pads high, BT_2 and BT_3 high, the slide in position 1 (PL9 low).
V2_REST = {(CHIP0, 99): 1, (CHIP0, 98): 1, (CHIP1, 12): 1, (CHIP1, 5): 1, (CHIP1, 9): 0, (CHIP1, 4): 1}
# v1 at rest: pads on 96 and 98 driven low, PL12 held low, PL4/PL5 floating.
V1_REST = {(CHIP0, 96): 0, (CHIP0, 98): 0, (CHIP0, 99): 1, (CHIP0, 100): 1, (CHIP1, 9): 1, (CHIP1, 12): 0}


def pressed(n=2, longest=0.3):
    return {"pulses": n, "longest_s": longest, "changes": 2 * n, "away_at_end": False, "gaps": []}


def run(board, pins, counted, *extra):
    """input-check.py on the stand-in board, touches from counted: (exit, out, pins after)."""
    board.install()
    with tempfile.TemporaryDirectory() as d:
        pins_path, touch_path = os.path.join(d, "controls-pins.json"), os.path.join(d, "touch.json")
        before = json.dumps(pins, indent=2) + "\n"
        open(pins_path, "w").write(before)
        json.dump(counted, open(touch_path, "w"))
        sys.argv = ["input-check.py", "--pins", pins_path, "--touch-from", touch_path, "--no-voice",
                    "--settle-seconds", "0.01", "--quiet-seconds", "0.05", *extra]
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            rc = ic.main()
        after = open(pins_path).read()
        return rc, out.getvalue(), (None if after == before else json.loads(after))


def records(out):
    return dict(l[len("RECORD "):].split("=", 1) for l in out.splitlines() if l.startswith("RECORD "))


def check(name, cond, detail=""):
    print(f"{'ok  ' if cond else 'FAIL'} {name}{': ' + detail if detail and not cond else ''}")
    return cond


def main():
    ok = True
    env = {}
    # The board, told by PL4.
    ok &= check("v1: PL4 and PL5 floating", Board(V1_REST).install() and ic.detect_hat(env)
                == ("v1", "PL4 floating, PL5 floating"))
    ok &= check("v2: slide in position 1 (PL4 high)", Board(V2_REST).install() and ic.detect_hat(env)[0] == "v2")
    ok &= check("v2: slide in position 2 (PL4 low)",
                Board({**V2_REST, (CHIP1, 9): 1, (CHIP1, 4): 0}).install() and ic.detect_hat(env)[0] == "v2")
    ok &= check("v2: BT_3 not bridged to PL5 is still v2",
                Board({**V2_REST, (CHIP1, 5): "float"}).install() and ic.detect_hat(env)
                == ("v2", "PL4 wired, PL5 floating"))
    hat, why = Board({(CHIP1, 4): "busy"}).install() and ic.detect_hat(env)
    ok &= check("PL4 busy: unknown", hat == "unknown" and "unread" in why, why)
    ok &= check("HAT=v1 over a v2 board", Board(V2_REST).install() and ic.detect_hat({"HAT": "v1"})[0] == "v1")

    # v2 reads its own lines only.
    chip0, pads, switches = ic.board_inputs("v2", V1_PINS)
    lines = {(chip0, n) for n in pads} | {(c, l) for _, c, l, _, _ in switches}
    ok &= check("v2 lines", lines == {(CHIP0, 99), (CHIP0, 98), (CHIP1, 12), (CHIP1, 5), (CHIP1, 9), (CHIP1, 4)},
                str(sorted(lines)))
    ok &= check("v1 lines from the pins file", [s[:3] for s in ic.board_inputs("v1", V1_PINS)[2]]
                == [("BUTTON_PRIMARY", CHIP0, 99), ("RESET_BUTTON", CHIP0, 100), ("PRIVACY_SWITCH", CHIP1, 9)])

    # A v2 run: both pads, BT_2, BT_3 and the slide moved.
    v2_touched = {"pad99": pressed(), "pad98": pressed(3), "BUTTON_PRIMARY": pressed(1),
                  "BUTTON_BT3": pressed(1), "SLIDE_PL9": pressed(1), "SLIDE_PL4": pressed(1)}
    os.environ.pop("HAT", None)
    board = Board(V2_REST)
    rc, out, written = run(board, V1_PINS, v2_touched)
    r = records(out)
    ok &= check("v2 pass", rc == 0 and r.get("INPUTS") == "PASS", out)
    ok &= check("v2 pads 99 and 98, active low", r.get("HEAD_PAD_LINES") == "99,98"
                and r.get("HEAD_PADS", "").count("active-low") == 2, r.get("HEAD_PADS", ""))
    ok &= check("v2 slide both ends", r.get("SLIDE_SWITCH") == "moved 2x, both ends (from position 1)",
                r.get("SLIDE_SWITCH", ""))
    ok &= check("v2 pins file left as it is", written is None and r.get("PINS_FILE", "").startswith("not written"))
    ok &= check("v2 never claims 37, 96, 97, 100 or PK24", not FORBIDDEN & set(board.claimed),
                str(sorted(FORBIDDEN & set(board.claimed))))

    rc, out, written = run(Board(V2_REST), V1_PINS, {**v2_touched, "BUTTON_BT3": pressed(0)})
    ok &= check("v2 BT_3 never pressed fails", rc == 1 and "button_bt3 not pressed" in records(out).get("INPUTS", ""),
                records(out).get("INPUTS", ""))
    rc, out, _ = run(Board({**V2_REST, (CHIP1, 9): 0, (CHIP1, 4): 0}), V1_PINS, v2_touched)
    ok &= check("v2 slide short fails", rc == 1 and records(out).get("SLIDE_SWITCH", "").startswith("SHORT"), out)
    # A short that starts after the slide was read at rest, in a window, fails too.
    class ShortingBoard(Board):
        """v2 at rest, then PL4 low after its first two reads: both ends low."""
        def install(self):
            super().install()
            base = ic.Line

            class Line(base):
                def __init__(self, chip, line, pull):
                    super().__init__(chip, line, pull)
                    self.at, self.calls = (chip, line), 0

                def value(self):
                    self.calls += 1
                    return 0 if self.at == (CHIP1, 4) and self.calls > 2 else self.v
            ic.Line = Line
            return self
    rc, out, _ = run(ShortingBoard(V2_REST), V1_PINS, v2_touched, "--quiet-seconds", "0.3")
    ok &= check("v2 slide short in the quiet window fails", rc == 1 and records(out).get("SLIDE_SWITCH", "")
                .startswith("SHORT (both ends low) in the quiet window"), records(out).get("SLIDE_SWITCH", ""))
    rc, out, _ = run(Board(V2_REST), V1_PINS, {**v2_touched, "SLIDE_PL4": pressed(0)})
    ok &= check("v2 slide end not wired is named", rc == 0 and "PL4 not: one end not wired"
                in records(out).get("SLIDE_SWITCH", ""), records(out).get("SLIDE_SWITCH", ""))
    rc, out, _ = run(Board(V2_REST), V1_PINS, {**v2_touched, "pad98": pressed(0)})
    ok &= check("v2 one pad only fails", rc == 1 and "head pads on [99]" in records(out).get("INPUTS", ""),
                records(out).get("INPUTS", ""))

    # A v1 run still writes the head pads it finds.
    v1_touched = {"pad96": pressed(), "pad98": pressed(), "BUTTON_PRIMARY": pressed(1),
                  "RESET_BUTTON": pressed(1), "PRIVACY_SWITCH": pressed(1)}
    rc, out, written = run(Board(V1_REST), V1_PINS, v1_touched)
    ok &= check("v1 pass, pins written", rc == 0 and written is not None
                and [p["line"] for p in written["head_pads"]] == [96, 98]
                and all(not p["active_low"] for p in written["head_pads"]), out)
    ok &= check("v1 privacy recorded as before", records(out).get("PRIVACY_SWITCH") == "moved 2x"
                and "SLIDE_SWITCH" not in records(out))

    # HAT v2's filter (the hardware team's handoff of 8 Dec): the lit ring's
    # blinks are dropped and counted, a touch counts after 80 ms, a release
    # after 100 ms, a new touch waits 250 ms after a release; buttons 30 ms.
    def filtered(samples, times=ic.V2_PAD_FILTER, rest=1, every=0.005):
        """(Filtered, [(t, level)]) over samples of (raw level, seconds held)."""
        t = [0.0]

        class Raw:
            v = rest

            def value(self):
                return self.v

        raw = Raw()
        f = ic.Filtered(raw, rest, times, clock=lambda: t[0])
        seen = []
        for level, secs in samples:
            raw.v = level
            end = t[0] + secs
            while t[0] < end - 1e-9:
                seen.append((round(t[0], 3), f.value()))
                t[0] += every
        return f, seen

    def touches(seen, rest=1):
        """When each filtered touch began."""
        return [t for (t, v), (_, p) in zip(seen[1:], seen) if v != rest and p == rest]

    f, seen = filtered([(1, 0.1)] + [(0, 0.012), (1, 0.15)] * 6)
    ok &= check("v2 filter drops the ring's blinks", touches(seen) == [] and f.glitches == 6
                and f.glitch_max_ms == 15.0, f"{touches(seen)} {f.glitches} {f.glitch_max_ms}")
    f, seen = filtered([(1, 0.1), (0, 0.06), (1, 0.2)])
    ok &= check("v2 filter drops a 60 ms touch", touches(seen) == [] and f.glitches == 1, f"{touches(seen)}")
    f, seen = filtered([(1, 0.1), (0, 0.3), (1, 0.3)])
    ok &= check("v2 filter counts a touch after 80 ms, the release after 100 ms",
                touches(seen) == [0.18] and seen[-1][1] == 1
                and next(t for t, v in seen if t > 0.4 and v == 1) == 0.5, f"{touches(seen)}")
    f, seen = filtered([(1, 0.1), (0, 0.2), (1, 0.12), (0, 0.4), (1, 0.3)])
    ok &= check("v2 filter holds a new touch 250 ms after a release", touches(seen) == [0.18, 0.65], f"{touches(seen)}")
    f, seen = filtered([(1, 0.05), (0, 0.02), (1, 0.05), (0, 0.05), (1, 0.05)], times=ic.V2_SWITCH_FILTER)
    ok &= check("v2 filter: a button counts after 30 ms", touches(seen) == [0.15], f"{touches(seen)}")
    Board(V2_REST).install()
    held, _, _, _ = ic.open_inputs("v2", V1_PINS)
    ok &= check("v2 inputs read through the filter", len(held) == 6
                and all(isinstance(l, ic.Filtered) for l, _ in held.values())
                and held["pad99"][0].away_s == 0.08 and held["BUTTON_BT3"][0].away_s == 0.03, f"{held}")
    Board(V1_REST).install()
    held, _, _, _ = ic.open_inputs("v1", V1_PINS)
    ok &= check("v1 inputs read as they are", not any(isinstance(l, ic.Filtered) for l, _ in held.values()))

    # Each pad says its number as it is touched: Touch 1 "one", Touch 2 "two".
    ok &= check("v2 pad numbers", ic.pad_numbers(v2_touched) == {"pad99": 1, "pad98": 2}, str(ic.pad_numbers(v2_touched)))
    ok &= check("v1 pad numbers by line", ic.pad_numbers(held) == {"pad96": 1, "pad98": 2}, str(ic.pad_numbers(held)))

    class Steps:
        """A pad's line that reads each level in turn, then the last one."""

        def __init__(self, *levels):
            self.levels = list(levels)

        def value(self):
            return self.levels.pop(0) if len(self.levels) > 1 else self.levels[0]

    said = []
    ic.watch({"pad99": (Steps(1, 0, 0, 1, 0, 1), 1), "pad98": (Steps(1, 1, 1, 1, 1, 0), 1)}, 0.1, on_touch=said.append)
    ok &= check("on_touch at each touch, not at a release", said == ["pad99", "pad99", "pad98"], str(said))

    class Player:
        """A stand-in aplay that plays until it is told to stop."""
        log = []

        def __init__(self, cmd, **_):
            self.name, self.on = os.path.basename(cmd[-1])[:-len(".wav")], True
            Player.log.append(self.name)

        def poll(self):
            return None if self.on else 0

        def terminate(self):
            self.on = False
            Player.log.append("cut " + self.name)

        def wait(self, timeout=None):
            self.on = False

    popen = ic.subprocess.Popen
    with tempfile.TemporaryDirectory() as d:
        for k in ("factory_inputs_touch", "factory_padcheck_rest", "factory_number_1", "factory_number_2"):
            open(os.path.join(d, k + ".wav"), "w").close()
        voice = ic.Voice(argparse.Namespace(prompts=d, speaker="x", no_voice=False))
        ic.subprocess.Popen = Player
        try:
            voice.say("factory_inputs_touch")
            voice.pad(1); voice.pad(1); voice.pad(2)
            voice.say("factory_padcheck_rest")
            voice.player.wait(); voice.pad(2)
            voice.player.wait(); voice.pad(2); voice.pad(3)
        finally:
            ic.subprocess.Popen = popen
    ok &= check("a pad's number cuts a prompt short and never itself; a prompt cuts a number short", Player.log == [
        "factory_inputs_touch", "cut factory_inputs_touch", "factory_number_1", "cut factory_number_1",
        "factory_number_2", "cut factory_number_2", "factory_padcheck_rest", "factory_number_2", "factory_number_2"],
        " ".join(Player.log))

    # servo-calibrate.py ends a v2 calibration on BT_3, v1's on the reset. It
    # opens the servo port as it loads, so only its open_inputs is compiled
    # here, from its own source, beside this input-check.py.
    src = open(os.path.join(HERE, "servo-calibrate.py")).read()
    fn = next(n for n in ast.parse(src).body if isinstance(n, ast.FunctionDef) and n.name == "open_inputs")
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
        json.dump(V1_PINS, f)
    space = {"json": json, "PINS": f.name, "input_check": lambda: ic}
    exec(compile(ast.Module([fn], []), "servo-calibrate.py", "exec"), space)
    try:
        for hat, levels, want in (("v2", V2_REST, "BUTTON_BT3"), ("v1", V1_REST, "RESET_BUTTON")):
            Board(levels).install()
            with contextlib.redirect_stdout(io.StringIO()):
                inputs, end = space["open_inputs"]()
            ok &= check(f"servo-calibrate {hat} ends on {want}", end == want and want in inputs, f"{end} {list(inputs)}")
    finally:
        os.unlink(f.name)

    print("PASS" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
