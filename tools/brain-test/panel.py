"""The wiring panel's two sources, both the bus's own: Tap (every message on the sim, by a plain
subscriber) and the supervisor's wire records (brain.Log). serve() shows them next to Mirror."""
import json, queue, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pai

HERE = Path(__file__).resolve().parent
QUIET = {"body/joint_states", "camera/frame", "mic/level"}  # streams: shown once a second at most


class Tap:
    def __init__(self, port, log, scrub):
        self.log, self.scrub, self.seen, self.lamp = log, scrub, {}, pai.connect("127.0.0.1", port, timeout=5)
        for t in self.lamp.topics():
            name = t["topic"]
            try:
                self.lamp.subscribe(name, lambda m, n=name: self.on(n, m))
            except Exception:
                pass

    def on(self, topic, msg):
        now = time.time()
        if now - self.seen.get(topic, 0) < (1.0 if topic in QUIET else 0.05):
            return
        self.seen[topic] = now
        s = json.dumps(msg, default=str)
        self.log("bus", topic=topic, summary=self.scrub(s[:60]))


def serve(log, sim_port, port):
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_GET(self):
            if self.path.startswith("/events"):
                q = queue.Queue()
                with log.lock:
                    log.listeners.append(q)
                    old = list(log.ring)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Cache-Control", "no-cache")
                self.end_headers()
                try:
                    for r in old:
                        self.wfile.write(f"data: {json.dumps(r)}\n\n".encode())
                    while True:
                        try:
                            r = q.get(timeout=10)
                            self.wfile.write(f"data: {json.dumps(r)}\n\n".encode())
                        except queue.Empty:
                            self.wfile.write(b": keepalive\n\n")
                        self.wfile.flush()
                except OSError:
                    pass
                finally:
                    with log.lock:
                        log.listeners.remove(q)
                return
            html = (HERE / "panel.html").read_text().replace("__SIM__", f"http://127.0.0.1:{sim_port}/")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(html.encode())

    srv = ThreadingHTTPServer(("127.0.0.1", port), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv
