"""`lamp unpair`: forget this computer's pairing with a lamp, on this computer only."""

import asyncio

import pytest

from lampos import cli
from lampos.errors import LampError
from lampos.keys import Keyring, Pairing
from lampos.testing import FakeLamp


def run(argv, monkeypatch, folder):
    monkeypatch.setenv("LAMPOS_HOME", str(folder))
    return cli.main(argv)


def pairing(lamp):
    # each lamp at its own address: one address is one lamp (a second pairing there replaces the first)
    return Pairing(lamp=lamp, client="c_1", grants=["light"], fp="ab" * 32, host="127.0.0.1", port=7000 + sum(map(ord, lamp)), name="x")


def test_unpair_the_only_lamp_removes_the_entry_and_the_key_and_hello_says_not_paired(tmp_path, monkeypatch, capsys):
    from lampos import Lamp

    home = tmp_path / "home"

    async def pair():
        async with FakeLamp(grants=("light",)) as fake:
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(home))

    asyncio.run(pair())
    assert (home / "lamps.json").exists() and (home / "key").exists()
    assert run(["unpair"], monkeypatch, home) == 0
    out = capsys.readouterr().out
    assert "unpaired from " in out
    assert "on this computer; the lamp still lists this computer until its owner removes it in the app" in out
    assert not (home / "lamps.json").exists() and not (home / "key").exists()
    assert run(["hello"], monkeypatch, home) == 1  # the CLI says it in one line, exit 1
    assert "not_paired" in capsys.readouterr().err


def test_with_several_lamps_it_asks_which_and_keeps_the_others_private(tmp_path, monkeypatch, capsys):
    ring = Keyring(tmp_path / "home")
    ring.key()
    ring.remember(pairing("lamp-a"))
    ring.remember(pairing("lamp-b"))
    assert run(["unpair"], monkeypatch, tmp_path / "home") == 2
    assert "lamp-a" in capsys.readouterr().err and set(ring.pairings()) == {"lamp-a", "lamp-b"}
    assert run(["unpair", "lamp-a"], monkeypatch, tmp_path / "home") == 0
    assert set(ring.pairings()) == {"lamp-b"}
    assert (tmp_path / "home" / "key").exists()  # another lamp is still paired: the key stays
    assert oct((tmp_path / "home" / "lamps.json").stat().st_mode & 0o777) == "0o600"
    assert run(["unpair", "lamp-zzz"], monkeypatch, tmp_path / "home") == 1
    assert "not paired with lamp-zzz" in capsys.readouterr().err
