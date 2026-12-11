import time
exec(open("/tmp/rr.py").read().split("torque = ")[0])
N = {1: "yaw", 2: "shoulder", 3: "elbow", 4: "roll", 5: "pitch"}
for s in range(1, 6): tx(s, 3, [40, 0]); rx(s, 0)
def pos(s):
    d = read(s, 56, 2); return d[0] | d[1] << 8 if d else None
base = {s: pos(s) for s in range(1, 6)}; last = dict(base); t0 = time.time()
print("torque off; rest " + " ".join(f"{N[s]}={base[s]}" for s in base), flush=True)
while time.time() - t0 < 300:
    now = {s: pos(s) for s in range(1, 6)}
    moved = [s for s in now if now[s] is not None and last[s] is not None and abs(now[s] - last[s]) >= 60]
    if moved:
        print(f"{time.time()-t0:5.1f}s " + "  ".join(f"{N[s]} {now[s]} ({now[s]-base[s]:+d} from rest)" for s in moved), flush=True)
        for s in moved: last[s] = now[s]
    time.sleep(0.2)
print("end; now " + " ".join(f"{N[s]}={pos(s)}" for s in range(1, 6)), flush=True)
