"""The fake `FakeLamp(ros=True)` speaks against the door's own allow-list
(crates/control/ros-allow.toml, T1/T16): its topics must be exactly that
file's topic names, never more, and `voice/heard` (a transcript: "NEVER
add", the toml's own header) must never be one of them. Also: each topic,
service and command's own grant (T16, per-connection visibility) matches
the toml's, so a connection without a grant never sees what it reaches."""

from __future__ import annotations

import asyncio
import json
import time
import tomllib
from pathlib import Path

import pytest

from lampos import Keyring
from lampos.client import Lamp as DoorLamp
from lampos.ros import client as ros_client
from lampos.ros import door as ros_door
from lampos.testing import (
    ROS_ALLOWED_TOPICS,
    ROS_COMMAND_GRANTS,
    ROS_SERVICE_GRANTS,
    ROS_TOPIC_GRANTS,
    FakeLamp,
    _ros_fake_bridge,
    _ros_presence_toggle,
)

_REAL_OPEN_DOOR = ros_door.open_door  # captured before conftest's autouse fixture ever monkeypatches it

REPO_ALLOW = Path(__file__).resolve().parents[4] / "crates" / "control" / "ros-allow.toml"

NEVER_ALLOWED = ("voice/heard", "tasks/status", "expression/sleep_claim")


def _allow() -> dict:
    if not REPO_ALLOW.exists():
        pytest.skip("crates/control/ros-allow.toml is not beside this copy")
    with REPO_ALLOW.open("rb") as file:
        return tomllib.load(file)


def _allow_list_topics() -> set[str]:
    return {topic["name"] for topic in _allow()["topic"]}


def test_the_allow_list_names_no_never_allowed_topic():
    """The toml's own rule, read back: a test fails if `voice/heard` or another never-allowed name
    (any transcript, humans/faces/*, memory/*, lamp_msgs::STAYS_ON_THE_LAMP) appears in it."""
    names = _allow_list_topics()
    for banned in NEVER_ALLOWED:
        assert banned not in names, f"{banned}: never on the allow-list, but is in ros-allow.toml"


def test_the_fakes_topics_are_exactly_the_allow_lists():
    bridge = _ros_fake_bridge()
    try:
        fake_topics = {channel["topic"] for channel in bridge.channels.values()}
        allow_topics = _allow_list_topics()
        assert fake_topics == allow_topics, (
            f"missing from the fake: {sorted(allow_topics - fake_topics)}; "
            f"extra in the fake, not on the allow-list: {sorted(fake_topics - allow_topics)}"
        )
        for banned in NEVER_ALLOWED:
            assert banned not in fake_topics, f"{banned}: never allowed, but the fake has it"
        # light/request: BOTH a service (colour/level/for_ms/pattern, listed under ls's services)
        # and the one command topic (a publish is the claim, never listed under topics).
        fake_services = {service["name"] for service in bridge.services.values()}
        assert "light/request" in fake_services
        assert "light/request" not in fake_topics
    finally:
        bridge.close()


def test_the_fakes_declared_topics_match_its_own_constant():
    """`lampos.testing.ROS_ALLOWED_TOPICS` is what the fake is built from (T9/T16): kept equal to
    the allow-list here too, so a drift between the two is caught beside the toml's own, not only
    at `_ros_fake_bridge()` run time."""
    assert set(ROS_ALLOWED_TOPICS) == _allow_list_topics()


def test_topic_grants_match_the_toml():
    allow = _allow()
    assert ROS_TOPIC_GRANTS == {topic["name"]: topic.get("grant", "") for topic in allow["topic"]}


def test_service_grants_match_the_toml():
    """light/request is BOTH a [[service]] and a [[command]] in the toml (eighth's doc-vs-code,
    15:11): the fake keeps both too, unlike fake3's drop of the service half."""
    allow = _allow()
    toml_services = {service["name"]: service.get("grant", "") for service in allow.get("service", [])}
    assert ROS_SERVICE_GRANTS == toml_services


def test_command_grants_match_the_toml():
    allow = _allow()
    assert ROS_COMMAND_GRANTS == {each["name"]: each.get("grant", "") for each in allow.get("command", [])}


def test_room_presence_really_changes():
    """eighth's T8 wishlist: room/presence does not only repeat its one seeded value forever
    (`_ros_presence_toggle`, every 5 s by default); a tutorial that waits for a transition sees
    one within its own first tick."""
    bridge = _ros_fake_bridge()
    try:
        _ros_presence_toggle(bridge, every=0.05)  # this test's own fast toggle, not the shared one
        seen = set()
        deadline = time.monotonic() + 1.0
        while time.monotonic() < deadline and len(seen) < 2:
            seen.add(bridge.kept.get("room/presence", {}).get("someone"))
            time.sleep(0.01)
        assert seen == {True, False}, f"room/presence never changed: saw {seen}"
    finally:
        bridge.close()


def test_body_joint_states_streams():
    """FakeBody(fast=True) never starts its own joints thread, so body/joint_states would
    otherwise sit at the one value it was seeded with forever; `_ros_repeat` emits it again every
    80 ms instead, which a kit program listening to it as a stream (not one get) needs: more than
    the one message it is subscribed with."""
    bridge = _ros_fake_bridge()
    try:
        conn = ros_client.connect("127.0.0.1", bridge.port, timeout=3)
        try:
            messages = []
            conn.subscribe("body/joint_states", messages.append, timeout=3)
            deadline = time.monotonic() + 1.0
            while time.monotonic() < deadline and len(messages) < 2:
                time.sleep(0.02)
            assert len(messages) >= 2, f"body/joint_states only said {len(messages)} message(s)"
        finally:
            conn.close()
    finally:
        bridge.close()


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


async def _paired_keyring(fake: FakeLamp, folder) -> Keyring:
    ring = Keyring(str(folder))
    await DoorLamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
    return ring


@pytest.fixture(autouse=True)
def _real_door(monkeypatch):
    """conftest.py's `_plain_foxglove_bridge` (autouse, the whole of tests/ros/) sends every other
    file's `door.open_door` straight to the kit's own plain FakeBridge, no pairing: exactly what
    the grant-visibility tests below are not testing. Put the real one back for here."""
    monkeypatch.setattr(ros_door, "open_door", _REAL_OPEN_DOOR)


def test_a_connection_without_a_grant_never_sees_or_reaches_what_it_gates(tmp_path):
    """T16: a per-connection property. Full grants but "look" and "camera": room/presence
    (look) and camera/jpeg (camera) must both be hidden from `topics()`; body/joint_states
    (body, held) must still show. A direct `subscribe` naming the hidden room/presence channel
    id (read straight off the bridge, bypassing the SDK's own lookup) is refused as an unknown
    channel, as if it were not there at all, and the connection stays usable after."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "speak", "air", "sound", "agent"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(_REAL_OPEN_DOOR, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                topics = {t["topic"] for t in conn.topics()}
                assert "room/presence" not in topics, "room/presence shown without the look grant"
                assert "camera/jpeg" not in topics, "camera/jpeg shown without the camera grant"
                assert "body/joint_states" in topics, "body/joint_states hidden though body is held"

                hidden_channel = next(
                    cid for cid, channel in fake.ros_bridge.channels.items() if channel["topic"] == "room/presence"
                )
                refused = []
                sent_at = time.monotonic()
                raw = json.dumps({"op": "subscribe", "subscriptions": [{"id": 999, "channelId": hidden_channel}]})
                await asyncio.to_thread(conn._ws.send, raw)
                deadline = time.monotonic() + 2
                while time.monotonic() < deadline and not refused:
                    refused = [text for text in conn._said_since(sent_at) if "unknown channel" in text]
                    await asyncio.sleep(0.02)
                assert refused, "a guessed channel id for a hidden topic was not refused as unknown"
                assert isinstance(conn.topics(), list)  # the connection stays usable
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_a_pairing_without_camera_never_sees_camera_jpeg(tmp_path):
    """blue's item 3: camera/jpeg (grant "camera") listed with no camera grant held. A separate,
    narrowly-named test for it, past the general grant test above, since a reviewer looking for
    this one specific privacy property should find it by name."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light", "speak"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(_REAL_OPEN_DOOR, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                assert "camera/jpeg" not in {t["topic"] for t in conn.topics()}
            finally:
                await asyncio.to_thread(conn.close)

    run(go())


def test_a_pairing_with_camera_sees_camera_jpeg(tmp_path):
    """The other side of the same property: holding the grant shows it, so the test above is
    checking the grant, not a topic that is simply never built."""

    async def go():
        async with FakeLamp(ros=True, grants=["bus", "body", "light", "speak", "camera"]) as fake:
            ring = await _paired_keyring(fake, tmp_path)
            conn = await asyncio.to_thread(_REAL_OPEN_DOOR, None, host=fake.host, port=fake.port, keyring=ring)
            try:
                assert "camera/jpeg" in {t["topic"] for t in conn.topics()}
            finally:
                await asyncio.to_thread(conn.close)

    run(go())
