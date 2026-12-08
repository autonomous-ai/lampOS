#!/usr/bin/env python3
"""HAT v2 head touch pad test - quiet: prints ONLY when a pad is touched.
Pins and logic from hat_pins.py / docs/03_CHUC_NANG.md 3.8:
  Touch 1 = PD3, pin 35, gpiochip0/99    Touch 2 = PD2, pin 33, gpiochip0/98
  internal pull-up, LOW = touched.
Run: sudo python3 touch_test.py      (Ctrl+C to quit)
"""
import time
import gpiod
from hat_pins import TOUCH1, TOUCH2

PADS = {"Touch 1": TOUCH1, "Touch 2": TOUCH2}
DEBOUNCE = 0.03

lines = {}
for name, (chip, line) in PADS.items():
    ln = gpiod.Chip(f"gpiochip{chip}").get_line(line)
    ln.request(consumer="touch-test", type=gpiod.LINE_REQ_DIR_IN, flags=gpiod.LINE_REQ_FLAG_BIAS_PULL_UP)
    lines[name] = ln

raw = {n: ln.get_value() for n, ln in lines.items()}
stable = dict(raw); since = {n: 0.0 for n in lines}; count = {n: 0 for n in lines}
print("Head touch pad test running. Touch a pad... (Ctrl+C to quit)", flush=True)
try:
    while True:
        now = time.monotonic()
        for n, ln in lines.items():
            v = ln.get_value()
            if v != raw[n]:
                raw[n] = v; since[n] = now
            elif v != stable[n] and now - since[n] >= DEBOUNCE:
                stable[n] = v
                if v == 0:
                    count[n] += 1
                    print(f"{time.strftime('%H:%M:%S')}  SUCCESS: {n} touched  (#{count[n]})", flush=True)
        time.sleep(0.002)
except KeyboardInterrupt:
    print("\nstopped. touches:", count)
