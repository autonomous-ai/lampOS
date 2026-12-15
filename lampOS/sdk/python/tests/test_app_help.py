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


def test_the_edges_of_the_stores_limits(tmp_path):
    def errors(help_):
        return [e for e in check(folder(tmp_path, help_)).errors]

    assert not errors({"en": "x" * 300})  # 300 bytes pass, 301 do not (above)
    assert not errors({"en": "a\nb\nc"})  # 3 lines pass, 4 do not (above)
    eight = {"en": "hi", **{f"l{c}": "hi" for c in "abcdefg"}}
    assert len(eight) == 8 and not errors(eight)
    assert any("at most 8 languages" in e for e in errors({**eight, "lh": "hi"}))


def test_a_lone_surrogate_is_refused_not_a_crash(tmp_path):
    app = folder(tmp_path, {"en": "ok"})
    (app / "app.json").write_text(json.dumps({**json.loads((app / "app.json").read_text()), "help": {"en": "a\ud800b"}}))
    assert any("help.en: not valid text" in e for e in check(app).errors)


def test_a_link_is_quoted_as_the_store_quotes_it(tmp_path):
    word = "https://example.com/" + "a" * 40
    found = [e for e in check(folder(tmp_path, {"en": f"see {word} now"})).errors if "links" in e]
    assert found and f'(found "{word[:32]}")' in found[0]


def test_a_refusal_with_no_words_and_no_advice_says_it_once():
    class Odd(LampError):
        code = "error"

    said = str(Odd(""))
    assert said.count("gave no reason") == 1, said


@pytest.mark.parametrize("level", [0, 6, -1, 3.0, "3", True])
def test_light_refuses_a_level_outside_one_to_five_before_sending(level):
    import asyncio

    from lampos import Lamp
    from lampos.errors import BY_CODE

    lamp = object.__new__(Lamp)  # the guard answers before anything is sent: no connection is needed
    with pytest.raises(BY_CODE["bad_request"], match="level is a whole number from 1 to 5"):
        asyncio.run(lamp.light("red", level=level))
