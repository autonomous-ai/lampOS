"""pai sim's think on a relay key, against a fake relay on this computer."""

from __future__ import annotations

import http.server
import json
import os
import socket
import threading
from typing import Any, Iterator

import pytest

import pai
from pai import cli, sim_background, sim_relay, testing

KEY = "test-key-not-real"


class FakeRelay:
    def __init__(self) -> None:
        self.status = 200
        self.text = "Good evening."
        self.location = ""
        self.seen: list[tuple[str, str, str | None, Any]] = []
        relay = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args: Any) -> None:
                pass

            def _answer(self) -> None:
                length = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(length)) if length else None
                relay.seen.append((self.command, self.path, self.headers.get("Authorization"), body))
                said = json.dumps({"choices": [{"message": {"content": relay.text}}]}).encode()
                self.send_response(relay.status)
                if relay.location:
                    self.send_header("Location", relay.location)
                self.send_header("Content-Length", str(len(said)))
                self.end_headers()
                self.wfile.write(said)

            do_GET = do_POST = _answer

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_port}/ai"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


@pytest.fixture
def fake() -> Iterator[FakeRelay]:
    relay = FakeRelay()
    yield relay
    relay.server.shutdown()
    relay.server.server_close()


@pytest.fixture(autouse=True)
def no_proxy(monkeypatch: pytest.MonkeyPatch) -> None:
    for name in ("http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"):
        monkeypatch.delenv(name, raising=False)


def dotenv(path, text: str, mode: int = 0o600):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(mode)
    return path


def test_no_key_anywhere(tmp_path):
    assert sim_relay.find({}, tmp_path, tmp_path) == (None, [])


def test_the_relay_settings_by_the_lamps_older_names_still_work_and_the_new_ones_win(tmp_path):
    url = "https://own.invalid/ai"
    older = sim_relay.find({"LAMP_RELAY_KEY": KEY, "LAMP_RELAY_URL": url}, tmp_path, tmp_path)
    assert older.relay._key == KEY and older.relay.chat_url.startswith(url)
    both = sim_relay.find({"PAI_RELAY_KEY": "new" + KEY, "LAMP_RELAY_KEY": KEY}, tmp_path, tmp_path)
    assert both.relay._key == "new" + KEY
    assert {"PAI_RELAY_KEY", "LAMP_RELAY_KEY", "PAI_RELAY_URL", "LAMP_RELAY_URL"} <= sim_relay.SECRET_NAMES


def test_exported_then_the_folders_then_the_home_one(tmp_path):
    folder, home = tmp_path / "work", tmp_path / "home"
    dotenv(home / ".lampos" / ".env", "PAI_RELAY_KEY=home\n")
    assert sim_relay.find({}, folder, home).relay._key == "home"
    dotenv(folder / ".env", '# team\nexport PAI_RELAY_KEY="folder" # note\n')
    assert sim_relay.find({}, folder, home).relay._key == "folder"
    assert sim_relay.find({"PAI_RELAY_KEY": "exported"}, folder, home).relay._key == "exported"
    assert sim_relay.find({"PAI_RELAY_KEY": ""}, folder, home).relay._key == "folder"


def test_an_address_counts_only_from_its_keys_place(tmp_path):
    dotenv(tmp_path / ".env", "PAI_RELAY_URL=https://elsewhere.invalid/ai\n")
    found = sim_relay.find({"PAI_RELAY_KEY": KEY}, tmp_path, tmp_path)
    assert found.relay.chat_url == sim_relay.URL + "/v1/deepseek/chat/completions"
    assert any("PAI_RELAY_URL is ignored" in note for note in found.notes)
    dotenv(tmp_path / ".env", f"PAI_RELAY_KEY={KEY}\nPAI_RELAY_URL=https://own.invalid/ai\n")
    assert sim_relay.find({}, tmp_path, tmp_path).relay.chat_url == "https://own.invalid/ai/v1/deepseek/chat/completions"


@pytest.mark.parametrize("url", ["http://elsewhere.invalid/ai", "https://a@b.invalid/ai", "https://b.invalid/ai?x=1", "ftp://b.invalid"])
def test_a_bad_address_gets_no_key(tmp_path, url):
    found = sim_relay.find({"PAI_RELAY_KEY": KEY, "PAI_RELAY_URL": url}, tmp_path, tmp_path)
    assert found.relay is None and "https://" in found.notes[0] and KEY not in " ".join(found.notes)


@pytest.mark.skipif(os.name == "nt", reason="file modes and links as on Linux and a Mac")
def test_a_readable_env_is_closed_and_a_link_is_skipped(tmp_path):
    path = dotenv(tmp_path / "a" / ".env", f"PAI_RELAY_KEY={KEY}\n", 0o644)
    found = sim_relay.find({}, tmp_path / "a", tmp_path)
    assert found.relay is not None and path.stat().st_mode & 0o777 == 0o600
    assert "now mode 600" in found.notes[0] and KEY not in found.notes[0]
    (tmp_path / "b").mkdir()
    (tmp_path / "b" / ".env").symlink_to(path)
    found = sim_relay.find({}, tmp_path / "b", tmp_path)
    assert found.relay is None and "is skipped" in found.notes[0]


def test_think_fast_asks_the_relay(fake):
    relay = sim_relay.Relay(KEY, fake.url)
    assert relay.think_fast({"prompt": "hi"}) == {"text": "Good evening."}
    method, path, authorization, body = fake.seen[-1]
    assert (method, path, authorization) == ("POST", "/ai/v1/deepseek/chat/completions", f"Bearer {KEY}")
    assert body["messages"] == [{"role": "system", "content": sim_relay.PERSONA}, {"role": "user", "content": "hi"}]
    relay.think_fast({"prompt": "hi", "persona": False})
    assert fake.seen[-1][3]["messages"] == [{"role": "user", "content": "hi"}]


@pytest.mark.parametrize("request_", [{}, {"prompt": " "}, {"prompt": "hi", "other": 1}, "hi"])
def test_a_refused_request_spends_nothing(fake, request_):
    assert sim_relay.Relay(KEY, fake.url).think_fast(request_) == {"error": "invalid_request"}
    assert fake.seen == []


@pytest.mark.parametrize(("status", "words"), [(401, "refused the key"), (429, "allowance"), (500, "answered 500")])
def test_a_failure_is_said_without_the_key(fake, status, words):
    fake.status, fake.text = status, KEY  # even a relay that repeats the key
    error = sim_relay.Relay(KEY, fake.url).think_fast({"prompt": "hi"})["error"]
    assert words in error and KEY not in error


def test_the_key_does_not_follow_a_redirect(fake):
    other = FakeRelay()
    try:
        fake.status, fake.location = 302, other.url
        assert "answered 302" in sim_relay.Relay(KEY, fake.url).think_fast({"prompt": "hi"})["error"]
        assert other.seen == []
    finally:
        other.server.shutdown()
        other.server.server_close()


@pytest.mark.parametrize(("status", "words"), [(200, "accepted"), (401, "refused (401)"), (429, "could not check")])
def test_the_start_line(fake, status, words):
    fake.status = status
    line = sim_relay.Relay(KEY, fake.url).check()
    assert words in line and KEY not in line
    assert fake.seen[-1][:2] == ("GET", "/ai/v1/elevenlabs/models")


def test_think_slow_ends_with_the_relays_answer_and_says_it(fake):
    fake.text = "Take a walk, then read."
    bridge = testing.lamp_bridge(fast=True)
    said: list[Any] = []
    emit = bridge.emit

    def emitted(topic, payload, *args, **kwargs):
        if topic == "voice/said":
            said.append(payload)
            heard.set()
        return emit(topic, payload, *args, **kwargs)

    heard = threading.Event()
    bridge.emit = emitted
    testing.FakeAgent(bridge, ask=sim_relay.Relay(KEY, fake.url).think_slow)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as robot:
            assert robot.think_slow("plan my evening", timeout=10, say=True) == "Take a walk, then read."
        assert heard.wait(5) and said == [{"text": "Take a walk, then read.", "finished": True}]
    finally:
        bridge.close()


def test_think_slow_fails_in_the_relays_words(fake):
    fake.status = 401
    bridge = testing.lamp_bridge(fast=True)
    testing.FakeAgent(bridge, ask=sim_relay.Relay(KEY, fake.url).think_slow)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as robot, pytest.raises(pai.ServiceError, match="refused the key"):
            robot.think_slow("plan my evening", timeout=10)
    finally:
        bridge.close()


def test_a_deployed_program_is_not_given_the_key(monkeypatch):
    for name in sim_relay.SECRET_NAMES:
        monkeypatch.setenv(name, KEY)
    seen: dict[str, str] = {}

    class Stop(Exception):
        pass

    def popen(*args, env, **kwargs):
        seen.update(env)
        raise OSError("enough")

    bridge = testing.lamp_bridge(fast=True)
    apps = testing.SimApps(bridge)
    monkeypatch.setattr(testing.subprocess, "Popen", popen)
    monkeypatch.setattr(apps, "_library", lambda: ".")
    try:
        try:
            apps._deploy({"name": "nosy", "entry": "main.py", "files": {"main.py": ""}})
        except Exception:
            pass
        assert seen.get("PAI_APP") == "nosy"
        assert not sim_relay.SECRET_NAMES & seen.keys() and KEY not in seen.values()
    finally:
        bridge.close()


@pytest.mark.parametrize(("relay_is", "line"), [
    (200, None),
    (401, "pai: the relay refused your key (401). Check PAI_RELAY_KEY, then pai sim stop and start it again"),
    (403, "pai: the relay refused your key (403). Check PAI_RELAY_KEY, then pai sim stop and start it again"),
    (502, "pai: the relay answered 502, so thinking and the relay's voice may not work now"),
    ("not there", "pai: the relay did not answer, so thinking and the relay's voice may not work now"),
    ("silent", "pai: the relay did not answer, so thinking and the relay's voice may not work now"),
])
def test_a_background_start_says_when_the_key_is_no_good(fake, monkeypatch, capsys, relay_is, line):
    url = fake.url
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    if relay_is == "silent":  # takes the connection and never answers
        listener.listen()
        monkeypatch.setattr(sim_relay, "CHECK_SECONDS", 0.3)
    if isinstance(relay_is, str):  # bound and not listening: refused
        url = f"http://127.0.0.1:{listener.getsockname()[1]}/ai"
    else:
        fake.status = relay_is
    found = sim_relay.Found(sim_relay.Relay(KEY, url), [])
    monkeypatch.setattr(sim_relay, "find", lambda: found)
    monkeypatch.setattr(sim_background, "start", lambda options: ({"robot": "127.0.0.1:1"}, True))
    with listener:
        assert cli.main(["sim", "--background"]) == 0
    said = capsys.readouterr()
    about = [each for each in said.err.splitlines() if "the relay" in each and "relay key set" not in each]
    assert about == ([line] if line else [])
    assert KEY not in said.out + said.err


def test_the_relay_key_and_address_by_their_older_names_still_work_and_the_new_ones_win(tmp_path):
    url = "https://own.invalid/ai"
    older = sim_relay.find({"LAMPOS_VOICE_RELAY_KEY": KEY, "LAMPOS_VOICE_RELAY_URL": url}, tmp_path, tmp_path)
    assert older.relay._key == KEY and older.relay.chat_url.startswith(url)
    both = sim_relay.find({"PAI_RELAY_KEY": "new" + KEY, "LAMPOS_VOICE_RELAY_KEY": KEY}, tmp_path, tmp_path)
    assert both.relay._key == "new" + KEY
