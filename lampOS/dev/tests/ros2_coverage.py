"""How much of the reference ROS 2 sees through `lm ros2`: python3 ros2_coverage.py [--namespace lamp].

A plain ROS 2 client (rclpy alone, no lamp library): start `lm ros2` first, in the same ROS domain.
The names come from the reference's catalog file beside the kit. It lists, and listens as
coverage.py does (not sound, pictures, or what carries people's words, faces or memory); then one
publish round trip on a topic of its own (`lm ros2 --publish demo/ros2_check`), and one call of a
service that only reads (apps/list). No message is printed or kept.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import rclpy
from rclpy.qos import QoSDurabilityPolicy, QoSProfile
from sensor_msgs.msg import JointState
from std_msgs.msg import String

from coverage import MEDIA, personal

CATALOG = Path(__file__).resolve().parents[1] / "python" / "src" / "lamp" / "catalog.json"
OWN = "demo/ros2_check"


def spin_for(node, seconds: float, done=lambda: False) -> None:
    end = time.monotonic() + seconds
    while time.monotonic() < end and not done():
        rclpy.spin_once(node, timeout_sec=0.1)


def look(node, namespace: str, seconds: float) -> dict:
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    topics, services = catalog["topics"], catalog["services"]
    spin_for(node, 5.0)  # discovery
    seen = dict(node.get_topic_names_and_types())
    listed = {name for name in topics if f"/{namespace}/{name}" in seen}
    publishable = {name for name in topics if f"/{namespace}/pub/{name}" in seen}
    offered = dict(node.get_service_names_and_types())
    served = {name for name in services if "lamp_ros_msgs/srv/Json" in offered.get(f"/{namespace}/{name}", [])}
    spoke: set[str] = set()
    for name in sorted(listed):
        topic = topics[name]
        if topic["type"] in MEDIA or personal(name):
            continue
        # Transient local gets a kept value however late; a volatile publisher would not match it.
        qos = QoSProfile(depth=10)
        if topic["kind"] == "latest":
            qos.durability = QoSDurabilityPolicy.TRANSIENT_LOCAL
        kind = JointState if name == "body/joint_states" else String
        node.create_subscription(kind, f"/{namespace}/{name}", lambda _, name=name: spoke.add(name), qos)
    spin_for(node, seconds)
    return {
        "topics": len(topics),
        "listed": len(listed),
        "publishable": len(publishable),
        "spoke": sorted(spoke),
        "services": len(services),
        "served": len(served),
        "missing_topics": sorted(set(topics) - listed),
        "missing_services": sorted(set(services) - served),
    }


def round_trip(node, namespace: str) -> float | None:
    """Seconds from publishing on pub/OWN to hearing it from the lamp's own topic, or None."""
    got: list[float] = []
    out = node.create_publisher(String, f"/{namespace}/pub/{OWN}", 10)
    node.create_subscription(String, f"/{namespace}/{OWN}", lambda _: got.append(time.monotonic()), 10)
    spin_for(node, 5.0, lambda: out.get_subscription_count() > 0)
    if not out.get_subscription_count():
        return None
    # The lamp makes the topic at the first message, and lists it about 2 s later: say it again until heard.
    sent = time.monotonic()
    while not got and time.monotonic() - sent < 15.0:
        at = time.monotonic()
        out.publish(String(data='{"check": 1}'))
        spin_for(node, 0.5, lambda: bool(got))
        if got:
            return got[0] - at
    return None


def call(node, namespace: str) -> str:
    try:
        from lamp_ros_msgs.srv import Json
    except ImportError:
        return "lamp_ros_msgs isn't built"
    client = node.create_client(Json, f"/{namespace}/apps/list")
    if not client.wait_for_service(5.0):
        return "no service"
    sent = time.monotonic()
    future = client.call_async(Json.Request(request=""))
    spin_for(node, 15.0, future.done)
    if not future.done():
        return "no answer"
    answer = future.result()
    return f"ok in {time.monotonic() - sent:.2f} s" if answer.ok else f"refused: {answer.error}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--namespace", default="lamp")
    parser.add_argument("--seconds", type=float, default=8.0, help="how long to listen")
    parser.add_argument("--list-only", action="store_true", help="no publish and no call")
    arguments = parser.parse_args(argv)
    rclpy.init()
    node = rclpy.create_node("lamp_coverage")
    try:
        found = look(node, arguments.namespace, arguments.seconds)
        print(f"topics listed in ROS 2: {found['listed']} of {found['topics']} (to publish: {found['publishable']})")
        print(f"services in ROS 2: {found['served']} of {found['services']}")
        print(f"topics that spoke in {arguments.seconds:g} s: {len(found['spoke'])}")
        for title in ("missing_topics", "missing_services"):
            if found[title]:
                print(f"{title}: {', '.join(found[title])}")
        if not arguments.list_only:
            took = round_trip(node, arguments.namespace)
            print(f"publish round trip: {'not heard' if took is None else f'heard in {took:.2f} s'}")
            print(f"service call apps/list: {call(node, arguments.namespace)}")
        return 0 if found["listed"] == found["topics"] and found["served"] == found["services"] else 1
    finally:
        node.destroy_node()
        rclpy.try_shutdown()


if __name__ == "__main__":
    sys.exit(main())
