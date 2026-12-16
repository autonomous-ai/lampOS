"""Clap to dance against the kit's simulated body: one clap, a sway and a laugh."""
import threading

from lamp.testing import FakeBody


def test_a_clap_makes_it_sway_then_laugh(load, bridge):
    bridge.add_topic("ears/sudden", kind="event")
    bridge.add_service("body/mood", lambda request: {"sent": True})
    body = FakeBody(bridge, fast=True)
    dance = load("clap_dance")
    thread = threading.Thread(target=lambda: _ends(dance), daemon=True)
    thread.start()
    bridge.wait_for(lambda: "ears/sudden" in bridge.subscribed())
    bridge.emit("ears/sudden", {"short": True, "peak_db": -20, "floor_db": -60})
    bridge.wait_for(lambda: len(body.asked) == 2)
    assert body.asked[0]["move"]["name"] == "kit-sway" and body.asked[1] == {"gesture": "laugh"}
    bridge.drop_clients()
    thread.join(3)


def _ends(dance):
    try:
        dance.main()
    except Exception:  # the bridge dropped: how the test ends it
        pass
