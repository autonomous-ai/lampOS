"""lm skill: skills on the lamp, from a folder (the library's lamp.skills).

    lm skill check pep-talk      check a skill folder on the lamp as a push would; nothing goes on it
    lm skill push pep-talk       put it on the lamp, where it runs on its own
    lm skill ls                  the skills pushed from the kit on this lamp
    lm skill rm pep-talk         take one off the lamp

They need the kit on the lamp. A pushed skill stays when the kit goes off. Plain
lines by default; --json gives the bridge's answer as it is (lm skill ls: the list).

lm's own helpers are imported in each function, never at the top: lm imports this module.
"""

from __future__ import annotations

import argparse
from collections.abc import Callable
from typing import Any

from . import skills

Run = Callable[[argparse.Namespace], int]


def add(command: Callable[[str, Run, str], argparse.ArgumentParser], common: argparse.ArgumentParser) -> None:
    """Add `lm skill` and its verbs to lm: ``command`` is lm's own maker of a command, and
    ``common`` gives each verb --lamp and --json, as every command has them."""
    from .cli import _seconds

    skill = command("skill", _which, "skills on the lamp, from a folder: check, push, ls and rm")
    verbs = skill.add_subparsers(dest="verb", required=True, metavar="verb")

    def verb(name: str, run: Run, text: str) -> argparse.ArgumentParser:
        sub = verbs.add_parser(name, parents=[common], help=text, description=text)
        sub.set_defaults(run=run)
        return sub

    folder = "the skill's folder, named as the skill, with skill.toml and SKILL.md at its top"
    within = "seconds the lamp's answer may take, once the files have gone out (default 60)"
    check = verb("check", _check, "check a skill folder on the lamp as a push would; nothing goes on the lamp")
    check.add_argument("folder", help=folder)
    check.add_argument("--timeout", type=_seconds, default=60.0, help=within)
    push = verb("push", _push, "put a skill folder on the lamp, where it runs on its own, and stays when the kit goes off")
    push.add_argument("folder", help=folder)
    push.add_argument("--timeout", type=_seconds, default=60.0, help=within)
    from .cli import _lamp_argument

    _lamp_argument(verb("ls", _ls, "the skills pushed from the kit on this lamp, and whether each is on"))
    rm = verb("rm", _rm, "take a skill pushed from the kit off the lamp")
    rm.add_argument("name", help="the skill's name, as lm skill ls shows it")


def _which(args: argparse.Namespace) -> int:
    from .cli import _Usage

    raise _Usage("lm skill check FOLDER, lm skill push FOLDER, lm skill ls, or lm skill rm NAME")


def _read(folder: str) -> tuple[str, dict[str, str]]:
    """A skill folder's name and files, read once, here, before anything connects: what is
    checked is what is sent. What the lamp would not take is usage (exit 2)."""
    from .cli import _Usage

    try:
        name, files, _ = skills.skill_files(folder)
    except (OSError, ValueError) as error:
        raise _Usage(str(error)) from None
    return name, files


def _check(args: argparse.Namespace) -> int:
    from . import cli

    name, files = _read(args.folder)
    with cli._connect(args) as lamp:
        answer = skills._send(lamp, "skills/check", {"name": name, "files": files}, args.timeout, upload=True)
    if not answer["ok"]:  # not ready to push: the lamp's words on why
        return cli._fail(cli.FAILED, skills._why(answer, "skills/check"), args.json)
    said = answer.get("said")
    cli._print_json(answer) if args.json else print(said if isinstance(said, str) and said else f"{name}: ready to push")
    return cli.OK


def _push(args: argparse.Namespace) -> int:
    from . import cli

    name, files = _read(args.folder)
    with cli._connect(args) as lamp:
        answer = skills._send(lamp, "skills/push", {"name": name, "files": files}, args.timeout, upload=True)
    skill = skills._part(answer, "skills/push", "skill", dict)  # refused: ServiceError, said as lm says a failed call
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
    return cli.OK


def _ls(args: argparse.Namespace) -> int:
    from . import cli

    with cli._connect(args) as lamp:
        found = skills.list_skills(lamp=lamp)
    if args.json:
        cli._print_json(found)
        return cli.OK
    if not found:
        print("no skills pushed from a laptop on this lamp (its own skills aren't listed here): lm skill push puts one there")
        return cli.OK
    now = cli._now()  # pushed_at_unix_ms is by the lamp's clock: close to this one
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
    # One the lamp does not load now (another skill took its function first, say): why, in
    # the lamp's words, under the table.
    for each in found:
        loads = each.get("loads") if isinstance(each, dict) else None
        if isinstance(loads, str) and loads:
            print(f"{cli._cell(each.get('name'))}: not loaded: {loads}")
    print("these are the skills pushed from a laptop: the lamp's own aren't listed here")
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
