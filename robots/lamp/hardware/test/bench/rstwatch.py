import sys, time
sys.path.insert(0, "/home/orangepi")
from importlib.machinery import SourceFileLoader
ic = SourceFileLoader("ic", "/home/orangepi/input-check.py").load_module() if False else None
exec(open("/home/orangepi/input-check.py").read().split("def read_once")[0])
lines = {"main": Line("/dev/gpiochip0", 99, "up"), "reset": Line("/dev/gpiochip0", 100, "up")}
last = None; t0 = time.time(); n = {k: 0 for k in lines}
print("watching 120 s (1 = rest)", flush=True)
while time.time() - t0 < 120:
    v = {k: l.value() for k, l in lines.items()}
    if v != last:
        if last:
            for k in v:
                if v[k] == 0 and last[k] == 1: n[k] += 1
        print(f"{time.time()-t0:5.1f}s main={v['main']} reset={v['reset']}", flush=True); last = v
    time.sleep(0.005)
print("presses:", n, flush=True)
