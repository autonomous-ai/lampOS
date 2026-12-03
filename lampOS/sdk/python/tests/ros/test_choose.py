"""Which pairing `lampos.ros.connect` uses: a kit program names a lamp by its host, ours are paired by id."""

import pytest

from lampos.keys import Keyring, Pairing
from lampos.ros.door import choose


def pairing(lamp, host, port=7731):
    return Pairing(lamp=lamp, client="c_1", grants=["bus"], fp="ab" * 32, host=host, port=port, name="x")


@pytest.fixture
def two(tmp_path, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)
    ring = Keyring(tmp_path)
    ring.remember(pairing("lamp-a", "lamp-a.local"))
    ring.remember(pairing("lamp-b", "192.168.1.11", 7741))
    return ring


def test_a_pairings_id_or_its_kept_host_names_it(two):
    assert choose(two, "lamp-b", None)[0].lamp == "lamp-b"
    assert choose(two, "lamp-a.local", None)[0].lamp == "lamp-a"
    assert choose(two, "192.168.1.11:7741", None)[0].lamp == "lamp-b"


def test_an_unknown_name_with_two_pairings_is_not_paired(two):
    assert choose(two, "lamp-zzzz.local", None)[0] is None
    assert choose(two, None, None)[0] is None  # two pairings and none named


def test_one_pairing_is_the_only_lamp_and_a_name_is_its_address(tmp_path, monkeypatch):
    monkeypatch.delenv("LAMP", raising=False)
    ring = Keyring(tmp_path)
    ring.remember(pairing("lamp-a", "lamp-a.local"))
    assert choose(ring, None, None)[0].lamp == "lamp-a"
    found, address = choose(ring, "10.0.0.5", None)
    assert found.lamp == "lamp-a" and address == "10.0.0.5"  # the pin still says it is that lamp


def test_the_LAMP_variable_is_the_kit_programs_way_of_naming_one(two, monkeypatch):
    monkeypatch.setenv("LAMP", "lamp-a.local")
    assert choose(two, None, None)[0].lamp == "lamp-a"
