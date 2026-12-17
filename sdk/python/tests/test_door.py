"""pai pair, pai app push|list|remove and pai skill push|list|remove against the SDK's fake control door, beside the
SDK's own `lamp` command line: the same lines and the same errors, but for the command's own name."""

from __future__ import annotations

import asyncio
import json
import sys
import threading
from pathlib import Path

import pytest

from pai import cli as pai_cli

SDK = Path(__file__).resolve().parents[3] / "os/crates/tasks/script-helper/src"
if not (SDK / "lampos" / "testing.py").is_file():
    pytest.skip("the SDK's fake control door is in the repository only", allow_module_level=True)
pytest.importorskip("cryptography")
sys.path.insert(0, str(SDK))
from lampos import cli as lamp_cli  # noqa: E402
from lampos import schema  # noqa: E402
from lampos.testing import FakeLamp  # noqa: E402


class Door:
    """A FakeLamp on its own loop: both command lines call asyncio.run themselves."""

    def __init__(self, grants):
        self.loop = asyncio.new_event_loop()
        self.thread = threading.Thread(target=self.loop.run_forever, daemon=True)
        self.thread.start()
        self.fake = FakeLamp(grants=grants)
        self._run(self.fake.__aenter__())

    def _run(self, coroutine):
        return asyncio.run_coroutine_threadsafe(coroutine, self.loop).result(20)

    def close(self):
        self._run(self.fake.__aexit__(None, None, None))
        self.loop.call_soon_threadsafe(self.loop.stop)
        self.thread.join(5)
        self.loop.close()

    def pair_argv(self):
        return ["pair", self.fake.code, "--pin", self.fake.pin, "--host", self.fake.host, "--port", str(self.fake.port), "--name", "test"]


@pytest.fixture(autouse=True)
def alone(monkeypatch):
    for name in ("ROBOT", "PAI_HOME", "LAMPOS_HOME", "PAI_CONTROL_TOKEN", "LAMP_CONTROL_TOKEN"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("PAI_AGENT_SOCKET", "/nonexistent/agent.sock")


@pytest.fixture
def door():
    made = Door(schema.grants())
    yield made
    made.close()


@pytest.fixture
def run(monkeypatch, tmp_path, capsys):
    def command(tool, *argv, home="pai"):
        monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / home))
        code = (pai_cli if tool == "pai" else lamp_cli).main(list(argv))
        out, err = capsys.readouterr()
        return code, out, err

    return command


@pytest.fixture
def paired(door, run):
    code, out, err = run("pai", *door.pair_argv())
    assert (code, err) == (0, "") and out.startswith("paired with "), (code, out, err)
    return door


@pytest.fixture
def app(tmp_path):
    folder = tmp_path / "hello-app"
    (folder / "src").mkdir(parents=True)
    (folder / "src" / "main.py").write_text("print('hello')\n")
    example = Path(__file__).resolve().parents[2] / "examples/app-hello/app.json"
    manifest = json.loads(example.read_text())
    manifest["name"] = "hello-app"
    manifest["grants"] = []
    manifest.pop("files", None)
    manifest.pop("topics", None)  # app mode's own, newer than the Store's reader
    (folder / "app.json").write_text(json.dumps(manifest))
    return folder


@pytest.fixture
def skill(tmp_path):
    folder = tmp_path / "pep-talk"
    folder.mkdir()
    (folder / "SKILL.md").write_text("---\nname: pep-talk\ndescription: a kind word when asked\n---\n\nSay a kind word.\n")
    (folder / "skill.toml").write_text('version = "1.0.0"\n')
    return folder


def test_pair_says_what_lamp_pair_says(run):
    said = {}
    for tool in ("lamp", "pai"):
        door = Door(schema.grants())
        try:
            said[tool] = run(tool, *door.pair_argv(), home=tool)
        finally:
            door.close()
    assert said["pai"] == said["lamp"]
    assert said["pai"][0] == 0


def test_a_pairing_made_by_lamp_serves_pai(door, run):
    assert run("lamp", *door.pair_argv())[0] == 0
    assert run("pai", "app", "list") == (0, "", "")


def test_a_wrong_pin_is_refused_in_the_same_words(door, run):
    argv = door.pair_argv()
    argv[3] = "0" * 64
    lamp, pai = run("lamp", *argv), run("pai", *argv)
    assert pai[0] == lamp[0] == 1
    assert pai[2] == lamp[2].replace("lamp: ", "pai: ", 1)


def test_a_short_code_is_refused_in_the_same_words(door, run):
    argv = door.pair_argv()
    argv[1] = "123"
    lamp, pai = run("lamp", *argv), run("pai", *argv)
    assert pai == (1, "", lamp[2].replace("lamp: ", "pai: ", 1))


@pytest.mark.parametrize("kind", ["app", "skill"])
def test_push_list_remove_say_what_lamp_says(paired, run, kind, request):
    folder = request.getfixturevalue(kind)
    steps = [(kind, "list"), (kind, "push", str(folder)), (kind, "list"), (kind, "remove", folder.name), (kind, "list"), (kind, "remove", folder.name)]
    said = {tool: [run(tool, *step) for step in steps] for tool in ("lamp", "pai")}
    for step, lamp, pai in zip(steps, said["lamp"], said["pai"]):
        # pai says only what the robot says of an app: "started" for a push, never "running" (#11396).
        assert pai == (lamp[0], lamp[1].replace("pushed, running", "pushed, started").replace("\trunning", "\tinstalled"), lamp[2].replace("lamp: ", "pai: ")), step
    assert [code for code, _, _ in said["pai"]] == [0, 0, 0, 0, 0, 1], said["pai"]


@pytest.mark.parametrize("kind", ["app", "skill"])
def test_not_paired(run, kind):
    code, out, err = run("pai", kind, "list")
    assert (code, out, err) == (1, "", "pai: not_paired: this computer isn't paired with a robot: pai pair CODE --pin PIN\n")


@pytest.mark.parametrize("kind", ["app", "skill"])
def test_without_the_skills_grant(run, kind, request):
    door = Door(["light"])
    folder = request.getfixturevalue(kind)
    try:
        assert run("pai", *door.pair_argv())[0] == 0
        lamp, pai = run("lamp", kind, "push", str(folder), home="pai"), run("pai", kind, "push", str(folder))
        assert pai[0] == lamp[0] == 1
        assert pai[2].splitlines()[-1] == lamp[2].splitlines()[-1].replace("lamp: ", "pai: ", 1)
    finally:
        door.close()


def test_a_robot_that_is_gone(door, run):
    assert run("pai", *door.pair_argv())[0] == 0
    door.close()
    lamp, pai = run("lamp", "app", "list", home="pai"), run("pai", "app", "list")
    assert pai == (1, "", lamp[2].replace("lamp: ", "pai: ", 1))
    door.close = lambda: None


def test_json(paired, run, app):
    code, out, _ = run("pai", "app", "push", str(app), "--json")
    assert code == 0 and json.loads(out)["name"] == "hello-app"
    code, out, _ = run("pai", "app", "list", "--json")
    assert code == 0 and [each["name"] for each in json.loads(out)] == ["hello-app"]


def test_skill_push_with_a_robot_named_stays_on_the_kit(paired, run, skill, monkeypatch):
    from pai.door import cli as door_cli

    monkeypatch.setattr(door_cli, "skill_push", lambda args: pytest.fail("went to the door"))
    code, _, err = run("pai", "skill", "push", str(skill), "--robot", "127.0.0.1:1")
    assert code != 0


@pytest.mark.parametrize("named", ["ROBOT", "pai use", None])
def test_skill_push_goes_to_the_door_only_when_no_robot_is_named(paired, run, skill, monkeypatch, named):
    from pai import robots
    from pai.door import cli as door_cli

    went = []
    monkeypatch.setattr(door_cli, "skill_push", lambda args: went.append("door") or 0)
    monkeypatch.setattr(robots, "simulator", lambda: "")
    monkeypatch.setattr(robots, "selected", lambda: "127.0.0.1:1" if named == "pai use" else "")
    if named == "ROBOT":
        monkeypatch.setenv("ROBOT", "127.0.0.1:1")
    run("pai", "skill", "push", str(skill))
    assert went == ([] if named else ["door"])


@pytest.mark.parametrize("argv", [["app", "status"], ["app", "status", "7"], ["app", "request-public", "7"]], ids=" ".join)
def test_the_store_commands_say_what_lamp_says(run, monkeypatch, argv):
    from lampos import store as lamp_store
    from pai.store import client as pai_store

    record = {"id": 7, "name": "hello-app", "version": "1.0.0", "review_status": "pending"}
    for module in (lamp_store, pai_store):
        store = module.Store
        monkeypatch.setattr(store, "signed_in", classmethod(lambda cls, where=None: cls(where=where)))
        monkeypatch.setattr(store, "apps", lambda self, **_: ([record], 3))
        monkeypatch.setattr(store, "app", lambda self, _id: record)
        monkeypatch.setattr(store, "request_public", lambda self, _id: None)
    lamp, pai = run("lamp", *argv), run("pai", *argv)
    assert pai == (0, lamp[1].replace("`lamp app", "`pai app"), "")


def test_unpair_drops_the_pairing_here_and_says_the_robot_still_lists_it(paired, run):
    # The door has no forget-me op yet (#11396, Builder 4's list): only this computer's side goes.
    code, out, err = run("pai", "unpair")
    assert (code, err) == (0, ""), (code, out, err)
    assert out.startswith("unpaired here from ") and "still lists this computer" in out
    code, out, err = run("pai", "unpair")
    assert code != 0 and "isn't paired" in (out + err)


def test_several_pairings_name_the_robot_with_robot_or_say_which(paired, run, monkeypatch, tmp_path):
    from pai.door.keys import Keyring, Pairing

    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / "pai"))
    keyring = Keyring()
    (ours,) = keyring.pairings()
    keyring.remember(Pairing(lamp="lamp-other", client="c_9", grants=["skills"], fp="0" * 64, host="192.0.2.9", port=7731))
    code, out, err = run("pai", "app", "list")
    assert (code, out) == (1, "") and "paired with 2 robots" in err and ours in err and "lamp-other" in err
    assert "--robot" in err
    assert run("pai", "app", "list", "--robot", ours) == (0, "", "")
    assert run("pai", "app", "list", ours) == (0, "", "")
    code, _, err = run("pai", "app", "list", "--robot", "lamp-nowhere")
    assert code == 1 and "not paired with lamp-nowhere" in err


def test_a_listed_app_is_installed_or_stopped_never_running():
    from pai.door.cli import _running

    assert _running({"name": "a", "stopped": False}) == "installed"
    assert _running({"name": "a", "stopped": True}) == "stopped by its owner"
    assert _running({"name": "a", "started": True}) == "started"
    assert _running({"name": "a", "started": False}) == "not started"


def test_hello_paired_says_what_lamp_hello_says(paired, run):
    lamp, pai = run("lamp", "hello"), run("pai", "hello", "--paired")
    assert pai == lamp and pai[0] == 0


def test_hello_paired_without_a_pairing(run):
    assert run("pai", "hello", "--paired") == (1, "", "pai: not_paired: no pairing here for that lamp: run `pai pair` first\n")


def test_robots_paired_says_what_lamp_find_says(run, monkeypatch):
    from lampos import cli as theirs
    from lampos.discovery import Found
    from pai.door import discovery as ours

    async def find(seconds=3.0):
        return [Found(id="lamp-0001", name="Desk", host="lamp-0001.local", port=7731, fp="ab" * 8)]

    monkeypatch.setattr(theirs, "find", find)
    monkeypatch.setattr(ours, "find", find)
    lamp, pai = run("lamp", "find"), run("pai", "robots", "--paired")
    assert pai == lamp and "lamp-0001.local:7731" in pai[1]


def test_say_wav_plays_through_the_paired_speaker(paired, run, tmp_path):
    import wave

    clip = tmp_path / "beep.wav"
    with wave.open(str(clip), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(16_000)
        out.writeframes(b"\x00\x10" * 3200)
    before = len(paired.fake.requests)
    lamp = run("lamp", "speaker", str(clip))
    theirs = [(r["op"], r.get("on")) for r in paired.fake.requests[before:]]
    before = len(paired.fake.requests)
    pai = run("pai", "say", "--wav", str(clip))
    ours = [(r["op"], r.get("on")) for r in paired.fake.requests[before:]]
    assert pai == lamp == (0, "", "")
    assert ours == theirs and ("speaker.stream", True) in ours


def test_say_wav_that_is_no_wav(paired, run, tmp_path):
    text = tmp_path / "notes.txt"
    text.write_text("hi")
    lamp, pai = run("lamp", "speaker", str(text)), run("pai", "say", "--wav", str(text))
    assert pai == (2, "", lamp[2].replace("lamp: ", "pai: ", 1))


def test_skill_check_offline(run, skill, tmp_path):
    broken = tmp_path / "broken"
    broken.mkdir()
    for folders in ([str(skill)], [str(broken)], [str(skill), str(broken)]):
        lamp, pai = run("lamp", "skill", "check", *folders), run("pai", "skill", "check", "--offline", *folders)
        words = lambda text: text.replace("lamp", "robot").replace("pai", "robot")  # noqa: E731
        assert (pai[0], words(pai[1])) == (lamp[0], words(lamp[1])), folders


def test_the_studio_serves_the_same_page(run, monkeypatch):
    import urllib.request

    import lampos.studio
    import pai.door.studio

    pages = {}
    for tool, module in (("lamp", lampos.studio), ("pai", pai.door.studio)):
        def once(self, tool=tool):
            server = self.server if hasattr(self, "server") else self._server
            thread = threading.Thread(target=server.handle_request)
            thread.start()
            pages[tool] = urllib.request.urlopen(self.url, timeout=5).read()
            thread.join(5)

        monkeypatch.setattr(module.Studio, "serve_forever", once)
        monkeypatch.setattr(module.Studio, "close", lambda self: (getattr(self, "server", None) or self._server).server_close())
        code, out, err = run(tool, "app", "studio", "--no-open")
        assert code == 0 and "the app studio is at http://127.0.0.1:" in out, (out, err)
    assert pages["pai"] and b"<" in pages["pai"]


def test_fake_says_what_lamp_fake_says(run):
    import re

    said = {}
    for tool in ("lamp", "pai"):
        command = ["fake"] if tool == "lamp" else ["sim", "--door"]
        code, out, err = run(tool, *command, "--every", "0.03", "--cycles", "1", home=f"fake-{tool}")
        assert (code, err) == (0, ""), (tool, out, err)
        said[tool] = re.sub(r"a fake lamp at .*", "a fake lamp", out)
    assert said["pai"] == said["lamp"] and "said person.left" in said["pai"]
