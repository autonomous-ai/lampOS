"""SDK 0.1.32 over a real simulator WebSocket and real local child programs."""

import json
import time

import lamp
import pytest
from lamp_kit_sim.protocol import Bridge, Peer
from lamp_kit_sim.server import load_moves
from test_sim import running_sim


def wait_state(client, name, state, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        status = next(row for row in client.apps() if row["name"] == name)
        if status["state"] == state:
            return status
        time.sleep(0.025)
    pytest.fail(f"{name} never reached {state}: {status}")


def test_sdk_deploy_finish_restart_logs_and_persistence(tmp_path):
    folder = tmp_path / "app-store"
    script = tmp_path / "main.py"
    script.write_text('''import lamp, os, sys, time
with lamp.connect() as c:
    c.publish("demo/deployed", {"name": lamp.deployed()}, latest=True)
    c.call("think/fast", {"prompt": "wire fence"})
print("identity", lamp.deployed(), os.environ["LAMP"], sys.flags.isolated, flush=True)
time.sleep(0.15)
''')
    with running_sim(tmp_path, extra_args=["--apps", str(folder)]) as (address, _), lamp.connect(address) as c:
        assert c.apps() == []
        started = c.deploy(script, name="once")
        assert started["started"]["state"] in {"running", "finished"}
        assert wait_state(c, "once", "finished")["last_exit"]["code"] == 0
        lines = list(c.logs("once"))
        identities = [row["line"] for row in lines if row["line"].startswith("identity ")]
        assert len(identities) == 1 and identities[0].endswith(" 1")
        assert "identity once 127.0.0.1:" in identities[0]
        assert c.latest("demo/deployed")["name"] == "once"
        assert any("finished (exit 0)" in row["line"] for row in lines)
        c.start_app("once")
        wait_state(c, "once", "finished")
        assert len([row for row in c.logs("once") if row["line"].startswith("identity ")]) == 2
    with running_sim(tmp_path, extra_args=["--apps", str(folder)]) as (address, _), lamp.connect(address) as c:
        assert c.apps()[0]["state"] == "finished"
        assert list(c.logs("once")) == []  # No child started on supervisor restart.
        c.start_app("once")
        wait_state(c, "once", "finished")
        c.remove_app("once")
        assert c.apps() == []
        # Inspect a fresh connection: the removed log channel must not linger.
        with lamp.connect(address) as fresh:
            assert "apps/once/log" not in fresh.topics()


def test_sdk_always_and_failure_restart(tmp_path):
    script = tmp_path / "main.py"
    script.write_text("import time\ntime.sleep(0.15)\n")
    with running_sim(tmp_path) as (address, _), lamp.connect(address) as c:
        c.deploy(script, name="again", always=True)
        assert wait_state(c, "again", "restarting")["last_exit"]["code"] == 0
        assert any("restarting in 1 s" in row["line"] for row in c.logs("again"))
        c.stop_app("again")
        assert wait_state(c, "again", "stopped")["pid"] is None
        script.write_text("import sys, time\ntime.sleep(0.15)\nsys.exit(7)\n")
        c.deploy(script, name="fails")
        assert wait_state(c, "fails", "restarting")["last_exit"]["code"] == 7
        c.remove_app("fails")
        with pytest.raises(lamp.ServiceError, match="no app"):
            c.start_app("absent")


def test_sdk_loaded_move_and_light_expiry(tmp_path):
    moves = tmp_path / "moves"
    moves.mkdir()
    move = {"name": "kit_sway", "step_ms": 800, "frames": [[0]*5, [0, 0, 60, 20, 0], [0]*5]}
    (moves / "sway.json").write_text(json.dumps(move))
    with running_sim(tmp_path, extra_args=["--moves", str(moves)]) as (address, _), lamp.connect(address) as c:
        limits = c.latest("body/limits")
        assert len(limits["gestures"]) == 22 and "kit_sway" in limits["gestures"]
        assert limits["joints"][0]["reach"] == {"low": 250, "high": 250}
        began = time.monotonic()
        assert c.gesture("kit_sway")["state"] == "over"
        elapsed = time.monotonic() - began
        assert 1.4 <= elapsed < 3.5
        base = c.latest("light/state")
        with c.listen("light/drawn", timeout=3) as lights:
            glow = c.light("blue", 3, seconds=0.5)
            assert next(value for value in lights if value["colour"] == "blue")["level"] == 3
            assert next(value for value in lights if value == base) == base
            glow.release()
        assert c.latest("light/state") == base


@pytest.mark.parametrize("topic", ["", "Bad/topic", "bad//topic", "a/1bad", "a/../b", "a/latest",
                                  "a/declaration", "a/pub-s", "é/data", "a/" + "b"*33, "a/"*48+"a"])
def test_raw_topic_names_follow_native_rules(topic):
    bridge, peer = Bridge(None, lambda *_: None), Peer(None)
    with pytest.raises(ValueError, match="invalid topic"):
        bridge.control(peer, {"op": "advertise", "channels": [
            {"id": 1, "topic": topic, "encoding": "json"}]})
    assert not peer.publishers


def test_move_loader_rejects_bad_files_but_keeps_valid_and_bounds_folder(tmp_path, capsys):
    move = {"name": "sway", "step_ms": 800, "frames": [[0]*5, [0, 0, 30, 0, 0], [0]*5]}
    (tmp_path / "a.json").write_text(json.dumps(move))
    (tmp_path / "b.json").write_text(json.dumps(move))
    (tmp_path / "bad.json").write_text("{}")
    (tmp_path / "large.json").write_text(" " * (256*1024+1))
    (tmp_path / ".ignored.json").write_text("broken")
    assert load_moves(tmp_path) == [move]
    errors = capsys.readouterr().err
    assert "another file" in errors and "262144" in errors
    for n in range(61):
        (tmp_path / f"more{n}.json").write_text(json.dumps(move))
    assert load_moves(tmp_path) == []
    assert "more than 64 moves" in capsys.readouterr().err


def test_sdk_deploy_larger_than_old_websocket_limit(tmp_path):
    app = tmp_path / "source"
    app.mkdir()
    (app / "main.py").write_text("import time; time.sleep(.1); print('large upload')")
    (app / "payload.txt").write_bytes(b"a" * (1200 * 1024))
    with running_sim(tmp_path) as (address, _), lamp.connect(address) as c:
        result = c.deploy(app, name="large")
        assert result["bytes"] > 1024 * 1024
        assert wait_state(c, "large", "finished")["last_exit"]["code"] == 0
