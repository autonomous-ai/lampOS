import re, statistics, time
exec(open("/tmp/rr.py").read().split("torque = ")[0])
env=open("/etc/lampOS/body/lamp.env").read()
def arg(n): return [int(x) for x in re.search(r"--%s ([0-9,]+)"%n, env).group(1).split(",")]
home, folded = arg("home"), arg("folded-arm")
FOLD={1:home[2],2:folded[0],3:folded[1],4:home[1],5:home[0]}
pos={}
for s in range(1,6):
    d=read(s,56,6); tq=read(s,40,1)
    if d: pos[s]=d[0]|d[1]<<8
    print(f"servo {s}: pos {pos.get(s)} (fold {FOLD[s]}) load {((d[4]|d[5]<<8)&0x3FF)/10 if d else None}% torque {tq[0] if tq else None}")
if all(s in pos and abs(pos[s]-FOLD[s])<=60 for s in (2,3)):
    for s in range(1,6): tx(s,3,[40,0]); rx(s,0)
    time.sleep(2)
    for s in range(1,6):
        v=[read(s,62,2) for _ in range(7)]; v=[x for x in v if x and x[1]<=100]
        print(f"servo {s}: clean temp {int(statistics.median([x[1] for x in v])) if v else None} C, supply {min(x[0] for x in v)/10 if v else None} V")
    print("torque left OFF (folded)")
else:
    print("arm not folded: torque left on, no clean temp read")
