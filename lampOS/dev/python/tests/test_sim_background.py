"""lm sim --background and stop, the fixed port, and the simulated lamp's light and doctor."""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
from pathlib import Path

import pytest

import lamp
from lamp.testing import FakeRing, lamp_bridge, seed_catalog

SRC = Path(__file__).resolve().parents[1] / "src"


def lm(tmp_path, *args):
    env = {**os.environ, "PYTHONPATH": str(SRC), "XDG_STATE_HOME": str(tmp_path)}
    env.pop("LAMP", None)
    return subprocess.run([sys.executable, "-m", "lamp", *args], env=env, capture_output=True, text=True, timeout=60)


def free_port() -> int:
    with socket.socket() as one:
        one.bind(("127.0.0.1", 0))
        return one.getsockname()[1]


@pytest.mark.skipif(sys.platform == "win32", reason="--background is for macOS and Linux")
def test_a_background_sim_outlives_its_command_is_one_only_and_stops(tmp_path):
    port = free_port()
    started = lm(tmp_path, "sim", "--background", "--fast", "--port", str(port))
    try:
        assert (started.returncode, started.stdout) == (0, f"export LAMP=127.0.0.1:{port}\n"), started.stderr
        with lamp.connect(f"127.0.0.1:{port}") as here:  # the command has returned; the lamp is up
            assert here.latest("light/state")["on"] is True
        again = lm(tmp_path, "--json", "sim", "--background")
        assert json.loads(again.stdout)["lamp"] == f"127.0.0.1:{port}"
        pid = json.loads(again.stdout)["pid"]
        assert os.getsid(pid) == pid  # a session of its own: no hang-up reaches it
    finally:
        stopped = lm(tmp_path, "sim", "stop")
    assert (stopped.returncode, stopped.stdout) == (0, f"stopped the simulated lamp at 127.0.0.1:{port}\n")
    with pytest.raises(OSError):
        socket.create_connection(("127.0.0.1", port), timeout=1)
    assert lm(tmp_path, "sim", "stop").stdout == "no background lm sim is running\n"


@pytest.mark.skipif(sys.platform == "win32", reason="--background is for macOS and Linux")
def test_a_background_sim_that_cannot_start_says_why(tmp_path):
    with socket.socket() as held:
        held.bind(("127.0.0.1", 0))
        held.listen()
        refused = lm(tmp_path, "sim", "--background", "--port", str(held.getsockname()[1]))
    assert refused.returncode == 1 and "no simulated lamp on port" in refused.stderr
    assert lm(tmp_path, "sim", "stop").stdout == "no background lm sim is running\n"


def test_light_command_sets_the_lamps_own_light():
    bridge = lamp_bridge(fast=True)
    try:
        FakeRing(bridge)
        seed_catalog(bridge)
        with lamp.connect(f"127.0.0.1:{bridge.port}") as here:
            wanted = {"on": True, "colour": "blue", "level": 4}
            with here.listen("light/state", timeout=5) as said:
                here.publish("light/command", wanted)
                assert next(state for state in said if state != {"on": True, "colour": "orange", "level": 2}) == wanted
            assert here.latest("light/drawn") == wanted
            here.publish("light/command", {"on": True, "colour": "plaid", "level": 4})
            assert here.latest("light/state") == wanted
    finally:
        bridge.close()


def test_the_simulated_lamp_is_at_rest_for_lm_doctor():
    bridge = lamp_bridge(fast=True)
    try:
        seed_catalog(bridge)
        assert bridge.kept["body/hand"]["pushed"] is False
        assert bridge.kept["body/stand_asked"]["share"] == 100
    finally:
        bridge.close()


def test_a_taken_port_says_what_happened_and_which_line_to_use(tmp_path):
    with socket.socket() as holder:
        try:
            holder.bind(("127.0.0.1", 8765))
            holder.listen()
        except OSError:
            pass  # someone else holds it: taken all the same
        started = lm(tmp_path, "sim", "--background", "--fast")
        try:
            port = started.stdout.strip().rsplit(":", 1)[1]
            assert port != "8765", started.stderr
            assert f"port 8765 is in use (another lm sim, or another program), so this simulated lamp is on port {port}: use the export LAMP line above" in started.stderr
        finally:
            lm(tmp_path, "sim", "stop")
