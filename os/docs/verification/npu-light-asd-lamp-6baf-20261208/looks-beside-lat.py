"""On the lamp: a look's round trip on the test lamp-npu's faces socket, alone and with Light-ASD's asks beside it."""
import json, socket, sys, threading, time
sock = sys.argv[1]; out = sys.argv[2]
FRAME = bytes(245760)
VIS = bytes(4 * 25 * 112 * 112); AUD = bytes(4 * 13 * 100)
def ask(line, data):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sock)
    t = time.monotonic()
    s.sendall((json.dumps(line) + "\n").encode() + data)
    f = s.makefile("rb"); head = json.loads(f.readline())
    if head.get("ok"): f.read(head["bytes"])
    ms = (time.monotonic() - t) * 1e3; s.close(); return head, ms
look = {"op": "faces", "width": 320, "height": 256, "layout": "bgr_planar", "bytes": 245760}
vis = {"op": "asd_visual", "frames": 25, "width": 112, "height": 112, "layout": "gray_f32", "bytes": 1254400}
aud = {"op": "asd_audio", "mfcc": 13, "frames": 100, "layout": "f32", "bytes": 5200}
def looks(seconds, rows, tag):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        t = time.monotonic()
        try:
            head, ms = ask(look, FRAME); rows.append((tag, head.get("ok"), head.get("code"), ms))
        except Exception as e:
            rows.append((tag, False, "error:" + type(e).__name__, (time.monotonic() - t) * 1e3))
        time.sleep(max(0, 0.25 - (time.monotonic() - t)))
def asd(seconds, rows, stop):
    end = time.monotonic() + seconds
    while time.monotonic() < end and not stop.is_set():
        t = time.monotonic()
        for line, data in ((vis, VIS), (vis, VIS), (aud, AUD)):
            try:
                head, ms = ask(line, data); rows.append((line["op"], head.get("ok"), head.get("code"), ms))
            except Exception as e:
                rows.append((line["op"], False, "error:" + type(e).__name__, 0))
        time.sleep(max(0, 1.0 - (time.monotonic() - t)))
rows = []
looks(30, rows, "look_alone")
asd_rows = []; stop = threading.Event()
th = threading.Thread(target=asd, args=(60, asd_rows, stop)); th.start()
looks(60, rows, "look_with_asd"); stop.set(); th.join()
def stats(tag, rs):
    ms = sorted(r[3] for r in rs)
    n = len(ms)
    if not n: return f"{tag}: none"
    codes = {}
    for r in rs: codes[("ok" if r[1] else r[2])] = codes.get(("ok" if r[1] else r[2]), 0) + 1
    return f"{tag}: n={n} p50={ms[n//2]:.1f}ms p95={ms[int(n*0.95)]:.1f}ms max={ms[-1]:.1f}ms {codes}"
lines = [stats(t, [r for r in rows if r[0] == t]) for t in ("look_alone", "look_with_asd")]
lines += [stats(t, [r for r in asd_rows if r[0] == t]) for t in ("asd_visual", "asd_audio")]
busy = [r for r in rows if r[0] == "look_with_asd" and not r[1]]
lines.append("looks told busy, their round trip: " + (f"p95={sorted(r[3] for r in busy)[int(len(busy)*0.95)]:.1f}ms max={max(r[3] for r in busy):.1f}ms" if busy else "none"))
open(out, "w").write("\n".join(lines) + "\n"); print("\n".join(lines))
