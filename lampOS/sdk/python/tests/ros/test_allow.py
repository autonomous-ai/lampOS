"""The fake `FakeLamp(ros=True)` speaks against the door's own allow-list
(crates/control/ros-allow.toml, T1/T16): its topics must be exactly that
file's topic names, never more, and `voice/heard` (a transcript: "NEVER
add", the toml's own header) must never be one of them."""

from __future__ import annotations

import time
import tomllib
from pathlib import Path

import pytest

from lampos.ros import client as ros_client
from lampos.testing import ROS_ALLOWED_TOPICS, _ros_fake_bridge, _ros_presence_toggle

REPO_ALLOW = Path(__file__).resolve().parents[4] / "crates" / "control" / "ros-allow.toml"

NEVER_ALLOWED = ("voice/heard", "tasks/status", "expression/sleep_claim")


def _allow_list_topics() -> set[str]:
    if not REPO_ALLOW.exists():
        pytest.skip("crates/control/ros-allow.toml is not beside this copy")
    with REPO_ALLOW.open("rb") as file:
        allow = tomllib.load(file)
    return {topic["name"] for topic in allow["topic"]}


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
    finally:
        bridge.close()


def test_the_fakes_declared_topics_match_its_own_constant():
    """`lampos.testing.ROS_ALLOWED_TOPICS` is what the fake is built from (T9/T16): kept equal to
    the allow-list here too, so a drift between the two is caught beside the toml's own, not only
    at `_ros_fake_bridge()` run time."""
    assert set(ROS_ALLOWED_TOPICS) == _allow_list_topics()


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
