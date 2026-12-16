"""The bundled script helper accepts both generations of installed settings."""

from pathlib import Path

import pytest

from lampos import debug, keys, store


def test_setting_precedence(monkeypatch, tmp_path):
    monkeypatch.setenv("HOME", str(tmp_path))
    for name, value in {
        "LAMPOS_HOME": str(tmp_path / "old"),
        "LAMPOS_LOG": "debug",
        "LAMP_ACCOUNT_URL": "https://old.account.test",
        "LAMP_STORE_URL": "https://old.store.test",
        "LAMP_STORE_TOKEN": "old",
    }.items():
        monkeypatch.delenv("PAI_" + name.split("_", 1)[1], raising=False)
        monkeypatch.setenv(name, value)
    assert keys.home() == tmp_path / "old"
    assert debug.on()
    assert store.endpoints().account == "https://old.account.test"
    assert store.endpoints().store == "https://old.store.test"
    assert store.kept_token(store.endpoints()) == ("old", None)

    current = {
        "PAI_HOME": str(tmp_path / "new"),
        "PAI_LOG": "quiet",
        "PAI_ACCOUNT_URL": "https://new.account.test",
        "PAI_STORE_URL": "https://new.store.test",
        "PAI_STORE_TOKEN": "new",
    }
    for name, value in current.items():
        monkeypatch.setenv(name, value)
    assert keys.home() == tmp_path / "new"
    assert not debug.on()
    assert store.endpoints().account == "https://new.account.test"
    assert store.endpoints().store == "https://new.store.test"
    assert store.kept_token(store.endpoints()) == ("new", None)

    for name in current:
        monkeypatch.setenv(name, "")
    assert keys.home() == Path.home() / ".config" / "lampos"
    assert not debug.on()
    assert store.endpoints() == store.PRODUCTION
    assert store.kept_token(store.endpoints()) == (None, None)


@pytest.mark.parametrize("name", ["PAI_ACCOUNT_URL", "PAI_STORE_URL"])
def test_current_endpoint_is_validated_before_use(monkeypatch, name):
    monkeypatch.setenv(name, "http://remote.test")
    with pytest.raises(store.StoreError, match=name):
        store.endpoints()
    assert store.endpoints(account="https://a.test", store="https://s.test").store == "https://s.test"
