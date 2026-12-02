"""RC2 client publication kinds and the ten-second last-publisher grace."""

import json
import struct
import time

import lamp
import pytest
from lamp_kit_sim.protocol import Bridge, Peer
from test_sim import running_sim


def offer(bridge, peer, topic, cid=1, kind=None):
    channel = {"id": cid, "topic": topic, "encoding": "json", "schemaName": "ignored/client/type"}
    if kind is not None:
        channel["lamp_kind"] = kind
    bridge.control(peer, {"op": "advertise", "channels": [channel]})


def send(bridge, peer, value, cid=1):
    bridge.binary(peer, struct.pack("<BI", 1, cid) + json.dumps(value).encode())


def test_last_publisher_grace_reappearance_and_distinct_ids():
    now = [0.0]
    bridge = Bridge(None, lambda *_: None, clock=lambda: now[0])
    a, b, watcher = Peer(None), Peer(None), Peer(None)
    bridge.peers.update((a, b, watcher))
    offer(bridge, a, "team/score", kind="latest")
    first = bridge.channels["team/score"]["id"]
    send(bridge, a, {"n": 1})
    offer(bridge, b, "team/score")
    bridge.release(a, 1)
    now[0] = 20
    bridge.expire_topics()
    assert "team/score" in bridge.channels  # b still owns its advertisement.
    bridge.control(b, {"op": "unadvertise", "channelIds": [1]})
    now[0] = 29.999
    bridge.expire_topics()
    assert "team/score" in bridge.channels
    bridge.control(watcher, {"op": "subscribe", "subscriptions": [{"id": 7, "channelId": first}]})
    now[0] = 30
    bridge.expire_topics()
    assert "team/score" not in bridge.channels and first not in bridge.topics
    assert "team/score" not in bridge.kept and not watcher.subs
    frames = []
    while not watcher.queue.empty():
        frame = watcher.queue.get_nowait()
        if isinstance(frame, str):
            frames.append(json.loads(frame))
    assert {"op": "unadvertise", "channelIds": [first]} in frames
    offer(bridge, a, "team/score", cid=2)
    assert bridge.channels["team/score"]["id"] > first


def test_rejoining_during_grace_resets_the_last_release_time():
    now = [0.0]
    bridge = Bridge(None, lambda *_: None, clock=lambda: now[0])
    peer = Peer(None)
    offer(bridge, peer, "team/restart")
    first = bridge.channels["team/restart"]["id"]
    bridge.release(peer, 1)
    now[0] = 9
    offer(bridge, peer, "team/restart", cid=2)
    now[0] = 11
    bridge.expire_topics()
    assert bridge.channels["team/restart"]["id"] == first
    bridge.release(peer, 2)
    now[0] = 20
    bridge.expire_topics()
    assert "team/restart" in bridge.channels
    now[0] = 21
    bridge.expire_topics()
    assert "team/restart" not in bridge.channels


@pytest.mark.parametrize(("topic", "kind", "reason"), [
    ("voice/heard", "latest", "declared event"),
    ("light/state", "event", "declared latest"),
    ("team/invalid", "sometimes", "lamp_kind is latest or event"),
    ("camera/image", None, "eyes' own topic"),
])
def test_declared_kind_conflicts_and_invalid_advertisements(topic, kind, reason):
    bridge, peer = Bridge(None, lambda *_: None), Peer(None)
    with pytest.raises(ValueError, match=reason):
        offer(bridge, peer, topic, kind=kind)
    assert not peer.publishers and not bridge.held


def test_client_latest_is_kept_but_undeclared_metadata_stays_unknown():
    bridge = Bridge(None, lambda *_: None)
    publisher, listener = Peer(None), Peer(None)
    offer(bridge, publisher, "team/score", kind="latest")
    send(bridge, publisher, {"n": 1})
    send(bridge, publisher, {"n": 2})
    channel = bridge.channels["team/score"]
    assert channel["lamp_kind"] == "unknown" and channel["schemaName"] == "json"
    bridge.control(listener, {"op": "subscribe", "subscriptions": [{"id": 8, "channelId": channel["id"]}]})
    data = listener.queue.get_nowait()
    assert json.loads(data[13:]) == {"n": 2}
    offer(bridge, publisher, "team/event", cid=2)
    send(bridge, publisher, {"n": 3}, cid=2)
    bridge.control(listener, {"op": "subscribe", "subscriptions": [{"id": 9, "channelId": bridge.channels["team/event"]["id"]}]})
    assert listener.queue.empty()


def test_simulator_owned_topics_never_expire_and_retention_is_bounded():
    now = [0.0]
    bridge = Bridge(None, lambda *_: None, clock=lambda: now[0])
    peer = Peer(None)
    offer(bridge, peer, "light/state")
    send(bridge, peer, {"on": False})
    bridge.release(peer, 1)
    now[0] = 100
    bridge.expire_topics()
    assert "light/state" in bridge.channels and "light/state" in bridge.kept
    for i in range(300):
        offer(bridge, peer, f"team/name_{i}")
        send(bridge, peer, {"n": i})
        bridge.release(peer, 1)
        now[0] += 10
        bridge.expire_topics()
    assert not bridge.made and not bridge.held
    assert not any(name.startswith("team/") for name in bridge.channels)


def test_sdk032_late_state_and_ten_second_disconnect_grace(tmp_path):
    with running_sim(tmp_path) as (address, _), lamp.connect(address) as observer:
        maker = lamp.connect(address)
        try:
            maker.publish("team/score", {"n": 1}, latest=True)
            maker.publish("team/score", {"n": 2}, latest=True)
            with lamp.connect(address) as late:
                assert next(late.listen("team/score", timeout=3)) == {"n": 2}
            other = lamp.connect(address)
            try:
                other.publish("team/score", {"n": 3}, latest=True)
                heard = observer.listen("team/score", timeout=3)
                try:
                    assert any(value == {"n": 3} for value in heard)
                finally:
                    heard.close()
                maker.close()
                time.sleep(0.2)
                assert any(t["topic"] == "team/score" for t in observer.topics())
            finally:
                other.close()
            released = time.monotonic()
            # This uses the real ten-second default, not a shortened fixture grace.
            while any(t["topic"] == "team/score" for t in observer.topics()):
                assert time.monotonic() - released < 13
                time.sleep(0.05)
            assert time.monotonic() - released >= 9.5
            with lamp.connect(address) as again:
                again.publish("team/score", {"n": 4}, latest=True)
                assert next(observer.listen("team/score", timeout=3)) == {"n": 4}
        finally:
            maker.close()
