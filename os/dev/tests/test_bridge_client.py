"""Installed Python client against the actual Rust bridge on loopback.

Fake Unix producers prove forwarding, not lamp hardware or live model performance.
An absent bridge executable is a failure, never a skip or a fake-bridge fallback.
"""
import importlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

import pytest

from test_conformance import conformance


class Producer:
    def __init__(self, path, response):
        path.parent.mkdir(parents=True, exist_ok=True)
        self.path = path
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.bind(str(path))
        self.socket.listen()
        self.socket.settimeout(0.05)
        self.response = response
        self.requests = []
        self.errors = []
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self.serve, daemon=True)
        self.thread.start()

    def serve(self):
        while not self.stopped.is_set():
            try:
                conn, _ = self.socket.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            try:
                with conn:
                    conn.settimeout(1)
                    data = bytearray()
                    while not data.endswith(b"\n") and len(data) <= 8192:
                        chunk = conn.recv(8192 - len(data) + 1)
                        if not chunk:
                            break
                        data.extend(chunk)
                    self.requests.append(json.loads(data))
                    conn.sendall(json.dumps(self.response).encode() + b"\n")
            except Exception as error:
                self.errors.append(type(error).__name__)

    def close(self):
        self.stopped.set()
        self.thread.join(2)
        self.socket.close()
        assert not self.thread.is_alive()
        assert not self.errors


@pytest.fixture
def host_bridge(monkeypatch):
    binary = Path(os.environ.get("LAMP_BRIDGE_BIN", "/nonexistent/lamp-bridge"))
    assert binary.is_file() and os.access(binary, os.X_OK), "Set LAMP_BRIDGE_BIN to the built Rust bridge"
    package = importlib.import_module("lamp")
    with tempfile.TemporaryDirectory(prefix="kit-", dir="/tmp") as directory:
        root = Path(directory)
        run = root / "run"
        speech = Producer(run / "lampos-say/say.sock", {"outcome": "spoken"})
        fast = Producer(run / "lampos-tasks/think.sock", {"text": "OK"})
        tasks = Producer(run / "lampos-tasks/request.sock", {"store_id": "fake", "summary": {}})
        # --run remaps service adapters, but lamp/socket forwards absolute paths unchanged.
        monkeypatch.setitem(conformance.REQUESTS, "lamp/socket", {
            **conformance.REQUESTS["lamp/socket"], "path": str(tasks.path)})
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        env = {k: v for k, v in os.environ.items() if not k.startswith("LAMP_")}
        # The integrated bridge resumes deployed apps at startup; never use the host store.
        env["LAMP_BRIDGE_APPS"] = str(root / "apps")
        log = (root / "bridge.log").open("w+")
        process = subprocess.Popen([str(binary), "--bind", "127.0.0.1", "--port", str(port),
                                    "--bus-root", str(root / "bus"), "--run", str(run),
                                    "--think-fast", str(run / "lampos-tasks/think.sock")],
                                   env=env, stdout=log, stderr=log)
        client = None
        try:
            deadline = time.monotonic() + 10
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            while True:
                if process.poll() is not None:
                    pytest.fail("bridge exited before readiness")
                try:
                    with opener.open(f"http://127.0.0.1:{port}/", timeout=0.2) as response:
                        assert response.status == 200
                        page = response.read(1024 * 1024)
                    break
                except OSError:
                    if time.monotonic() >= deadline:
                        pytest.fail("bridge did not serve HTTP within 10 seconds")
                    threading.Event().wait(0.02)
            client = package.connect("127.0.0.1", port=port, timeout=3)
            if "apps/list" in client.services():
                log.seek(0)
                assert f"lamp-bridge: apps in {root / 'apps'}" in log.read(), "app storage must belong to fixture"
                assert client.call("apps/list", {}, timeout=3) == []
            call = client.call

            def private_call(service, request, **kwargs):
                if service == "lamp/socket":
                    # Refuse before forwarding, even if a later edit restores a host path.
                    assert request["path"] == str(tasks.path), "socket target must belong to fixture"
                return call(service, request, **kwargs)

            monkeypatch.setattr(client, "call", private_call)
            yield client, speech, fast, tasks, page
        finally:
            if client is not None:
                client.close()
            if process.poll() is None:
                process.terminate()
            try:
                code = process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
                pytest.fail("bridge did not shut down after SIGTERM")
            finally:
                log.close()
                speech.close()
                fast.close()
                tasks.close()
            assert code == 0, "bridge shutdown failed"


def test_http_advertisement_and_fresh_publish_readback(host_bridge):
    client, _, _, _, page = host_bridge
    assert page  # HTTP delivery only: this is not a non-placeholder Mirror UI qualification.
    assert set(conformance.REQUIRED_SERVICES) <= set(client.services())
    report = conformance.Report(lambda _: None)
    conformance.round_trip(client, report, 3)
    assert report.result()["passed"], report.result()
    assert any(t["topic"].startswith("dev/tests/conformance/") for t in client.topics())


def test_the_real_bridge_serves_the_catalogs_services(host_bridge):
    """The library's catalog (lamp/catalog.json, gen.py) and the bridge name the same services."""
    client = host_bridge[0]
    catalog = importlib.import_module("lamp._catalog").catalog()
    assert set(client.services()) == set(catalog["services"])
    assert set(conformance.REQUIRED_SERVICES) <= set(catalog["services"])


def test_real_client_forwards_say_and_think_fast_to_private_producers(host_bridge):
    client, speech, fast, _, _ = host_bridge
    assert client.call("voice/say", {"text": "Hello"}, timeout=3) == {"outcome": "spoken"}
    assert client.think_fast("Reply OK", timeout=3) == "OK"
    assert speech.requests[-1]["text"] == "Hello"
    assert speech.requests[-1]["expires_in_ms"] > 0
    assert fast.requests[-1]["prompt"] == "Reply OK"


def test_real_missing_producers_cannot_pass_full_conformance(host_bridge):
    client, _, fast, tasks, _ = host_bridge
    fast.response = {"error": "PRIVATE_PRODUCER_ERROR"}
    lines = []
    result = conformance.run(client, observe_seconds=0.03, timeout=3, slow_timeout=3, emit=lines.append)
    assert not result["passed"]
    rows = {r["check"]: r for r in result["rows"]}
    assert rows["publish/readback"]["status"] == "PASS"
    assert rows["service/voice/say"]["status"] == "PASS"
    assert rows["service/tasks/call"]["status"] == "PASS"
    assert rows["service/lamp/socket"]["status"] == "PASS"
    # tasks/call, slow-task preflight, and lamp/socket each read the private status.
    assert tasks.requests == [{"op": "status"}] * 3
    for service in ("memory/call", "think/fast", "think/slow"):
        assert rows["service/" + service]["status"] == "FAIL"
    assert "PRIVATE_PRODUCER_ERROR" not in "\n".join(lines) + json.dumps(result)


@pytest.mark.parametrize("path", ["/run/lampos-tasks/request.sock", "/tmp/unrelated.sock"])
def test_fixture_refuses_non_fixture_socket_before_forwarding(host_bridge, path):
    client, _, _, tasks, _ = host_bridge
    with pytest.raises(AssertionError, match="socket target must belong to fixture"):
        client.call("lamp/socket", {**conformance.REQUESTS["lamp/socket"], "path": path})
    assert tasks.requests == []


@pytest.mark.parametrize("service,relative,reply,status,expected_request", [
    ("actions/call", "lampos-actions/call.sock",
     {"ok": True, "level": {"volume": 25, "raw": 20, "max_volume": 80}}, "PASS",
     {"op": "call", "name": "volume_level", "args": {}}),
    ("actions/call", "lampos-actions/call.sock", {"ok": True, "level": "not-a-level"}, "FAIL",
     {"op": "call", "name": "volume_level", "args": {}}),
    ("actions/call", "lampos-actions/call.sock", {"ok": True}, "FAIL",
     {"op": "call", "name": "volume_level", "args": {}}),
])
def test_real_client_runner_validates_native_reply_fields(host_bridge, service, relative, reply, status, expected_request):
    client, _, _, tasks, _ = host_bridge
    producer = Producer(tasks.path.parent.parent / relative, reply)
    try:
        result = conformance.run(client, observe_seconds=0.03, timeout=3, slow_timeout=3,
                                 emit=lambda _: None)
        row = next(row for row in result["rows"] if row["check"] == "service/" + service)
        assert row["status"] == status
        assert row["detail"] == ("validated_reply" if status == "PASS" else "unexpected_or_error_reply")
        assert producer.requests == [expected_request]
        # The integrated slow adapter adds one status preflight, then rejects this stub.
        assert tasks.requests == [{"op": "status"}] * 3
        assert not result["passed"]  # Other required producers are deliberately absent.
    finally:
        producer.close()


@pytest.mark.parametrize("reply", [{"ok": True, "people": []}, {"ok": True, "people": "not-an-array"}, {"ok": True}])
def test_native_memory_is_closed_without_contacting_producer(host_bridge, reply):
    client, _, _, tasks, _ = host_bridge
    producer = Producer(tasks.path.parent.parent / "lampos-memory/memory.sock", reply)
    try:
        with pytest.raises(importlib.import_module("lamp").ServiceError, match="memory isn't open to the kit yet"):
            client.call("memory/call", {"op": "status"}, timeout=3)
        assert producer.requests == []
    finally:
        producer.close()


def test_cli_dead_endpoint_returns_nonzero_and_writes_failure(tmp_path):
    # Hold the port bound but not listening, so no unrelated process can acquire it.
    with socket.socket() as blocked:
        blocked.bind(("127.0.0.1", 0))
        report = tmp_path / "failure.json"
        command = [sys.executable, "-I", str(Path(__file__).with_name("conformance.py")),
                   "127.0.0.1", "--port", str(blocked.getsockname()[1]), "--timeout", "0.2",
                   "--report", str(report)]
        result = subprocess.run(command, text=True, capture_output=True, timeout=5)
    assert result.returncode == 1
    assert "NotConnected" in result.stdout, result.stdout
    assert "FAIL conformance" in result.stdout
    assert json.loads(report.read_text())["passed"] is False
