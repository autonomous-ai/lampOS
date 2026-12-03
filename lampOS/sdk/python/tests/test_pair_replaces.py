"""`lamp pair` replaces a pairing at the same host and port: a lamp that restarted has a new id, and the old entry would make `hello` pick a dead lamp."""

import asyncio

from lampos import cli
from lampos.keys import Keyring, Pairing
from lampos.testing import FakeLamp


def pairing(lamp, host="127.0.0.1", port=7731):
    return Pairing(lamp=lamp, client="c_1", grants=["light"], fp="ab" * 32, host=host, port=port, name="x")


def test_remember_drops_the_old_pairing_at_the_same_address_only(tmp_path):
    ring = Keyring(tmp_path)
    ring.remember(pairing("old", port=7731))
    ring.remember(pairing("elsewhere", port=7800))
    ring.remember(pairing("elsewhere-host", host="10.0.0.5", port=7731))
    ring.remember(pairing("new", port=7731))
    assert set(ring.pairings()) == {"new", "elsewhere", "elsewhere-host"}
    ring.remember(pairing("new", port=7731))  # the same lamp again: still one
    assert set(ring.pairings()) == {"new", "elsewhere", "elsewhere-host"}


def test_on_a_lan_two_lamps_at_one_address_are_both_kept(tmp_path):
    # DHCP: lamp A was at .10, comes back at .11, and lamp B gets .10. B's pairing must not delete A's.
    ring = Keyring(tmp_path)
    ring.remember(pairing("lamp-a", host="192.168.1.10", port=7731))
    ring.remember(pairing("lamp-b", host="192.168.1.10", port=7731))
    assert set(ring.pairings()) == {"lamp-a", "lamp-b"}
    for loopback in ("127.0.0.1", "localhost", "::1"):  # the virtual lamp's own addresses replace
        ring.remember(pairing("old-" + loopback, host=loopback, port=7731))
        ring.remember(pairing("new-" + loopback, host=loopback, port=7731))
    assert {"new-127.0.0.1", "new-localhost", "new-::1", "lamp-a", "lamp-b"} == set(ring.pairings())


def test_the_cli_says_which_pairing_it_replaced(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path))

    async def go():
        async with FakeLamp(grants=("light",), lamp_id="lamp-new") as fake:
            Keyring(tmp_path).remember(pairing("lamp-old", host=fake.host, port=fake.port))
            return await asyncio.to_thread(
                cli.main, ["pair", fake.code, "--pin", fake.pin, "--host", fake.host, "--port", str(fake.port)]
            )

    assert asyncio.run(go()) == 0
    out = capsys.readouterr().out
    assert "paired with lamp-new" in out and "replaced the old pairing with lamp-old" in out
    assert set(Keyring(tmp_path).pairings()) == {"lamp-new"}
