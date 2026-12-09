"""The simulated lamp takes a browser's page as lamp-bridge does (dev/bridge/src/origin.rs): from
this computer or its own, and no other site."""

import socket

import pytest
from websockets.exceptions import InvalidStatus
from websockets.sync.client import connect

from lamp.testing import SUBPROTOCOL, FakeBridge, page_allowed

ON_LAN = ("192.0.2.20", 8765)


@pytest.mark.parametrize(
    "origin",
    [
        None,
        "http://192.0.2.20:8765",
        "http://localhost:5173",
        "http://127.0.0.1:18765",
        "http://127.1.2.3",
        "http://[::1]:8765",
    ],
)
def test_no_origin_its_own_page_and_this_computers_are_taken(origin):
    assert page_allowed(origin, ON_LAN)
    assert page_allowed(origin, ("::ffff:192.0.2.20", 8765, 0, 0))


@pytest.mark.parametrize(
    "origin",
    [
        "https://evil.example",
        "http://evil.example:8765",
        "http://192.0.2.20:9000",
        "https://192.0.2.20",
        "http://192.0.2.21:8765",
        "null",
        "",
        "file://",
        "chrome-extension://abcdef",
        "http://user@192.0.2.20:8765",
        "http://192.0.2.20:8765/path",
        "http://:8765",
        "http://[::1",
    ],
)
def test_any_other_page_is_refused(origin):
    assert not page_allowed(origin, ON_LAN)


def test_its_own_name_at_its_port_is_taken():
    name = socket.gethostname().rstrip(".").lower().split(".")[0]
    assert page_allowed(f"http://{name}.local:8765", ON_LAN)
    assert not page_allowed(f"http://{name}.local", ON_LAN)


def test_the_simulated_lamp_answers_another_sites_page_403():
    bridge = FakeBridge()
    try:
        url = f"ws://127.0.0.1:{bridge.port}"
        for origin in (None, "http://localhost:8000"):
            with connect(url, origin=origin, subprotocols=[SUBPROTOCOL]) as page:
                assert "serverInfo" in page.recv(timeout=5)
        with pytest.raises(InvalidStatus) as refused:
            connect(url, origin="https://evil.example", subprotocols=[SUBPROTOCOL])
        assert refused.value.response.status_code == 403
    finally:
        bridge.close()
