"""One delivery and one policy decision while RC3 and current clients coexist."""

import json

import pytest
from websockets.sync.client import connect

import pai
import pai.api
from pai import _compat, mcp_server, wire
from pai.testing import FakeBridge


def test_one_channel_over_both_protocol_views():
    bridge = FakeBridge()
    try:
        bridge.add_topic("lamp/health", "lamp_msgs/Health", kind="latest", kept={"text": "lamp/health"})
        bridge.add_topic("body/unplug_state", "lamp_body/UnplugState", kind="latest")
        bridge.add_service("lamp/socket", lambda request: request)
        with connect(f"ws://127.0.0.1:{bridge.port}", subprotocols=[wire.SUBPROTOCOL], proxy=None) as old:
            assert json.loads(old.recv())["name"] == "simulated lamp-bridge"
            assert [(c["topic"], c["schemaName"]) for c in json.loads(old.recv())["channels"]] == [
                ("lamp/health", "lamp_msgs/Health"), ("body/unplug_state", "lamp_body/UnplugState")
            ]
            assert [s["name"] for s in json.loads(old.recv())["services"]] == ["lamp/socket"]
        with pai.connect("127.0.0.1", bridge.port) as robot:
            assert robot.services() == ["robot/socket"]
            assert robot.topics() == [
                {"topic": "body/unplug_state", "type": "pai_body/UnplugState"},
                {"topic": "robot/health", "type": "pai_msgs/Health"},
            ]
            with robot.listen("robot/health", timeout=2) as new, robot.listen("lamp/health", timeout=2) as legacy:
                assert next(iter(new)) == next(iter(legacy)) == {"text": "lamp/health"}
                assert bridge.subscribed() == ["robot/health"]
                robot.publish("lamp/health", {"n": 1}, latest=True)
                assert next(iter(new)) == next(iter(legacy)) == {"n": 1}
                assert bridge.published == [("robot/health", {"n": 1})]
            for name in ["lamp/socket", "robot/socket"]:
                assert robot.call(name, {"name": name}) == {"name": name}
            assert len(bridge.calls) == 2
        assert bridge.violations == []
    finally:
        bridge.close()


def test_aliases_do_not_change_policy_or_custom_names():
    assert pai.api.topics.robot_health is pai.api.topics.lamp_health
    assert pai.api.services.robot_socket is pai.api.services.lamp_socket
    assert _compat.schema("lamp_body/Unrelated") == "lamp_body/Unrelated"
    assert _compat.current("lamp/custom") == "lamp/custom"
    server = mcp_server.Server("unused", actions=True)
    for prefix in ("lamp", "robot"):
        assert server.call(prefix + "_describe", {"name": prefix + "/health"})["type"] == "pai_msgs/Health"
        with pytest.raises(mcp_server.Refused, match="allow-private"):
            server.call(prefix + "_socket", {})
        with pytest.raises(mcp_server.Refused, match="no topic"):
            server.call(prefix + "_describe", {"name": prefix + "/did"})
