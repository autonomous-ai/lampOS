"""Keep developer credentials and endpoints out of the helper tests."""

import pytest


@pytest.fixture(autouse=True)
def isolated_settings(monkeypatch, tmp_path):
    for key in (
        "PAI_HOME", "PAI_LOG", "LAMPOS_LOG",
        "PAI_STORE_TOKEN", "PAI_ACCOUNT_URL", "PAI_STORE_URL",
        "LAMP_STORE_TOKEN", "LAMP_ACCOUNT_URL", "LAMP_STORE_URL",
    ):
        monkeypatch.delenv(key, raising=False)
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / "pairings"))
