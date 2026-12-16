"""Run the dual cases against the published helper as well as the installed one."""
import asyncio
import os

import pytest

from lampos import Keyring, Lamp, client, errors
from lampos.testing import FakeLamp


@pytest.fixture(autouse=True)
def clean(monkeypatch):
    for prefix in ("PAI", "LAMP", "LAMPOS"):
        for key in ("APP_SOCKET", "CONTROL_TOKEN", "CONTROL_SOCKET", "AGENT_SOCKET"):
            monkeypatch.delenv(f"{prefix}_{key}", raising=False)


@pytest.mark.parametrize("layout", ["dual", "legacy", "current", "conflict"])
def test_skill_and_app_connections(layout, monkeypatch, tmp_path):
    def set_pair(name, value):
        if layout != "current":
            monkeypatch.setenv("LAMP_" + name, "/missing" if layout == "conflict" else value)
        if layout != "legacy":
            monkeypatch.setenv("PAI_" + name, value)

    async def run():
        async with FakeLamp(local=True, grants=("light",)) as fake:
            set_pair("CONTROL_SOCKET", fake.local_path)
            set_pair("CONTROL_TOKEN", fake.mint_token(["light"], run="r1", skill="water"))
            async with await Lamp.connect(keyring=Keyring(tmp_path / "keys")) as lamp:
                assert (lamp.grants, lamp.run, lamp.skill) == (["light"], "r1", "water")
                assert (await lamp.light("warm", 3, 1000))["to"] == "ring"
        async with FakeLamp(app=True, app_name="lessons", app_grants=("hear",)) as fake:
            set_pair("APP_SOCKET", fake.app_path)
            async with await Lamp.connect_app() as lamp:
                assert (lamp.app, lamp.grants) == ("lessons", ["hear"])

    asyncio.run(asyncio.wait_for(run(), 15))


def test_empty_current_token_does_not_restore_a_legacy_grant(monkeypatch):
    monkeypatch.setenv("PAI_CONTROL_TOKEN", "")
    monkeypatch.setenv("LAMP_CONTROL_TOKEN", "stale")
    with pytest.raises(errors.BY_CODE["no_grant"]):
        asyncio.run(Lamp.local())


@pytest.mark.parametrize("part,leaf", [("apps", "apps"), ("control", "control"), ("agent", "agent")])
def test_default_paths_and_explicit_overrides(monkeypatch, part, leaf):
    new = f"/run/pai-{part}/{leaf}.sock"
    old = f"/run/lampos-{part}/{leaf}.sock"
    key = f"PAI_{leaf.upper()}_SOCKET" if part != "apps" else "PAI_APP_SOCKET"
    legacy = "LAMPOS_AGENT_SOCKET" if part == "agent" else key.replace("PAI_", "LAMP_")
    present = {old}
    original = os.stat

    def lookup(path, *args, **kwargs):
        if path in (new, old):
            if path not in present:
                raise FileNotFoundError(path)
            return os.stat_result((0o140000,) + (0,) * 9)
        return original(path, *args, **kwargs)

    monkeypatch.setattr(os, "stat", lookup)
    assert client._socket_path(None, key, legacy, new) == old
    present.add(new)
    assert client._socket_path(None, key, legacy, new) == new
    monkeypatch.setenv(legacy, "/stale-choice.sock")
    monkeypatch.setenv(key, "")
    assert client._socket_path(None, key, legacy, new) == new
    assert client._socket_path("/explicit", key, legacy, new) == "/explicit"
    present.remove(new)
    assert client._socket_path(None, key, legacy, new) == old
    present.add(new)
    monkeypatch.delenv(key)
    monkeypatch.setenv(legacy, old)
    assert client._socket_path(None, key, legacy, new) == old
    monkeypatch.setenv(key, new)
    assert client._socket_path(None, key, legacy, new) == new
    assert client._socket_path("/explicit", key, legacy, new) == "/explicit"
    if part == "agent":
        assert client._agent_socket() == new
        monkeypatch.delenv(key)
        assert client._agent_socket() == old
