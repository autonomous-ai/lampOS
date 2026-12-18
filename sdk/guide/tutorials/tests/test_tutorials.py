"""Execute the exact Markdown programs against the PhysicalAI SDK's existing fake bridge."""
from __future__ import annotations

import base64
import importlib.util
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time

import pai
import pytest

from pai import client
from move_clock import PausedMoveTime

# GitHub's hosted macOS runner holds a thread up for as long as 2 s: added to upper bounds on
# elapsed time there only (the library's tests do the same, python/tests/conftest.py).
STALL = 2.0 if sys.platform == "darwin" else 0.0
ROOT = Path(__file__).resolve().parents[1]
PYTHON_SOURCE = Path(os.environ.get("PAI_PYTHON_SOURCE", ROOT.parent.parent / "python"))
sys.path.insert(0, str(PYTHON_SOURCE / "tests"))
SPEC = importlib.util.spec_from_file_location("tutorial_library_fixtures", PYTHON_SOURCE / "tests/conftest.py")
fixtures = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fixtures)

PAGES = sorted(ROOT.glob("[0-9][0-9]-*.md"))


def program(slug):
    page = ROOT / (slug + ".md")
    blocks = re.findall(r"^```python\n(.*?)^```", page.read_text(), re.M | re.S)
    assert len(blocks) == 1, "each tutorial has one complete executable program"
    return compile(blocks[0], str(page), "exec")


@pytest.fixture(autouse=True)
def run_in_place(monkeypatch):
    """A page that ends with pai.run(main) runs main in place here, for the test to see what it
    does; pai.run's own exit (what main returns, 130 on Ctrl-C) is the library's to test."""
    monkeypatch.setattr(pai, "run", lambda main: main())


@pytest.fixture
def bridge(monkeypatch):
    server = fixtures.lamp_bridge()
    server.kept["body/joint_states"] = fixtures.JOINTS
    server.add_topic("camera/jpeg", kind="event")
    server.add_topic("mic2/audio", kind="event")
    server.remove_service("think/fast")
    server.add_service("think/fast", lambda request: {"text": "Hello"})
    fixtures.FakeAgent(server, answer="Take a short stretch break.")
    monkeypatch.setenv("ROBOT", f"127.0.0.1:{server.port}")
    pai.close()
    pai._default = None
    stop = threading.Event()
    errors = []
    sent_presence = []
    server.tutorial_presence = True
    server.tutorial_camera = True
    server.tutorial_transition_at = None
    server.tutorial_senses = False
    server.tutorial_rows = None  # room/presence's values in turn, then none, in place of the default

    def produce():
        count = 0
        try:
            while not stop.wait(0.02):
                count += 1
                server.emit("body/joint_states", fixtures.JOINTS)
                if server.tutorial_senses:
                    topics = server.subscribed()
                    if "controls/pet" in topics and "controls/touch" in topics:
                        server.emit("controls/touch", {"source": "head", "contact_id": 4})
                        server.emit("controls/pet", {"contact_id": 4})
                    if "ears/sudden" in topics:
                        server.emit("ears/sudden", {"peak_db": -18})
                    if "air/state" in topics and server.tutorial_transition_at is not None:
                        server.emit("air/state", {"feel": "fresh", "co2_ppm": 612})
                        server.emit("air/state", {"feel": "stuffy", "co2_ppm": 1520})
                if server.tutorial_camera and "camera/jpeg" in server.subscribed():
                    server.emit("camera/jpeg", {"format": "jpeg", "data": base64.b64encode(b"\xff\xd8\xff\xd9").decode()})
                if "mic2/audio" in server.subscribed():
                    server.emit("mic2/audio", {"audio": {"sample_rate": 16000, "channels": 1, "sample_format": "S16LE"}, "pcm_b64": base64.b64encode(bytes(640)).decode()})
                if server.tutorial_rows is not None and "room/presence" in server.subscribed():
                    if server.tutorial_rows:
                        server.emit("room/presence", server.tutorial_rows.pop(0))
                elif server.tutorial_presence and "room/presence" in server.subscribed():
                    # Repeat empty then occupied after startup: code must ignore the kept true.
                    present = len(sent_presence) >= 2
                    sent_presence.append(time.monotonic())
                    if present and server.tutorial_transition_at is None:
                        server.tutorial_transition_at = time.monotonic()
                    server.emit("room/presence", {"someone": present, "nobody_s": 0 if present else 30})
        except Exception as error:
            errors.append(error)

    worker = threading.Thread(target=produce, daemon=True)
    worker.start()
    yield server
    pai.close()
    pai._default = None
    stop.set()
    worker.join(2)
    server.close()
    assert not worker.is_alive()
    assert not errors
    assert not server.violations


@pytest.mark.parametrize("page", PAGES, ids=lambda p: p.stem)
def test_exact_program(page, bridge, capsys):
    if page.stem.startswith("06"):
        fixtures.FakeBody(bridge, stale=True)
    if page.stem.startswith("10"):
        bridge.kept["air/state"] = {"feel": "stuffy", "co2_ppm": 1520}
        bridge.add_topic("ears/level", kept={"level_db": -58}, kind="latest")
        for topic in ("controls/touch", "controls/pet", "ears/sudden"):
            bridge.add_topic(topic, kind="event")
        bridge.tutorial_senses = True
    started = time.monotonic()
    exec(program(page.stem), {"__name__": "__main__"})
    assert time.monotonic() - started < 6 + STALL, "fake success must not wait for a tutorial deadline"
    output = capsys.readouterr().out
    wanted = re.search(r"^```text\n(.*?)^```", page.read_text(), re.M | re.S).group(1)
    pattern = "".join(r"[^\n]+" if part.startswith("<") else re.escape(part)
                      for part in re.split(r"(<[^>]+>)", wanted))
    assert re.fullmatch(pattern, output), (wanted, output)
    assert pai._default.closed
    assert all(not c.subscriptions for c in bridge.clients)
    if page.stem.startswith("01"):
        assert "Connected\n" in output and output.endswith("Closed\n")
    elif page.stem.startswith("02"):
        assert output.count("joints: 5") == 3 and "Latest available: True" in output
    elif page.stem.startswith("03"):
        assert bridge.calls == [("voice/say", {"text": "Hello", "expires_in_ms": 5000}), ("body/mood", {"gesture": "nod"})]
        assert "Speech outcome: spoken\nNod sent: True" in output
    elif page.stem.startswith("04"):
        assert len(bridge.published) == 2
        first, second = bridge.published
        assert first[0] == second[0] and re.fullmatch(r"tutorial/hello/run_[a-f0-9]{8}", first[0])
        assert first[1]["stage"] == "ready" and second[1]["stage"] == "hello"
        assert "Read back my fresh message" in output
    elif page.stem.startswith("05"):
        assert bridge.calls == [("body/mood", {"gesture": "nod"})]
        assert "One nod requested" in output
    elif page.stem.startswith("06"):
        name, request = bridge.calls[0]
        assert name == "body/mood" and len(bridge.calls) == 1
        assert request == {"move": {"name": "tutorial-turn", "step_ms": 1000, "frames": [[0,0,0,0,0], [0,0,34,0,0], [0,0,0,0,0]]}}
        assert output == "Body reported tutorial-turn complete\n"
    elif page.stem.startswith("07"):
        assert "JPEG bytes: 4\nAudio topic: mic2/audio\nSample rate: 16000\nChannels: 1\nPCM bytes: 640" in output
    elif page.stem.startswith("08"):
        assert output == "Answer: Hello\n"
        assert [name for name, _ in bridge.calls] == ["think/fast"]
    elif page.stem.startswith("09"):
        assert output == "Step: call\nStep: reply\nFinal: Take a short stretch break.\n"
    elif page.stem.startswith("10"):
        assert "Sound (dBFS): -58" in output and "Peak (dBFS): -18" in output
        assert "Pet: 4" in output and bridge.tutorial_transition_at is not None
        assert bridge.calls == [("voice/say", {"text": "It's getting stuffy. Shall we open a window?", "exact": True})]
    if page.stem[:2] in ("01", "02", "07"):
        assert bridge.calls == [] and bridge.published == []


@pytest.mark.parametrize("outcome", ["dropped", "silent"])
def test_move_does_not_report_success_or_retry_without_completion(bridge, monkeypatch, capsys, outcome):
    fixtures.FakeBody(bridge, drop=outcome == "dropped", silent=outcome == "silent", why="held by a hand")
    original = pai.move

    def bounded_move(*args, **kwargs):
        kwargs["timeout"] = 0.2
        if outcome == "dropped":
            # This case checks refusal, not host scheduling. Keep the actual
            # transport and body; pause only this call's SDK deadline, bounded
            # by a separate real-time fixture guard. Silence still times out.
            with monkeypatch.context() as clock_patch:
                clock_patch.setattr(client, "time", PausedMoveTime())
                return original(*args, **kwargs)
        return original(*args, **kwargs)

    monkeypatch.setattr(pai, "move", bounded_move)
    error = pai.ServiceError if outcome == "dropped" else pai.Timeout
    with pytest.raises(error):
        exec(program("06-move"), {"__name__": "__main__"})
    assert capsys.readouterr().out == ""
    assert len(bridge.calls) == 1 and bridge.calls[0][0] == "body/mood"
    assert pai._default.closed


def test_delayed_move_refusal_uses_the_same_error_path(bridge, monkeypatch, capsys):
    # A response later than the injected 200 ms deadline reproduces the old
    # fixture race. The refusal checks must still run, without racing that clock.
    body = fixtures.FakeBody

    def delayed_body(*args, **kwargs):
        return body(*args, **kwargs, after=0.35)

    monkeypatch.setattr(fixtures, "FakeBody", delayed_body)
    test_move_does_not_report_success_or_retry_without_completion(bridge, monkeypatch, capsys, "dropped")


def test_slow_displays_reported_progress_text(bridge, monkeypatch, capsys):
    monkeypatch.setattr(fixtures.FakeAgent, "_step", lambda self, n, kind, tool="", **more: {
        "task": 42, "n": n, "run": 100, "kind": "progress", "tool": "",
        "about": f"Reading source {n}", "untrusted": True,
    })
    exec(program("09-think-slow"), {"__name__": "__main__"})
    assert capsys.readouterr().out == (
        "Step: Reading source 1\nStep: Reading source 2\n"
        "Final: Take a short stretch break.\n"
    )
    assert [name for name, _ in bridge.calls] == ["think/slow"]
    assert not bridge.published and pai._default.closed


def test_refused_speech_does_not_nod_or_retry(bridge):
    bridge.remove_service("voice/say")
    bridge.add_service("voice/say", lambda request: {"outcome": "muted"})
    with pytest.raises(RuntimeError, match="Speech did not complete"):
        exec(program("03-services"), {})
    assert [name for name, _ in bridge.calls] == ["voice/say"]
    assert pai._default.closed


def test_camera_missing_never_enables_or_publishes(bridge):
    bridge.remove_topic("camera/jpeg")
    with pytest.raises(RuntimeError, match="not advertised"):
        exec(program("07-camera-and-mic"), {})
    assert not bridge.calls and not bridge.published
    assert pai._default.closed


def test_silent_camera_times_out_without_mutation(bridge):
    bridge.tutorial_camera = False
    started = time.monotonic()
    with pytest.raises(pai.Timeout):
        exec(program("07-camera-and-mic"), {})
    assert 2.8 <= time.monotonic() - started < 4 + STALL
    assert not bridge.calls and not bridge.published
    assert pai._default.closed


def test_fast_error_never_speaks(bridge):
    bridge.remove_service("think/fast")
    bridge.add_service("think/fast", lambda request: {"error": "fixture unavailable"})
    with pytest.raises(pai.ServiceError):
        exec(program("08-think-fast"), {})
    assert [name for name, _ in bridge.calls] == ["think/fast"]
    assert pai._default.closed


def test_pages_have_short_background_next_link_and_valid_shell():
    assert len(PAGES) == 10
    for page in PAGES:
        text = page.read_text()
        opening = re.match(r"^# [^\n]+\n\n## Background\n\n(.*?)\n\n", text, re.S)
        assert opening, "start with Background immediately after the title"
        assert 2 <= len(opening.group(1).splitlines()) <= 3
        assert "## Before you start" in text
        assert "## Check" in text
        assert "```text\n" in text
        next_link = re.search(r"^Next → \[.+\]\(([^)]+)\)\s*$", text, re.M)
        assert next_link and text.rstrip().endswith(next_link.group(0).strip())
        assert (page.parent / next_link.group(1).split("#")[0]).is_file()
        program(page.stem)
        for shell in re.findall(r"^```sh\n(.*?)^```", text, re.M | re.S):
            subprocess.run(["bash", "-n"], input=shell, text=True, check=True)



def readonly_module():
    spec = importlib.util.spec_from_file_location("readonly_tutorials", ROOT / "verify_readonly.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_readonly_runner(bridge):
    result = readonly_module().run(f"127.0.0.1:{bridge.port}")
    assert result["passed"] and len(result["rows"]) == 3
    assert not bridge.calls and not bridge.published


@pytest.mark.parametrize("receiver", ["pai", "connection"])
@pytest.mark.parametrize("operation", ["call", "publish", "move", "think_fast", "think_slow"])
def test_readonly_guard_refuses_accidental_mutating_page(bridge, monkeypatch, tmp_path, receiver, operation):
    module = readonly_module()
    monkeypatch.setattr(module, "ROOT", tmp_path)
    for name in module.READ_ONLY:
        # No arguments deliberately: patched deny must run before argument validation/transport.
        (tmp_path / name).write_text("```python\nimport pai\nwith pai.connect() as connection:\n    " + receiver + "." + operation + "()\n```\n")
    result = module.run(f"127.0.0.1:{bridge.port}")
    assert not result["passed"]
    assert all(row["error"] == "RuntimeError" for row in result["rows"])
    assert not bridge.calls and not bridge.published


def test_readonly_existing_report_is_not_overwritten(monkeypatch, tmp_path):
    module = readonly_module()
    report = tmp_path / "existing.json"
    report.write_text("keep")
    monkeypatch.setattr(sys, "argv", ["verify_readonly.py", "not-contacted", "--report", str(report)])
    with pytest.raises(FileExistsError):
        module.main()
    assert report.read_text() == "keep"


def test_kept_occupied_presence_alone_does_not_nod(bridge):
    bridge.tutorial_presence = False
    with pytest.raises(pai.Timeout):
        exec(program("05-reflex"), {})
    assert not bridge.calls and not bridge.published
    assert pai._default.closed


def test_a_turn_away_is_no_leaving_and_gets_no_nod(bridge):
    # The eyes end `someone` 3.5 or 5 s after the last sight once they see the room empty; a leaving is
    # nobody for 20 s, so a person who turns away for 6 s and back is not greeted.
    bridge.tutorial_rows = [{"someone": True, "nobody_s": 0}, {"someone": True, "nobody_s": 0},
                            {"someone": False, "nobody_s": 6}, {"someone": True, "nobody_s": 0}]
    with pytest.raises(pai.Timeout):
        exec(program("05-reflex"), {})
    assert not bridge.calls and not bridge.published


def test_reflex_dispatch_latency(bridge, record_property):
    received = []
    bridge.remove_service("body/mood")
    def nod(request):
        received.append(time.monotonic())
        return {"sent": True}
    bridge.add_service("body/mood", nod)
    exec(program("05-reflex"), {})
    elapsed_ms = (received[0] - bridge.tutorial_transition_at) * 1000
    record_property("reflex_publish_to_handler_ms", round(elapsed_ms, 3))
    # A wider boundary than Python arrival→send: fake publish through real client to fake handler.
    assert 0 <= elapsed_ms < 100 + STALL * 1000, elapsed_ms
