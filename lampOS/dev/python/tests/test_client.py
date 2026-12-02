"""Every call of the library against the fake bridge, over a real local WebSocket."""

from __future__ import annotations

import importlib.metadata
import logging
import socket
import struct
import threading
import time

import pytest
from conftest import JOINTS, PRESENCE, lamp_bridge
from fake_bridge import NO_ANSWER, FakeBridge

import lampkit


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)


def test_topics_lists_each_topic_with_its_type(lamp):
    assert lamp.topics() == [
        {"topic": "air/state", "type": "lamp_msgs/AirState"},
        {"topic": "body/joint_states", "type": "lamp_msgs/JointState"},
        {"topic": "room/presence", "type": "lamp_msgs/RoomPresence"},
        {"topic": "tasks/status", "type": "lamp_msgs/TaskStatus"},
        {"topic": "voice/heard", "type": "json"},
    ]


def test_services_lists_the_names_and_server_info_is_the_bridges(lamp):
    assert lamp.services() == ["body/mood", "think/fast", "voice/say"]
    assert lamp.server_info["capabilities"] == ["clientPublish", "services"]
    assert lamp.server_info["supportedEncodings"] == ["json"]


def test_listen_yields_the_kept_value_first_then_each_message_in_order(bridge, lamp):
    with lamp.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
        for seconds in (1, 2, 3):
            bridge.emit("room/presence", {"someone": False, "nobody_s": seconds})
        assert [next(presence)["nobody_s"] for _ in range(3)] == [1, 2, 3]
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_listen_raises_timeout_when_nothing_comes(lamp):
    with lamp.listen("voice/heard", timeout=0.2) as heard:
        started = time.monotonic()
        with pytest.raises(lampkit.Timeout):
            next(heard)
        assert time.monotonic() - started < 1.5


def test_subscribe_calls_back_on_its_own_thread_so_a_callback_may_call_the_lamp(bridge, lamp):
    said = []
    done = threading.Event()

    def on_joints(joints):
        said.append(lamp.call("voice/say", {"text": f"{joints['name'][0]} moved"}))
        done.set()

    subscription = lamp.subscribe("body/joint_states", on_joints)
    bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
    bridge.emit("body/joint_states", JOINTS)
    assert done.wait(3)
    assert said == [{"outcome": "spoken"}]
    assert bridge.calls == [("voice/say", {"text": "base_yaw moved"})]
    subscription.close()
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_a_callback_that_raises_is_logged_and_the_next_message_still_comes(bridge, lamp, caplog):
    got = []

    def flaky(message):
        got.append(message["n"])
        if message["n"] == 1:
            raise RuntimeError("a bug in the callback")

    with lamp.subscribe("voice/heard", flaky):
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"n": 1})
        bridge.emit("voice/heard", {"n": 2})
        until(lambda: got == [1, 2])
    assert any("raised" in record.getMessage() for record in caplog.records)


def test_latest_gives_the_kept_value_or_none(bridge, lamp):
    assert lamp.latest("air/state") == {"co2_ppm": 612}
    started = time.monotonic()
    assert lamp.latest("voice/heard", timeout=0.2) is None
    assert time.monotonic() - started < 1.5
    bridge.wait_for(lambda: bridge.subscribed() == [])  # each latest() let its subscription go


def test_latest_of_a_listened_topic_is_its_newest_message(bridge, lamp):
    with lamp.listen("room/presence", timeout=3) as presence:
        assert next(presence) == PRESENCE
        bridge.emit("room/presence", {"someone": False, "nobody_s": 4})
        assert next(presence)["nobody_s"] == 4
        subscribes = bridge.count("subscribe")
        assert lamp.latest("room/presence") == {"someone": False, "nobody_s": 4}
        assert bridge.count("subscribe") == subscribes


def test_publish_advertises_the_topic_once_then_sends_each_message(bridge, lamp):
    lamp.publish("my/topic", {"x": 1})
    lamp.publish("my/topic", {"x": 2})
    bridge.wait_for(lambda: len(bridge.published) == 2)
    assert bridge.published == [("my/topic", {"x": 1}), ("my/topic", {"x": 2})]
    adverts = [message for message in bridge.ops if message["op"] == "advertise"]
    assert len(adverts) == 1
    channel = adverts[0]["channels"][0]
    assert (channel["topic"], channel["encoding"], channel["schemaName"]) == ("my/topic", "json", "json")


def test_publish_on_a_lamp_topic_names_its_type(bridge, lamp):
    lamp.publish("room/presence", {"someone": False, "nobody_s": 9})
    bridge.wait_for(lambda: bridge.published)
    advert = next(message for message in bridge.ops if message["op"] == "advertise")
    assert advert["channels"][0]["schemaName"] == "lamp_msgs/RoomPresence"


def test_a_message_published_here_reaches_a_listener_on_another_connection(bridge, lamp):
    lamp.publish("my/topic", {"x": 0})  # the bridge makes the topic, as its rescan would
    bridge.wait_for(lambda: bridge.published)
    with lampkit.connect("127.0.0.1", bridge.port) as other, other.listen("my/topic", timeout=3) as messages:
        bridge.wait_for(lambda: "my/topic" in bridge.subscribed())
        lamp.publish("my/topic", {"x": 1})
        assert next(messages) == {"x": 1}
    assert {"topic": "my/topic", "type": "json"} in lamp.topics()


def test_close_sends_what_was_published_first(bridge):
    with lampkit.connect("127.0.0.1", bridge.port) as lamp:
        for n in range(50):
            lamp.publish("my/topic", {"n": n})
    bridge.wait_for(lambda: len(bridge.published) == 50)
    assert [payload["n"] for _, payload in bridge.published] == list(range(50))


def test_call_sends_the_request_and_returns_the_answer(bridge, lamp):
    assert lamp.call("voice/say", {"text": "Hello"}) == {"outcome": "spoken"}
    assert bridge.calls == [("voice/say", {"text": "Hello"})]


def test_calls_in_parallel_each_get_their_own_answer(bridge, lamp):
    def echo(request):
        time.sleep(request["wait"])
        return {"n": request["n"]}

    bridge.add_service("echo", echo)
    until(lambda: "echo" in lamp.services())
    answers = {}

    def ask(n):
        answers[n] = lamp.call("echo", {"n": n, "wait": 0.3 - n * 0.05})

    threads = [threading.Thread(target=ask, args=(n,)) for n in range(5)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(5)
    assert answers == {n: {"n": n} for n in range(5)}


def test_a_failed_call_raises_service_error(bridge, lamp):
    def broken(request):
        raise RuntimeError("no such socket")

    bridge.add_service("lamp/socket", broken)
    until(lambda: "lamp/socket" in lamp.services())
    with pytest.raises(lampkit.ServiceError, match="lamp/socket failed: no such socket"):
        lamp.call("lamp/socket", {"path": "/run/nothing.sock", "line": {}})


def test_a_call_with_no_answer_times_out_and_the_connection_goes_on(bridge, lamp):
    bridge.add_service("slow", lambda request: NO_ANSWER)
    until(lambda: "slow" in lamp.services())
    started = time.monotonic()
    with pytest.raises(lampkit.Timeout, match="slow did not answer"):
        lamp.call("slow", timeout=0.3)
    assert time.monotonic() - started < 2
    assert lamp.call("voice/say", {"text": "still here"}) == {"outcome": "spoken"}


def test_a_service_that_goes_away_mid_call_fails_the_call(bridge, lamp):
    bridge.add_service("slow", lambda request: NO_ANSWER)
    until(lambda: "slow" in lamp.services())
    failed = []
    thread = threading.Thread(target=lambda: failed.append(_raises(lambda: lamp.call("slow", timeout=5))))
    thread.start()
    bridge.wait_for(lambda: ("slow", {}) in bridge.calls)
    bridge.remove_service("slow")
    thread.join(3)
    assert isinstance(failed[0], lampkit.ServiceError)
    assert "slow" not in lamp.services()


def test_unknown_topics_and_services_raise_with_a_suggestion(lamp):
    with pytest.raises(lampkit.UnknownTopic, match="did you mean 'room/presence'"):
        lamp.listen("room/presense")
    with pytest.raises(lampkit.UnknownTopic):
        lamp.latest("no/such")
    with pytest.raises(lampkit.UnknownTopic):
        lamp.subscribe("no/such", print)
    with pytest.raises(lampkit.UnknownService, match="did you mean 'voice/say'"):
        lamp.call("voice/sya", {"text": "Hi"})
    assert issubclass(lampkit.UnknownTopic, LookupError)
    assert issubclass(lampkit.UnknownService, lampkit.LampError)


def test_publish_and_call_take_only_json(lamp):
    with pytest.raises(ValueError, match="must be JSON"):
        lamp.publish("my/topic", {"x": float("nan")})
    with pytest.raises(TypeError, match="must be JSON"):
        lamp.publish("my/topic", {"x": object()})
    with pytest.raises(TypeError, match="a service request is a dict"):
        lamp.call("voice/say", "Hello")  # type: ignore[arg-type]


def test_a_topic_that_goes_and_comes_back_is_listened_to_again(bridge, lamp):
    with lamp.listen("body/joint_states", timeout=3) as joints:
        bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
        bridge.remove_topic("body/joint_states")
        until(lambda: {"topic": "body/joint_states", "type": "lamp_msgs/JointState"} not in lamp.topics())
        bridge.add_topic("body/joint_states", "lamp_msgs/JointState")
        bridge.wait_for(lambda: bridge.subscribed() == ["body/joint_states"])
        bridge.emit("body/joint_states", JOINTS)
        assert next(joints) == JOINTS
    assert bridge.count("subscribe") == 2


def test_leaving_a_listen_loop_lets_its_subscription_go(bridge, lamp):
    for _ in lamp.listen("room/presence", timeout=3):
        break
    # Dropped without close(): its subscription ends at the topic's next message.
    bridge.emit("room/presence", PRESENCE)
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_two_listeners_share_one_subscription_and_each_gets_its_own_copy(bridge, lamp):
    with lamp.listen("voice/heard", timeout=3) as first, lamp.listen("voice/heard", timeout=3) as second:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"text": "hey lamp"})
        mine = next(first)
        mine["text"] = "changed here"
        assert next(second) == {"text": "hey lamp"}
    assert bridge.count("subscribe") == 1
    bridge.wait_for(lambda: bridge.subscribed() == [])


def test_a_slow_reader_keeps_the_newest_messages(bridge, lamp):
    with lamp.listen("voice/heard", timeout=3, queue_size=2) as heard:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        for n in range(10):
            bridge.emit("voice/heard", {"n": n})
        until(lambda: heard.dropped == 8)
        assert [next(heard)["n"], next(heard)["n"]] == [8, 9]


def test_a_lost_connection_ends_listen_after_what_came_and_fails_calls(bridge, lamp):
    with lamp.listen("voice/heard", timeout=3) as heard:
        bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
        bridge.emit("voice/heard", {"text": "last words"})
        bridge.drop_clients()
        assert next(heard) == {"text": "last words"}
        with pytest.raises(lampkit.NotConnected):
            next(heard)
    with pytest.raises(lampkit.NotConnected, match="closed the connection"):
        lamp.call("voice/say", {"text": "Hi"})
    assert lamp.closed


def test_close_ends_a_listener_in_another_thread(bridge):
    lamp = lampkit.connect("127.0.0.1", bridge.port)
    got = []

    def read():
        for message in lamp.listen("voice/heard"):
            got.append(message)
        got.append("ended")

    thread = threading.Thread(target=read)
    thread.start()
    bridge.wait_for(lambda: bridge.subscribed() == ["voice/heard"])
    lamp.close()
    thread.join(3)
    assert got == ["ended"]
    assert lamp.closed
    with pytest.raises(lampkit.NotConnected):
        lamp.topics()


def test_statuses_are_logged_and_other_messages_ignored(bridge, lamp, caplog):
    with caplog.at_level(logging.INFO, logger="lampkit"):
        bridge.send_all({"op": "status", "level": 1, "message": "the camera is closed", "id": "camera"})
        bridge.send_all({"op": "removeStatus", "statusIds": ["camera"]})
        bridge.send_all({"op": "status", "level": 2, "message": "the body stopped"})
        bridge.send_all(struct.pack("<BQ", 0x02, time.time_ns()))  # a server time
        bridge.send_all({"op": "parameterValues", "parameters": []})
        bridge.send_all({"op": "anOpFromANewerBridge"})
        bridge.send_all(b"\x09an opcode from a newer bridge")
        assert lamp.call("voice/say", {"text": "still fine"}) == {"outcome": "spoken"}
        until(lambda: len([r for r in caplog.records if r.getMessage().startswith("lamp: ")]) == 2)
    said = [(r.levelno, r.getMessage()) for r in caplog.records if r.getMessage().startswith("lamp: ")]
    assert said == [(logging.WARNING, "lamp: the camera is closed"), (logging.ERROR, "lamp: the body stopped")]


def test_connecting_to_nothing_raises_not_connected_at_once():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    started = time.monotonic()
    with pytest.raises(lampkit.NotConnected) as raised:
        lampkit.connect("127.0.0.1", port, timeout=2)
    assert isinstance(raised.value, ConnectionError)
    assert time.monotonic() - started < 2


def test_a_server_without_the_foxglove_subprotocol_is_refused():
    bridge = FakeBridge(subprotocol=None)
    try:
        with pytest.raises(lampkit.NotConnected, match="foxglove.websocket.v1"):
            lampkit.connect("127.0.0.1", bridge.port, timeout=2)
    finally:
        bridge.close()


def test_a_server_that_never_says_hello_is_refused_within_the_timeout():
    bridge = FakeBridge(hello=False)
    try:
        started = time.monotonic()
        with pytest.raises(lampkit.NotConnected, match="serverInfo"):
            lampkit.connect("127.0.0.1", bridge.port, timeout=0.5)
        assert time.monotonic() - started < 3
    finally:
        bridge.close()


def test_a_bridge_without_client_publish_refuses_publish_clearly():
    bridge = lamp_bridge(capabilities=("services",))
    try:
        with lampkit.connect("127.0.0.1", bridge.port) as lamp:
            with pytest.raises(lampkit.LampError, match="clientPublish"):
                lamp.publish("my/topic", {"x": 1})
            assert lamp.call("voice/say", {"text": "Hi"}) == {"outcome": "spoken"}
    finally:
        bridge.close()
    assert bridge.violations == []


def test_the_version_is_the_packages():
    assert importlib.metadata.version("lampkit") == lampkit.__version__


def _raises(do):
    try:
        do()
    except Exception as e:
        return e
    return None
