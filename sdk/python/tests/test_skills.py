"""Skills from the kit (pai skill, pai.push_skill): a skill folder's files as the robot takes them,
and the library's and pai's side of skills/check, push, list and remove, against the fake bridge's
skills/* services (sdk/bridge/src/skills.rs)."""

from __future__ import annotations

import base64
import json
import os
import re
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import pytest
from conftest import STALL, lamp_bridge
from fake_bridge import FakeBridge

import pai
from pai import cli, skills

TOML = 'version = "1.0.0"\ntool = "pep_talk"\nneeds = ["voice", "body", "light"]\n'
GUIDE = "---\nname: pep-talk\ndescription: A short pep talk, when someone asks for one.\n---\n"
SAID = (
    "pep-talk 1.0.0: ready to push. It may use: speak, light, body. "
    "The voice's model may call it in a conversation, as its function pep_talk."
)
NOT_READY = 'pep-talk: not ready: skill.toml: unknown field "tol"'
SHOWN = ["moves the robot's body", "changes the light", "speaks and plays sounds"]
SHA = "ab" * 32
PUSHED_MS = 1_796_224_300_000  # when the fake lamp says a skill was pushed
REMOVED = "removed pep-talk: a running pai-skills lets it go within 2 s"


class FakeSkills:
    """The bridge's skills/* services as lamp-bridge gives them (sdk/bridge/src/skills.rs):
    skills/check and skills/push take {name, files: {path: base64}}. check answers {"ok": true,
    "said"} for a folder ready to push, {"ok": false, "error"} for one that isn't (here: a
    skill.toml with a field "tol"); push that refusal too, or a core skill's name refused, or
    {"ok": true, "skill": {name, version, sha256, on, held, asks, shown}}; skills/list
    {"ok": true, "skills"}; skills/remove {"name"} {"ok": true, "said"}. With ``refusing`` each
    answers {"ok": false, "error": refusing}, as with the kit off; with ``failing`` each
    call fails on the bridge's side (a serviceCallFailure), as with no helper to ask."""

    CORE = ("dance",)

    def __init__(self, bridge: FakeBridge) -> None:
        self.bridge = bridge
        self.skills: dict[str, dict[str, Any]] = {}
        self.files: dict[str, dict[str, bytes]] = {}
        self.on, self.held, self.shown = True, None, list(SHOWN)
        self.refusing: str | None = None
        self.failing: str | None = None
        self.delay = 0.0  # how long a check or a push takes
        for verb in ("check", "push", "list", "remove"):
            bridge.add_service(f"skills/{verb}", getattr(self, f"_{verb}"))

    def _refused(self) -> dict[str, Any] | None:
        if self.failing:
            raise RuntimeError(self.failing)
        return {"ok": False, "error": self.refusing} if self.refusing else None

    def _checked(self, request: dict[str, Any]) -> tuple[str, dict[str, bytes], str, str | None] | str:
        """A folder ready to push, (name, files, version, tool), or why it isn't."""
        time.sleep(self.delay)
        name = request["name"]
        files = {path: base64.b64decode(data) for path, data in request["files"].items()}
        toml = files["skill.toml"].decode()
        if re.search(r"^tol\b", toml, re.M):
            return f'{name}: not ready: skill.toml: unknown field "tol"'
        version = re.search(r'^version = "(.*)"$', toml, re.M)
        tool = re.search(r'^tool = "(.*)"$', toml, re.M)
        return name, files, version.group(1) if version else "", tool.group(1) if tool else None

    def _check(self, request: dict[str, Any]) -> dict[str, Any]:
        checked = self._refused() or self._checked(request)
        if isinstance(checked, dict):
            return checked
        if isinstance(checked, str):
            return {"ok": False, "error": checked}
        name, _, version, tool = checked
        function = f" The voice's model may call it in a conversation, as its function {tool}." if tool else ""
        return {"ok": True, "said": f"{name} {version}: ready to push. It may use: speak, light, body.{function}"}

    def _push(self, request: dict[str, Any]) -> dict[str, Any]:
        checked = self._refused() or self._checked(request)
        if isinstance(checked, dict):
            return checked
        if isinstance(checked, str):
            return {"ok": False, "error": checked}
        name, files, version, tool = checked
        if name in self.CORE:
            return {"ok": False, "error": f"not installed: {name} is a core skill"}
        self.files[name] = files
        at = datetime.fromtimestamp(PUSHED_MS / 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        self.skills[name] = {
            "name": name, "version": version, "tool": tool, "sha256": SHA, "on": self.on,
            "loads": None, "pushed_at": at, "pushed_at_unix_ms": PUSHED_MS,
        }
        skill = {"name": name, "version": version, "sha256": SHA, "on": self.on, "held": self.held, "asks": [], "shown": self.shown}
        return {"ok": True, "skill": skill}

    def _list(self, request: dict[str, Any]) -> dict[str, Any]:
        return self._refused() or {"ok": True, "skills": list(self.skills.values())}

    def _remove(self, request: dict[str, Any]) -> dict[str, Any]:
        refused = self._refused()
        if refused:
            return refused
        name = request["name"]
        if self.skills.pop(name, None) is None:
            return {"ok": False, "error": f"no skill {name} pushed from the kit on this robot"}
        del self.files[name]
        return {"ok": True, "said": f"removed {name}: a running pai-skills lets it go within 2 s"}


@pytest.fixture
def kit(bridge):
    return FakeSkills(bridge)


@pytest.fixture
def at(bridge):
    """--robot for the fake bridge."""
    return f"127.0.0.1:{bridge.port}"


def run_cli(capsys, *argv: str) -> tuple[int, str, str]:
    code = cli.main(list(argv))
    out, err = capsys.readouterr()
    return code, out, err


def a_skill(folder: Path, toml: str = TOML, **more: str) -> Path:
    """A skill folder: its skill.toml and SKILL.md, and ``more`` files by their paths (__ for /)."""
    for name, text in {"skill.toml": toml, "SKILL.md": GUIDE, **more}.items():
        file = folder / name.replace("__", "/")
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
    return folder


def b64(text: str) -> str:
    return base64.b64encode(text.encode()).decode()


# A skill folder's files.


def test_skill_files_are_the_folders_plain_files_by_their_paths(tmp_path, monkeypatch):
    folder = a_skill(tmp_path / "pep-talk", **{"scripts__main.py": "print('hi')\n", "words__hello.txt": "hello\n"})
    for hidden in (".DS_Store", ".git/config", "scripts/.secret", "__pycache__/x.cpython-311.pyc", "scripts/__pycache__/main.cpython-311.pyc"):
        (folder / hidden).parent.mkdir(parents=True, exist_ok=True)
        (folder / hidden).write_text("never sent")
    (folder / ".venv").symlink_to(tmp_path)  # hidden: passed over, link or not
    os.mkfifo(folder / "pipe")  # no plain file: never opened to wait for a writer
    name, files, size = skills.skill_files(folder)
    decoded = {path: base64.b64decode(data) for path, data in files.items()}
    assert name == "pep-talk"
    assert decoded == {
        "SKILL.md": GUIDE.encode(), "scripts/main.py": b"print('hi')\n", "skill.toml": TOML.encode(), "words/hello.txt": b"hello\n",
    }
    assert list(files) == sorted(files) and size == sum(len(data) for data in decoded.values())
    assert skills.skill_files(f"{folder}{os.sep}") == (name, files, size)
    monkeypatch.chdir(folder / "scripts")
    assert skills.skill_files("..") == (name, files, size)  # named as the folder, however it's reached


def test_a_skills_name_is_its_folders(tmp_path):
    for bad in ("Pep-Talk", "pep_talk", "pep talk", "pep.talk", "a" * 65):
        with pytest.raises(ValueError, match=f"a skill's name is the folder's, 1 to 64 of a-z, 0-9 and -, not {re.escape(repr(bad))}"):
            skills.skill_files(a_skill(tmp_path / bad))
    assert skills.skill_files(a_skill(tmp_path / ("a" * 64)))[0] == "a" * 64
    assert skills.skill_files(a_skill(tmp_path / "desk-nudge-2"))[0] == "desk-nudge-2"


def test_a_link_anywhere_in_a_skill_is_refused(tmp_path):
    outside = tmp_path / "outside.txt"
    outside.write_text("elsewhere\n")
    for n, (place, target) in enumerate(
        (("helper.py", outside), ("scripts/helper.py", outside), ("data", tmp_path), ("gone.txt", tmp_path / "nowhere"))
    ):
        folder = a_skill(tmp_path / f"skill-{n}", **{"scripts__main.py": "pass\n"})
        (folder / place).symlink_to(target)
        with pytest.raises(ValueError, match=f"^a skill is plain files: {re.escape(place)} is a link$"):
            skills.skill_files(folder)


def test_a_file_that_became_a_link_after_it_was_found_is_refused_unread(tmp_path, monkeypatch):
    folder = a_skill(tmp_path / "pep-talk")
    (tmp_path / "secret.txt").write_text("not the skill's")
    (folder / "late.txt").symlink_to(tmp_path / "secret.txt")
    monkeypatch.setattr(skills, "_plain_files", lambda root, name: [("late.txt", folder / "late.txt")])  # found as a file
    with pytest.raises(ValueError, match="^a skill is plain files: late.txt is a link$"):
        skills.skill_files(folder)


def test_a_skill_holds_skill_toml_and_skill_md_at_its_top(tmp_path):
    folder = tmp_path / "pep-talk"
    (folder / "scripts").mkdir(parents=True)
    (folder / "skill.toml").write_text(TOML)
    said = "a skill's folder holds skill.toml and SKILL.md at its top: pep-talk has no SKILL.md"
    with pytest.raises(ValueError, match=f"^{said}$"):
        skills.skill_files(folder)
    (folder / "scripts" / "SKILL.md").write_text(GUIDE)  # not at its top
    with pytest.raises(ValueError, match=f"^{said}$"):
        skills.skill_files(folder)
    (folder / "SKILL.md").mkdir()  # a folder of that name is no file
    with pytest.raises(ValueError, match=f"^{said}$"):
        skills.skill_files(folder)
    (folder / "SKILL.md").rmdir()
    (folder / "SKILL.md").write_text(GUIDE)
    (folder / "skill.toml").unlink()
    with pytest.raises(ValueError, match="pep-talk has no skill.toml$"):
        skills.skill_files(folder)


def test_a_skill_is_1_mib_and_512_files_at_most(tmp_path):
    folder = a_skill(tmp_path / "big")
    room = 1024 * 1024 - len(TOML) - len(GUIDE)
    (folder / "data.bin").write_bytes(b"\0" * room)  # 1 MiB in all, exactly
    assert skills.skill_files(folder)[2] == 1024 * 1024
    (folder / "data.bin").write_bytes(b"\0" * (room + 1))
    with pytest.raises(ValueError, match=r"^the skill is over 1 MiB \(1,048,576 bytes\) in all: 1 MiB at most$"):
        skills.skill_files(folder)
    many = a_skill(tmp_path / "many")
    for n in range(510):  # with skill.toml and SKILL.md, 512 files
        (many / f"{n:03}.txt").write_text("x")
    (many / ".hidden").write_text("not one of its files")
    assert len(skills.skill_files(many)[1]) == 512
    (many / "one-more.txt").write_text("x")
    with pytest.raises(ValueError, match="^a skill is 512 files at most: many has more$"):
        skills.skill_files(many)


def test_a_skill_is_a_folder(tmp_path):
    (tmp_path / "pep-talk.toml").write_text(TOML)
    with pytest.raises(ValueError, match=r"pep-talk.toml' is not a folder: a skill is a folder holding skill.toml and SKILL.md$"):
        skills.skill_files(tmp_path / "pep-talk.toml")
    with pytest.raises(ValueError, match=r"^no folder '.*nowhere': a skill is a folder holding skill.toml and SKILL.md$"):
        skills.skill_files(tmp_path / "nowhere")


def test_each_file_is_read_once_and_what_was_read_is_sent(capsys, kit, bridge, conn, at, tmp_path, monkeypatch):
    folder = a_skill(tmp_path / "pep-talk", **{"scripts__main.py": "pass\n"})
    reads = []
    read_plain = skills._read_plain

    def counted(file, inside, room):
        reads.append(inside)
        return read_plain(file, inside, room)

    monkeypatch.setattr(skills, "_read_plain", counted)
    skills.push_skill(folder)
    assert sorted(reads) == ["SKILL.md", "scripts/main.py", "skill.toml"]
    reads.clear()
    assert run_cli(capsys, "skill", "push", str(folder), "--robot", at)[0] == 0
    assert sorted(reads) == ["SKILL.md", "scripts/main.py", "skill.toml"]
    assert kit.files["pep-talk"] == {"SKILL.md": GUIDE.encode(), "scripts/main.py": b"pass\n", "skill.toml": TOML.encode()}


# The library's calls.


def test_check_skill_gives_the_lamps_answer_as_it_is(kit, bridge, conn, tmp_path):
    folder = a_skill(tmp_path / "pep-talk")
    assert skills.check_skill(folder) == {"ok": True, "said": SAID}
    assert bridge.calls == [("skills/check", {"name": "pep-talk", "files": {"SKILL.md": b64(GUIDE), "skill.toml": b64(TOML)}})]
    (folder / "skill.toml").write_text(TOML + "tol = 3\n")
    assert skills.check_skill(folder, lamp=conn) == {"ok": False, "error": NOT_READY}  # not ready: said, not raised
    assert kit.skills == {}  # a check puts nothing on the robot


def test_push_skill_returns_what_the_lamp_made_of_it_or_says_why_not(kit, bridge, conn, tmp_path):
    folder = a_skill(tmp_path / "pep-talk")
    assert skills.push_skill(folder) == {
        "name": "pep-talk", "version": "1.0.0", "sha256": SHA, "on": True, "held": None, "asks": [], "shown": SHOWN,
    }
    assert bridge.calls[-1] == ("skills/push", {"name": "pep-talk", "files": {"SKILL.md": b64(GUIDE), "skill.toml": b64(TOML)}})
    (folder / "skill.toml").write_text(TOML + "tol = 3\n")
    with pytest.raises(pai.ServiceError) as refused:
        skills.push_skill(folder)
    assert str(refused.value) == NOT_READY
    with pytest.raises(pai.ServiceError, match="^not installed: dance is a core skill$"):
        skills.push_skill(a_skill(tmp_path / "dance"), lamp=conn)
    kit.failing = "no such socket"  # the bridge can't reach the robot's skills helper
    with pytest.raises(pai.ServiceError, match="^skills/push failed: no such socket$"):
        skills.push_skill(a_skill(tmp_path / "desk-nudge"))
    assert list(kit.skills) == ["pep-talk"]


def test_a_pushs_timeout_counts_from_when_its_files_have_gone_out(kit, conn, tmp_path, monkeypatch):
    # As deploy's: a slow upload doesn't spend the robot's time to answer.
    from websockets.sync.client import ClientConnection

    send = ClientConnection.send

    budget = 0.3 + STALL

    def slow_upload(self, message, *args, **kwargs):
        if isinstance(message, bytes) and b'"files"' in message:
            time.sleep(budget + 0.1)  # the files take longer to go out than the whole timeout
        return send(self, message, *args, **kwargs)

    monkeypatch.setattr(ClientConnection, "send", slow_upload)
    # 64 KiB: 2 s to go out at the slowest the library allows for, which the upload's 0.4 s is not.
    folder = a_skill(tmp_path / "pep-talk", **{"words.txt": "w" * 64 * 1024})
    kit.delay = 0.1
    assert skills.push_skill(folder, timeout=budget)["on"] is True
    assert skills.check_skill(folder, timeout=budget)["ok"] is True
    kit.delay = budget + STALL + 0.2  # an answer slower than its own timeout still fails
    with pytest.raises(pai.Timeout, match=f"^skills/check did not answer within {budget:g} s$"):
        skills.check_skill(folder, timeout=budget)


def test_list_skills_and_remove_skill(kit, bridge, conn, tmp_path):
    assert skills.list_skills() == []
    skills.push_skill(a_skill(tmp_path / "pep-talk"))
    (listed,) = skills.list_skills()
    assert {key: listed[key] for key in ("name", "version", "tool", "on", "pushed_at_unix_ms")} == {
        "name": "pep-talk", "version": "1.0.0", "tool": "pep_talk", "on": True, "pushed_at_unix_ms": PUSHED_MS,
    }
    assert skills.remove_skill("pep-talk") == REMOVED
    assert bridge.calls[-1] == ("skills/remove", {"name": "pep-talk"})
    assert skills.list_skills(lamp=conn) == []
    with pytest.raises(pai.ServiceError, match="^no skill pep-talk pushed from the kit on this robot$"):
        skills.remove_skill("pep-talk")
    sent = len(bridge.calls)
    for bad in ("Pep-Talk", "../x", "", "a" * 65, None):
        with pytest.raises(ValueError, match="^a skill's name is 1 to 64 of a-z, 0-9 and -, not "):
            skills.remove_skill(bad)
    assert len(bridge.calls) == sent  # refused before anything was sent


def test_with_the_kit_off_the_lamp_says_no_to_each(kit, conn, tmp_path):
    kit.refusing = "the developer kit is off on this robot"
    folder = a_skill(tmp_path / "pep-talk")
    assert skills.check_skill(folder) == {"ok": False, "error": kit.refusing}
    for call in (lambda: skills.push_skill(folder), skills.list_skills, lambda: skills.remove_skill("pep-talk")):
        with pytest.raises(pai.ServiceError, match="^the developer kit is off on this robot$"):
            call()


def test_an_answer_of_another_shape_is_a_service_error(bridge, tmp_path):
    bridge.add_service("skills/list", lambda request: ["pep-talk"])
    bridge.add_service("skills/push", lambda request: {"ok": True})
    bridge.add_service("skills/remove", lambda request: {"ok": False})
    with pai.connect("127.0.0.1", bridge.port) as conn:
        with pytest.raises(pai.ServiceError, match=r"^skills/list answered with something other than ok: \['pep-talk'\]$"):
            skills.list_skills(lamp=conn)
        with pytest.raises(pai.ServiceError, match=r"^skills/push answered with no skill: \{'ok': True\}$"):
            skills.push_skill(a_skill(tmp_path / "pep-talk"), lamp=conn)
        with pytest.raises(pai.ServiceError, match="^skills/remove failed: no reason given$"):
            skills.remove_skill("pep-talk", lamp=conn)


def test_the_calls_use_the_default_connection_or_the_lamp_given(kit, bridge, tmp_path):
    folder = a_skill(tmp_path / "pep-talk")
    with pytest.raises(pai.NotConnected, match=r'call pai.connect\("lamp-xxxx.local"\) first'):
        skills.push_skill(folder)
    other_bridge = lamp_bridge()
    try:
        theirs = FakeSkills(other_bridge)
        pai.connect("127.0.0.1", bridge.port)  # the default
        with pai.connect("127.0.0.1", other_bridge.port) as other:
            assert skills.push_skill(folder, lamp=other)["name"] == "pep-talk"
            assert list(theirs.skills) == ["pep-talk"] and kit.skills == {}
            assert skills.list_skills() == [] and [each["name"] for each in skills.list_skills(lamp=other)] == ["pep-talk"]
            assert skills.remove_skill("pep-talk", lamp=other) == REMOVED
    finally:
        other_bridge.close()
    assert other_bridge.violations == []


# pai skill.


def test_lm_skill_check_prints_the_lamps_line_or_fails_saying_why(capsys, kit, at, tmp_path):
    folder = str(a_skill(tmp_path / "pep-talk"))
    assert run_cli(capsys, "skill", "check", folder, "--robot", at) == (0, f"{SAID}\n", "")
    code, out, _ = run_cli(capsys, "skill", "check", folder, "--json", "--robot", at)
    assert (code, json.loads(out)) == (0, {"ok": True, "said": SAID})
    (tmp_path / "pep-talk" / "skill.toml").write_text(TOML + "tol = 3\n")
    assert run_cli(capsys, "skill", "check", folder, "--robot", at) == (1, "", f"pai: {NOT_READY}\n")
    code, out, err = run_cli(capsys, "skill", "check", folder, "--json", "--robot", at)
    assert (code, json.loads(out), err) == (1, {"error": NOT_READY, "exit": 1}, f"pai: {NOT_READY}\n")
    assert kit.skills == {}


def test_lm_skill_push_says_whether_it_is_on_and_what_it_does(capsys, kit, at, tmp_path):
    folder = str(a_skill(tmp_path / "pep-talk"))
    does = "  it moves the robot's body; changes the light; speaks and plays sounds\n"
    assert run_cli(capsys, "skill", "push", folder, "--robot", at) == (
        0, f"pushed pep-talk 1.0.0 (on)\n{does}"
        "  Before calling pep_talk, wait for it to appear in pai call skills/tools.\n", "",
    )
    kit.on, kit.held = False, "waiting for the owner's yes in the app"
    assert run_cli(capsys, "skill", "push", folder, "--robot", at) == (
        0, f"pushed pep-talk 1.0.0 (off: waiting for the owner's yes in the app)\n{does}", "",
    )
    kit.held, kit.shown = None, []
    assert run_cli(capsys, "skill", "push", folder, "--robot", at) == (0, "pushed pep-talk 1.0.0 (off)\n", "")
    code, out, _ = run_cli(capsys, "skill", "push", folder, "--json", "--robot", at)
    assert (code, json.loads(out)) == (0, {
        "ok": True,
        "skill": {"name": "pep-talk", "version": "1.0.0", "sha256": SHA, "on": False, "held": None, "asks": [], "shown": []},
    })


def test_lm_skill_push_refused_fails_saying_why(capsys, kit, at, tmp_path):
    dance = str(a_skill(tmp_path / "dance"))
    assert run_cli(capsys, "skill", "push", dance, "--robot", at) == (1, "", "pai: not installed: dance is a core skill\n")
    code, out, err = run_cli(capsys, "skill", "push", dance, "--json", "--robot", at)
    assert (code, json.loads(out), err) == (
        1, {"error": "not installed: dance is a core skill", "exit": 1}, "pai: not installed: dance is a core skill\n",
    )
    folder = str(a_skill(tmp_path / "pep-talk", toml=TOML + "tol = 3\n"))
    assert run_cli(capsys, "skill", "push", folder, "--robot", at) == (1, "", f"pai: {NOT_READY}\n")
    kit.failing = "no such socket"
    assert run_cli(capsys, "skill", "push", folder, "--robot", at) == (1, "", "pai: skills/push failed: no such socket\n")
    kit.failing, kit.delay = None, 0.5
    assert run_cli(capsys, "skill", "push", dance, "--timeout", "0.2", "--robot", at) == (
        1, "", "pai: skills/push did not answer within 0.2 s\n",
    )
    assert kit.skills == {}


def test_lm_skill_ls_is_a_table_of_the_kits_skills(capsys, kit, at, tmp_path, monkeypatch):
    # Only those pushed from a laptop, said each time, so no one takes the robot for one with no skills.
    empty = "no skills pushed from a laptop on this robot (its own skills aren't listed here): pai skill push puts one there\n"
    assert run_cli(capsys, "skill", "ls", "--robot", at) == (0, empty, "")
    assert run_cli(capsys, "skill", "ls", "--json", "--robot", at) == (0, "[]\n", "")
    run_cli(capsys, "skill", "push", str(a_skill(tmp_path / "pep-talk")), "--robot", at)
    kit.on = False
    run_cli(capsys, "skill", "push", str(a_skill(tmp_path / "desk-nudge", toml='version = "0.2.0"\n')), "--robot", at)
    kit.skills["desk-nudge"]["pushed_at_unix_ms"] -= 2 * 3600 * 1000  # pushed two hours before
    monkeypatch.setattr(cli, "_now", lambda: PUSHED_MS / 1000 + 180)
    code, out, _ = run_cli(capsys, "skill", "ls", "--robot", at)
    assert (code, out.splitlines()) == (0, [
        "name        version  on   function  pushed",
        "pep-talk    1.0.0    yes  pep_talk  3 min ago",
        "desk-nudge  0.2.0    no             2 h ago",
        "these are the skills pushed from a laptop: the robot's own aren't listed here",
    ])
    code, out, _ = run_cli(capsys, "skill", "ls", "--json", "--robot", at)
    assert (code, json.loads(out)) == (0, list(kit.skills.values()))
    kit.refusing = "the developer kit is off on this robot"
    code, out, err = run_cli(capsys, "skill", "ls", "--json", "--robot", at)
    assert (code, json.loads(out), err) == (1, {"error": kit.refusing, "exit": 1}, f"pai: {kit.refusing}\n")


def test_lm_skill_ls_says_why_one_the_lamp_does_not_load(capsys, kit, at, tmp_path, monkeypatch):
    run_cli(capsys, "skill", "push", str(a_skill(tmp_path / "pep-talk")), "--robot", at)
    taken = "its tool \"pep_talk\" is the installable skill alpha-mac's: a function the model calls is one skill's"
    kit.skills["pep-talk"].update(on=False, loads=taken)
    monkeypatch.setattr(cli, "_now", lambda: PUSHED_MS / 1000 + 180)
    code, out, _ = run_cli(capsys, "skill", "ls", "--robot", at)
    assert (code, out.splitlines()) == (0, [
        "name      version  on  function  pushed",
        "pep-talk  1.0.0    no  pep_talk  3 min ago",
        f"pep-talk: not loaded: {taken}",
        "these are the skills pushed from a laptop: the robot's own aren't listed here",
    ])


def test_lm_skill_rm_takes_a_skill_off_the_lamp(capsys, kit, at, tmp_path):
    folder = str(a_skill(tmp_path / "pep-talk"))
    run_cli(capsys, "skill", "push", folder, "--robot", at)
    assert run_cli(capsys, "skill", "rm", "pep-talk", "--robot", at) == (0, "removed pep-talk\n", "")
    assert kit.skills == {}
    said = "no skill pep-talk pushed from the kit on this robot"
    assert run_cli(capsys, "skill", "rm", "pep-talk", "--robot", at) == (1, "", f"pai: {said}\n")
    code, out, _ = run_cli(capsys, "skill", "rm", "pep-talk", "--json", "--robot", at)
    assert (code, json.loads(out)) == (1, {"error": said, "exit": 1})
    run_cli(capsys, "skill", "push", folder, "--robot", at)
    code, out, _ = run_cli(capsys, "skill", "rm", "pep-talk", "--json", "--robot", at)
    assert (code, json.loads(out)) == (0, {"ok": True, "said": REMOVED})


def test_lm_skill_takes_lamp_and_json_before_or_after_its_verb(capsys, kit, at, monkeypatch):
    for argv in (["--robot", at, "--json", "skill", "ls"], ["skill", "--robot", at, "--json", "ls"], ["skill", "ls", "--json", "--robot", at]):
        assert run_cli(capsys, *argv) == (0, "[]\n", ""), argv
    monkeypatch.setenv("ROBOT", at)  # the robot from the environment, as every command takes it
    assert run_cli(capsys, "skill", "ls")[0] == 0


def test_lm_skill_usage_is_exit_2_before_anything_connects(capsys, monkeypatch, tmp_path):
    monkeypatch.delenv("ROBOT", raising=False)  # no robot: each is said before connecting
    monkeypatch.delenv("PAI_HOME", raising=False)
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / "unpaired"))  # nor a pairing of whoever runs this
    (tmp_path / "notes.txt").write_text("hi")
    no_guide = tmp_path / "no-guide"
    no_guide.mkdir()
    (no_guide / "skill.toml").write_text(TOML)
    linked = a_skill(tmp_path / "linked")
    (linked / "elsewhere.py").symlink_to(tmp_path / "notes.txt")
    nowhere = str(tmp_path / "nowhere")
    for argv, said in (
        (["skill", "push", nowhere], f"no folder {nowhere!r}: a skill is a folder holding skill.toml and SKILL.md"),
        (["skill", "check", str(tmp_path / "notes.txt")], "notes.txt' is not a folder: a skill is a folder holding skill.toml"),
        (["skill", "push", str(a_skill(tmp_path / "Pep_Talk"))], "a skill's name is the folder's, 1 to 64 of a-z, 0-9 and -, not 'Pep_Talk'"),
        (["skill", "check", str(no_guide)], "a skill's folder holds skill.toml and SKILL.md at its top: no-guide has no SKILL.md"),
        (["skill", "push", str(linked)], "a skill is plain files: elsewhere.py is a link"),
        (["skill", "rm", "Pep_Talk"], "a skill's name is 1 to 64 of a-z, 0-9 and -, not 'Pep_Talk'"),
        (["skill", "rm", "pep-talk"], "which robot? Use --robot NAME, set ROBOT or run pai use NAME"),  # all else was right
    ):
        code, out, err = run_cli(capsys, *argv)
        assert (code, out) == (2, ""), argv
        assert err.startswith("pai: ") and said in err and err.count("\n") == 1, (argv, err)
    code, out, _ = run_cli(capsys, "skill", "rm", "Pep_Talk", "--json")
    assert (code, json.loads(out)["exit"]) == (2, 2)
    for argv in (["skill"], ["skill", "frob"], ["skill", "push"], ["skill", "check", str(linked), "--timeout", "0"]):
        with pytest.raises(SystemExit) as raised:
            cli.main(argv)  # argparse says what's wrong
        assert raised.value.code == 2, argv
    assert "the following arguments are required: verb" in capsys.readouterr().err


def test_cli_push_waits_for_callable_registration_without_repeating_the_write(kit, bridge, at, capsys, tmp_path):
    replies = iter([{"tools": []}, {"tools": [{"name": "pep_talk"}]}])
    bridge.add_service("skills/tools", lambda request: next(replies))
    folder = str(a_skill(tmp_path / "pep-talk"))
    code, out, err = run_cli(capsys, "skill", "push", folder, "--robot", at)
    assert (code, err) == (0, "")
    assert "Before calling" not in out
    assert [name for name, _ in bridge.calls] == ["skills/push", "skills/tools", "skills/tools"]


def test_readiness_failure_does_not_undo_a_successful_push(kit, bridge, at, capsys, tmp_path):
    def failed(request):
        raise RuntimeError("reloading")

    bridge.add_service("skills/tools", failed)
    folder = str(a_skill(tmp_path / "pep-talk"))
    code, out, err = run_cli(capsys, "skill", "push", folder, "--robot", at)
    assert (code, err) == (0, "")
    assert "pushed pep-talk" in out and "Before calling pep_talk" in out
    assert [name for name, _ in bridge.calls] == ["skills/push", "skills/tools"]
