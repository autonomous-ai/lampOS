"""`help` in app.json: the checker takes it as the lamp and the Store do (lamp_msgs::app_help::help_ok), and refuses the
Store's refusals in the Store's words. And a refusal with no words says so."""

import json
import pathlib

import pytest

from lampos.app import check, manifest_errors, pack
from lampos.errors import LampError


def folder(tmp_path: pathlib.Path, help_=None) -> pathlib.Path:
    import shutil
    app = tmp_path / "helper"
    shutil.rmtree(app, ignore_errors=True)
    (app / "src" / "helper").mkdir(parents=True)
    (app / "src" / "helper" / "__init__.py").write_text("")
    (app / "src" / "helper" / "app.py").write_text("print('x')\n")
    manifest = {"name": "helper", "title": "Helper", "version": "1.0.0", "min_build": 1,
                "runtime": {"name": "python3", "entry": "helper.app"}, "grants": ["light"], "net": False,
                "logs": False, "triggers": []}
    if help_ is not None:
        manifest["help"] = help_
    (app / "app.json").write_text(json.dumps(manifest))
    return app


def test_an_app_with_help_checks_ok_and_packs(tmp_path):
    app = folder(tmp_path, {"en": "Say hello and it nods.", "vi": "Nói xin chào và đèn gật đầu."})
    assert not check(app).errors
    assert pack(app).name == "helper"


def test_the_stores_refusals_come_in_the_stores_words(tmp_path):
    def errors(help_):
        return [e for e in check(folder(tmp_path, help_)).errors]

    assert any("help: en is required when help is given" in e for e in errors({"vi": "xin chào"}))
    assert any('help.en: no quotes, markup or links (found "<")' in e for e in errors({"en": "Say <b>hi</b>"}))
    assert any("no quotes, markup or links" in e for e in errors({"en": "see https://example.com now"}))
    assert any("help.en: 1 to 300 bytes" in e for e in errors({"en": "x" * 301}))
    assert any("at most 3 lines" in e for e in errors({"en": "a\nb\nc\nd"}))
    assert any("is not a language key" in e for e in errors({"en": "hi", "EN-us": "hi"}))
    assert any("is not a language key" in e for e in errors({"en": "hi", "vi\n": "hi"}))  # `$` would let a trailing newline through
    assert any("is not a language key" in e for e in errors({"en": "hi", "pt-br\n": "hi"}))
    assert not errors({"en": "It doesn't need anything."})  # an apostrophe passes
    assert not errors({})  # empty is no help


def test_help_must_be_a_map():
    assert manifest_errors({"help": ["en"]}) and any("help is {language: text}" in e for e in _all({"help": ["en"]}))


def _all(extra):
    base = {"format": 2, "kind": "app", "name": "x", "title": "X", "version": "1.0.0", "min_build": 1,
            "runtime": {"name": "python3", "entry": "x.app"}, "grants": [], "triggers": [], "files": []}
    return manifest_errors({**base, **extra})


def test_a_refusal_with_no_words_says_so():
    text = str(LampError("", code="refused"))
    assert "no reason" in text and not text.endswith(": ")
    assert str(LampError("out of reach", code="refused")) == "refused: out of reach"
