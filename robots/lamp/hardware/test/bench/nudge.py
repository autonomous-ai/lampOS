import sys, time
exec(open("/tmp/rr.py").read().split("torque = ")[0])
sid = int(sys.argv[1]); delta = int(sys.argv[2])
def pos(s):
    d = read(s, 56, 2); return d[0] | d[1] << 8 if d else None
def goal(s, p, speed=150):
    tx(s, 3, [41, 20]); rx(s, 0)
    tx(s, 3, [42, p & 0xFF, p >> 8, 0, 0, speed & 0xFF, speed >> 8]); rx(s, 0)
start = {s: pos(s) for s in range(1, 6)}
print("start", start, flush=True)
for s in range(1, 6):
    goal(s, start[s]); tx(s, 3, [40, 1]); rx(s, 0)
time.sleep(0.5)
goal(sid, start[sid] + delta); time.sleep(3.5)
print(f"servo {sid} at {pos(sid)} (asked {start[sid]+delta}); holding 3 s", flush=True)
time.sleep(3)
goal(sid, start[sid]); time.sleep(3.5)
print(f"servo {sid} back at {pos(sid)}", flush=True)
for s in range(1, 6):
    tx(s, 3, [40, 0]); rx(s, 0)
print("torque off", flush=True)
