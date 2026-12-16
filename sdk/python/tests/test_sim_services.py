"""Every service of the catalog answers on the simulated robot, from Python and pai, in the shape of
its reference example, or refuses as the reference says it does."""

from __future__ import annotations

import base64
import json
import os
import subprocess
import sys

import pytest

import pai
from conftest import lamp_bridge
from pai._catalog import catalog
from pai.sim_services import SimServices
from pai.testing import FakeAgent, FakeBody, FakeRing, SimApps, seed_catalog


def folder(**files: str) -> dict[str, str]:
    return {name: base64.b64encode(text.encode()).decode() for name, text in files.items()}


SERVICES = catalog()["services"]
SKILL = {"name": "pep-talk", "files": folder(**{"skill.toml": 'version = "1.0.0"\n', "SKILL.md": "---\n"})}
# the reference's example request, but where its files are an ellipsis
REQUESTS = {name: service["example"]["request"] for name, service in SERVICES.items()}
REQUESTS["skills/check"] = REQUESTS["skills/push"] = SKILL
ANSWERED = sorted(name for name, service in SERVICES.items() if "refused" not in service)
REFUSED = sorted(set(SERVICES) - set(ANSWERED))


@pytest.fixture
def sim():
    bridge = lamp_bridge()
    for part in (FakeBody, FakeRing, FakeAgent, SimApps, seed_catalog, SimServices):  # as pai sim
        part(bridge)
    yield bridge
    bridge.close()


def run_cli(bridge, name: str, request: dict) -> subprocess.CompletedProcess:
    env = {**os.environ, "ROBOT": f"127.0.0.1:{bridge.port}"}
    return subprocess.run(
        [sys.executable, "-m", "pai", "call", name, json.dumps(request)],
        capture_output=True, text=True, env=env, timeout=30,
    )


def ready(conn, name: str) -> None:
    if name.startswith("apps/") and name != "apps/deploy":
        conn.call("apps/deploy", REQUESTS["apps/deploy"])
    if name == "skills/remove":
        conn.call("skills/push", SKILL)


def shaped(answer, example) -> None:
    """The answer has the example's kind, and an object every key of the example's."""
    assert type(answer) is type(example), answer
    if isinstance(example, dict):
        assert set(example) <= set(answer), answer
        assert answer.get("ok") == example.get("ok"), answer


@pytest.mark.parametrize("name", ANSWERED)
def test_a_service_answers(sim, name: str) -> None:
    request = REQUESTS[name]
    with pai.connect(f"127.0.0.1:{sim.port}") as conn:
        ready(conn, name)
        shaped(conn.call(name, request), SERVICES[name]["example"]["response"])
        ready(conn, name)
    run = run_cli(sim, name, request)
    assert run.returncode == 0, run.stderr
    # a bare call of think/slow listens to no events; the library's think_slow does
    assert [v for v in sim.violations if not v.startswith("think/slow called before")] == []


@pytest.mark.parametrize("name", REFUSED)
def test_a_refusal_by_design(sim, name: str) -> None:
    request, why = REQUESTS[name], SERVICES[name]["refused"]
    with pai.connect(f"127.0.0.1:{sim.port}") as conn:
        with pytest.raises(Exception, match=why):
            conn.call(name, request)
    run = run_cli(sim, name, request)
    assert run.returncode != 0 and why in run.stderr


def test_a_pushed_skill_is_listed_and_removed(sim) -> None:
    with pai.connect(f"127.0.0.1:{sim.port}") as conn:
        reply = conn.call("skills/push", SKILL)
        assert "stores this skill but cannot run it" in reply["said"]
        refusal = conn.call("skills/call", {"name": "pep_talk"})
        assert refusal["ok"] is False and "full virtual lamp" in refusal["error"]
        assert [s["name"] for s in conn.call("skills/list", {})["skills"]] == ["pep-talk"]
        removed = conn.call("skills/remove", {"name": "pep-talk"})
        assert removed["ok"] and "a running pai-skills" in removed["said"]
        assert conn.call("skills/list", {})["skills"] == []
        assert not conn.call("skills/remove", {"name": "pep-talk"})["ok"]


def test_lamp_socket_reaches_only_the_kits_sockets(sim) -> None:
    with pai.connect(f"127.0.0.1:{sim.port}") as conn:
        with pytest.raises(Exception, match="reaches only the kit's sockets"):
            conn.call("lamp/socket", {"path": "/run/other.sock", "line": "x"})


@pytest.mark.parametrize("name,folder", [("lamp/socket", "lampos"), ("robot/socket", "pai")])
def test_both_socket_names_apply_the_same_allowlist(sim, name, folder):
    with pai.connect(f"127.0.0.1:{sim.port}") as conn:
        path = f"/run/{folder}-schedule/call.sock"
        result = conn.call(name, {"path": path, "line": {"op": "status"}})
        assert result["lines"][0]["pending"] == 0
        with pytest.raises(pai.ServiceError, match="reaches only"):
            conn.call(name, {"path": path.replace("call.sock", "../call.sock"), "line": "x"})
