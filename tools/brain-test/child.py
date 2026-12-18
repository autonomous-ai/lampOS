"""Runs INSIDE the sandbox: connects to the sim through a loopback relay, wraps pai so every
subscribe / listen / publish / call is reported as a wire record, then runs the model's code.

Usage: child.py <mode: watch|run> <sim-port> <unix-socket> <code-file>
Output protocol (stdout, one JSON per line): {"wire": ...} records and {"emit": {...}} events."""
import json, os, socket, sys, threading, traceback

mode, port, unix, codefile = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
OUT = threading.Lock()


def out(obj):
    with OUT:
        sys.stdout.write(json.dumps(obj, default=str) + "\n")
        sys.stdout.flush()


def relay():
    """The container has no network but its own loopback. 127.0.0.1:<sim port> there is relayed to
    the one unix socket mounted in: the only door out."""
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", port))
    srv.listen(16)

    def pump(a, b):
        try:
            while (d := a.recv(65536)):
                b.sendall(d)
        except OSError:
            pass
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def serve():
        while True:
            c, _ = srv.accept()
            u = socket.socket(socket.AF_UNIX)
            u.connect(unix)
            threading.Thread(target=pump, args=(c, u), daemon=True).start()
            threading.Thread(target=pump, args=(u, c), daemon=True).start()
    threading.Thread(target=serve, daemon=True).start()


relay()
import pai  # noqa: E402

lamp = pai.connect("127.0.0.1", port, timeout=5)


def short(v, n=80):
    s = json.dumps(v, default=str) if not isinstance(v, str) else v
    return s if len(s) <= n else s[: n - 1] + "…"


def wrap_subscribe(fn_name):
    orig = getattr(lamp, fn_name)

    def wrapped(topic, *a, **k):
        out({"wire": fn_name, "topic": topic})
        return orig(topic, *a, **k)
    setattr(lamp, fn_name, wrapped)


for n in ("subscribe", "listen"):
    wrap_subscribe(n)
_pub, _call = lamp.publish, lamp.call


def publish(topic, msg, **k):
    out({"wire": "publish", "topic": topic, "summary": short(msg)})
    return _pub(topic, msg, **k)


def call(service, *a, **k):
    out({"wire": "call", "topic": service, "summary": short(a[0] if a else k)})
    return _call(service, *a, **k)


lamp.publish, lamp.call = publish, call
for n, f in (("subscribe", lamp.subscribe), ("listen", lamp.listen), ("publish", publish), ("call", call)):
    setattr(pai, n, f)


def emit(data, important=False):
    """For a watch: report an event. important=True wakes the brain now; False is queued for later."""
    out({"emit": {"data": data, "important": bool(important)}})


def wait_forever():
    """A watch's last line: the subscriptions live as long as the code runs (the supervisor ends it when it must)."""
    import time
    while True:
        time.sleep(1)


env = {"pai": pai, "lamp": lamp, "emit": emit, "wait_forever": wait_forever, "__name__": "__brain__"}
try:
    exec(compile(open(codefile).read(), "<model code>", "exec"), env)
except SystemExit:
    pass
except BaseException:
    tb = traceback.format_exc().splitlines()
    out({"error": {"kind": "raised", "tail": tb[-10:]}})
    sys.exit(1)

finally_ = None
try:  # a publish is queued: let it go out, and the relay carry it, before the container ends
    lamp.close()
    import time
    time.sleep(0.3)
except Exception:
    pass
