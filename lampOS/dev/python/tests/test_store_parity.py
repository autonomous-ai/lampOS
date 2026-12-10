"""lm app and the SDK's `lamp app` say the same of the same app: the check's lines, the pack's bytes,
and the bounds both hold to. The SDK (lampOS/sdk/python/src) runs in a Python of its own, from this
checkout, so a change to its rules that the kit's copy (lamp.store) does not take fails here."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from test_store import make_app, wav

from lamp.store import app as kit_app
from lamp.store import client as kit_client
from lamp.store import moves as kit_moves

REPO = Path(__file__).resolve().parents[3]
SDK = REPO / "sdk" / "python" / "src"

pytestmark = pytest.mark.skipif(not (SDK / "lampos" / "app.py").is_file(), reason="the SDK is not beside this copy")

# The SDK's words for its own commands, where the kit names lm's.
_SDK_WORDS = (("`lm app ", "`lamp app "), ("`lm skill push`", "`lamp skill push`"), ("`lm login`", "`lamp login`"),
              ("'lampos-kit[check]'", "'lampos[check]'"))

_RUN_SDK = """
import json, sys
from lampos import app, moves, store
asked = json.loads(sys.argv[1])
said = {"checks": [], "packs": []}
for path in asked["check"]:
    report = app.check(path)
    said["checks"].append({"ok": report.ok, "errors": report.errors, "warnings": report.warnings})
for path in asked["pack"]:
    said["packs"].append(app.pack(path).sha256)
said["constants"] = {
    name: value for module, prefix in ((app, "app."), (store, "store."), (moves, "moves."))
    for name, value in vars(module).items()
    if name.isupper() and isinstance(value, (int, float, str, tuple))
    for name in [prefix + name]
}
print(json.dumps(said))
"""


def _sdk(check: list[Path], pack: list[Path]) -> dict:
    env = {**os.environ, "PYTHONPATH": str(SDK)}
    asked = json.dumps({"check": [str(p) for p in check], "pack": [str(p) for p in pack]})
    done = subprocess.run([sys.executable, "-c", _RUN_SDK, asked], env=env, capture_output=True, text=True, timeout=120)
    assert done.returncode == 0, done.stderr
    return json.loads(done.stdout)


def _in_sdk_words(lines: list[str]) -> list[str]:
    for kit, sdk in _SDK_WORDS:
        lines = [line.replace(kit, sdk) for line in lines]
    return lines


def _cases(root: Path) -> list[Path]:
    """A good app, a tar of it, one the reader refuses for each of its reasons, a loud asset and a
    broken companion skill, and a tar changed after packing."""
    good = make_app(root / "good")
    cases = [good]
    tar = root / "good.tar"
    tar.write_bytes(kit_app.pack(good).data)
    cases.append(tar)
    for at, change in enumerate([
        {"runtime": {"name": "python3", "entry": "gym_coach.missing"}},
        {"grants": ["speak"]},
        {"grants": ["speak", "hear", "gmail"]},
        {"version": "1.0"},
        {"min_build": 0},
        {"triggers": ["go"]},
        {"settings": [{"key": "on", "type": "toggle", "label": "On", "default": 1}]},
        {"name": "x"},
        {"files": []},
    ]):
        cases.append(make_app(root / f"bad{at}", **change))
    loud = make_app(root / "loud")
    wav(loud / "assets" / "ok.wav", level=30_000)
    (loud / "skills" / "gym-tips" / "SKILL.md").write_text("no front matter\n")
    cases.append(loud)
    kit_code = make_app(root / "kitcode")
    (kit_code / "src" / "gym_coach" / "app.py").write_text("import lamp\n")
    cases.append(kit_code)
    changed = root / "changed.tar"
    changed.write_bytes(kit_app.pack(good).data.replace(b"print('hi')", b"print('HI')"))
    cases.append(changed)
    return cases


def test_the_check_says_what_the_sdks_says_and_the_pack_is_its_bytes(tmp_path):
    cases = _cases(tmp_path)
    folders = [case for case in cases if case.is_dir() and kit_app.check(case).ok]
    sdk = _sdk(cases, folders)
    for case, theirs in zip(cases, sdk["checks"], strict=True):
        ours = kit_app.check(case)
        assert ours.ok == theirs["ok"], case
        assert _in_sdk_words(ours.errors) == theirs["errors"], case
        assert _in_sdk_words(ours.warnings) == theirs["warnings"], case
    assert [kit_app.pack(folder).sha256 for folder in folders] == sdk["packs"]
    assert any(not each["ok"] for each in sdk["checks"]) and any(each["ok"] for each in sdk["checks"])


def test_the_bounds_are_the_sdks():
    theirs = _sdk([], [])["constants"]
    mine = {
        prefix + name: list(value) if isinstance(value, tuple) else _in_sdk_words([value])[0] if isinstance(value, str) else value
        for module, prefix in ((kit_app, "app."), (kit_client, "store."), (kit_moves, "moves."))
        for name, value in vars(module).items()
        if name.isupper() and isinstance(value, (int, float, str, tuple))
    }
    # The kit keeps of lampos.moves only what the skill check reads, and of the schema the gestures.
    mine.pop("moves.GESTURES")
    # Both's names: `help` and its bounds are the kit's before the SDK's until #9478 merges.
    if "help" not in theirs["app.FIELDS"]:
        mine["app.FIELDS"].remove("help")
    both = sorted(set(mine) & set(theirs))
    assert len(both) > 40 and {name: theirs[name] for name in both} == {name: mine[name] for name in both}


def test_the_gestures_are_the_protocols():
    schema = json.loads((REPO / "docs" / "control.schema.json").read_text("utf-8"))
    assert kit_moves.GESTURES == tuple(schema["$defs"]["gesture"]["examples"])


def test_the_packaged_format_schema_is_the_sdks():
    ours = Path(kit_app.__file__).with_name("skill-format.schema.json").read_bytes()
    assert ours == (SDK / "lampos" / "skill-format.schema.json").read_bytes()
