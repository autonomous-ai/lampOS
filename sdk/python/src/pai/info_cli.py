"""`pai info <name>`: what the reference says of one topic or service (catalog.json), with no robot."""

from __future__ import annotations

import argparse
import difflib
from collections.abc import Callable
from typing import Any

from ._catalog import catalog
from ._compat import current
from ._version import DISTRIBUTION, __version__


def add(command: Callable[[str, Callable[[argparse.Namespace], int], str], argparse.ArgumentParser]) -> None:
    """Add `pai info` to pai: ``command`` is pai's own maker of a command."""
    info = command("info", _info, "what a topic or a service is: its type, fields and an example (no robot needed)")
    info.add_argument("name", help="its whole name, such as body/joint_states or voice/say")


def _info(args: argparse.Namespace) -> int:
    from .cli import FAILED, OK, _fail, _print_json

    name = current(args.name.strip("/"))
    topics, services = catalog()["topics"], catalog()["services"]
    if name in topics:
        kind, entry, lines = "topic", topics[name], _topic(name, topics[name])
    elif name in services:
        kind, entry, lines = "service", services[name], _service(name, services[name])
    else:
        close = difflib.get_close_matches(name, [*topics, *services], n=3)
        return _fail(
            FAILED,
            f"no topic or service named {name} in the reference of {DISTRIBUTION} {__version__}"
            + (f"; did you mean {', '.join(close)}?" if close else "; pai ls lists what your robot has"),
            args.json,
        )
    if args.json:
        _print_json({kind: name, **entry})
    else:
        print("\n".join(lines))
    return OK


def _topic(name: str, entry: dict[str, Any]) -> list[str]:
    lines = [f"{name}: a topic ({entry['group']}), {entry['type']}, {entry['kind']}", entry["summary"]]
    lines += _fields("fields", entry["fields"])
    if entry["example"] is not None:
        lines += _value("example", entry["example"])
    return lines


def _service(name: str, entry: dict[str, Any]) -> list[str]:
    lines = [f"{name}: a service", entry["summary"]]
    if "refused" in entry:
        lines.append(f"refused: {entry['refused']}")
    lines += _fields("request", entry["request"])
    lines.append(f"response: {entry['response']}")
    lines += _value("example request", entry["example"]["request"])
    if entry["example"]["response"] is not None:
        lines += _value("example response", entry["example"]["response"])
    return lines


def _fields(title: str, fields: list[dict[str, str]]) -> list[str]:
    lines = [f"{title}:"] if fields else [f"{title}: no fields"]
    for field in fields:
        # "—" is the reference's blank: no unit, or nothing said of the field.
        about = ", ".join(field[key] for key in ("type", "unit") if field.get(key, "—") != "—")
        meaning = field["meaning"] if field["meaning"] != "—" else ""
        lines.append(f"  {field['name']} ({about})" + (f": {meaning}" if meaning else ""))
    return lines


def _value(title: str, value: Any) -> list[str]:
    from .cli import _readable

    return [f"{title}:", _readable(value, "  ", whole=True)]
