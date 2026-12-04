"""Every call of the library against the fake bridge, over a real local WebSocket."""

from __future__ import annotations

import logging
import re
import socket
import struct
import threading
import time
from unittest import mock

import pytest

import lampos.ros as lamp
from lampos.ros.testing import JOINTS, NO_ANSWER, PRESENCE, FakeAgent, FakeBridge, lamp_bridge


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)


def test_topics_lists_each_topic_with_its_type(conn):
    assert conn.topics() == [
        {"topic": "air/state", "type": "lamp_msgs/AirState"},
        {"topic": "body/joint_states", "type": "lamp_msgs/JointState"},
        {"topic": "room/presence", "type": "lamp_msgs/RoomPresence"},
        {"topic": "tasks/status", "type": "lamp_msgs/TaskStatus"},
        {"topic": "voice/heard", "type": "lamp_msgs/Speech"},
    ]


def test_services_lists_the_names_and_server_info_is_the_bridges(conn):
    assert conn.services() == ["body/mood", "think/fast", "voice/say"]
    assert conn.server_info["capabilities"] == ["clientPublish", "services"]
    assert conn.server_info["supportedEncodings"] == ["json"]


def test_listen_yields_the_kept_value_first_then_each_message_in_order(bridge, conn):
    with conn.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
        for seconds in (1, 2, 3):
            bridge.emit("room/presence", {"someone": False, "nobody_s": seconds})
        assert [next(presence)["nobody_s"] for _ in range(3)] == [1, 2, 3]
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_listen_raises_timeout_when_nothing_comes(conn):
    with conn.listen("voice/heard", timeout=0.2) as heard:
        started = time.monotonic()
        with pytest.raises(lamp.Timeout):
            next(heard)
        assert time.monotonic() - started < 1.5


def test_subscribe_calls_back_on_its_own_thread_so_a_callback_may_call_the_lamp(bridge, conn):
    said = []
    done = threading.Event()

    def on_joints(joints):
        said.append(conn.call("voice/say", {"text": f"{joints['name'][0]} moved"}))
        done.set()

    subscription = conn.subscribe("body/joint_states", on_joints)
    bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
    bridge.emit("body/joint_states", JOINTS)
    assert done.wait(3)
    assert said == [{"outcome": "spoken"}]
    assert bridge.calls == [("voice/say", {"text": "base_yaw moved"})]
    subscription.close()
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_a_callback_that_raises_is_logged_and_the_next_message_still_comes(bridge, conn, caplog):
    got = []

    def flaky(message):
        got.append(message["n"])
        if message["n"] == 1:
            raise RuntimeError("a bug in the callback")

    with conn.subscribe("voice/heard", flaky):
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"n": 1})
        bridge.emit("voice/heard", {"n": 2})
        until(lambda: got == [1, 2])
    assert any("raised" in record.getMessage() for record in caplog.records)


def test_latest_gives_the_kept_value_or_none(bridge, conn):
    assert conn.latest("air/state") == {"co2_ppm": 612}
    started = time.monotonic()
    assert conn.latest("voice/heard", timeout=0.2) is None
    assert time.monotonic() - started < 1.5
    bridge.wait_for(lambda: bridge.subscribed() == [])  # each latest() let its subscription go


def test_latest_of_a_listened_topic_is_its_newest_message(bridge, conn):
    with conn.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
        bridge.emit("room/presence", {"someone": False, "nobody_s": 4})
        assert next(presence)["nobody_s"] == 4
        subscribes = bridge.count("subscribe")
        assert conn.latest("room/presence") == {"someone": False, "nobody_s": 4}
        assert bridge.count("subscribe") == subscribes


def test_publish_advertises_the_topic_once_then_sends_each_message(bridge, conn):
    conn.publish("my/topic", {"x": 1})
    conn.publish("my/topic", {"x": 2})
    bridge.wait_for(lambda: len(bridge.published) == 2)
    assert bridge.published == [("my/topic", {"x": 1}), ("my/topic", {"x": 2})]
    adverts = [message for message in bridge.ops if message["op"] == "advertise"]
    assert len(adverts) == 1
    channel = adverts[0]["channels"][0]
    assert (channel["topic"], channel["encoding"], channel["schemaName"]) == ("my/topic", "json", "json")


def test_publish_on_a_lamp_topic_names_its_type(bridge, conn):
    conn.publish("room/presence", {"someone": False, "nobody_s": 9})
    bridge.wait_for(lambda: bridge.published)
    advert = next(message for message in bridge.ops if message["op"] == "advertise")
    assert advert["channels"][0]["schemaName"] == "lamp_msgs/RoomPresence"


def test_a_message_published_here_reaches_a_listener_on_another_connection(bridge, conn):
    conn.publish("my/topic", {"x": 0})  # the bridge makes the topic, as its rescan would
    bridge.wait_for(lambda: bridge.published)
    with lamp.connect("127.0.0.1", bridge.port) as other, other.listen("my/topic", timeout=3) as messages:
        bridge.wait_for(lambda: "my/topic" in bridge.subscribed())
        conn.publish("my/topic", {"x": 1})
        assert next(messages) == {"x": 1}
    assert {"topic": "my/topic", "type": "json"} in conn.topics()


def test_close_sends_what_was_published_first(bridge):
    with lamp.connect("127.0.0.1", bridge.port) as conn:
        for n in range(50):
            conn.publish("my/topic", {"n": n})
    bridge.wait_for(lambda: len(bridge.published) == 50)
    assert [payload["n"] for _, payload in bridge.published] == list(range(50))


def test_call_sends_the_request_and_returns_the_answer(bridge, conn):
    assert conn.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}
    assert bridge.calls == [("voice/say", {"text": "Hello"})]


def test_calls_in_parallel_each_get_their_own_answer(bridge, conn):
    def echo(request):
        time.sleep(request["wait"])
        return {"n": request["n"]}

    bridge.add_service("echo", echo)
    until(lambda: "echo" in conn.services())
    answers = {}

    def ask(n):
        answers[n] = conn.call("echo", {"n": n, "wait": 0.3 - n * 0.05})

    threads = [threading.Thread(target=ask, args=(n,)) for n in range(5)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(5)
    assert answers == {n: {"n": n} for n in range(5)}


def test_a_failed_call_raises_service_error(bridge, conn):
    def broken(request):
        raise RuntimeError("no such socket")

    bridge.add_service("lamp/socket", broken)
    until(lambda: "lamp/socket" in conn.services())
    with pytest.raises(lamp.ServiceError, match="lamp/socket failed: no such socket"):
        conn.call("lamp/socket", {"path": "/run/nothing.sock", "line": {}})


def test_a_call_with_no_answer_times_out_and_the_connection_goes_on(bridge, conn):
    bridge.add_service("slow", lambda request: NO_ANSWER)
    until(lambda: "slow" in conn.services())
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="slow did not answer"):
        conn.call("slow", timeout=0.3)
    assert time.monotonic() - started < 2
    assert conn.call("voice/say", {"text": "still here"}) == {"outcome": "spoken"}


def test_a_service_that_goes_away_mid_call_fails_the_call(bridge, conn):
    bridge.add_service("slow", lambda request: NO_ANSWER)
    until(lambda: "slow" in conn.services())
    failed = []
    thread = threading.Thread(target=lambda: failed.append(_raises(lambda: conn.call("slow", timeout=5))))
    thread.start()
    bridge.wait_for(lambda: ("slow", {}) in bridge.calls)
    bridge.remove_service("slow")
    thread.join(3)
    assert isinstance(failed[0], lamp.ServiceError)
    assert "slow" not in conn.services()


def test_unknown_topics_and_services_raise_with_a_suggestion(conn, monkeypatch):
    monkeypatch.setattr(lamp.client, "_RESCAN_WAIT", 0.05)  # each unknown topic waits this long first
    with pytest.raises(lamp.UnknownTopic, match="did you mean 'room/presence'"):
        conn.listen("room/presense", timeout=0.05)  # a timeout given: no topic in it is an error
    with pytest.raises(lamp.UnknownTopic):
        conn.latest("no/such", timeout=0.05)
    with pytest.raises(lamp.UnknownTopic):
        conn.subscribe("no/such", print, timeout=0.05)
    with pytest.raises(lamp.UnknownService, match="did you mean 'voice/say'"):
        conn.call("voice/sya", {"text": "Hi"})
    assert issubclass(lamp.UnknownTopic, LookupError)
    assert issubclass(lamp.UnknownService, lamp.LampError)


def test_publish_and_call_take_only_json(conn):
    with pytest.raises(ValueError, match="must be JSON"):
        conn.publish("my/topic", {"x": float("nan")})
    with pytest.raises(TypeError, match="must be JSON"):
        conn.publish("my/topic", {"x": object()})
    with pytest.raises(TypeError, match="a service request is a dict"):
        conn.call("voice/say", "Hello")  # type: ignore[arg-type]


def test_a_topic_that_goes_and_comes_back_is_listened_to_again(bridge, conn):
    with conn.listen("body/joint_states", timeout=3) as joints:
        bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
        bridge.remove_topic("body/joint_states")
        until(lambda: {"topic": "body/joint_states", "type": "lamp_msgs/JointState"} not in conn.topics())
        bridge.add_topic("body/joint_states", "lamp_msgs/JointState")
        bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
        bridge.emit("body/joint_states", JOINTS)
        assert next(joints) == JOINTS
    assert bridge.count("subscribe") == 2


def test_leaving_a_listen_loop_lets_its_subscription_go(bridge, conn):
    for _ in conn.listen("room/presence", timeout=3):
        break
    # Dropped without close(): its subscription ends at the topic's next message.
    bridge.emit("room/presence", PRESENCE)
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_two_listeners_share_one_subscription_and_each_gets_its_own_copy(bridge, conn):
    with conn.listen("voice/heard", timeout=3) as first, conn.listen("voice/heard", timeout=3) as second:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"text": "hey lamp"})
        mine = next(first)
        mine["text"] = "changed here"
        assert next(second) == {"text": "hey lamp"}
    assert bridge.count("subscribe") == 1
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_a_slow_reader_keeps_the_newest_messages(bridge, conn):
    with conn.listen("voice/heard", timeout=3, queue_size=2) as heard:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        for n in range(10):
            bridge.emit("voice/heard", {"n": n})
        until(lambda: heard.dropped == 8)
        assert [next(heard)["n"], next(heard)["n"]] == [8, 9]


def test_a_lost_connection_ends_listen_after_what_came_and_fails_calls(bridge, conn):
    with conn.listen("voice/heard", timeout=3) as heard:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"text": "last words"})
        bridge.drop_clients()
        assert next(heard) == {"text": "last words"}
        with pytest.raises(lamp.NotConnected):
            next(heard)
    with pytest.raises(lamp.NotConnected, match="closed the connection"):
        conn.call("voice/say", {"text": "Hi"})
    assert conn.closed


def test_close_ends_a_listener_in_another_thread(bridge):
    conn = lamp.connect("127.0.0.1", bridge.port)
    got = []

    def read():
        for message in conn.listen("voice/heard"):
            got.append(message)
        got.append("ended")

    thread = threading.Thread(target=read)
    thread.start()
    bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
    conn.close()
    thread.join(3)
    assert got == ["ended"]
    assert conn.closed
    with pytest.raises(lamp.NotConnected):
        conn.topics()


def test_statuses_are_logged_and_other_messages_ignored(bridge, conn, caplog):
    with caplog.at_level(logging.INFO, logger="lamp"):
        bridge.send_all({"op": "status", "level": 1, "message": "the camera is closed", "id": "camera"})
        bridge.send_all({"op": "removeStatus", "statusIds": ["camera"]})
        bridge.send_all({"op": "status", "level": 2, "message": "the body stopped"})
        bridge.send_all(struct.pack("<BQ", 0x02, time.time_ns()))  # a server time
        bridge.send_all({"op": "parameterValues", "parameters": []})
        bridge.send_all({"op": "anOpFromANewerBridge"})
        bridge.send_all(b"\x09an opcode from a newer bridge")
        assert conn.call("voice/say", {"text": "still fine"}) == {"outcome": "spoken"}
        until(lambda: len([r for r in caplog.records if r.getMessage().startswith("the lamp says: ")]) == 2)
    said = [(r.levelno, r.getMessage()) for r in caplog.records if r.getMessage().startswith("the lamp says: ")]
    assert said == [
        (logging.WARNING, "the lamp says: the camera is closed"),
        (logging.ERROR, "the lamp says: the body stopped"),
    ]


def test_connecting_to_nothing_raises_not_connected_at_once():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    started = time.monotonic()
    with pytest.raises(lamp.NotConnected) as raised:
        lamp.connect("127.0.0.1", port, timeout=2)
    assert isinstance(raised.value, ConnectionError)
    assert time.monotonic() - started < 2


def test_a_server_without_the_foxglove_subprotocol_is_refused():
    bridge = FakeBridge(fast=True, subprotocol=None)
    try:
        with pytest.raises(lamp.NotConnected, match="foxglove.websocket.v1"):
            lamp.connect("127.0.0.1", bridge.port, timeout=2)
    finally:
        bridge.close()


def test_a_server_that_never_says_hello_is_refused_within_the_timeout():
    bridge = FakeBridge(fast=True, hello=False)
    try:
        started = time.monotonic()
        with pytest.raises(lamp.NotConnected, match="serverInfo"):
            lamp.connect("127.0.0.1", bridge.port, timeout=0.5)
        assert time.monotonic() - started < 3
    finally:
        bridge.close()


def test_a_bridge_without_client_publish_refuses_publish_clearly():
    bridge = lamp_bridge(fast=True, capabilities=("services",))
    try:
        with lamp.connect("127.0.0.1", bridge.port) as conn:
            with pytest.raises(lamp.LampError, match="clientPublish"):
                conn.publish("my/topic", {"x": 1})
            assert conn.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
    finally:
        bridge.close()
    assert bridge.violations == []


def test_a_second_listener_and_a_callback_get_the_kept_value_first(bridge, conn):
    # Reviewer-three's P2 on #9427: the bridge sends the kept value once, on subscribing.
    with conn.listen("room/presence", timeout=0.5) as first:
        assert next(first) == PRESENCE
        with conn.listen("room/presence", timeout=0.5) as second:
            assert next(second) == PRESENCE
        got = []
        with conn.subscribe("room/presence", got.append):
            until(lambda: got == [PRESENCE])
        bridge.emit("room/presence", {"someone": False, "nobody_s": 7})
        assert next(first) == {"someone": False, "nobody_s": 7}
        with conn.listen("room/presence", timeout=0.5) as third:  # the newest, not the first kept
            assert next(third) == {"someone": False, "nobody_s": 7}
    assert bridge.count("subscribe") == 1


def test_a_bridge_reached_without_the_door_has_no_client_id(conn):
    # connect(host) speaks to a bridge with no pairing: the door names no app/<id>/ for it.
    assert conn.client_id is None


def test_a_latest_topic_that_goes_and_comes_back_empty_gives_a_new_listener_nothing_old(bridge, conn):
    # The Reviewer's second HOLD on #9545 (the JS client kept the old value): the kept value goes with the
    # topic's channel, so a topic back again gives a later listener only what it says from then on.
    bridge.add_topic("demo/reborn", kept={"generation": "old"}, kind="latest")
    until(lambda: "demo/reborn" in [t["topic"] for t in conn.topics()])
    with conn.listen("demo/reborn", timeout=0.3) as first:
        assert next(first) == {"generation": "old"}
        bridge.remove_topic("demo/reborn")
        bridge.kept.pop("demo/reborn", None)  # it expired: it comes back with nothing kept
        until(lambda: "demo/reborn" not in [t["topic"] for t in conn.topics()])
        bridge.add_topic("demo/reborn", kind="latest")
        until(lambda: "demo/reborn" in [t["topic"] for t in conn.topics()])
        with conn.listen("demo/reborn", timeout=0.3) as second:
            with pytest.raises(lamp.Timeout):
                next(second)  # the old generation's value is not given
            bridge.emit("demo/reborn", {"generation": "new"}, keep=True)
            assert next(second) == {"generation": "new"}
        with conn.listen("demo/reborn", timeout=0.3) as third:
            assert next(third) == {"generation": "new"}


def test_a_message_over_16384_bytes_on_demo_or_app_is_refused_before_it_is_sent(bridge, conn):
    # The door's limit (docs/ros-door.md); its refusal names no topic, so the client says it first.
    fits = {"s": "x" * (16384 - 8)}
    conn.publish("demo/big", fits)
    with pytest.raises(ValueError, match=r"^demo/big: a message of 16385 bytes: 16384 at most on demo/ and app/ topics$"):
        conn.publish("demo/big", {"s": "x" * (16384 - 7)})
    with pytest.raises(ValueError, match="16384 at most"):
        conn.publish("app/c_ab12/big", {"s": "x" * 20000})
    conn.flush(timeout=3)
    bridge.wait_for(lambda: bridge.published)
    assert bridge.published == [("demo/big", fits)]


def test_a_bridge_fault_raises_and_a_programs_own_answer_comes_back(bridge, conn):
    # The bridge says its own faults with serviceCallFailure, as the spec has it
    # ({"op": "serviceCallFailure", "serviceId", "callId", "message"}); a program's answer is
    # returned as it is, a say's being its outcome.
    def no_socket(request):
        raise RuntimeError("no such socket")

    bridge.remove_service("voice/say")
    until(lambda: "voice/say" not in conn.services())
    bridge.add_service("voice/say", no_socket)
    until(lambda: "voice/say" in conn.services())
    with pytest.raises(lamp.ServiceError, match="voice/say failed: no such socket"):
        conn.call("voice/say", {"text": "Hello"})
    bridge.add_service("voice/refuses", lambda request: {"outcome": "refused", "why": "the lamp is muted"})
    until(lambda: "voice/refuses" in conn.services())
    assert conn.call("voice/refuses", {"text": "Hello"}) == {"outcome": "refused", "why": "the lamp is muted"}


def test_connect_takes_host_and_port_together(bridge):
    with lamp.connect(f"127.0.0.1:{bridge.port}") as conn:
        assert conn.url == f"ws://127.0.0.1:{bridge.port}"
        assert conn.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
    from lampos.ros.client import _url

    assert _url("lamp-xxxx.local", 8765) == "ws://lamp-xxxx.local:8765"
    assert _url("127.0.0.1:7761", 8765) == "ws://127.0.0.1:7761"
    assert _url("[::1]:7761", 8765) == "ws://[::1]:7761"
    assert _url("::1", 8765) == "ws://[::1]:8765"
    assert _url("[::1]", 8765) == "ws://[::1]:8765"
    # An address that is none is a mistake in the program: ValueError, before anything connects.
    for wrong in ("127.0.0.1:port", "host:port:x", "[::1]:x", "[nowhere]:80", "lamp-1a2b:0", "a b", ""):
        with pytest.raises(ValueError, match="is not a lamp's address"):
            lamp.connect(wrong)


def test_a_topic_the_bridge_finds_a_moment_later_is_waited_for(bridge, conn, monkeypatch):
    # publish then listen: the bridge finds a new topic at its next rescan (every 2 s).
    threading.Timer(0.5, lambda: bridge.add_topic("my/late")).start()
    started = time.monotonic()
    with conn.listen("my/late", timeout=3) as late:
        assert 0.4 < time.monotonic() - started < 2.5
        bridge.wait_for(lambda: "my/late" in bridge.subscribed())
        bridge.emit("my/late", {"x": 1})
        assert next(late) == {"x": 1}
    started = time.monotonic()
    with pytest.raises(lamp.UnknownTopic):
        conn.listen("my/never", timeout=0.3)
    assert 0.25 < time.monotonic() - started < 1.5


def test_listen_for_seconds_ends_in_silence_and_when_busy(bridge, conn):
    # Builder #3's control (#9427): one kept value, then silence, must still end on time.
    started = time.monotonic()
    assert list(conn.listen("room/presence", seconds=0.5)) == [PRESENCE]
    assert 0.45 <= time.monotonic() - started < 1.0
    bridge.wait_for(lambda: bridge.subscribed() == [])  # it let its subscription go
    stop = threading.Event()

    def busy() -> None:
        while not stop.wait(0.02):
            bridge.emit("voice/heard", {"text": "hey lamp"})

    threading.Thread(target=busy, daemon=True).start()
    try:
        started = time.monotonic()
        heard = list(conn.listen("voice/heard", seconds=0.4))
        assert 0.35 <= time.monotonic() - started < 0.8 and len(heard) >= 5
    finally:
        stop.set()
    # The idle bound, shorter, still raises.
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="no message on room/presence within 0.3 s"):
        list(conn.listen("room/presence", seconds=3, timeout=0.3))
    assert time.monotonic() - started < 1.0


def test_a_given_timeout_is_how_long_a_topic_is_waited_for(bridge, conn, monkeypatch):
    # RD-4 (a developer's run, 2 Dec): listen first, then start the program that says it.
    # A topic that comes later than the bridge's rescan is found within the caller's own timeout.
    monkeypatch.setattr(lamp.client, "_RESCAN_WAIT", 0.1)
    threading.Timer(0.5, lambda: bridge.add_topic("my/later")).start()
    got = []
    with conn.listen("my/later", timeout=3) as later:
        bridge.wait_for(lambda: "my/later" in bridge.subscribed())
        bridge.emit("my/later", {"x": 1})
        assert next(later) == {"x": 1}
    threading.Timer(0.5, lambda: bridge.add_topic("my/later_too")).start()
    with conn.subscribe("my/later_too", got.append, timeout=3):
        bridge.wait_for(lambda: "my/later_too" in bridge.subscribed())
        bridge.emit("my/later_too", {"x": 2})
        until(lambda: got == [{"x": 2}])
    # A timeout given, a name not there within it is a mistake; and seconds bounds the wait as it
    # bounds the listening.
    for look in (lambda: conn.listen("my/never", timeout=0.1), lambda: conn.listen("my/never", seconds=0.2, timeout=5)):
        started = time.monotonic()
        with pytest.raises(lamp.UnknownTopic):
            look()
        assert time.monotonic() - started < 0.6


def test_a_callers_timeout_bounds_the_wait_for_a_topic(bridge, conn):
    # The Reviewer's P2 on #9427 at f7dca162: the rescan grace (2.5 s) never outlasts the caller's
    # own timeout.
    for look in (
        lambda: conn.listen("my/never", timeout=0.1),
        lambda: conn.subscribe("my/never", print, timeout=0.1),
        lambda: conn.latest("my/never", timeout=0.1),
    ):
        started = time.monotonic()
        with pytest.raises(lamp.UnknownTopic):
            look()
        assert time.monotonic() - started < 0.4


@pytest.mark.parametrize("kind", ["event", "unknown", None], ids=["event", "unknown", "kind-not-said"])
def test_an_event_is_never_replayed_to_a_later_listener_or_callback(bridge, conn, kind):
    # The Reviewer's P2 on #9427 at 2aded288fe: a later listener or callback was given an event
    # that came before it (voice/heard). Only a topic the bridge says is "latest" keeps a value
    # (first/kit-bridge 665d03eba7 advertises "lamp_kind": "latest", "event" or "unknown" on every
    # channel); an "unknown" one, or one with no lamp_kind (a bridge before it), is never seeded.
    topic = "voice/heard" if kind == "event" else "ears/sudden"
    if kind != "event":
        bridge.add_topic(topic, kind=kind)
        until(lambda: topic in [t["topic"] for t in conn.topics()])
    with conn.listen(topic, timeout=0.3) as first:
        bridge.wait_for(lambda: bridge.subscribed() == [topic])
        bridge.emit(topic, {"text": "hey lamp"})
        assert next(first) == {"text": "hey lamp"}
        with conn.listen(topic, timeout=0.3) as later:
            with pytest.raises(lamp.Timeout):
                next(later)  # the event before it is not replayed
        got = []
        with conn.subscribe(topic, got.append):
            time.sleep(0.3)
            assert got == []
            bridge.emit(topic, {"text": "again"})
            until(lambda: got == [{"text": "again"}])
            assert next(first) == {"text": "again"}
    if kind == "event":
        started = time.monotonic()
        assert conn.latest(topic) is None  # an event topic keeps nothing
        assert time.monotonic() - started < 0.1


def test_a_latest_topic_is_given_to_a_later_listener_and_by_latest_at_once(bridge, conn):
    with conn.listen("air/state", timeout=0.5) as first:
        assert next(first) == {"co2_ppm": 612}
        bridge.emit("air/state", {"co2_ppm": 640}, keep=True)
        assert next(first) == {"co2_ppm": 640}
        with conn.listen("air/state", timeout=0.5) as later:
            assert next(later) == {"co2_ppm": 640}
        started = time.monotonic()
        assert conn.latest("air/state") == {"co2_ppm": 640}
        assert time.monotonic() - started < 0.1
    assert bridge.count("subscribe") == 1


def _raises(do):
    try:
        do()
    except Exception as e:
        return e
    return None


def test_say_says_it_word_for_word_and_again_only_when_it_wasnt_made_in_time(bridge, conn, monkeypatch):
    # TEAM-11: on a slow night voice/say answered "refused: not rendered: not within 6 s", and the
    # agent's answer was lost. Said again once, after about 2 s; any other refusal never is.
    monkeypatch.setattr(lamp.client, "_SAY_AGAIN_AFTER", 0.05)
    answers: list[dict] = []
    bridge.add_service("voice/say", lambda request: answers.pop(0))
    until(lambda: conn._service_of.get("voice/say") == max(i for i, s in bridge.services.items() if s["name"] == "voice/say"))
    slow = {"outcome": "refused", "why": "not rendered: not within 6 s"}
    answers[:] = [slow, {"outcome": "spoken"}]
    assert conn.say("Sunny tomorrow.") == {"outcome": "spoken"}
    assert bridge.calls[-2:] == [("voice/say", {"text": "Sunny tomorrow.", "exact": True})] * 2
    answers[:] = [slow, slow]
    assert conn.say("Sunny tomorrow.") == slow  # once again, then its outcome as it is
    for other in ({"outcome": "refused", "why": "paused"}, {"outcome": "muted"}, {"outcome": "dropped", "why": "busy"}):
        answers[:] = [other]
        calls = len(bridge.calls)
        assert conn.say("Sunny tomorrow.") == other and len(bridge.calls) == calls + 1
    answers[:] = [slow]
    assert conn.say("Sunny tomorrow.", retries=0) == slow
    with pytest.raises(ValueError, match="a text to say is a sentence"):
        conn.say("  ")
    lamp.connect("127.0.0.1", bridge.port)
    answers[:] = [{"outcome": "spoken"}]
    assert lamp.say("Hello") == {"outcome": "spoken"}


def test_a_call_given_up_before_it_went_out_is_never_sent(bridge, conn, monkeypatch):
    # The second reader's P2 at b95db25c63: the writer held by an earlier frame, a call timed out
    # while still queued, and ran on the lamp when the writer went on (speech, a move, an app's
    # stop, after its caller had given up). It is taken out of the queue, and says so.
    held, release = threading.Event(), threading.Event()
    send = conn._ws.send

    def holding(message, *args, **kwargs):
        if isinstance(message, bytes) and message[:1] == b"\x01":  # an earlier publish holds the writer
            held.set()
            release.wait(3)
        return send(message, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", holding)
    conn.publish("my/note", {"n": 1})
    assert held.wait(3)
    with pytest.raises(lamp.Timeout, match="^voice/say did not answer within 0.1 s: it was never sent, so nothing was done$"):
        conn.call("voice/say", {"text": "already given up"}, timeout=0.1)
    release.set()
    bridge.wait_for(lambda: bridge.published == [("my/note", {"n": 1})])
    assert conn.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
    assert bridge.calls == [("voice/say", {"text": "Hi"})]  # the one given up never came


def test_think_slow_never_waits_on_when_its_events_were_lost(bridge, conn):
    # The second reader's P2: a slow on_step, the finished event, then 1,000 other tasks' events:
    # the inbox lost its end, and think_slow waited for ever. It says it lost track, at once.
    FakeAgent(bridge)
    until(lambda: "think/slow" in conn.services())
    flooded = threading.Event()

    def slow_step(step: dict) -> None:
        if not flooded.is_set():
            for n in range(1100):  # its end, then others' events, as it sits in on_step
                bridge.emit("think/slow/events", {"task_id": str(1000 + n), "store": "f" * 32, "state": "working"})
            flooded.set()
            time.sleep(0.5)

    result: list[object] = []

    def think() -> None:
        try:
            result.append(conn.think_slow("Check tomorrow's weather", on_step=slow_step, timeout=None))
        except lamp.LampError as error:
            result.append(error)

    thinking = threading.Thread(target=think, daemon=True)
    thinking.start()
    thinking.join(10)
    assert result, "think_slow still waits"
    assert isinstance(result[0], lamp.ServiceError) and str(result[0]).startswith("lost track of task 42: ")


def test_close_interrupted_still_ends_the_connection_and_again_does_nothing_more(bridge, monkeypatch):
    # The second reader's P2: Ctrl-C as close() waited for what was published left a connection
    # no later close() could end: its socket and reader on, .closed false.
    conn = lamp.connect("127.0.0.1", bridge.port)
    held, release = threading.Event(), threading.Event()
    send = conn._ws.send

    def holding(message, *args, **kwargs):
        if isinstance(message, bytes) and message[:1] == b"\x01":
            held.set()
            release.wait(5)
        return send(message, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", holding)
    conn.publish("my/note", {"n": 1})
    assert held.wait(3)

    def interrupted(timeout: float) -> None:
        raise KeyboardInterrupt

    monkeypatch.setattr(conn._outbox, "flush", interrupted)
    with pytest.raises(KeyboardInterrupt):
        conn.close()
    release.set()
    conn.close()  # again: nothing left to do, and no error
    assert conn.closed and not conn._reader.is_alive()
    bridge.wait_for(lambda: not bridge.clients)


class StallingRelay:
    """A TCP relay between a client and the fake bridge that, once ``stall`` is set, stops reading
    what the client sends, as a lamp whose Wi-Fi dropped: the client's big send fills the
    buffers and waits in sendall for ever."""

    def __init__(self, port: int) -> None:
        self.stall = threading.Event()
        self._listener = socket.create_server(("127.0.0.1", 0))
        self.port = self._listener.getsockname()[1]
        self._sockets: list[socket.socket] = [self._listener]
        threading.Thread(target=self._serve, args=(port,), daemon=True).start()

    def _serve(self, port: int) -> None:
        client, _ = self._listener.accept()
        bridge = socket.create_connection(("127.0.0.1", port))
        self._sockets += [client, bridge]
        threading.Thread(target=self._pump, args=(client, bridge, True), daemon=True).start()
        threading.Thread(target=self._pump, args=(bridge, client, False), daemon=True).start()

    def _pump(self, source: socket.socket, sink: socket.socket, stalls: bool) -> None:
        try:
            while True:
                if stalls and self.stall.is_set():
                    time.sleep(0.05)  # reads nothing more: the client's buffers fill
                    continue
                data = source.recv(65536)
                if not data:
                    return
                sink.sendall(data)
        except OSError:
            return

    def close(self) -> None:
        for each in self._sockets:
            try:
                each.close()
            except OSError:
                pass


def test_close_and_publish_return_when_the_lamp_stops_reading(bridge, monkeypatch):
    # The kit reader's P2 (3 Dec): the lamp stopped reading mid-send (Wi-Fi gone); the writer sat in
    # sendall holding the socket's lock, so close() waited on it for ever, and publish() waited for
    # room for ever. Both return now.
    monkeypatch.setattr(lamp.client, "_ROOM_WITHIN", 0.5, raising=False)
    relay = StallingRelay(bridge.port)
    try:
        conn = lamp.connect("127.0.0.1", relay.port)
        relay.stall.set()
        conn.publish("my/big", {"data": "x" * 8_000_000})  # the writer is stuck sending it
        for n in range(256):  # the queue full behind it
            conn.publish("my/small", {"n": n})
        outcome: list[object] = []

        def publish_once_more() -> None:
            try:
                conn.publish("my/small", {"n": 256})
                outcome.append("queued")
            except lamp.LampError as error:
                outcome.append(error)

        more = threading.Thread(target=publish_once_more, daemon=True)
        more.start()
        more.join(3)
        assert outcome and isinstance(outcome[0], lamp.Timeout), outcome
        assert "waited 0.5 s for room to go out, and wasn't sent" in str(outcome[0])
        closed: list[bool] = []
        closing = threading.Thread(target=lambda: (conn.close(), closed.append(conn.closed)), daemon=True)
        started = time.monotonic()
        closing.start()
        closing.join(12)
        assert closed == [True], "close() never returned"
        assert time.monotonic() - started < 10
    finally:
        relay.close()


def test_say_waits_past_the_voices_own_expiry(bridge, conn, monkeypatch):
    # The kit reader's P2: say() gave up at 30 s, the bridge's own expiry of a line (SAY_EXPIRES_MS
    # 30,000), so the voice's "expired" never came back, and a line spoken late was said again.
    waited: list[float | None] = []
    call = lamp.Lamp.call

    def recorded(self, service, request=None, *, timeout=30.0):
        waited.append(timeout)
        return call(self, service, request, timeout=timeout)

    monkeypatch.setattr(lamp.Lamp, "call", recorded)
    assert conn.say("Hi") == {"outcome": "spoken"}
    assert waited == [35.0] and lamp.client._SAY_WITHIN > 30


def test_a_local_name_is_reached_by_ipv4_first_without_the_5_s_ipv6_wait(bridge, monkeypatch):
    # The laptop run (3 Dec): a lamp answers mDNS's A question but not AAAA, so each lookup of
    # lamp-dbda.local asking for both stalled 5.0 s (here 1 s). IPv4 alone, first.
    resolve = socket.getaddrinfo

    def lamp_answers_a_only(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            if family == socket.AF_INET:
                return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port))]
            time.sleep(1.0)  # the AAAA question, never answered
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", port))]
        return resolve(host, port, family, type, *args, **kwargs)

    monkeypatch.setattr(socket, "getaddrinfo", lamp_answers_a_only)
    started = time.monotonic()
    with lamp.connect(f"lamp-1a2b.local:{bridge.port}") as named:
        assert named.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
    assert time.monotonic() - started < 0.8


def test_the_module_say_waits_as_the_lamps_does(bridge, monkeypatch):
    # The Reviewer's P2 on #9468 at 9b1a604d37: Lamp.say waited 35 s, past the voice's own 30 s
    # expiry, but the module's lamp.say passed its own 30 s. One constant for both.
    waited: list[float | None] = []
    call = lamp.Lamp.call

    def recorded(self, service, request=None, *, timeout=30.0):
        waited.append(timeout)
        return call(self, service, request, timeout=timeout)

    monkeypatch.setattr(lamp.Lamp, "call", recorded)
    lamp.connect("127.0.0.1", bridge.port)
    assert lamp.say("Hi") == {"outcome": "spoken"}
    assert waited == [lamp.client._SAY_WITHIN] and lamp.client._SAY_WITHIN > 30


def test_one_deadline_covers_a_local_names_lookup_addresses_and_handshake(monkeypatch):
    # The Reviewer's P2 at 9b1a604d37: each IPv4 address, then the handshake, had the whole timeout
    # anew: connect(timeout=.08) took .249 s. One deadline covers all of it.
    dead = ("10.9.9.1", "10.9.9.2")
    resolve, dial = socket.getaddrinfo, socket.create_connection

    def lookup(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", (address, port)) for address in dead]
        return resolve(host, port, family, type, *args, **kwargs)

    def unanswered(address, timeout=None, *args, **kwargs):
        if address[0] in dead or address[0] == "lamp-1a2b.local":
            time.sleep(timeout or 0)  # no answer: it takes all the time it is given
            raise TimeoutError("timed out")
        return dial(address, timeout, *args, **kwargs)

    monkeypatch.setattr(socket, "getaddrinfo", lookup)
    monkeypatch.setattr(socket, "create_connection", unanswered)
    started = time.monotonic()
    with pytest.raises(lamp.NotConnected):
        lamp.connect("lamp-1a2b.local:8765", timeout=0.08)
    assert time.monotonic() - started < 0.16


def the_budget_spent_on_ipv4(monkeypatch) -> list[int]:
    """The Reviewer's probe on #9468 at 14a1f20240: lamp-1a2b.local's A lookup at once, its one
    IPv4 address taking all the time it is given, and the full lookup (IPv6 too) 200 ms; the
    families looked up, for the test to read."""
    families: list[int] = []
    resolve, dial = socket.getaddrinfo, socket.create_connection

    def lookup(host, port, family=0, type=0, *args, **kwargs):
        if host == "lamp-1a2b.local":
            families.append(family)
            if family != socket.AF_INET:
                time.sleep(0.2)
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("10.9.9.1", port))]
        return resolve(host, port, family, type, *args, **kwargs)

    def unanswered(address, timeout=None, *args, **kwargs):
        if address[0] == "lamp-1a2b.local":  # by name, as the standard library does: it looks it up first
            socket.getaddrinfo(address[0], address[1], 0, socket.SOCK_STREAM)
            address = ("10.9.9.1", address[1])
        if address[0] == "10.9.9.1":
            time.sleep(timeout or 0)
            raise TimeoutError("timed out")
        return dial(address, timeout, *args, **kwargs)

    monkeypatch.setattr(socket, "getaddrinfo", lookup)
    monkeypatch.setattr(socket, "create_connection", unanswered)
    return families


def test_no_fallback_lookup_starts_once_the_budget_is_spent(monkeypatch):
    # The Reviewer's P2 at 14a1f20240: the IPv4 address took the whole 80 ms, then the fallback
    # still started its own (blocking) lookup: 0.291 s. None starts once no time is left.
    families = the_budget_spent_on_ipv4(monkeypatch)
    started = time.monotonic()
    with pytest.raises(lamp.NotConnected, match="within 0.08 s"):
        lamp.connect("lamp-1a2b.local:8765", timeout=0.08)
    assert time.monotonic() - started < 0.16 and families == [socket.AF_INET]


def test_a_local_name_that_doesnt_resolve_is_said_so_though_its_lookup_took_all_the_time(monkeypatch):
    # The second reader's P2 on #9468 at 0f3be47d99, in the library too: an A lookup failing only
    # after the time (a Mac's takes about 5 s) was said "no answer ... is the lamp on?".
    def unanswered(host, *args, **kwargs):
        time.sleep(0.15)
        raise socket.gaierror(8, "nodename nor servname provided, or not known")

    monkeypatch.setattr(socket, "getaddrinfo", unanswered)
    with pytest.raises(lamp.NotConnected) as raised:
        lamp.connect("lamp-zzzz.local", timeout=0.1)
    assert str(raised.value) == (
        "could not connect to the lamp's bridge at ws://lamp-zzzz.local:8765: "
        "[Errno 8] nodename nor servname provided, or not known; "
        "is this computer paired with it (lamp pair), and is developer access on in the app? "
        "`lamp hello` shows what the pairing says"
    )


def test_an_address_found_once_the_time_is_spent_is_never_said_silent(monkeypatch):
    tried: list = []

    def late(host, port, *args, **kwargs):
        time.sleep(0.15)
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("10.9.9.1", port))]

    def dial(address, *args, **kwargs):
        tried.append(address)
        raise TimeoutError("timed out")

    monkeypatch.setattr(socket, "getaddrinfo", late)
    monkeypatch.setattr(socket, "create_connection", dial)
    with pytest.raises(lamp.NotConnected) as raised:
        lamp.connect("lamp-1a2b.local", timeout=0.1)
    assert re.fullmatch(
        r"looking up lamp-1a2b\.local took 0\.\d s, all the time given, so 10\.9\.9\.1 wasn't tried: "
        r"connect by its address, 10\.9\.9\.1, which needs no lookup",
        str(raised.value),
    ), raised.value
    assert tried == []


def test_a_topic_not_there_yet_is_waited_for_until_it_comes_without_a_timeout(bridge, conn, caplog):
    # The RC1 developer's run (3 Dec): a program listening for a teammate's topic failed after
    # 2.5 s, and its app was restarted again and again. It waits.
    threading.Timer(3.0, lambda: bridge.add_topic("team/score", kind="event")).start()
    got: list = []
    with caplog.at_level(logging.WARNING, logger="lamp"):
        with conn.listen("team/score") as scores, conn.subscribe("team/score", got.append):
            bridge.wait_for(lambda: "team/score" in bridge.subscribed(), 5)
            bridge.emit("team/score", {"n": 1})
            assert next(scores) == {"n": 1}
            until(lambda: got == [{"n": 1}])
    assert caplog.records == []  # no name near it: nothing to say
    # A name near one there is said once, as a warning: a typo would wait for ever otherwise.
    with caplog.at_level(logging.WARNING, logger="lamp"):
        with conn.listen("room/presense", seconds=0.2) as listened:
            assert list(listened) == []  # its seconds end it
    assert [record.getMessage() for record in caplog.records] == [
        "lamp: no topic 'room/presense' on this lamp yet, waiting for it; did you mean 'room/presence'?"
    ]


def test_a_name_no_topic_can_have_is_refused_at_once(conn):
    for name in ("Bad Topic", "Room/presence", "room//presence", "/room", "room/", ""):
        started = time.monotonic()
        with pytest.raises(ValueError, match="a topic's name is words of a-z, 0-9, _ and -, joined by /"):
            conn.listen(name)
        assert time.monotonic() - started < 0.1
    with pytest.raises(ValueError, match="no topic can be named"):
        conn.subscribe("Bad Topic", print)
    with pytest.raises(ValueError, match="no topic can be named"):
        conn.latest("Bad Topic")
    with pytest.raises(TypeError, match="a topic is a name"):
        conn.listen(42)  # type: ignore[arg-type]
    with conn.listen("apps/desk-nudge/log", seconds=0.05):  # the bridge's own: a program's log
        pass


def test_mirrors_address_is_taken_as_the_lamps(bridge):
    # The RC1 developer's run: --lamp http://host:8765/, Mirror's address, exited 3.
    with lamp.connect(f"http://127.0.0.1:{bridge.port}/") as by_page:
        assert by_page.url == f"ws://127.0.0.1:{bridge.port}"
    assert lamp.client._url("http://lamp-1a2b.local/", 8765) == "ws://lamp-1a2b.local:8765"
    assert lamp.client._url("https://10.0.0.5:8443", 8765) == "wss://10.0.0.5:8443"


def test_a_topic_published_as_latest_keeps_its_newest_for_who_listens_later(bridge, conn, caplog):
    # #9491 (first/kit-topics at 9df893894e): a client may advertise a topic it makes as latest,
    # so programs share a state, said on the advertise as lamp_kind; the default stays an event.
    conn.publish("team/score", {"n": 3}, latest=True)
    conn.publish("team/score", {"n": 4}, latest=True)
    conn.publish("team/chat", {"text": "hi"})
    until(lambda: len(bridge.published) == 3)
    advertised = [each["channels"][0] for each in bridge.ops if each.get("op") == "advertise"]
    assert [(each["topic"], each.get("lamp_kind")) for each in advertised] == [("team/score", "latest"), ("team/chat", None)]
    with lamp.connect("127.0.0.1", bridge.port) as later:
        assert later.latest("team/score") == {"n": 4}  # given at once to one that listens later
        assert later.latest("team/chat", timeout=0.2) is None  # an event keeps nothing
    with pytest.raises(ValueError, match="team/score is published here as latest topic: a connection publishes a topic as one kind"):
        conn.publish("team/score", {"n": 5})
    # A topic the bus declares an event can't keep a value: the bridge says so, and it is logged.
    with caplog.at_level(logging.WARNING, logger="lamp"):
        conn.publish("voice/heard", {"text": "hi"}, latest=True)
        until(lambda: any("voice/heard is declared event: it keeps no value" in each.getMessage() for each in caplog.records))



def test_flush_waits_until_what_was_published_has_gone_out(bridge, conn, monkeypatch):
    # The second Mac 3 team: publish only queues its message; a readback at once found nothing.
    conn.flush()  # nothing sent: at once
    held = threading.Event()
    send = conn._ws.send

    def slow(frame, *args, **kwargs):
        held.wait(5)  # the network, slow
        return send(frame, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", slow)
    conn.publish("team/score", {"n": 1})
    started = time.monotonic()
    with pytest.raises(lamp.Timeout, match="waited more than 0.2 s to go out"):
        conn.flush(timeout=0.2)
    assert 0.15 < time.monotonic() - started < 1.0
    held.set()
    conn.flush(timeout=5)
    until(lambda: ("team/score", {"n": 1}) in bridge.published)
    conn.close()
    with pytest.raises(lamp.NotConnected):
        conn.flush()



def test_flush_settles_when_a_frame_it_waits_for_is_taken_back(bridge, conn, monkeypatch):
    # Reviewer-three's P2 on #9506 at 27b9bbe718: flush took the newest frame's number, a
    # listener's queued subscribe; the listener closed, so its subscribe was taken back, never
    # sent, and flush waited for it until its timeout ("backed up"), with an empty queue.
    held = threading.Event()
    send = conn._ws.send

    def slow(frame, *args, **kwargs):
        held.wait(5)  # the network, slow: the first subscribe being written
        return send(frame, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", slow)
    first = conn.subscribe("room/presence", lambda message: None)
    second = conn.subscribe("air/state", lambda message: None)  # queued behind the first
    newest = conn._outbox.newest
    taken = threading.Event()

    def noted() -> int:
        number = newest()
        taken.set()
        return number

    monkeypatch.setattr(conn._outbox, "newest", noted)
    ended: list = []
    flushing = threading.Thread(target=lambda: ended.append(_raised(lambda: conn.flush(timeout=1.0))))
    flushing.start()
    assert taken.wait(2)
    second.close()  # its subscribe, never sent, is taken back
    held.set()
    flushing.join(3)
    assert ended == [None]  # settled: the first went out, the second was taken back
    until(lambda: bridge.subscribed() == ["room/presence"])
    first.close()


def _raised(call):
    try:
        call()
    except Exception as error:  # noqa: BLE001 - what it raised, for the test to see
        return error
    return None



def flush_as_the_peer_goes(*, before_its_snapshot: bool) -> list:
    """Reviewer-three's schedule on #9506 at 3a32103ada: the writer held, a message queued, flush
    begun, and the peer gone, just before flush takes its snapshot of what to wait for, or just
    after; what flush raised."""
    writer, looking, go_on, done = (threading.Event() for _ in range(4))
    raised: list = []
    next_frame = lamp.client._Outbox.next

    def held_next(self):
        assert writer.wait(4)
        return next_frame(self)

    bridge = lamp_bridge(fast=True)
    conn = None
    try:
        with mock.patch.object(lamp.client._Outbox, "next", held_next):
            conn = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
            conn.publish("audit/lost", {"value": 1})
            newest = conn._outbox.newest

            def looked() -> int:
                if before_its_snapshot:
                    looking.set()
                    assert go_on.wait(3)
                    return newest()
                number = newest()
                looking.set()
                assert go_on.wait(3)
                return number

            conn._outbox.newest = looked

            def flushing() -> None:
                try:
                    conn.flush(timeout=0.3)
                except Exception as error:  # noqa: BLE001 - what it raised, for the test to see
                    raised.append(type(error).__name__)
                finally:
                    done.set()

            thread = threading.Thread(target=flushing)
            thread.start()
            assert looking.wait(2)
            bridge.drop_clients()
            until(lambda: not conn._open)
            go_on.set()
            assert done.wait(2)
            thread.join()
    finally:
        writer.set()
        go_on.set()
        if conn is not None:
            conn.close()
        bridge.close()
    return raised


def test_a_flush_never_counts_what_a_lost_connection_dropped_as_gone_out():
    # Reviewer-three's P2 on #9506 at 3a32103ada: the peer gone between flush's look at the
    # connection and its snapshot, the queue emptied, and flush said all had gone out.
    assert flush_as_the_peer_goes(before_its_snapshot=True) == ["NotConnected"]


def test_a_flush_whose_snapshot_came_first_says_the_connection_went_too():
    assert flush_as_the_peer_goes(before_its_snapshot=False) == ["NotConnected"]
