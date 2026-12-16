"""`pai info` of every topic and service of the reference, and every topic from `pai ls` and
`pai echo` against the simulated robot. Calling the services is test_sim_services.py's."""

from __future__ import annotations

import json
import threading

import pytest

from pai import cli, testing
from pai._catalog import catalog

TOPICS = catalog()["topics"]
SERVICES = catalog()["services"]


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


@pytest.fixture(scope="module")
def sim():
    bridge = testing.lamp_bridge(fast=True)
    testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    testing.FakeAgent(bridge)
    testing.seed_catalog(bridge)
    yield bridge
    bridge.close()


@pytest.mark.parametrize("name", sorted({*TOPICS, *SERVICES}))
def test_info_says_what_a_name_is_with_no_lamp(capsys, monkeypatch, name):
    monkeypatch.delenv("ROBOT", raising=False)
    kind = "topic" if name in TOPICS else "service"
    entry = TOPICS[name] if name in TOPICS else SERVICES[name]
    code, out, _ = run_cli(capsys, "info", name)
    assert code == 0 and out.startswith(f"{name}: a {kind}") and entry["summary"] in out
    for field in entry.get("fields", entry.get("request")):
        assert f"  {field['name']} (" in out
    code, out, _ = run_cli(capsys, "info", name, "--json")
    assert code == 0 and json.loads(out) == {kind: name, **entry}


def test_info_of_a_name_the_reference_hasnt_says_what_is_close(capsys):
    code, _, err = run_cli(capsys, "info", "voice/sai")
    assert code == 1 and "no topic or service named voice/sai" in err and "voice/say" in err
    code, out, _ = run_cli(capsys, "info", "lamp/did", "--json")  # stays on the robot: not in the reference
    assert code == 1 and json.loads(out)["exit"] == 1


def test_ls_lists_every_topic(capsys, sim):
    code, out, _ = run_cli(capsys, "ls", "--topics", "--json", "--robot", f"127.0.0.1:{sim.port}")
    assert code == 0 and set(TOPICS) <= {each["topic"] for each in json.loads(out)}


@pytest.mark.parametrize("name", sorted(TOPICS))
def test_echo_reads_every_topic(capsys, sim, name):
    argv = ("echo", name, "--once", "--json", "--timeout", "5", "--robot", f"127.0.0.1:{sim.port}")
    if TOPICS[name]["kind"] == "latest" and TOPICS[name]["example"] is not None:
        code, out, err = run_cli(capsys, *argv)
        assert code == 0, err
        assert json.loads(out) is not None
        return
    # Nothing kept: said once pai listens.
    said = {"heard": name}

    def say():
        sim.wait_for(lambda: name in sim.subscribed(), timeout=5)
        sim.emit(name, said)

    speaker = threading.Thread(target=say)
    speaker.start()
    code, out, err = run_cli(capsys, *argv)
    speaker.join()
    assert code == 0, err
    assert json.loads(out) == said
