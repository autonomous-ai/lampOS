"""``lm ros2``: the lamp's topics and services as ROS 2 ones, on your computer (nothing of ROS runs
on the lamp).

- ``/lamp/<name>`` says what the lamp's topic says: std_msgs/String holding the message's JSON,
  camera/jpeg as sensor_msgs/CompressedImage and body/joint_states as sensor_msgs/JointState, its
  ``commanded`` as a second JointState on ``/lamp/body/commanded``. The lamp is listened to only
  while a ROS subscriber is.
- ``/lamp/pub/<name>`` takes a std_msgs/String of JSON and publishes it on the lamp's ``<name>``.
  A name of its own, so relaying what the lamp says never publishes it back. A refusal is printed here.
- ``/lamp/<service>`` is the lamp's service, of type lamp_ros_msgs/srv/Json (dev/ros2/lamp_ros_msgs,
  built once). Without that package the topics work and the services are off, saying so.

Whoever finds these may use the lamp with this computer's pairing, so they are kept to this
computer: ROS's middleware (Fast DDS) is given the loopback interface and shared memory only.
``--lan`` leaves ROS's own settings, which reach the whole network.

rclpy comes with ROS, not from pip: source ROS (``source /opt/ros/jazzy/setup.bash``) before this.
"""

from __future__ import annotations

import base64
import json
import logging
import os
import sys
import threading
from pathlib import Path
from typing import Any

from . import client
from ._catalog import catalog
from .errors import LampError

_PICTURES = "foxglove.CompressedImage"
_JOINTS = "body/joint_states"
_COMMANDED = "body/commanded"  # no lamp topic: the joints' ``commanded``, said beside them
_LOOK_EVERY = 0.2  # a new ROS subscriber has the lamp listened to within this
_CALL_WITHIN = 60.0

NO_ROS = (
    "ROS 2 isn't here: lm ros2 needs rclpy, which comes with ROS, not pip. Source it first "
    "(source /opt/ros/jazzy/setup.bash) with the Python it was built for, or use the container: "
    "lampOS/dev/ros2/README.md"
)
NO_SERVICES = (
    "services are off: lamp_ros_msgs isn't built here. Build it once and source it: "
    "colcon build --base-paths lampOS/dev/ros2/lamp_ros_msgs && source install/local_setup.bash"
)


def _reach(lan: bool) -> str:
    """Set who may reach this node, before rclpy.init reads it; says it for the start line."""
    if lan:
        return "open to every ROS node on your network (--lan)"
    rmw = os.environ.get("RMW_IMPLEMENTATION", "")
    if rmw and not rmw.startswith("rmw_fastrtps"):
        raise LampError(
            f"lm ros2 can keep the lamp to this computer only with Fast DDS, ROS's own default, and "
            f"RMW_IMPLEMENTATION is {rmw}: unset it for this terminal, or --lan to open the lamp to your network"
        )
    # The transports are what keeps others out: a discovery range alone still answers a host that
    # names this computer in ROS_STATIC_PEERS. Over what the shell says, so nothing left in it opens it.
    only = str(Path(__file__).with_name("ros2_this_computer.xml"))
    os.environ["FASTRTPS_DEFAULT_PROFILES_FILE"] = os.environ["FASTDDS_DEFAULT_PROFILES_FILE"] = only
    os.environ["ROS_AUTOMATIC_DISCOVERY_RANGE"] = "LOCALHOST"
    for name in ("ROS_STATIC_PEERS", "ROS_DISCOVERY_SERVER"):
        os.environ.pop(name, None)
    if os.environ.get("ROS_DISTRO") in ("foxy", "galactic", "humble"):  # before the range existed
        os.environ["ROS_LOCALHOST_ONLY"] = "1"
    return "kept to this computer (--lan opens it to your network)"


def run(target: str, *, namespace: str = "lamp", publish: tuple[str, ...] = (), lan: bool = False) -> None:
    """Bridge the lamp at ``target`` into ROS 2 until Ctrl-C. LampError when ROS isn't here."""
    try:
        import rclpy
        from rclpy.executors import ExternalShutdownException, MultiThreadedExecutor
    except ImportError as error:
        raise LampError(f"{NO_ROS} ({error})") from None

    # Every name of the reference is offered, so one this lamp hasn't said yet is nobody's typo.
    logging.getLogger("lamp").addFilter(lambda record: not str(record.msg).startswith("lamp: no topic"))
    reach = _reach(lan)
    lamp = client.connect(target)  # a lamp that isn't there is said before ROS starts
    rclpy.init(args=[])
    bridge = None
    try:
        bridge = _Bridge(target, lamp, namespace.strip("/"), publish)
        bridge.node.get_logger().info(reach)
        executor = MultiThreadedExecutor(num_threads=16)  # the lamp takes 16 calls at once
        executor.add_node(bridge.node)
        executor.spin()
    except ExternalShutdownException:
        pass
    finally:
        if bridge is not None:
            bridge.close()
        rclpy.try_shutdown()


class _Bridge:
    def __init__(self, target: str, lamp: Any, namespace: str, publish: tuple[str, ...]) -> None:
        from rclpy.callback_groups import MutuallyExclusiveCallbackGroup, ReentrantCallbackGroup
        from rclpy.node import Node
        from rclpy.qos import DurabilityPolicy, QoSProfile
        from sensor_msgs.msg import CompressedImage, JointState
        from std_msgs.msg import String

        try:
            from lamp_ros_msgs.srv import Json
        except ImportError:
            Json = None
        self._String, self._Image, self._Json = String, CompressedImage, Json
        self._JointState = JointState
        self._commanded: Any = None  # /lamp/body/commanded's publisher
        self._target, self._lamp, self._ns = target, lamp, namespace
        self._events = QoSProfile(depth=100)
        # A topic that keeps its value gives it to a ROS subscriber that comes second too.
        self._kept = QoSProfile(depth=1, durability=DurabilityPolicy.TRANSIENT_LOCAL)
        self._known = catalog()["topics"]
        self._lock = threading.RLock()
        self._out: dict[str, Any] = {}  # lamp topic -> ROS publisher
        self._listening: dict[str, Any] = {}  # lamp topic -> the lamp's Subscription
        self._in: set[str] = set()
        self._services: set[str] = set()
        self.node = Node("lamp_bridge")
        self._calls = ReentrantCallbackGroup()
        self._looking = MutuallyExclusiveCallbackGroup()
        self._log = self.node.get_logger()
        for name in sorted(self._known):
            self._offer_topic(name)
        for name in publish:
            self._offer_publish(name)
        if Json is None:
            self._log.warning(NO_SERVICES)
        else:
            for name in catalog()["services"]:
                self._offer_service(name)
        self._offer_the_lamps_own()
        self._log.info(
            f"ready: the lamp's {len(self._out)} topics are under /{self._ns}/, publish under /{self._ns}/pub/, "
            f"{len(self._services)} services (another ROS terminal may take some seconds to find them)"
        )
        self.node.create_timer(_LOOK_EVERY, self._look, callback_group=self._looking)
        self.node.create_timer(2.0, self._keep_up, callback_group=self._looking)

    def close(self) -> None:
        self._lamp.close()

    # What is offered to ROS.

    def _ros_name(self, name: str) -> str:
        return f"/{self._ns}/{name}"

    def _offer_topic(self, name: str) -> None:
        if name == _COMMANDED:
            return  # the joints' own: a lamp program's topic of that name would be taken for it
        if name not in self._out:
            entry = self._known.get(name, {})
            kind = self._Image if entry.get("type") == _PICTURES else self._String
            if name == _JOINTS:
                kind = self._JointState
            qos = self._kept if entry.get("kind") == "latest" else self._events
            try:
                self._out[name] = self._publisher(kind, name, qos)
                if name == _JOINTS:
                    self._commanded = self._publisher(kind, _COMMANDED, qos)
            except Exception as error:  # a name ROS refuses (a program's own): the rest still work
                self._log.warning(f"{name} is not offered: {error}")
                return
        self._offer_publish(name)

    def _publisher(self, kind: Any, name: str, qos: Any) -> Any:
        from rclpy.event_handler import PublisherEventCallbacks

        # No QoS event handlers: destroying a publisher that has them ends rclpy's executor.
        return self.node.create_publisher(
            kind, self._ros_name(name), qos, event_callbacks=PublisherEventCallbacks(use_default_callbacks=False)
        )

    def _offer_publish(self, name: str) -> None:
        if name in self._in:
            return
        try:
            self.node.create_subscription(
                self._String,
                f"/{self._ns}/pub/{name}",
                lambda msg, name=name: self._to_lamp(name, msg),
                10,
                callback_group=self._looking,  # one at a time: they reach the lamp in order
            )
        except Exception as error:
            self._log.warning(f"pub/{name} is not offered: {error}")
            return
        self._in.add(name)

    def _offer_service(self, name: str) -> None:
        if self._Json is None or name in self._services:
            return
        try:
            self.node.create_service(
                self._Json,
                self._ros_name(name),
                lambda request, response, name=name: self._call(name, request, response),
                callback_group=self._calls,
            )
        except Exception as error:
            self._log.warning(f"service {name} is not offered: {error}")
            return
        self._services.add(name)

    def _offer_the_lamps_own(self) -> None:
        """What this lamp has beside the reference: a program's topics and services."""
        try:
            for each in self._lamp.topics():
                self._offer_topic(each["topic"])
            for name in self._lamp.services():
                self._offer_service(name)
        except LampError:
            pass  # gone: _keep_up connects again

    # Between the two.

    def _look(self) -> None:
        """Listen to the lamp's topic while a ROS subscriber listens to ours, and only then."""
        with self._lock:
            for name, publisher in list(self._out.items()):
                wanted = publisher.get_subscription_count() > 0
                if name == _JOINTS and self._commanded is not None:
                    wanted = wanted or self._commanded.get_subscription_count() > 0
                listening = self._listening.get(name)
                if wanted and listening is None and not self._lamp.closed:
                    try:
                        self._listening[name] = self._lamp._subscribe_timed(
                            name, lambda message, at_ns, name=name: self._from_lamp(name, message, at_ns)
                        )
                    except (LampError, ValueError) as error:
                        self._log.warning(f"can't listen to {name}: {error}", throttle_duration_sec=10.0)
                elif not wanted and listening is not None:
                    del self._listening[name]
                    listening.close()
                    if self._known.get(name, {}).get("kind") == "latest":
                        # Its kept value grows old with nobody listening: the next subscriber
                        # gets the lamp's own, not this.
                        self.node.destroy_publisher(self._out.pop(name))
                        if name == _JOINTS and self._commanded is not None:
                            self.node.destroy_publisher(self._commanded)
                        self._offer_topic(name)

    def _joints(self, message: Any, position: str, at_ns: int) -> Any:
        """A JointState of the lamp's: its ``position`` or ``commanded`` list as the positions, in
        radians, stamped with the bridge's time (the lamp's message has none)."""
        out = self._JointState()
        out.header.stamp.sec, out.header.stamp.nanosec = divmod(int(at_ns), 1_000_000_000)
        out.name = [str(name) for name in message.get("name", [])]
        out.position = [float(value) for value in message.get(position, [])]
        if position == "position":
            out.velocity = [float(value) for value in message.get("velocity", [])]
            out.effort = [float(value) for value in message.get("effort", [])]  # 0 to 1, not N m
        return out

    def _from_lamp(self, name: str, message: Any, at_ns: int = 0) -> None:
        publisher = self._out.get(name)
        if publisher is None:
            return
        if name == _JOINTS:
            try:
                out = self._joints(message, "position", at_ns)
                commanded = self._joints(message, "commanded", at_ns) if message.get("commanded") else None
            except (AttributeError, TypeError, ValueError) as error:
                self._log.warning(f"a {name} message was not joints: {error}", throttle_duration_sec=10.0)
                return
            try:
                publisher.publish(out)
                if commanded is not None:
                    self._commanded.publish(commanded)
            except Exception:  # destroyed as the message came
                pass
            return
        if publisher.msg_type is self._Image:
            out = self._Image()
            out.data = base64.b64decode(message.get("data", ""))
            out.format = str(message.get("format", "jpeg"))
            out.header.frame_id = str(message.get("frame_id", ""))
            stamp = message.get("timestamp") or {}
            out.header.stamp.sec = int(stamp.get("sec", 0))
            out.header.stamp.nanosec = int(stamp.get("nsec", 0))
        else:
            out = self._String(data=json.dumps(message, ensure_ascii=False, separators=(",", ":")))
        try:
            publisher.publish(out)
        except Exception:  # destroyed as the message came
            pass

    def _to_lamp(self, name: str, msg: Any) -> None:
        try:
            self._lamp.publish(name, json.loads(msg.data))
        except json.JSONDecodeError as error:
            self._log.error(f"pub/{name}: not published, the data is not JSON: {error}")
        except (LampError, ValueError) as error:
            self._log.error(f"pub/{name}: not published: {error}")

    def _call(self, name: str, request: Any, response: Any) -> Any:
        try:
            try:
                asked = json.loads(request.request) if request.request.strip() else {}
            except json.JSONDecodeError:  # said with what arrived: shells eat and add quotes
                raise ValueError(f"the request is not JSON, it arrived as {request.request[:80]!r}: send {{}} or nothing for none") from None
            if not isinstance(asked, dict):
                raise ValueError("the request is a JSON object, such as {\"text\": \"Hello\"}")
            answer = self._lamp._call_seeing_the_body(name, asked, _CALL_WITHIN)
        except (LampError, ValueError, TypeError) as error:
            response.ok, response.response, response.error = False, "", str(error)
        else:
            response.ok, response.error = True, ""
            response.response = json.dumps(answer, ensure_ascii=False, separators=(",", ":"))
        return response

    def _keep_up(self) -> None:
        """Connect again after the lamp restarted, and offer what it has now."""
        if self._lamp.closed:
            try:
                lamp = client.connect(self._target, timeout=1.5)
            except LampError as error:
                self._log.warning(f"the lamp is gone, trying again: {error}", throttle_duration_sec=30.0)
                return
            with self._lock:
                self._listening.clear()
                self._lamp = lamp
            self._log.info("the lamp is back")
        self._offer_the_lamps_own()


if __name__ == "__main__":  # pragma: no cover - lm ros2 is the way in
    run(sys.argv[1])
