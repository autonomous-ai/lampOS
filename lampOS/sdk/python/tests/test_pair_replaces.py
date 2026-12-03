"""`lamp pair` and an older pairing at the same host and port: the older lamp is asked, and removed only when it says it is another lamp or no
longer paired with this computer. One that answers (a relay to a real lamp), or does not answer, is kept."""

import asyncio

import pytest

from lampos import cli
from lampos.client import Lamp
from lampos.errors import Unreachable
from lampos.keys import Keyring, Pairing
from lampos.testing import FakeLamp


def pairing(lamp, host="127.0.0.1", port=7731, fp="ab" * 32):
    return Pairing(lamp=lamp, client="c_1", grants=["light"], fp=fp, host=host, port=port, name="x")


def test_remember_keeps_every_lamp_it_is_given(tmp_path):
    ring = Keyring(tmp_path)
    ring.remember(pairing("lamp-a", host="192.168.1.10"))
    ring.remember(pairing("lamp-b", host="192.168.1.10"))
    assert set(ring.pairings()) == {"lamp-a", "lamp-b"}


def run_pair(fake, tmp_path, monkeypatch):
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path))
    return asyncio.to_thread(cli.main, ["pair", fake.code, "--pin", fake.pin, "--host", fake.host, "--port", str(fake.port)])


def test_a_dead_old_pairing_at_the_address_is_removed_and_said(tmp_path, monkeypatch, capsys):
    async def go():
        async with FakeLamp(grants=("light",), lamp_id="lamp-new") as fake:
            Keyring(tmp_path).remember(pairing("lamp-old", host=fake.host, port=fake.port))  # another certificate: another lamp now
            return await run_pair(fake, tmp_path, monkeypatch)

    assert asyncio.run(go()) == 0
    out = capsys.readouterr().out
    assert "paired with lamp-new" in out and "replaced the old pairing with lamp-old" in out
    assert set(Keyring(tmp_path).pairings()) == {"lamp-new"}


def test_a_working_old_pairing_at_the_address_is_kept_and_said(tmp_path, monkeypatch, capsys):
    # A relay at 127.0.0.1 to a real lamp: the older pairing still answers hello there, so `pair` keeps both.
    async def go():
        async with FakeLamp(grants=("light",), lamp_id="lamp-real") as fake:
            ring = Keyring(tmp_path)
            first = await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=ring)
            ring.remember(Pairing(lamp="relay-old", client=first.client, grants=first.grants, fp=first.fp, host=fake.host, port=fake.port, name="x"))
            ring.forget("lamp-real")  # only the older entry (the same certificate, so it answers) is left
            return await run_pair(fake, tmp_path, monkeypatch)

    assert asyncio.run(go()) == 0
    out = capsys.readouterr().out
    assert "kept the old pairing with relay-old: it still answers" in out
    assert set(Keyring(tmp_path).pairings()) == {"relay-old", "lamp-real"}


def test_an_old_pairing_that_does_not_answer_is_kept_and_said(tmp_path, monkeypatch, capsys):
    async def silent(*args, **kwargs):
        raise Unreachable("nothing answered")

    async def go():
        async with FakeLamp(grants=("light",), lamp_id="lamp-new") as fake:
            Keyring(tmp_path).remember(pairing("lamp-a", host=fake.host, port=fake.port))
            monkeypatch.setattr(Lamp, "connect", staticmethod(silent))
            return await run_pair(fake, tmp_path, monkeypatch)

    assert asyncio.run(go()) == 0
    out = capsys.readouterr().out
    assert "kept the old pairing with lamp-a: it did not answer" in out
    assert set(Keyring(tmp_path).pairings()) == {"lamp-a", "lamp-new"}
