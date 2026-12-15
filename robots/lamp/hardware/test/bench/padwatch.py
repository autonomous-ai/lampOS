# padwatch.py — live read of head pads 97/98 (active-high, level) for 90 s; prints each change, then touch counts and longest gap
import sys, time
exec(open("/home/orangepi/input-check.py").read().split("def read_once")[0])
lines = {97: Line("/dev/gpiochip0", 97, "down"), 98: Line("/dev/gpiochip0", 98, "down")}
last = None; t0 = time.time(); n = {k: 0 for k in lines}; on = {k: None for k in lines}; held = {k: 0.0 for k in lines}; drop = {k: [] for k in lines}
print("watching 90 s (0 = rest, 1 = touched)", flush=True)
while time.time() - t0 < 90:
    t = time.time() - t0
    v = {k: l.value() for k, l in lines.items()}
    if v != last:
        for k in v:
            if last and v[k] == 1 and last[k] == 0: n[k] += 1; on[k] = t
            if last and v[k] == 0 and last[k] == 1 and on[k] is not None: held[k] = max(held[k], t - on[k])
        print(f"{t:5.1f}s pad97={v[97]} pad98={v[98]}", flush=True); last = v
    time.sleep(0.005)
print("touches:", n, "longest hold s:", {k: round(x, 2) for k, x in held.items()}, flush=True)
