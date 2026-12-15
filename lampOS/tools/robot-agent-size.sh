#!/bin/sh
# R4 (#10751). Run on a Docker or Podman host. No host mounts or model keys.
# Disk is the unpacked runtime payload. RSS is for each agent, excluding the
# test server and OS. A loopback model makes both turns repeatable.
set -eu
if command -v docker >/dev/null; then runtime=docker; else runtime=podman; fi
exec "$runtime" run --rm -i --platform linux/arm64 --memory 4g --memory-swap 4g \
    debian:bookworm-slim sh -ec '
    set -eu
    test "$(uname -m)" = aarch64
    cap=$(cat /sys/fs/cgroup/memory.max)
    echo "Debian $(cat /etc/debian_version) $(uname -m), memory.max=$cap"
    test "$cap" = 4294967296
    apt-get -qq update
    apt-get -qq install -y --no-install-recommends ca-certificates curl openssl python3 python3-websocket >/dev/null
    curl -fsSL --retry 3 https://registry.npmjs.org/@openai/codex/-/codex-0.177.4-linux-arm64.tgz -o /tmp/codex.tgz
    test "$(openssl dgst -sha512 -binary /tmp/codex.tgz | base64 -w0)" = "vjnkpPe0ZsQRgJSin3gjQ7pxkwXwjNKl6JCVna1aATurelz76ezktRGvjhkZY+T8GK/bGsjFiBgVAtOXt1nM1Q=="
    tar -xzf /tmp/codex.tgz -C /opt
    curl -fsSL --retry 3 https://github.com/autonomous-ai/picoclaw/releases/download/v0.3.1-fixvision/picoclaw-linux-arm64 -o /opt/picoclaw
    echo "4bd0159fd02ca108b5c21bf08f6a044c8678f24c6d4a38ace2cadfb3ac9cffde  /opt/picoclaw" | sha256sum -c -
    chmod 755 /opt/picoclaw
    mkdir /work && cd /work
    exec timeout 150 python3 -u -
' <<'PY'
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import threading
import time

import websocket

PROMPT = "Reply with the word BENCHOK only."
BASE = "http://127.0.0.1:18881/v1"
CODEX = "/opt/package/vendor/aarch64-unknown-linux-musl/bin/codex"
PICO = "/opt/picoclaw"


class Model(BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        time.sleep(1)
        if self.path.endswith("/responses"):
            item = dict(type="message", id="msg_1", role="assistant", status="completed",
                        content=[dict(type="output_text", text="BENCHOK", annotations=[])])
            events = [
                dict(type="response.created", response=dict(id="resp_1", status="in_progress")),
                dict(type="response.output_item.done", output_index=0, item=item),
                dict(type="response.completed", response=dict(id="resp_1", status="completed",
                     output=[item], usage=dict(input_tokens=100, output_tokens=3, total_tokens=103))),
            ]
        elif self.path.endswith("/chat/completions"):
            answer = dict(role="assistant", content="BENCHOK")
            chunk = dict(id="chatcmpl-1", model="gpt-4o", created=int(time.time()))
            if not request.get("stream"):
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(json.dumps(dict(chunk, object="chat.completion",
                    choices=[dict(index=0, message=answer, finish_reason="stop")])).encode())
                return
            events = [dict(chunk, object="chat.completion.chunk",
                           choices=[dict(index=0, delta=answer, finish_reason="stop")])]
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for event in events:
            self.wfile.write(f"data: {json.dumps(event)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")


def rss(process):
    status = Path(f"/proc/{process.pid}/status").read_text()
    return int(next(line.split()[1] for line in status.splitlines() if line.startswith("VmRSS:")))


def report(name, path, idle, peak):
    size = int(subprocess.check_output(["du", "-sb", path]).split()[0])
    print(f"| {name} | {size / 2**20:.2f} | {idle / 1024:.2f} | {peak / 1024:.2f} |")


def codex():
    home = Path.home() / ".codex"
    home.mkdir(exist_ok=True)
    (home / "config.toml").write_text(f"""
model = "gpt-5.4"
model_provider = "localtest"
[model_providers.localtest]
name = "localtest"
base_url = "{BASE}"
wire_api = "responses"
""")
    # lamp-agent-gateway runs a new process per spoken task. wait4 returns
    # the Linux RSS high water mark even when the process exits quickly.
    pid = os.posix_spawn(CODEX, [CODEX, "exec", "--json", "--skip-git-repo-check", PROMPT],
                         os.environ, file_actions=[(os.POSIX_SPAWN_OPEN, 0, "/dev/null", os.O_RDONLY, 0),
                         (os.POSIX_SPAWN_OPEN, 1, "events",
                         os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)])
    _, status, usage = os.wait4(pid, 0)
    lines = Path("events").read_text()
    events = [json.loads(line) for line in lines.splitlines()]
    if status or not any(e.get("type") == "turn.completed" for e in events) or not any(
            e.get("item", {}).get("text", "").strip() == "BENCHOK" for e in events):
        raise RuntimeError(lines[-1500:])
    report("Codex 0.177.4", "/opt/package", 0, usage.ru_maxrss)


def picoclaw():
    home = Path.home() / ".picoclaw"
    (home / "workspace").mkdir(parents=True, exist_ok=True)
    config = dict(version=3, agents=dict(defaults=dict(workspace=str(home / "workspace"),
                  model_name="bench")), gateway=dict(host="127.0.0.1", port=18790),
                  model_list=[dict(model_name="bench", model="openai/gpt-4o",
                                   api_base=BASE, api_keys=["localtest"])],
                  channel_list=dict(pico=dict(enabled=True, type="pico", settings=dict(
                      token="localtest", ping_interval=30, read_timeout=60, write_timeout=10,
                      max_connections=10, streaming=dict(enabled=False)))))
    (home / "config.json").write_text(json.dumps(config))
    with open("gateway.log", "w") as log, subprocess.Popen(
            [PICO, "gateway"], stdout=log, stderr=subprocess.STDOUT) as gateway:
        try:
            for _ in range(100):
                if gateway.poll() is not None:
                    raise RuntimeError("gateway exited")
                try:
                    ws = websocket.create_connection("ws://127.0.0.1:18790/pico/ws/",
                            header=["Authorization: Bearer localtest"], timeout=30)
                    break
                except ConnectionRefusedError:
                    time.sleep(.2)
            else:
                raise TimeoutError("gateway not ready")
            time.sleep(2)
            idle = rss(gateway)
            # Reset only this process's RSS high water mark after startup.
            Path(f"/proc/{gateway.pid}/clear_refs").write_text("5")
            ws.send(json.dumps(dict(type="message.send", id="one", payload=dict(content=PROMPT))))
            while True:
                frame = json.loads(ws.recv())
                payload = frame.get("payload") or {}
                if frame["type"] in ("message.create", "message.update") and (
                        (payload.get("content") or "").strip() == "BENCHOK"):
                    break
            status = Path(f"/proc/{gateway.pid}/status").read_text()
            peak = next(int(s.split()[1]) for s in status.splitlines() if s.startswith("VmHWM:"))
            report("PicoClaw v0.3.1-fixvision", PICO, idle, peak)
            ws.close()
        except Exception:
            print(Path("gateway.log").read_text()[-1500:])
            raise
        finally:
            gateway.kill()


server = ThreadingHTTPServer(("127.0.0.1", 18881), Model)
threading.Thread(target=server.serve_forever, daemon=True).start()
print("| Linux arm64 | Installed MiB | Idle RSS MiB | Task peak RSS MiB |")
print("|---|---:|---:|---:|")
codex()
picoclaw()
PY
