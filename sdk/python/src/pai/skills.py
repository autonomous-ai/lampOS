"""Skills on the robot, from a folder on your laptop: check one, push it, list them, remove one.

    from pai import skills
    skills.check_skill("pep-talk")   # {"ok": True, "said": "pep-talk 1.0.0: ready to push. ..."}
    skills.push_skill("pep-talk")    # {"name": "pep-talk", "version": "1.0.0", "on": True, ...}
    skills.list_skills()             # [{"name": "pep-talk", "tool": "pep_talk", "on": True, ...}]
    skills.remove_skill("pep-talk")  # "removed pep-talk: ..."

A skill is a folder named as the skill, with its skill.toml (what it does, and what it may use)
and SKILL.md (when the voice's model calls it) at its top, beside what they use. Pushed, it runs
on the robot on its own, as the robot's own skills do: the voice's model may call its function in a
conversation. It stays when the kit goes off, and it never replaces a core skill, one from the
Store or one made on the robot. The robot accepts these calls by default on its own network.
Turning off Connect SDK in the app stops new requests.
"""

from __future__ import annotations

import base64
import errno
import os
import re
import stat
from pathlib import Path
from typing import Any

from . import client
from .errors import ServiceError

__all__ = ["check_skill", "list_skills", "push_skill", "remove_skill", "skill_files"]

# A skill as the robot takes one from the kit (sdk/bridge/src/skills.rs): named as its
# folder, 1 to 64 of a-z, 0-9 and -; 512 files and 1 MiB in all at most; skill.toml and SKILL.md
# at its top.
_SKILL_NAME = re.compile(r"[a-z0-9-]{1,64}")
_MOST_FILES = 512
_MOST_BYTES = 1024 * 1024
_NEEDED = ("skill.toml", "SKILL.md")
_A_SKILL = "a skill is a folder holding skill.toml and SKILL.md"
# What each skills/* call says on the simulated robot (pai sim), which runs none.
NOT_ON_THE_SIMULATED_LAMP = (
    "the simulated robot doesn't run Physical Skills: push them to a robot, as pai skill push FOLDER --robot NAME"
)


def skill_files(path: str | os.PathLike[str]) -> tuple[str, dict[str, str], int]:
    """A skill folder's files as the robot takes them: its name (the folder's), its files ({path
    in the folder, with /: base64}) and their size in bytes.

    Every plain file in the folder and the folders in it, but hidden ones (a name that starts
    with .) and __pycache__ folders. ValueError for what the robot would not take: a path that is
    no folder, a name that is no skill's, a link anywhere in it, no skill.toml or SKILL.md at its
    top, more than 512 files or 1 MiB in all. Each file is read once, into what is sent, and the
    1 MiB holds on the bytes read.
    """
    root = Path(path)
    if not root.is_dir():
        shown = str(path)
        raise ValueError(f"{shown!r} is not a folder: {_A_SKILL}" if root.exists() else f"no folder {shown!r}: {_A_SKILL}")
    name = Path(os.path.abspath(root)).name
    if not _SKILL_NAME.fullmatch(name):
        raise ValueError(f"a skill's name is the folder's, 1 to 64 of a-z, 0-9 and -, not {name!r}")
    files: dict[str, str] = {}
    size = 0
    for inside, file in _plain_files(root, name):
        data = _read_plain(file, inside, _MOST_BYTES - size)
        if data is None:  # since it was found, something other than a plain file took its place
            continue
        size += len(data)
        files[inside] = base64.b64encode(data).decode("ascii")
    for needed in _NEEDED:
        if needed not in files:
            raise ValueError(f"a skill's folder holds skill.toml and SKILL.md at its top: {name} has no {needed}")
    return name, files, size


def check_skill(
    path: str | os.PathLike[str], *, timeout: float | None = 60.0, lamp: client.Lamp | None = None
) -> dict[str, Any]:
    """Check a skill folder on the robot as a push would check it, putting nothing on the robot,
    and return the robot's answer as it is: {"ok": True, "said": ...} when it is ready to push
    (what it may use, and its function), or {"ok": False, "error": ...} saying why not.

    The folder is read once (skill_files), and checked by the robot's own skills against the
    skills it has. ``timeout`` is how long the robot's answer may take, from when the files have
    gone out. ``lamp`` is a connection, or None for the default one. It needs the kit on the
    lamp.
    """
    name, files, _ = skill_files(path)
    return _send(_connection(lamp), "skills/check", {"name": name, "files": files}, timeout, upload=True)


def push_skill(
    path: str | os.PathLike[str], *, timeout: float | None = 60.0, lamp: client.Lamp | None = None
) -> dict[str, Any]:
    """Put a skill folder on the robot, checked first as check_skill() checks it, and return what
    the robot made of it: {"name", "version", "sha256", "on", "held", "asks", "shown"}: "on"
    whether it runs, "held" what holds it off (or None), "shown" what it does in plain words,
    such as "moves the robot's body".

    It then runs on the robot on its own, as the robot's own skills do: the voice's model may call
    its function in a conversation. It stays when the kit goes off, and it never replaces
    a core skill, one from the Store or one made on the robot. ServiceError says why the robot
    refused it. ``timeout`` and ``lamp`` as for check_skill(); it needs the kit on the robot.
    """
    name, files, _ = skill_files(path)
    answer = _send(_connection(lamp), "skills/push", {"name": name, "files": files}, timeout, upload=True)
    return _part(answer, "skills/push", "skill", dict)


def list_skills(*, timeout: float | None = 30.0, lamp: client.Lamp | None = None) -> list[dict[str, Any]]:
    """The skills pushed from the kit on the robot, each {"name", "version", "tool" (its function),
    "sha256", "on", "loads", "pushed_at", "pushed_at_unix_ms"}; never the robot's own. ServiceError
    when the robot says no. It needs the kit on the robot."""
    answer = _send(_connection(lamp), "skills/list", {}, timeout)
    return _part(answer, "skills/list", "skills", list)


def remove_skill(name: str, *, timeout: float | None = 30.0, lamp: client.Lamp | None = None) -> str:
    """Take a skill pushed from the kit off the robot, and return the robot's words on it: "removed
    pep-talk: a running pai-skills lets it go within 2 s". Only a skill the kit pushed: never a
    core skill, one from the Store or one made on the robot. ValueError for a name that is no
    skill's, before anything is sent; ServiceError says why the robot refused. It needs the kit on
    the robot."""
    _check_name(name)
    answer = _send(_connection(lamp), "skills/remove", {"name": name}, timeout)
    return _part(answer, "skills/remove", "said", str)


# Helpers, pai skill's too.


def _check_name(name: Any) -> None:
    if not isinstance(name, str) or not _SKILL_NAME.fullmatch(name):
        raise ValueError(f"a skill's name is 1 to 64 of a-z, 0-9 and -, not {name!r}")


def _plain_files(root: Path, name: str) -> list[tuple[str, Path]]:
    """The folder's plain files, sorted, by their paths in it (with /): never into a hidden
    folder or a __pycache__ one. ValueError for a link, or for more than 512 files."""
    found: list[tuple[str, Path]] = []
    folders: list[tuple[Path, str]] = [(root, "")]
    while folders:
        folder, prefix = folders.pop()
        with os.scandir(folder) as listed:
            entries = sorted(listed, key=lambda entry: entry.name)
        for entry in entries:
            if entry.name.startswith("."):
                continue
            inside = prefix + entry.name
            if entry.is_symlink():
                raise ValueError(f"a skill is plain files: {inside} is a link")
            if entry.is_dir(follow_symlinks=False):
                if entry.name != "__pycache__":
                    folders.append((Path(entry.path), inside + "/"))
            elif entry.is_file(follow_symlinks=False):  # a pipe or a socket is no file of a skill
                found.append((inside, Path(entry.path)))
                if len(found) > _MOST_FILES:
                    raise ValueError(f"a skill is {_MOST_FILES} files at most: {name} has more")
    return sorted(found)


def _read_plain(file: Path, inside: str, room: int) -> bytes | None:
    """A plain file's bytes, read once, at most ``room`` of them: ValueError past that, and for a
    link. None for what isn't a plain file now. Opened without waiting for a pipe's writer, then
    checked by what was opened."""
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0)
    try:
        descriptor = os.open(file, flags)
    except OSError as error:
        if error.errno == errno.ELOOP:  # a link, opened without following it
            raise ValueError(f"a skill is plain files: {inside} is a link") from None
        raise
    with open(descriptor, "rb") as opened:
        if not stat.S_ISREG(os.fstat(opened.fileno()).st_mode):
            return None
        data = opened.read(room + 1)
    if len(data) > room:
        raise ValueError(f"the skill is over 1 MiB ({_MOST_BYTES:,} bytes) in all: 1 MiB at most")
    return data


def _connection(lamp: client.Lamp | None) -> client.Lamp:
    if lamp is not None:
        return lamp
    from . import _the_lamp  # the module's default connection; imported here, as lamp imports this

    return _the_lamp()


def _send(
    lamp: client.Lamp, service: str, request: dict[str, Any], timeout: float | None, *, upload: bool = False
) -> dict[str, Any]:
    """One of the skills/* calls, and the bridge's answer: {"ok": true, ...}, or {"ok": false,
    "error"} when the robot says no. ServiceError for any other answer. With ``upload`` (a skill's
    files), ``timeout`` counts from when the request has gone out, as deploy's does. On the
    simulated robot, which has no skills/*, ServiceError says it runs none, and where they go (a
    dry run, 3 Dec: pai skill ls there was told "no service 'skills/list'... did you mean
    'apps/list'?")."""
    if lamp.server_info.get("name") == client.SIMULATED_BRIDGE and service not in lamp._service_of:
        raise ServiceError(NOT_ON_THE_SIMULATED_LAMP)
    answer = lamp._ask(service, request, timeout, upload=upload)
    if not isinstance(answer, dict) or not isinstance(answer.get("ok"), bool):
        raise ServiceError(f"{service} answered with something other than ok: {answer!r}")
    return answer


def _why(answer: dict[str, Any], service: str) -> str:
    """Why the robot said no, in its words."""
    error = answer.get("error")
    return error if isinstance(error, str) and error.strip() else f"{service} failed: no reason given"


def _part(answer: dict[str, Any], service: str, key: str, kind: type) -> Any:
    """The answer's ``key``, of ``kind``; ServiceError saying why when the robot said no."""
    if not answer["ok"]:
        raise ServiceError(_why(answer, service))
    part = answer.get(key)
    if not isinstance(part, kind):
        raise ServiceError(f"{service} answered with no {key}: {answer!r}")
    return part
