#!/usr/bin/env python3
"""Head touch pad test. Prints only when a pad is touched. Run: sudo python3 run_touch_test.py"""
import time
from touch_sensor import TouchSensor

def on_touch(pad, count):
    print(f"{time.strftime('%H:%M:%S')}  SUCCESS: {pad} touched  (#{count})", flush=True)

ts = TouchSensor(on_touch=on_touch)
print("Touch sensor test running (line 99 = Touch 1, line 98 = Touch 2, pull-up, LOW = touched).", flush=True)
print("Start levels:", ts.levels(), "- touch a pad... (Ctrl+C to quit)", flush=True)
try:
    ts.run()
except KeyboardInterrupt:
    print("\nstopped. touches:", ts.count)
    ts.close()
