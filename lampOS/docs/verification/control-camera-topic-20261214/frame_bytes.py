"""Bytes per camera frame by size: numbers only, headers parsed, no picture shown."""
import os, struct, sys, statistics
def size(head):
    at = 2
    while at + 4 <= len(head):
        if head[at] != 0xff: return None
        m = head[at+1]; ln = struct.unpack('>H', head[at+2:at+4])[0]
        if 0xc0 <= m <= 0xcf and m not in (0xc4, 0xc8, 0xcc):
            h, w = struct.unpack('>HH', head[at+5:at+9]); return (w, h)
        if m == 0xda: return None
        at += 2 + ln
    return None
def frames(path):
    if os.path.isdir(path):
        for n in sorted(os.listdir(path)):
            if n.endswith('.jpg'):
                p = os.path.join(path, n); L = os.path.getsize(p)
                with open(p, 'rb') as f: yield L, f.read(2048)
    else:
        with open(path, 'rb') as f:
            while True:
                h = f.read(12)
                if len(h) < 12: break
                _, L = struct.unpack('<QI', h); b = f.read(L)
                if len(b) < L: break
                yield L, b[:2048]
for path in sys.argv[1:]:
    by = {}
    for L, head in frames(path):
        by.setdefault(size(head), []).append(L / 1000)
    for k, v in sorted(by.items(), key=lambda kv: str(kv[0])):
        v.sort(); p = lambda q: v[int(round((len(v)-1)*q))]
        print(f"{path.split('/data/')[-1]}: {k} n={len(v)} kB mean {statistics.mean(v):.1f} p50 {p(.5):.1f} p95 {p(.95):.1f}")
