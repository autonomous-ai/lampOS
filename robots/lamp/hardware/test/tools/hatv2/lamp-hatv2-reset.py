#!/usr/bin/env python3
"""lamp-hatv2-reset: HAT v2's reset button for lampOS, until lampOS reads buttons on gpiochip1 (#9865).

BT_3 (PL5, gpiochip1 line 5; R18 pulls it up to 3.3 V, LOW = pressed) does what v1's reset does
under lampOS: held 5 s or more and let go, on a set-up lamp, a factory reset. lampOS does it on v1 as
lamp-controls ("reset held ... and let go") and lamp-setup watch-reset; this does it as
factory-run.sh's RESET=yes does, the reset proven on the bench: the lamp's parts stopped first, then
lamp-setup reset-now in a unit of its own (lamp-setup-wipe), which wipes the person's data and starts
setup again.

As lamp-controls does, a button read pressed through its first second resets nothing until this starts
again (a stuck or shorted line), and a press counts after 30 ms each way. A lamp not set up has nothing
to reset (as on v1, where lampOS's reset unit does not run then): the press is only logged.
--dry-run logs what it would do and resets nothing.
"""
import argparse
import os
import signal
import subprocess
import sys
import time

CHIP, LINE = "gpiochip1", 5            # BT_3 = PL5
HOLD_S = 5.0                           # lampOS's reset: held 5 s and let go
DEBOUNCE_S = 0.03
POLL_S = 0.01
SET_UP = "/var/lib/lampos-setup/done"
PLAN = "/etc/lampOS/setup/reset-plan.json"
SETUP_BIN = "/opt/lampOS/setup/current/lamp-setup"


def log(message):
    print(f"lamp-hatv2-reset: {message}", flush=True)


def request_line():
    import gpiod  # python3-libgpiod 1.6
    while True:
        try:
            line = gpiod.Chip(CHIP).get_line(LINE)
            flags = getattr(gpiod, "LINE_REQ_FLAG_BIAS_PULL_UP", 0)
            line.request(consumer="lamp-hatv2-reset", type=gpiod.LINE_REQ_DIR_IN, flags=flags)
            return line
        except OSError as error:       # held by a factory run's input check: wait for it
            log(f"BT_3 (chip 1 line {LINE}) not free yet: {error}; trying again in 2 s")
            time.sleep(2)


def reset(dry_run):
    if not os.path.exists(SET_UP):
        log("held 5 s and let go, but this lamp is not set up: nothing to reset")
        return
    if dry_run:
        log("held 5 s and let go: a factory reset would start now (--dry-run: nothing done)")
        return
    log("held 5 s and let go: factory reset, the lamp stopped first")
    parts = subprocess.run(["systemctl", "show", "-p", "ConsistsOf", "--value", "lampos.target"],
                           capture_output=True, text=True).stdout.split()
    stopped = subprocess.run(["systemctl", "stop", "lampos-setup-done.path"]).returncode == 0 and \
        subprocess.run(["systemctl", "stop", "lampos.target", *parts]).returncode == 0
    if not stopped:
        log("the lamp could not be stopped: no reset")
        return
    started = subprocess.run(["systemd-run", "--no-block", "--collect", "--unit=lamp-setup-wipe",
                              "--property=Type=oneshot", SETUP_BIN, "reset-now", "--plan", PLAN,
                              "--enable"]).returncode == 0
    log("lamp-setup reset-now started (lamp-setup-wipe)" if started else "lamp-setup reset-now could not start")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    line = request_line()
    began = time.monotonic()
    stable = line.get_value() == 0     # True: pressed
    candidate, since = stable, began
    refused = False
    pressed_at = began if stable else None
    log(f"BT_3 on chip 1 line {LINE}: {'pressed' if stable else 'free'} at start"
        f"{' (--dry-run)' if args.dry_run else ''}")
    while True:
        now = time.monotonic()
        pressed = line.get_value() == 0
        if pressed != candidate:
            candidate, since = pressed, now
        elif pressed != stable and now - since >= DEBOUNCE_S:
            stable = pressed
            if pressed:
                pressed_at = now
                log("pressed")
            else:
                held = now - pressed_at if pressed_at is not None else 0.0
                if refused:
                    log(f"let go after {held:.1f} s; it was pressed through its first second, so nothing resets until this starts again")
                elif held >= HOLD_S:
                    reset(args.dry_run)
                else:
                    log(f"let go after {held:.1f} s: under {HOLD_S:.0f} s, nothing")
                pressed_at = None
        if not refused and stable and pressed_at == began and now - began >= 1.0:
            refused = True
            log("pressed through its first second: no reset until this starts again")
        time.sleep(POLL_S)


if __name__ == "__main__":
    main()
