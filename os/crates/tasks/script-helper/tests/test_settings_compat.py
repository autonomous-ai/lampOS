"""Run against temporary pairings only, even on a signed-in developer machine."""

import pytest

from lampos import debug, keys, store


@pytest.mark.parametrize("mode", ["old", "new", "both"])
def test_helper_settings(monkeypatch, tmp_path, mode):
    for old, value in {
        "LAMPOS_HOME": str(tmp_path),
        "LAMPOS_LOG": "debug",
        "LAMP_ACCOUNT_URL": "https://account.example",
        "LAMP_STORE_URL": "https://store.example",
        "LAMP_STORE_TOKEN": "test-token",
    }.items():
        new = "PAI_" + old.split("_", 1)[1]
        monkeypatch.delenv(old, raising=False)
        monkeypatch.delenv(new, raising=False)
        if mode != "new":
            monkeypatch.setenv(old, value if mode == "old" else "ignored")
        if mode != "old":
            monkeypatch.setenv(new, value)

    assert keys.home() == tmp_path
    assert debug.on()
    where = store.endpoints()
    assert where == store.Endpoints(account="https://account.example", store="https://store.example")
    assert store.kept_token(where) == ("test-token", None)


def test_empty_settings_do_not_reactivate_old_token_or_logging(monkeypatch, tmp_path):
    monkeypatch.setenv("PAI_HOME", str(tmp_path))
    monkeypatch.setenv("LAMP_STORE_TOKEN", "stale")
    monkeypatch.setenv("PAI_STORE_TOKEN", "")
    monkeypatch.setenv("LAMPOS_LOG", "debug")
    monkeypatch.setenv("PAI_LOG", "")
    assert store.kept_token(store.PRODUCTION) == (None, None)
    assert not debug.on()
