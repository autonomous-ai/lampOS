"""Finite recordings and real-client motion requests; no lamp or motors involved."""
import json
import os
import subprocess
import sys
from pathlib import Path
import threading
import time

import lamp
import pytest


def test_move_uses_encoder_counts_and_waits_for_body(bridge, load, capsys):
    demo = load("new_gesture")
    def mood(request):
        bridge.emit("body/gesture", {"name": "another", "state": "over"})
        bridge.emit("body/gesture", {"name": request["move"]["name"], "state": "began"})
        bridge.emit("body/gesture", {"name": request["move"]["name"], "state": "over"})
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    demo.main()
    request = bridge.calls[0][1]
    assert request["move"]["frames"] == [[0]*5, [0, 0, -171, 57, -57], [0, 0, 171, -57, 57], [0]*5]
    assert request["move"]["step_ms"] == 900
    assert "'state': 'over'" in capsys.readouterr().out
    assert not bridge.violations


@pytest.mark.parametrize("reply", [{"error": "no such socket"}, {"sent": False}])
def test_move_does_not_call_failed_send_completion(bridge, load, reply):
    bridge.add_service("body/mood", lambda request: reply)
    with pytest.raises(lamp.ServiceError, match="didn.t take"):
        load("new_gesture").main()


def test_move_reports_body_refusal(bridge, load):
    def mood(request):
        bridge.emit("body/gesture", {"name": request["move"]["name"], "state": "dropped", "why": "held"})
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    with pytest.raises(lamp.ServiceError, match="held"):
        load("new_gesture").main()


@pytest.mark.parametrize("reason", ["held", "busy with another move"])
def test_gesture_cli_refusal_is_one_line_without_traceback(bridge, load, reason):
    def mood(request):
        bridge.emit("body/gesture", {"name": request["move"]["name"], "state": "dropped", "why": reason})
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    script = load("new_gesture").__file__
    ran = subprocess.run([sys.executable, script], env=dict(os.environ, LAMP=f"127.0.0.1:{bridge.port}"),
                         capture_output=True, text=True, timeout=8)
    assert ran.returncode == 1
    assert ran.stderr == f"the body dropped kit-curious: {reason}\n"
    assert "Traceback" not in ran.stdout + ran.stderr and "dropped" not in ran.stdout
    assert len(bridge.calls) == 1 and not bridge.violations


def test_record_multiple_topics_and_replay_separate_names(bridge, load, tmp_path, monkeypatch):
    demo = load("record_replay")
    monkeypatch.setattr(demo, "SECONDS", 0.2)
    path = tmp_path / "minute.json"
    with lamp.connect() as connection:
        demo.record(connection, path, ["room/presence", "body/joint_states"])
        data = json.loads(path.read_text())
        assert data["seconds"] == 0.2
        assert {row[1] for row in data["messages"]} == {"room/presence", "body/joint_states"}
        demo.replay(path)
    assert {topic for topic, payload in bridge.published} == {
        "demo/replay/room/presence", "demo/replay/body/joint_states"}
    assert len(bridge.published) == len(data["messages"])
    assert not bridge.violations


def test_record_never_overwrites(bridge, load, tmp_path):
    path = tmp_path / "existing.json"
    path.write_text("private old recording")
    with lamp.connect() as connection, pytest.raises(FileExistsError):
        load("record_replay").record(connection, path, ["room/presence"])
    assert path.read_text() == "private old recording"


@pytest.mark.parametrize("messages", [
    [[2, "room/presence", {}], [1, "room/presence", {}]],
    [[61, "room/presence", {}]], [[float("nan"), "room/presence", {}]],
    [[0, "../../light/command", {}]], [[0, "light/command", {"bad": float("inf")}]],
    [[0, "room/presence", {}], [1, "bad topic", {}]],
])
def test_bad_replay_is_fully_validated_before_any_publish(load, tmp_path, monkeypatch, messages, capsys):
    path = tmp_path / "bad.json"
    path.write_text(json.dumps({"seconds": 60, "messages": messages}))
    sent = []
    monkeypatch.setattr(lamp, "publish", lambda *args: sent.append(args))
    with pytest.raises((ValueError, TypeError)):
        load("record_replay").replay(path)
    assert sent == []
    assert capsys.readouterr().out == ""  # No "Replaying" line for a file it refuses.


def test_replay_bounds_file_read(load, tmp_path):
    path = tmp_path / "large.json"
    path.write_bytes(b" " * 1_048_577)
    with pytest.raises(ValueError, match="1 MiB"):
        load("record_replay").replay(path)


def test_replay_uses_one_clock_and_finishes_silent_tail(load, tmp_path, monkeypatch, capsys):
    demo = load("record_replay")
    now, sent = [10.0], []
    monkeypatch.setattr(demo.time, "monotonic", lambda: now[0])
    monkeypatch.setattr(demo.time, "sleep", lambda seconds: now.__setitem__(0, now[0] + seconds))
    monkeypatch.setattr(lamp, "publish", lambda topic, data: sent.append((now[0], topic, data)))
    path = tmp_path / "valid.json"
    path.write_text(json.dumps({"seconds": 60, "messages": [[1, "light/command", {"on": True}], [2, "x", 3]]}))
    demo.replay(path)
    assert sent == [(11, "demo/replay/light/command", {"on": True}), (12, "demo/replay/x", 3)]
    assert now[0] == 70
    assert capsys.readouterr().out.splitlines() == [
        "Replaying 2 payloads under demo/replay/ for 60 seconds.", "Replayed 2 payloads under demo/replay/."]


def test_record_disconnect_leaves_unreplayable_empty_file(bridge, load, tmp_path, monkeypatch):
    demo = load("record_replay")
    monkeypatch.setattr(demo, "SECONDS", 0.3)
    path = tmp_path / "interrupted.json"
    def drop():
        bridge.wait_for(lambda: bool(bridge.subscribed()))
        bridge.drop_clients()
    thread = threading.Thread(target=drop)
    thread.start()
    with lamp.connect() as connection, pytest.raises(RuntimeError, match="incomplete"):
        demo.record(connection, path, ["room/presence"])
    thread.join(3)
    assert not thread.is_alive()
    assert path.read_text() == ""


@pytest.mark.parametrize("reason", ["size", "invalid"])
def test_record_rejects_limit_and_invalid_json_payload(bridge, load, tmp_path, monkeypatch, reason):
    demo = load("record_replay")
    monkeypatch.setattr(demo, "SECONDS", 0.2)
    if reason == "size":
        monkeypatch.setattr(demo, "MAX_BYTES", 1024)
        topic = "room/presence"
    else:
        bridge.add_topic("bad/value", kept={"value": float("nan")})
        topic = "bad/value"
    path = tmp_path / "failed.json"
    with lamp.connect() as connection, pytest.raises(RuntimeError, match="incomplete"):
        demo.record(connection, path, [topic])
    assert path.read_text() == ""


def test_replay_rejects_overflow_number_in_payload_before_any_output(load, tmp_path, monkeypatch):
    path = tmp_path / "overflow.json"
    path.write_text('{"seconds":60,"messages":[[0,"x",1],[1,"x",1e9999]]}')
    sent = []
    monkeypatch.setattr(lamp, "publish", lambda *args: sent.append(args))
    with pytest.raises(ValueError):
        load("record_replay").replay(path)
    assert not sent


BAD_TOPICS = ["/".join(("a" * 30, "b" * 30, "c" * 28)), "a" * 33,
              "subs", "a/latest", "a/pubs/x", "declaration/value", "1a", "_a",
              "has-hyphen", "Upper", "a/", "a//b", "a/é"]


@pytest.mark.parametrize("topic", BAD_TOPICS)
def test_replay_validates_all_prefixed_native_names_before_any_publish(load, tmp_path, monkeypatch, topic):
    demo = load("record_replay")
    monkeypatch.setattr(demo.time, "sleep", lambda seconds: None)  # Invalid files must never wait.
    path = tmp_path / "invalid-destination.json"
    path.write_text(json.dumps({"seconds": 60, "messages": [[0, "valid/topic", {}], [0, topic, {}]]}))
    sent = []
    monkeypatch.setattr(lamp, "publish", lambda *args: sent.append(args))
    with pytest.raises(ValueError):
        demo.replay(path)
    assert sent == []


@pytest.mark.parametrize("topic", BAD_TOPICS)
def test_record_identifies_unreplayable_source_before_file_or_subscription(load, tmp_path, monkeypatch, topic):
    path = tmp_path / "not-created.json"
    subscribed = []
    monkeypatch.setattr(lamp, "subscribe", lambda *args: subscribed.append(args))
    with pytest.raises(ValueError, match="Unreplayable"):
        load("record_replay").record(None, path, ["valid/topic", topic])
    assert not path.exists() and not subscribed


def test_native_topic_length_boundary_applies_after_prefix(load):
    demo = load("record_replay")
    source = "/".join(("a" * 32, "b" * 32, "c" * 18))
    assert len(demo.destination(source)) == 96
    with pytest.raises(ValueError, match="Unreplayable"):
        demo.destination(source + "c")


def test_previous_move_completion_cannot_hide_this_runs_drop(bridge, load):
    names = []
    def mood(request):
        name = request["move"]["name"]
        bridge.emit("body/gesture", {"name": name, "state": "over"})
        if names:
            bridge.emit("body/gesture", {"name": name, "state": "dropped", "why": "held"})
        else:
            bridge.emit("body/gesture", {"name": name, "state": "began"})
            bridge.emit("body/gesture", {"name": name, "state": "over"})
        names.append(name)
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    demo = load("new_gesture")
    demo.main()
    with pytest.raises(lamp.ServiceError, match="held"):
        demo.main()
    assert names == ["kit-curious", "kit-curious"]
    assert not bridge.violations


def test_repeated_recipe_runs_use_one_native_name_slot(bridge, load):
    names = set()
    def mood(request):
        name = request["move"]["name"]
        names.add(name)
        if len(names) > 64:
            bridge.emit("body/gesture", {"name": name, "state": "dropped", "why": "name limit"})
        else:
            bridge.emit("body/gesture", {"name": name, "state": "began"})
            bridge.emit("body/gesture", {"name": name, "state": "over"})
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    demo = load("new_gesture")
    for _ in range(65):
        demo.main()
    assert names == {"kit-curious"}
    assert len(bridge.calls) == 65 and not bridge.violations



def test_folded_start_can_complete_after_six_seconds(bridge, load):
    done = threading.Event()
    def finish(name):
        try:
            done.wait(6)
            bridge.emit("body/gesture", {"name": name, "state": "began"})
            bridge.emit("body/gesture", {"name": name, "state": "over"})
        finally:
            done.set()
    workers = []
    def mood(request):
        worker = threading.Thread(target=finish, args=(request["move"]["name"],))
        workers.append(worker)
        worker.start()
        return {"sent": True}
    bridge.add_service("body/mood", mood)
    start = time.monotonic()
    try:
        load("new_gesture").main()
        assert 6 <= time.monotonic() - start < 9
        assert len(bridge.calls) == 1
    finally:
        done.set()
        for worker in workers:
            worker.join(2)


def test_shared_wait_rejects_known_feedback_loss(bridge, load, monkeypatch):
    """An overflowing real inbox must not certify the surviving completion."""
    from lamp.client import Lamp, _Inbox, _SendMarks

    ready, boundary, inboxes = threading.Event(), threading.Event(), []
    attach, take, written = Lamp._attach, _Inbox.take, _SendMarks.written

    def observed(self, topics, *args, **kwargs):
        inbox = attach(self, topics, *args, **kwargs)
        if topics == ("body/gesture",):
            inboxes.append(inbox)
        return inbox

    def gated(self, timeout):
        if self.topics == ("body/gesture",):
            assert ready.wait(3)
        return take(self, timeout)

    def marked(self):
        written(self)
        boundary.set()

    monkeypatch.setattr(_SendMarks, "written", marked)
    monkeypatch.setattr(Lamp, "_attach", observed)
    monkeypatch.setattr(_Inbox, "take", gated)

    def mood(request):
        assert boundary.wait(3)  # Inject after the helper has established its send boundary.
        capacity = inboxes[0]._size  # Exercise the actual queue; never shrink it for the test.
        for index in range(capacity + 1):
            state = "dropped" if index == 0 else "began" if index == capacity - 1 else "over" if index == capacity else "progress"
            bridge.emit("body/gesture", {"name": request["move"]["name"], "state": state, "why": "held"})
        bridge.wait_for(lambda: len(inboxes[0]._items) == capacity and inboxes[0].dropped == 1)
        ready.set()
        return {"sent": True}

    bridge.add_service("body/mood", mood)
    try:
        with pytest.raises(lamp.LampError, match="(?i)lost|overflow"):
            load("new_gesture").main()
    finally:
        ready.set()
        assert len(inboxes) == 1 and inboxes[0].dropped == 1
        assert len(bridge.calls) == 1 and not bridge.published and not bridge.violations


def test_shared_wait_preserves_refusal_while_writer_is_paused(bridge, load, monkeypatch, capsys):
    """A real refusal during send cannot be erased and replaced by a later completion."""
    from lamp import client

    boundary = threading.Event()
    # Support the old client too, so this same schedule proves the b95 failure.
    if hasattr(client, "_SendMarks"):
        written = client._SendMarks.written
        def marked(self):
            written(self)
            boundary.set()
        monkeypatch.setattr(client._SendMarks, "written", marked)
    else:
        clear = client._Inbox.clear
        def cleared(self):
            result = clear(self)
            if self.topics == ("body/gesture",):
                boundary.set()
            return result
        monkeypatch.setattr(client._Inbox, "clear", cleared)

    demo = load("new_gesture")
    def emit(state):
        bridge.emit("body/gesture", {"name": demo.NAME, "state": state, "why": "busy, conversation"})

    def refused(request):
        emit("dropped")
        return {"sent": True}
    bridge.add_service("body/mood", refused)
    connect = lamp.connect
    def paused_connect(address=None):
        connection = connect(address)
        send = connection._ws.send
        def paused_send(frame, *args, **kwargs):
            result = send(frame, *args, **kwargs)
            if isinstance(frame, bytes) and frame[0] == 2:
                bridge.wait_for(lambda: len(connection._topics["body/gesture"].inboxes[0]._items) == 1)
                assert len(bridge.calls) == 1
            return result
        monkeypatch.setattr(connection._ws, "send", paused_send)
        return connection
    monkeypatch.setattr(lamp, "connect", paused_connect)

    def later_pair():
        if boundary.wait(3):
            emit("began")
            emit("over")
    worker = threading.Thread(target=later_pair)
    worker.start()
    try:
        with pytest.raises(lamp.ServiceError, match="busy, conversation"):
            demo.main()
    finally:
        worker.join(4)
        assert boundary.is_set() and not worker.is_alive()
        assert len(bridge.calls) == 1 and not bridge.published and not bridge.violations
    assert "'state': 'over'" not in capsys.readouterr().out


@pytest.mark.parametrize("mode", ["clean", "refused", "overflow"])
def test_shared_wait_rechecks_loss_at_dequeue(bridge, load, monkeypatch, capsys, mode):
    """Overflow after the top-of-loop check cannot turn a refusal into success."""
    from lamp.client import Lamp, _NumberedInbox, _SendMarks

    boundary, entered, release = threading.Event(), threading.Event(), threading.Event()
    inboxes, takes, requests = [], [], []
    service_replied = threading.Event()
    attach, written, take = Lamp._attach, _SendMarks.written, _NumberedInbox.take_numbered

    def observed(self, topics, *args, **kwargs):
        inbox = attach(self, topics, *args, **kwargs)
        if topics == ("body/gesture",):
            inboxes.append(inbox)
        return inbox

    def marked(self):
        written(self)
        boundary.set()

    def paused(self, timeout):
        takes.append(True)
        if len(takes) == 2:
            entered.set()
            assert release.wait(3)
        return take(self, timeout)

    monkeypatch.setattr(Lamp, "_attach", observed)
    monkeypatch.setattr(_SendMarks, "written", marked)
    monkeypatch.setattr(_NumberedInbox, "take_numbered", paused)
    demo = load("new_gesture")

    def emit(state, name=None):
        event = {"name": name or demo.NAME, "state": state, "why": "busy, conversation"}
        if "source" in requests[0]:
            event["source"] = requests[0]["source"]
        bridge.emit("body/gesture", event)

    def mood(request):
        requests.append(request)
        assert boundary.wait(3)
        emit("began")
        service_replied.set()
        return {"sent": True}
    bridge.add_service("body/mood", mood)

    def produce():
        if not entered.wait(3):
            return
        inbox = inboxes[0]
        if mode == "clean":
            emit("over")
        else:
            emit("dropped")
            emit("began")
            emit("over")
            if mode == "overflow":
                for _ in range(inbox._size - 1):
                    emit("progress", name="another")
                bridge.wait_for(lambda: inbox.dropped == 2 and len(inbox._items) == inbox._size)
        release.set()

    worker = threading.Thread(target=produce)
    worker.start()
    try:
        if mode == "clean":
            demo.main()
            assert "'state': 'over'" in capsys.readouterr().out
        else:
            # Require failure after a successful dispatch and observed refusal/loss,
            # without coupling the safety oracle to the client's diagnostic wording.
            with pytest.raises(lamp.ServiceError):
                demo.main()
            assert "'state': 'over'" not in capsys.readouterr().out
    finally:
        release.set()
        worker.join(4)
        assert service_replied.is_set() and entered.is_set() and not worker.is_alive()
        assert len(inboxes) == 1 and len(requests) == 1
        assert len(bridge.calls) == 1 and not bridge.published and not bridge.violations
        assert inboxes[0].dropped == (2 if mode == "overflow" else 0)
