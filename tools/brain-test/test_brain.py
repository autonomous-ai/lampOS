"""Tests with a FAKE key in a temp .env: the cap on model calls, and that the key and URL never reach the log,
the panel's feed, the transcript or an error shown to the model. No docker, no sim, no network."""
import json, queue, threading, time
import pytest

import brain

KEY = "sk-test-FAKEKEY0123456789abcdefXYZ"
URL = "https://gateway.invalid.example/v1"


@pytest.fixture
def secrets(tmp_path, monkeypatch):
    env = tmp_path / ".env"
    env.write_text(f"BRAIN_BASE_URL={URL}\nBRAIN_API_KEY={KEY}\nOTHER=1\n")
    s = brain.Secrets(env)
    monkeypatch.setattr(brain, "SECRETS", s)
    return s


def test_reads_exactly_the_two_names(tmp_path):
    env = tmp_path / ".env"
    env.write_text(f"OPENAI_API_KEY={KEY}\nAPI_KEY={KEY}\nURL={URL}\n")
    s = brain.Secrets(env)
    assert (s.url, s.key) == (None, None)  # no guessing
    env.write_text(f"BRAIN_BASE_URL={URL}\nBRAIN_API_KEY={KEY}\n")
    s = brain.Secrets(env)
    assert (s.url, s.key) == (URL, KEY)


def test_a_missing_file_gives_no_model(tmp_path, monkeypatch):
    monkeypatch.setattr(brain, "SECRETS", brain.Secrets(tmp_path / "nope"))
    with pytest.raises(SystemExit):
        brain.OpenAIModel()


def make(tmp_path, steps, **kw):
    log = brain.Log(str(tmp_path / "events.jsonl"))
    return brain.Brain(brain.FakeModel(steps), 0, log), log


def test_the_cap_stops_the_session_and_the_slow_brain_shares_it(tmp_path, monkeypatch, secrets):
    monkeypatch.setattr(brain, "MAX_CALLS", 4)
    b, log = make(tmp_path, [lambda w: ("", [])] * 50)
    t = threading.Thread(target=b.loop, args=("start",), daemon=True)
    t.start()
    for i in range(10):
        b.events.put(("event", "w", {"i": i}, True))
    t.join(5)
    assert not t.is_alive() and b.stop
    assert b.calls == 4 and b.model.i == 4  # no fifth call reached the model
    assert any(json.loads(l)["type"] == "cap" for l in open(tmp_path / "events.jsonl"))
    assert b.spend() is False  # the slow brain is refused too


def test_the_slow_brain_spends_from_the_same_cap(tmp_path, monkeypatch, secrets):
    monkeypatch.setattr(brain, "MAX_CALLS", 3)
    b, log = make(tmp_path, [])
    assert [b.spend(), b.spend(), b.spend(), b.spend()] == [True, True, True, False]


def test_the_key_and_url_never_reach_the_log_the_feed_or_the_transcript(tmp_path, monkeypatch, secrets, capsys):
    pieces = f"error with {KEY} and {URL} and sk-other-ABCDEFGHIJKLMNOP and /home/x/brain-test/.env and /tmp/brain-abc/code.py"
    b, log = make(tmp_path, [lambda w: (f"I saw {KEY}", [("drop", {"name": f"{URL}"})]), lambda w: ("", [])])
    feed = queue.Queue()
    log.listeners.append(feed)  # what the panel's SSE would send
    t = threading.Thread(target=b.loop, args=(f"start {KEY}",), daemon=True)
    t.start()
    time.sleep(0.3)
    b.events.put(("error", "watch1", "raised", [pieces, f"  File x line {KEY}"]))  # an error tail
    time.sleep(0.5)
    b.stop = True
    t.join(5)
    log("fired", name="w", important=True, data=json.dumps({"k": KEY}))
    log("watch_crashed", name="w", kind="raised", tail=[pieces])  # a list field
    log("publish", source="run", kind="call", topic="voice/say", summary=f"say {KEY}", receivers=[URL])
    import transcript_lib
    text = transcript_lib.render(str(tmp_path / "events.jsonl"))
    everything = open(tmp_path / "events.jsonl").read() + "".join(json.dumps(r) for r in log.ring) + text
    while not feed.empty():
        everything += json.dumps(feed.get())
    everything += json.dumps(b.history)  # what the model was shown
    for secret in (KEY, URL, "sk-other-ABCDEFGHIJKLMNOP", "gateway.invalid"):
        assert secret not in everything, secret
    assert "<secret>" in everything
    # panel.html shows only those records and never the model's messages or the env
    html = open(brain.HERE / "panel.html").read()
    assert "BRAIN_" not in html and "Authorization" not in html


def panel_state(records):
    """What panel.html makes of the records: each watch's topics, and each publish's arrow."""
    watches, arrows = {}, []
    for r in records:
        if r["type"] in ("watch_created", "watch_replaced"):
            watches[r["name"]] = []
        elif r["type"] == "watch_topics":
            watches[r["name"]] = r["topics"]
        elif r["type"] == "publish":
            arrows.append((r["topic"], ", ".join(r["receivers"]) or "the sim"))
    return watches, arrows


def test_the_transcript_says_the_same_topics_and_receivers_as_the_panel(tmp_path, secrets):
    import transcript_lib
    log = brain.Log(str(tmp_path / "events.jsonl"))
    log("watch_created", name="desk", topics=[])
    log("watch_topics", name="desk", topics=["room/presence"])
    log("watch_created", name="slow", topics=[])
    log("watch_topics", name="slow", topics=["agent/update"])
    log("publish", source="run", kind="publish", topic="agent/task", summary="{}", receivers=[])
    log("publish", source="slow brain", kind="publish", topic="agent/update", summary="final", receivers=["slow"])
    records = list(log.ring)
    watches, arrows = panel_state(records)
    lines = transcript_lib.render(str(tmp_path / "events.jsonl")).splitlines()
    for name, topics in watches.items():
        assert any(f"watch_topics   name={name}" in l and json.dumps(topics) in l for l in lines), name
    assert not any("topics=[]" in l for l in lines)
    pubs = [l for l in lines if " publish " in l]
    assert len(pubs) == len(arrows)
    for line, (topic, receivers) in zip(pubs, arrows):
        assert f"topic={topic}" in line and json.dumps(receivers.split(", ")) in line


def test_a_run_that_speaks_every_2_seconds_for_a_minute_is_stopped_and_slower_is_not(tmp_path, monkeypatch, secrets):
    b, log = make(tmp_path, [])
    monkeypatch.setattr(b, "shutdown", lambda: None)
    clock = [1000.0]
    monkeypatch.setattr(brain.time, "time", lambda: clock[0])
    for i in range(30):  # one line every 2 s for a minute: allowed
        clock[0] += 2.0
        b.wire("run", {"wire": "call", "topic": "voice/say", "summary": "x"})
    assert not b.stop
    for i in range(3):  # faster than that: stopped
        clock[0] += 0.5
        b.wire("run", {"wire": "call", "topic": "voice/say", "summary": "x"})
    assert b.stop


def test_the_slow_brain_is_a_receiver_of_a_task(tmp_path, secrets):
    b, log = make(tmp_path, [])
    b.services["agent/task"] = ["slow brain"]
    assert b.receivers("agent/task") == ["slow brain"]
    assert b.receivers("voice/say") == []


# ---- a run is a background job the brain can stop (no docker: a plain process stands in for the container)
def make_brain(monkeypatch, tmp_path):
    import subprocess, sys
    procs = []

    def spawn(mode, name, code):
        p = subprocess.Popen([sys.executable, "-c", code], stdout=subprocess.PIPE, text=True)
        p.container = "c%d" % len(procs)
        procs.append(p)
        return p, lambda: None
    monkeypatch.setattr(brain.subprocess, "run", lambda cmd, **k: procs[int(cmd[-1][1:])].kill())  # docker kill
    b = brain.Brain(brain.FakeModel([]), 0, brain.Log(str(tmp_path / "e.jsonl")))
    b.spawn = spawn
    return b


def test_a_short_run_answers_at_once(monkeypatch, tmp_path):
    b = make_brain(monkeypatch, tmp_path)
    assert b.run_code("print('hi')") == "ran ok: hi"


def test_a_long_run_is_a_background_job_the_brain_can_stop(monkeypatch, tmp_path):
    monkeypatch.setattr(brain, "QUICK_S", 0.5)
    b = make_brain(monkeypatch, tmp_path)
    res = b.run_code("import time; time.sleep(60)")
    assert res.startswith("j1 is running in the background")
    assert b.stop_job("j1") and not b.stop_job("j1")
    assert b.jobs["j1"].done.wait(5) and b.jobs["j1"].result == "j1 was stopped"
    assert b.events.empty()  # a stop the brain asked for is not an alarm


def test_the_ceiling_ends_a_run_and_a_failure_is_an_important_event(monkeypatch, tmp_path):
    monkeypatch.setattr(brain, "QUICK_S", 0.2)
    monkeypatch.setattr(brain, "RUN_CEILING", 1)
    b = make_brain(monkeypatch, tmp_path)
    assert b.run_code("import time; time.sleep(60)").startswith("j1 is running")
    ev = b.events.get(timeout=5)
    assert ev[0] == "error" and ev[2] == "timeout"
