"""pai sim --background and stop, the fixed port, and the simulated robot's light and doctor."""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path

import pytest

import pai
from pai.testing import FakeRing, lamp_bridge, seed_catalog

SRC = Path(__file__).resolve().parents[1] / "src"


def robot_line(port):
    if sys.platform == "win32":
        return f"$env:ROBOT = '127.0.0.1:{port}'\n"
    return f"export ROBOT=127.0.0.1:{port}\n"


def run_cli(tmp_path, *args):
    env = {**os.environ, "PYTHONPATH": str(SRC), "XDG_STATE_HOME": str(tmp_path)}
    env.pop("ROBOT", None)
    return subprocess.run([sys.executable, "-m", "pai", *args], env=env, capture_output=True, text=True, timeout=60)


def free_port() -> int:
    with socket.socket() as one:
        one.bind(("127.0.0.1", 0))
        return one.getsockname()[1]


def test_a_background_sim_outlives_its_command_is_one_only_and_stops(tmp_path):
    port = free_port()
    started = run_cli(tmp_path, "sim", "--background", "--fast", "--port", str(port))
    try:
        assert (started.returncode, started.stdout) == (0, robot_line(port)), started.stderr
        with pai.connect(f"127.0.0.1:{port}") as here:  # the command has returned; the robot is up
            assert here.latest("light/state")["on"] is True
        again = run_cli(tmp_path, "--json", "sim", "--background")
        assert json.loads(again.stdout)["robot"] == f"127.0.0.1:{port}"
        pid = json.loads(again.stdout)["pid"]
        assert run_cli(tmp_path, "sim", "status").stdout == "Your virtual lamp is running in the background.\n"
        said = json.loads(run_cli(tmp_path, "--json", "sim", "status").stdout)
        assert said == {"running": [{"robot": f"127.0.0.1:{port}", "where": "background"}]}
        if sys.platform != "win32":
            assert os.getsid(pid) == pid  # a session of its own: no hang-up reaches it
    finally:
        stopped = run_cli(tmp_path, "sim", "stop")
    assert (stopped.returncode, stopped.stdout) == (0, "Stopping your virtual lamp... done\n")
    with pytest.raises(OSError):
        socket.create_connection(("127.0.0.1", port), timeout=1)
    assert run_cli(tmp_path, "sim", "stop").stdout == "No virtual lamp is running.\n"
    assert run_cli(tmp_path, "sim", "status").stdout == "No virtual lamp is running.\n"


def test_a_background_sim_that_cannot_start_says_why(tmp_path):
    with socket.socket() as held:
        held.bind(("127.0.0.1", 0))
        held.listen()
        refused = run_cli(tmp_path, "sim", "--background", "--port", str(held.getsockname()[1]))
    assert refused.returncode == 1 and refused.stderr.startswith("Starting your virtual lamp... failed\n")
    assert "sim.log" in refused.stderr and refused.stderr.endswith("Try:\n  pai sim\n")
    assert run_cli(tmp_path, "sim", "stop").stdout == "No virtual lamp is running.\n"


def test_light_command_sets_the_lamps_own_light():
    bridge = lamp_bridge(fast=True)
    try:
        FakeRing(bridge)
        seed_catalog(bridge)
        with pai.connect(f"127.0.0.1:{bridge.port}") as here:
            wanted = {"on": True, "colour": "blue", "level": 4}
            with here.listen("light/state", timeout=5) as said:
                here.publish("light/command", wanted)
                assert next(state for state in said if state != {"on": True, "colour": "warm", "level": 1}) == wanted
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
        # Mirror can leave 8765 in TIME_WAIT. Match the server's Unix reuse policy
        # so a closed connection cannot masquerade as a listening socket.
        if sys.platform != "win32":
            holder.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            holder.bind(("127.0.0.1", 8765))
            holder.listen()
        except OSError:
            pass  # someone else holds it: taken all the same
        started = run_cli(tmp_path, "sim", "--background", "--fast")
        try:
            port = started.stdout.strip().rstrip("'").rsplit(":", 1)[1]
            assert port != "8765", started.stderr
            assert started.stdout == robot_line(port)
            assert port not in started.stderr and "pai mirror" in started.stderr
        finally:
            run_cli(tmp_path, "sim", "stop")


def foreground(tmp_path, port: int) -> subprocess.Popen:
    env = {**os.environ, "PYTHONPATH": str(SRC), "XDG_STATE_HOME": str(tmp_path)}
    run = subprocess.Popen([sys.executable, "-m", "pai", "sim", "--fast", "--port", str(port)], env=env,
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    assert run.stdout.readline() == robot_line(port)
    if sys.platform == "win32":  # the venv launcher PID can differ from the interpreter
        return run
    note = tmp_path / "physical-ai" / "foreground" / f"{run.pid}.json"
    until = time.monotonic() + 10
    while not (note.is_file() and note.stat().st_size) and time.monotonic() < until:
        time.sleep(0.02)
    return run


def test_stop_ends_the_lamp_in_a_terminal_and_says_which_when_there_are_two(tmp_path):
    first, second = free_port(), free_port()
    runs = [foreground(tmp_path, first), foreground(tmp_path, second)]
    try:
        seen = run_cli(tmp_path, "sim", "status").stdout
        assert all(f"pai sim stop --port {each}" in seen for each in (first, second))
        both = run_cli(tmp_path, "sim", "stop")
        assert both.returncode == 1 and "2 simulated robots run in terminals" in both.stderr
        assert run_cli(tmp_path, "sim", "stop", "--port", str(second)).stdout == "Stopping your virtual lamp... done\n"
        assert runs[1].wait(10) == 0 and runs[0].poll() is None
        assert run_cli(tmp_path, "sim", "stop").stdout == "Stopping your virtual lamp... done\n"
        assert runs[0].wait(10) == 0
        assert run_cli(tmp_path, "sim", "stop").stdout == "No virtual lamp is running.\n"
    finally:
        for run in runs:
            if run.poll() is None:
                run.kill()


def test_registration_time_beats_pid_and_background_order(tmp_path, monkeypatch):
    from pai import robots, sim_background

    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    folder = sim_background.folder()
    folder.mkdir(parents=True, exist_ok=True)
    notes = [folder / "900.json", folder / "100.json", folder / "sim.json"]
    for i, note in enumerate(notes):
        note.write_text(json.dumps({"robot": f"127.0.0.1:{9000 + i}"}))
        os.utime(note, (100 + i, 100 + i))
    monkeypatch.setattr(sim_background, "_lock", lambda: None)
    monkeypatch.setattr(sim_background, "_in_terminals", lambda: [
        (note, json.loads(note.read_text())) for note in reversed(notes[:2])])
    assert robots.simulator() == "127.0.0.1:9002"
    os.utime(notes[1], (110, 110))
    assert robots.simulator() == "127.0.0.1:9001"


def test_newest_live_sim_is_the_default_for_the_cli_and_python(tmp_path, monkeypatch):
    from pai import robots

    monkeypatch.delenv("ROBOT", raising=False)
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    with pytest.raises(pai.NotConnected, match="which robot"):
        pai.connect()
    port = free_port()
    started = run_cli(tmp_path, "sim", "--background", "--fast", "--port", str(port))
    try:
        assert started.returncode == 0, started.stderr
        with pai.connect() as here, here.listen("voice/said", timeout=5) as said:
            spoken = run_cli(tmp_path, "say", "Hello, world")
            assert spoken.returncode == 0, spoken.stderr
            assert next(said) == {"text": "Hello, world", "finished": True}
        other = free_port()
        second = foreground(tmp_path, other)
        try:
            with pai.connect() as newest, newest.listen("voice/said", timeout=5) as said:
                spoken = run_cli(tmp_path, "say", "Newest")
                assert spoken.returncode == 0
                assert spoken.stderr == "Several virtual lamps are running. Using the newest one.\n"
                assert next(said)["text"] == "Newest"
                hello = run_cli(tmp_path, "hello", "--json")
                assert next(said) == {"text": "Hi!", "finished": True}
            assert not hello.stderr and json.loads(hello.stdout)["address"] == f"127.0.0.1:{other}"
            explicit = run_cli(tmp_path, "hello", f"127.0.0.1:{port}", "--json")
            assert not explicit.stderr and json.loads(explicit.stdout)["address"] == f"127.0.0.1:{port}"
            changed = run_cli(tmp_path, "sim", "people", "1")
            assert changed.returncode == 0 and changed.stderr == spoken.stderr
        finally:
            run_cli(tmp_path, "sim", "stop", "--port", str(other))
            second.wait(10)
        assert robots.simulator() == f"127.0.0.1:{port}"
        robots.save("saved.local")
        assert robots.default() == ("saved.local", "saved")
        monkeypatch.setenv("ROBOT", "chosen.local")
        assert robots.default() == ("chosen.local", "environment")
    finally:
        run_cli(tmp_path, "sim", "stop")


def test_sim_room_changes_state_and_delivers_one_contact_and_clap(tmp_path):
    port = free_port()
    address = f"127.0.0.1:{port}"

    def change(*words):
        result = run_cli(tmp_path, "sim", *words, "--json")
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)

    assert run_cli(tmp_path, "sim", "touch", "pet").returncode != 0
    try:
        started = run_cli(tmp_path, "sim", "--background", "--fast", "--port", str(port))
        assert started.returncode == 0, started.stderr
        with pai.connect(address) as robot:
            fresh = robot.latest("air/state")
            assert fresh == {"co2_ppm": 612, "feel": "fresh", "humidity": 46.0, "temperature": 24.5,
                             "pm1_0": 3.6, "pm2_5": 5.2, "pm4_0": 5.8, "pm10": 6.4}
            assert change("air", "stuffy") == {"sense": "air", "value": "stuffy"}
            assert robot.latest("air/state")["co2_ppm"] == 1520
            assert robot.latest("air/state")["feel"] == "stuffy"
            assert run_cli(tmp_path, "sim", "air", "fog").returncode != 0
            change("air", "fresh", "--port", str(port))
            assert robot.latest("air/state") == fresh
            change("people", "0")
            assert robot.latest("room/presence")["someone"] is False
            change("people", "1")
            assert robot.latest("room/presence") == {"someone": True, "nobody_s": 0, "by": "face"}
            with robot.listen("controls/touch", timeout=5) as touches, robot.listen("controls/pet", timeout=5) as pets:
                change("touch", "pet")
                touch, pet = next(touches), next(pets)
                assert touch["source"] == "head" and touch["gesture"] == "touch"
                assert touch["contact_id"] == pet["contact_id"] > 0
                assert pet["began_us"] <= pet["petted_us"] <= pet["observed_us"]
            with robot.listen("ears/level", timeout=5) as levels, robot.listen("ears/sudden", timeout=5) as sounds:
                quiet = next(levels)
                assert quiet["level_db"] == -58
                change("hear", "clap")
                sound = next(sounds)
                assert sound["short"] and sound["peak_db"] == next(levels)["level_db"] == -18
                assert next(levels) == quiet
    finally:
        run_cli(tmp_path, "sim", "stop")


def test_senses_require_a_registered_local_simulator(monkeypatch, capsys):
    from pai import cli, sim_background

    monkeypatch.setenv("ROBOT", "example.invalid")
    monkeypatch.setattr(sim_background, "running", lambda port: [{"robot": "example.invalid:8765"}])
    assert cli.main(["sim", "people", "1"]) == 2
    assert "invalid local simulator" in capsys.readouterr().err
