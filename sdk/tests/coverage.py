"""How much of the reference a robot serves, by group: python coverage.py ADDRESS.

ADDRESS is any robot the kit can reach: a robot, the virtual lamp or `pai sim` (the line it prints).
It only lists and listens: nothing is published or called, and no message is printed or kept,
only which topics spoke and the names of fields the reference does not document. Sound,
pictures, and what carries people's words, faces or memory (``personal``) are not listened to:
those are only checked as listed.
"""

from __future__ import annotations

import argparse
import sys
import time

import pai
from pai._catalog import catalog

MEDIA = ("lamp_msgs/Audio", "foxglove.CompressedImage", "lamp_msgs/ImageRef")
# By the start of the name: what a person said, looks like, does or had remembered.
PERSONAL = ("humans/", "memory/", "privacy/observation", "voice/heard", "voice/said", "voice/exchange",
            "voice/line", "voice/turn", "voice/remarked", "voice/tone", "voice/arrival", "apps/context",
            "apps/remember", "apps/said", "lamp/note", "tasks/", "think/", "diary/", "camera/")


def personal(name: str) -> bool:
    return name.startswith(PERSONAL)


def look(client, seconds: float) -> dict:
    """What `client`'s lamp serves of the catalog: listed, type, and for `seconds` what spoke."""
    topics = catalog()["topics"]
    listed = {each["topic"]: each["type"] for each in client.topics()}
    spoke: dict[str, set[str]] = {}
    subscriptions = []
    for name, topic in topics.items():
        if name in listed and topic["type"] not in MEDIA and not personal(name):
            def heard(message, name=name):
                spoke.setdefault(name, set()).update(message if isinstance(message, dict) else ())

            subscriptions.append(client.subscribe(name, heard))
    time.sleep(seconds)
    for subscription in subscriptions:
        subscription.close()
    undocumented = {}
    for name, keys in spoke.items():
        documented = {field["name"] for field in topics[name]["fields"]}
        extra = sorted(keys - documented) if documented else []
        if extra:
            undocumented[name] = extra
    groups: dict[str, dict[str, int]] = {}
    for name, topic in topics.items():
        row = groups.setdefault(topic["group"], {"topics": 0, "listed": 0, "spoke": 0, "as_documented": 0})
        row["topics"] += 1
        row["listed"] += name in listed
        row["spoke"] += name in spoke
        row["as_documented"] += name in spoke and name not in undocumented
    served = set(client.services())
    # A subscriber alone makes a name appear in the list, typed "json": nothing shows anyone
    # writes it, so it is said apart and not as another type.
    untyped = {n for n, t in topics.items() if listed.get(n) == "json" != t["type"] and n not in spoke}
    return {
        "groups": groups,
        "not_listened": sum(name in listed and (personal(name) or topics[name]["type"] in MEDIA) for name in topics),
        "missing_topics": sorted(set(topics) - set(listed)),
        "other_type": sorted(f"{n}: {listed[n]}, not {t['type']}" for n, t in topics.items()
                             if n in listed and n not in untyped and listed[n] != t["type"]),
        "untyped_and_silent": sorted(untyped),
        "undocumented_fields": undocumented,
        "services": {"in_reference": len(catalog()["services"]),
                     "listed": len(served & set(catalog()["services"])),
                     "missing": sorted(set(catalog()["services"]) - served)},
    }


def lines(found: dict) -> list[str]:
    said = [f"{'group':<22}{'topics':>7}{'listed':>8}{'spoke':>7}{'as documented':>15}"]
    total = {"topics": 0, "listed": 0, "spoke": 0, "as_documented": 0}
    for group, row in sorted(found["groups"].items()):
        said.append(f"{group:<22}{row['topics']:>7}{row['listed']:>8}{row['spoke']:>7}{row['as_documented']:>15}")
        for key in total:
            total[key] += row[key]
    said.append(f"{'all':<22}{total['topics']:>7}{total['listed']:>8}{total['spoke']:>7}{total['as_documented']:>15}")
    services = found["services"]
    said.append(f"services listed: {services['listed']} of {services['in_reference']}")
    said.append(f"listed but not listened to (sound, pictures, people): {found['not_listened']}")
    for title, key in (("missing topics", "missing_topics"), ("another type", "other_type")):
        if found[key]:
            said.append(f"{title}: {', '.join(found[key])}")
    if found["untyped_and_silent"]:
        said.append(f"listed with no type and not heard, so perhaps nobody writes them "
                    f"({len(found['untyped_and_silent'])}): {', '.join(found['untyped_and_silent'])}")
    if services["missing"]:
        said.append(f"missing services: {', '.join(services['missing'])}")
    for name, extra in sorted(found["undocumented_fields"].items()):
        said.append(f"fields the reference lacks, {name}: {', '.join(extra)}")
    return said


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("address", help="host or host:port of the robot's bridge")
    parser.add_argument("--seconds", type=float, default=5.0, help="how long to listen")
    arguments = parser.parse_args(argv)
    try:
        client = pai.connect(arguments.address)
    except pai.LampError as error:
        print(f"coverage: {error}", file=sys.stderr)
        return 1
    with client:
        print("\n".join(lines(look(client, arguments.seconds))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
