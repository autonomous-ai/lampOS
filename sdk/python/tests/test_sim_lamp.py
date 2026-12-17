"""pai sim keeps the simulated lamp's name and skin on disk, for Mirror and for programs."""

import pytest

import pai
from pai import sim_browser, sim_lamp
from pai.testing import FakeBridge


@pytest.fixture(autouse=True)
def config(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    return tmp_path


def run():
    """One ``pai sim``: its bridge, and what it says."""
    bridge = FakeBridge(fast=True)
    sim_browser.install(bridge, None)
    said, emit = [], bridge.emit

    def watch(topic, payload, *args, **kwargs):
        if topic == "voice/said":
            said.append(payload["text"])
        emit(topic, payload, *args, **kwargs)

    bridge.emit = watch
    return bridge, said


def ask(bridge, request):
    with pai.connect(f"127.0.0.1:{bridge.port}") as page:
        return page.call("sim/lamp", request)


def test_the_first_run_has_nothing_saved_and_the_second_has():
    bridge, _ = run()
    try:
        assert ask(bridge, {}) == {"saved": False, "name": None, "skin": None}
        ask(bridge, {"name": "Pip", "skin": "walnut"})
    finally:
        bridge.close()
    again, _ = run()
    try:
        assert ask(again, {})["saved"]
    finally:
        again.close()


def test_a_new_browser_is_given_the_same_name_and_skin():
    bridge, _ = run()
    try:
        ask(bridge, {"name": "Pip", "skin": "walnut"})
        assert ask(bridge, {}) == {"saved": True, "name": "Pip", "skin": "walnut"}
    finally:
        bridge.close()


def test_the_lamp_says_its_name_once():
    bridge, said = run()
    try:
        ask(bridge, {"name": "  Pip   the lamp ", "skin": "walnut", "introduce": True})
        ask(bridge, {"name": "Dot", "skin": "tide", "introduce": True})
        assert said == ["hello there, my name is Pip the lamp"]
    finally:
        bridge.close()


@pytest.mark.parametrize(("hears", "after"), [(True, ["I can hear you, loud and clear"]), (False, [])], ids=["mic granted", "mic not granted"])
def test_with_the_mic_already_allowed_it_says_it_can_hear(hears, after):
    bridge, said = run()
    try:
        ask(bridge, {"name": "Pip", "skin": "walnut", "introduce": True, "hears": hears})
        assert said == ["hello there, my name is Pip", *after]
    finally:
        bridge.close()


def test_the_mic_granted_later_in_live_is_when_it_says_it():
    bridge, said = run()
    try:
        ask(bridge, {"name": "Pip", "skin": "walnut", "introduce": True, "hears": False})
        ask(bridge, {"hears": True})
        ask(bridge, {"hears": True})
        assert said == ["hello there, my name is Pip", "I can hear you, loud and clear"]
    finally:
        bridge.close()


@pytest.mark.parametrize("granted", ["at Done", "later, in Live"])
def test_it_is_not_said_again_on_the_next_run(granted):
    bridge, _ = run()
    try:
        ask(bridge, {"name": "Pip", "skin": "walnut", "introduce": True, "hears": granted == "at Done"})
        ask(bridge, {"hears": True})
        ask(bridge, {"name": "Dot", "skin": "tide"})  # a rename keeps that it was said
    finally:
        bridge.close()
    again, said = run()
    try:
        ask(again, {"hears": True})
        assert said == []
    finally:
        again.close()


def test_a_mic_granted_before_there_is_a_name_says_nothing_yet():
    bridge, said = run()
    try:
        assert ask(bridge, {"hears": True})["saved"] is False
        assert said == []
    finally:
        bridge.close()


@pytest.mark.parametrize("request_", [{"name": "", "skin": "walnut"}, {"name": 3, "skin": "walnut"},
                                      {"name": "Pip", "skin": "../x"}, {"name": "Pip"}])
def test_what_is_not_a_name_and_a_skin_is_not_saved(config, request_):
    bridge, _ = run()
    try:
        with pytest.raises(Exception):
            ask(bridge, request_)
        assert not sim_lamp.file().exists()
    finally:
        bridge.close()


def test_a_damaged_file_is_a_first_run(config):
    sim_lamp.file().parent.mkdir(parents=True)
    sim_lamp.file().write_text("{half")
    assert sim_lamp.read()["saved"] is False
