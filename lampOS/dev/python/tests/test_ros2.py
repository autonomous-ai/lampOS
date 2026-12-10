"""lm ros2. Without ROS it says what to source (everywhere); with rclpy it is run against a fake
bridge and driven by a plain ROS 2 client (CI's ros:jazzy job; skipped elsewhere)."""

from __future__ import annotations

import json
import os
import signal
import subprocess
import sys
import time
import types
from xml.etree import ElementTree

import pytest

from lamp import cli, ros2
from lamp.testing import FakeBody

from conftest import lamp_bridge


def test_without_ros_it_says_what_to_source(monkeypatch, capsys):
    monkeypatch.setitem(sys.modules, "rclpy", None)
    assert cli.main(["ros2", "--lamp", "127.0.0.1:1"]) == cli.FAILED
    said = capsys.readouterr().err
    assert "source /opt/ros/jazzy/setup.bash" in said and "dev/ros2/README.md" in said


NAMES = ("ROS_AUTOMATIC_DISCOVERY_RANGE", "ROS_STATIC_PEERS", "ROS_DISCOVERY_SERVER", "ROS_LOCALHOST_ONLY",
         "FASTRTPS_DEFAULT_PROFILES_FILE")


class Stop(Exception):
    pass


def started_with(monkeypatch, flags, **shell):
    """lm ros2's exit code, and the environment rclpy would have read as it started (none: it never did)."""
    seen = []

    def init(**_):
        seen.append({name: os.environ.get(name) for name in NAMES})
        raise Stop

    rclpy = types.ModuleType("rclpy")
    rclpy.init = init
    executors = types.ModuleType("rclpy.executors")
    executors.ExternalShutdownException = executors.MultiThreadedExecutor = Stop
    monkeypatch.setitem(sys.modules, "rclpy", rclpy)
    monkeypatch.setitem(sys.modules, "rclpy.executors", executors)
    monkeypatch.setattr(os, "environ", dict(os.environ))  # nothing of this outlives the test
    for name in (*NAMES, "RMW_IMPLEMENTATION"):
        os.environ.pop(name, None)
    os.environ.update(shell)
    bridge = lamp_bridge()
    code = None
    try:
        code = cli.main(["ros2", "--lamp", f"127.0.0.1:{bridge.port}", *flags])
    except Stop:
        pass
    finally:
        bridge.close()
    return code, seen


# A shell that says the network: only --lan may leave it so.
OPEN = {"ROS_AUTOMATIC_DISCOVERY_RANGE": "SUBNET", "ROS_STATIC_PEERS": "192.0.2.7",
        "ROS_DISCOVERY_SERVER": "192.0.2.8:11811", "FASTRTPS_DEFAULT_PROFILES_FILE": "/theirs.xml"}


@pytest.mark.parametrize("distro, only", [("jazzy", None), ("humble", "1")])
def test_ros_is_kept_to_this_computer_by_default(monkeypatch, distro, only):
    _, seen = started_with(monkeypatch, [], ROS_DISTRO=distro, **OPEN)
    [env] = seen
    assert (env["ROS_AUTOMATIC_DISCOVERY_RANGE"], env["ROS_STATIC_PEERS"], env["ROS_DISCOVERY_SERVER"],
            env["ROS_LOCALHOST_ONLY"]) == ("LOCALHOST", None, None, only)
    profile = ElementTree.parse(env["FASTRTPS_DEFAULT_PROFILES_FILE"]).getroot()
    space = {"d": "http://www.eprosima.com"}
    assert [a.text for a in profile.iterfind(".//d:interfaceWhiteList/d:address", space)] == ["127.0.0.1"]
    assert profile.find(".//d:useBuiltinTransports", space).text == "false"  # no other way in


def test_lan_leaves_the_shells_settings(monkeypatch):
    _, seen = started_with(monkeypatch, ["--lan"], **OPEN)
    assert seen == [{**OPEN, "ROS_LOCALHOST_ONLY": None}]


def test_a_middleware_that_cannot_be_kept_here_is_refused(monkeypatch, capsys):
    code, seen = started_with(monkeypatch, [], RMW_IMPLEMENTATION="rmw_cyclonedds_cpp")
    assert code == cli.FAILED and seen == []
    assert "--lan" in capsys.readouterr().err


@pytest.fixture(scope="module")
def ros():
    rclpy = pytest.importorskip("rclpy")
    patch = pytest.MonkeyPatch()
    patch.setenv("ROS_DOMAIN_ID", str(1 + os.getpid() % 100))  # alone among other runs here
    patch.setenv("ROS_AUTOMATIC_DISCOVERY_RANGE", "LOCALHOST")
    patch.setenv("PYTHONPATH", os.pathsep.join(path for path in sys.path if path))
    bridge = lamp_bridge()
    process = subprocess.Popen(
        [sys.executable, "-m", "lamp", "ros2", "--lamp", f"127.0.0.1:{bridge.port}", "--publish", "demo/ros2"],
        stderr=subprocess.PIPE,
        text=True,
    )
    rclpy.init()
    node = rclpy.create_node("test_lm_ros2")
    try:
        yield rclpy, node, bridge, process
    finally:
        node.destroy_node()
        rclpy.try_shutdown()
        if process.poll() is None:
            process.kill()
        process.communicate()
        bridge.close()
        patch.undo()


def until(rclpy, node, done, seconds=15.0):
    end = time.monotonic() + seconds
    while not done():
        assert time.monotonic() < end, "it did not come"
        rclpy.spin_once(node, timeout_sec=0.05)


def hear(rclpy, node, topic, kept=True):
    from rclpy.qos import QoSDurabilityPolicy, QoSProfile
    from std_msgs.msg import String

    qos = QoSProfile(depth=10)
    if kept:
        qos.durability = QoSDurabilityPolicy.TRANSIENT_LOCAL
    got: list = []
    subscription = node.create_subscription(String, topic, lambda msg: got.append(json.loads(msg.data)), qos)
    until(rclpy, node, lambda: got)
    return subscription, got


def test_a_topic_is_heard_and_heard_again_by_a_later_subscriber(ros):
    rclpy, node, _, _ = ros
    first, got = hear(rclpy, node, "/lamp/room/presence")
    assert "someone" in got[0]
    second, again = hear(rclpy, node, "/lamp/room/presence")  # beside the first
    assert again[0] == got[0]
    node.destroy_subscription(first)
    node.destroy_subscription(second)
    time.sleep(1.0)  # let go on the lamp, then asked for anew
    third, anew = hear(rclpy, node, "/lamp/room/presence")
    assert "someone" in anew[0]
    node.destroy_subscription(third)


def test_the_joints_are_a_joint_state_and_the_commanded_ones_beside_it(ros):
    from rclpy.qos import QoSDurabilityPolicy, QoSProfile
    from sensor_msgs.msg import JointState

    rclpy, node, bridge, _ = ros
    qos = QoSProfile(depth=10, durability=QoSDurabilityPolicy.TRANSIENT_LOCAL)
    names = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
    said = {"name": names, "position": [0.1, 0.2, 0.3, 0.0, -0.4], "velocity": [0, 0, 0, 0, 0.5],
            "effort": [], "commanded": [0.1, 0.2, 0.3, 0.0, -0.1]}
    bridge.emit("body/joint_states", said, keep=True)
    joints: list = []
    asked: list = []
    # The commanded alone first: it brings the lamp's joints to be listened to by itself.
    two = node.create_subscription(JointState, "/lamp/body/commanded", asked.append, qos)
    until(rclpy, node, lambda: asked)
    one = node.create_subscription(JointState, "/lamp/body/joint_states", joints.append, qos)
    until(rclpy, node, lambda: joints)
    assert list(joints[0].name) == names and list(joints[0].position) == said["position"]
    assert list(joints[0].velocity) == [0.0, 0.0, 0.0, 0.0, 0.5] and list(joints[0].effort) == []
    assert list(asked[0].name) == names and list(asked[0].position) == said["commanded"]
    assert abs(joints[0].header.stamp.sec - time.time()) < 60  # the bridge's time, not zero
    node.destroy_subscription(one)
    node.destroy_subscription(two)


def test_what_is_published_reaches_the_lamp_and_not_json_does_not(ros):
    from std_msgs.msg import String

    import lamp

    rclpy, node, bridge, _ = ros
    out = node.create_publisher(String, "/lamp/pub/demo/ros2", 10)
    until(rclpy, node, lambda: out.get_subscription_count() > 0)
    with lamp.connect("127.0.0.1", bridge.port) as client:
        got: list = []
        client.subscribe("demo/ros2", got.append)
        end = time.monotonic() + 15
        while not got and time.monotonic() < end:
            out.publish(String(data="not json"))
            out.publish(String(data='{"n": 1}'))
            time.sleep(0.5)
    assert got and all(message == {"n": 1} for message in got)


def test_a_service_answers_and_a_refusal_is_said(ros):
    Json = pytest.importorskip("lamp_ros_msgs.srv").Json
    rclpy, node, _, _ = ros

    def call(service, request):
        client = node.create_client(Json, service)
        assert client.wait_for_service(15.0)
        future = client.call_async(Json.Request(request=request))
        until(rclpy, node, future.done)
        return future.result()

    said = call("/lamp/voice/say", '{"text": "Hello"}')
    assert said.ok and json.loads(said.response)["outcome"] == "spoken" and said.error == ""
    refused = call("/lamp/voice/say", "[1]")
    assert not refused.ok and "JSON object" in refused.error


def test_ctrl_c_ends_it_quietly(ros):  # last: it stops the one the others use
    rclpy, node, _, process = ros
    from std_msgs.msg import String

    # A name of the reference this lamp hasn't said: waited for, with no "did you mean" at the user.
    node.create_subscription(String, "/lamp/account/state", lambda _: None, 10)
    end = time.monotonic() + 2
    while time.monotonic() < end:
        rclpy.spin_once(node, timeout_sec=0.05)
    process.send_signal(signal.SIGINT)
    assert process.wait(15) == 0
    said = process.stderr.read()
    assert "Traceback" not in said and "did you mean" not in said


def test_a_gesture_the_body_drops_is_not_ok_over_ros(bridge, conn):
    body = FakeBody(bridge, drop=True).known_to(conn)
    body.fields = {"reason": "not a gesture this body has"}

    def call(request):
        response = types.SimpleNamespace(ok=None, response=None, error=None)
        asked = types.SimpleNamespace(request=json.dumps(request))
        return ros2._Bridge._call(types.SimpleNamespace(_lamp=conn), "body/mood", asked, response)

    dropped = call({"gesture": "shake"})
    assert not dropped.ok and "the body dropped shake: not a gesture this body has" in dropped.error
    body.drop = False
    played = call({"gesture": "nod"})
    assert played.ok and json.loads(played.response) == {"sent": True}
