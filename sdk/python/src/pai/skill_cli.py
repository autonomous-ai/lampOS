"""pai skill: skills on the robot, from a folder (the library's pai.skills).

    pai skill check pep-talk      check a skill folder on the robot as a push would; nothing goes on it
    pai skill push pep-talk       put it on the robot, where it runs on its own
    pai skill ls                  the skills pushed from the kit on this robot
    pai skill rm pep-talk         take one off the robot

They need the kit on the robot. A pushed skill stays when the kit goes off. Plain
lines by default; --json gives the bridge's answer as it is (pai skill ls: the list).

pai's own helpers are imported in each function, never at the top: pai imports this module.
"""

from __future__ import annotations

import argparse
import base64
import time
from collections.abc import Callable
from typing import Any

from . import skills
from .errors import LampError

Run = Callable[[argparse.Namespace], int]


def add(command: Callable[[str, Run, str], argparse.ArgumentParser], common: argparse.ArgumentParser) -> None:
    """Add `pai skill` and its verbs to pai: ``command`` is pai's own maker of a command, and
    ``common`` gives each verb --robot and --json, as every command has them."""
    from .cli import _seconds

    skill = command("skill", _which, "skills on the robot, from a folder: check, push, ls and rm")
    verbs = skill.add_subparsers(dest="verb", required=True, metavar="verb")

    def verb(name: str, run: Run, text: str) -> argparse.ArgumentParser:
        sub = verbs.add_parser(name, parents=[common], help=text, description=text)
        sub.set_defaults(run=run)
        return sub

    folder = "the skill's folder, named as the skill, with skill.toml and SKILL.md at its top"
    within = "seconds the robot's answer may take, once the files have gone out (default 60)"
    check = verb("check", _check, "check a skill folder on the robot as a push would; nothing goes on the robot")
    check.add_argument("folders", nargs="+", metavar="folder", help=folder + "; several with --offline")
    check.add_argument("--offline", action="store_true", help="check against the skill format here, with no robot")
    check.add_argument("--timeout", type=_seconds, default=60.0, help=within)
    push = verb("push", _push, "put a skill folder on the robot, where it runs on its own, and stays when the kit goes off")
    push.add_argument("folder", help=folder)
    push.add_argument("lamp", nargs="?", help="a paired robot's id: push over its control door instead of the kit")
    push.add_argument("--timeout", type=_seconds, default=60.0, help=within)
    from .cli import _robot_argument

    _robot_argument(verb("ls", _ls, "the skills pushed from the kit on this robot, and whether each is on"))
    from .door.cli import add_skill_verbs

    add_skill_verbs(verb)
    rm = verb("rm", _rm, "take a skill pushed from the kit off the robot")
    rm.add_argument("name", help="the skill's name, as pai skill ls shows it")


def _which(args: argparse.Namespace) -> int:
    from .cli import _Usage

    raise _Usage("pai skill check FOLDER, push FOLDER, ls, rm NAME, or on a paired robot list and remove NAME")


def _read(folder: str) -> tuple[str, dict[str, str]]:
    """A skill folder's name and files, read once, here, before anything connects: what is
    checked is what is sent. What the robot would not take is usage (exit 2)."""
    from .cli import _Usage

    try:
        name, files, _ = skills.skill_files(folder)
    except (OSError, ValueError) as error:
        raise _Usage(str(error)) from None
    return name, files


def _check(args: argparse.Namespace) -> int:
    from . import cli

    if args.offline:
        from .door.cli import check_offline

        return check_offline(args)
    if len(args.folders) > 1:
        raise cli._Usage("the robot checks one folder at a time: name one, or add --offline")
    name, files = _read(args.folders[0])
    with cli._connect(args) as lamp:
        answer = skills._send(lamp, "skills/check", {"name": name, "files": files}, args.timeout, upload=True)
    if not answer["ok"]:  # not ready to push: the robot's words on why
        return cli._fail(cli.FAILED, skills._why(answer, "skills/check"), args.json)
    said = answer.get("said")
    cli._print_json(answer) if args.json else print(said if isinstance(said, str) and said else f"{name}: ready to push")
    return cli.OK


def _loading_hint(lamp: Any, files: dict[str, str], deadline: float) -> str:
    """A push acknowledges storage before the service reloads. Only poll the read-only list."""
    try:
        import tomllib
    except ImportError:  # Python 3.10
        import tomli as tomllib
    try:
        tool = tomllib.loads(base64.b64decode(files["skill.toml"]).decode()).get("tool")
    except (KeyError, ValueError):
        return ""
    if not isinstance(tool, str) or not tool:
        return ""
    try:
        if "skills/tools" in lamp.services():
            while (remaining := deadline - time.monotonic()) > 0:
                reply = lamp.call("skills/tools", timeout=remaining)
                tools = reply.get("tools") if isinstance(reply, dict) else None
                if not isinstance(tools, list):
                    break
                if any(isinstance(item, dict) and item.get("name") == tool for item in tools):
                    return ""
                time.sleep(min(0.25, max(0, deadline - time.monotonic())))
    except LampError:
        pass  # A failed readiness check must not imply the write failed.
    return f"Before calling {tool}, wait for it to appear in pai call skills/tools."


def _push(args: argparse.Namespace) -> int:
    from . import cli
    from .door import cli as door_cli

    if door_cli.paired_here(args):
        return door_cli.skill_push(args)
    name, files = _read(args.folder)
    with cli._connect(args) as lamp:
        deadline = time.monotonic() + min(args.timeout, 5.0)
        answer = skills._send(lamp, "skills/push", {"name": name, "files": files}, args.timeout, upload=True)
        skill = skills._part(answer, "skills/push", "skill", dict)
        hint = answer.get("said")
        if not hint and skill.get("on") is True:
            hint = _loading_hint(lamp, files, deadline)
    if args.json:
        cli._print_json(answer)
        return cli.OK
    held = skill.get("held")
    state = "on" if skill.get("on") is True else f"off: {held}" if isinstance(held, str) and held else "off"
    named = " ".join(cli._cell(part) for part in (skill.get("name") or name, skill.get("version")) if part)
    print(f"pushed {named} ({state})")
    shown = skill.get("shown")
    shown = [each for each in shown if isinstance(each, str) and each] if isinstance(shown, list) else []
    if shown:
        print("  it " + "; ".join(shown))
    if hint:
        print("  " + cli._cell(hint))
    return cli.OK


def _ls(args: argparse.Namespace) -> int:
    from . import cli

    with cli._connect(args) as lamp:
        found = skills.list_skills(lamp=lamp)
    if args.json:
        cli._print_json(found)
        return cli.OK
    if not found:
        print("no skills pushed from a laptop on this robot (its own skills aren't listed here): pai skill push puts one there")
        return cli.OK
    now = cli._now()  # pushed_at_unix_ms is by the robot's clock: close to this one
    columns = ("name", "version", "on", "function", "pushed")
    rows = [
        [
            cli._cell(each.get("name")),
            cli._cell(each.get("version")),
            "yes" if each.get("on") is True else "no",
            cli._cell(each.get("tool")),
            _pushed(each, now),
        ]
        for each in found
        if isinstance(each, dict)
    ]
    widths = [max([len(column), *(len(row[at]) for row in rows)]) for at, column in enumerate(columns)]
    for row in [list(columns), *rows]:
        print("  ".join(cell.ljust(width) for cell, width in zip(row, widths)).rstrip())
    # One the robot does not load now (another skill took its function first, say): why, in
    # the robot's words, under the table.
    for each in found:
        loads = each.get("loads") if isinstance(each, dict) else None
        if isinstance(loads, str) and loads:
            print(f"{cli._cell(each.get('name'))}: not loaded: {loads}")
    print("these are the skills pushed from a laptop: the robot's own aren't listed here")
    return cli.OK


def _pushed(skill: dict[str, Any], now: float) -> str:
    """When a skill was pushed, as a person says it: 3 min ago."""
    from . import cli

    at = skill.get("pushed_at_unix_ms")
    if isinstance(at, (int, float)) and not isinstance(at, bool):
        return f"{cli._ago(now - at / 1000)} ago"
    return cli._cell(skill.get("pushed_at"))


def _rm(args: argparse.Namespace) -> int:
    from . import cli

    skills._check_name(args.name)  # ValueError: usage (exit 2), before anything connects
    with cli._connect(args) as lamp:
        answer = skills._send(lamp, "skills/remove", {"name": args.name}, 30.0)
    if not answer["ok"]:
        return cli._fail(cli.FAILED, skills._why(answer, "skills/remove"), args.json)
    cli._print_json(answer) if args.json else print(f"removed {args.name}")
    return cli.OK
