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
# The app services first and in this order (remove last of them); every other service follows, sorted.
APP_ORDER = ("apps/deploy", "apps/start", "apps/logs", "apps/stop", "apps/remove")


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
    groups: dict[str, dict[str, int]] = {}
    for name, topic in topics.items():
        row = groups.setdefault(topic["group"], {"topics": 0, "listed": 0, "spoke": 0, "publishable": 0})
        row["topics"] += 1
        row["listed"] += name in listed
        row["spoke"] += name in spoke
        row["publishable"] += name in publishable
    return {
        "groups": groups,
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


def call_all(node, namespace: str) -> list[tuple[str, str]]:
    """Every service of the catalog called once with its documented example request, as a plain ROS 2 client.

    These act on the lamp (a sound, a move, an app deployed or removed): only on `lm sim` or a virtual lamp.
    Per service: whether it answered, in how many seconds, and the lamp's own words if it refused.
    """
    try:
        from lamp_ros_msgs.srv import Json
    except ImportError:
        return [("lamp_ros_msgs", "isn't built")]
    services = json.loads(CATALOG.read_text(encoding="utf-8"))["services"]
    rows = []
    # An app is deployed, started, read, stopped and only then removed: sorted order would remove it before start and stop.
    order = [name for name in APP_ORDER if name in services] + sorted(set(services) - set(APP_ORDER))
    for name in order:
        service = services[name]
        client = node.create_client(Json, f"/{namespace}/{name}")
        if not client.wait_for_service(5.0):
            rows.append((name, "no service"))
            continue
        request = (service.get("example") or {}).get("request", {})
        sent = time.monotonic()
        future = client.call_async(Json.Request(request=json.dumps(request)))
        spin_for(node, 20.0, future.done)
        if not future.done():
            rows.append((name, "no answer in 20 s"))
            continue
        answer, took = future.result(), time.monotonic() - sent
        rows.append((name, f"ok in {took:.2f} s" if answer.ok else f"refused in {took:.2f} s: {answer.error[:90]}"))
    return rows


def group_lines(found: dict) -> list[str]:
    said = [f"{'group':<22}{'topics':>7}{'in ROS 2':>10}{'spoke':>7}{'to publish':>12}"]
    total = {"topics": 0, "listed": 0, "spoke": 0, "publishable": 0}
    for group, row in sorted(found["groups"].items()):
        said.append(f"{group:<22}{row['topics']:>7}{row['listed']:>10}{row['spoke']:>7}{row['publishable']:>12}")
        for key in total:
            total[key] += row[key]
    said.append(f"{'all':<22}{total['topics']:>7}{total['listed']:>10}{total['spoke']:>7}{total['publishable']:>12}")
    return said


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--namespace", default="lamp")
    parser.add_argument("--seconds", type=float, default=8.0, help="how long to listen")
    parser.add_argument("--list-only", action="store_true", help="no publish and no call")
    parser.add_argument("--groups", action="store_true", help="the table by group, as coverage.py says it")
    parser.add_argument("--call-all", action="store_true",
                        help="call every service once with its example (it acts on the lamp, apps/remove among them): "
                             "needs --virtual-lamp, and cannot be combined with --list-only")
    parser.add_argument("--virtual-lamp", action="store_true",
                        help="you say the lamp is a virtual lamp or lm sim, nothing a person is using: the only target --call-all accepts")
    arguments = parser.parse_args(argv)
    if arguments.call_all and arguments.list_only:
        parser.error("--call-all calls services: it cannot be combined with --list-only")
    if arguments.call_all and not arguments.virtual_lamp:
        parser.error("--call-all acts on the lamp (apps/remove among its calls): only on a virtual lamp or lm sim, which you say with --virtual-lamp")
    rclpy.init()
    node = rclpy.create_node("lamp_coverage")
    try:
        found = look(node, arguments.namespace, arguments.seconds)
        print(f"topics listed in ROS 2: {found['listed']} of {found['topics']} (to publish: {found['publishable']})")
        print(f"services in ROS 2: {found['served']} of {found['services']}")
        print(f"topics that spoke in {arguments.seconds:g} s: {len(found['spoke'])}")
        if arguments.groups:
            print("\n".join(group_lines(found)))
        for title in ("missing_topics", "missing_services"):
            if found[title]:
                print(f"{title}: {', '.join(found[title])}")
        if not arguments.list_only:
            took = round_trip(node, arguments.namespace)
            print(f"publish round trip: {'not heard' if took is None else f'heard in {took:.2f} s'}")
            print(f"service call apps/list: {call(node, arguments.namespace)}")
        if arguments.call_all:
            rows = call_all(node, arguments.namespace)
            for name, said in rows:
                print(f"  {name:<16} {said}")
            print(f"services that answered: {sum(said.startswith(('ok', 'refused')) for _, said in rows)} of {len(rows)}")
        return 0 if found["listed"] == found["topics"] and found["served"] == found["services"] else 1
    finally:
        node.destroy_node()
        rclpy.try_shutdown()


if __name__ == "__main__":
    sys.exit(main())
