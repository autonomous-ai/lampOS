"""`lamp skill check FOLDER`: a skill folder against the public skill format,
1 or 2 (docs/skill-format.md), before it goes to a lamp or the Store.

It checks what can be checked off the lamp: the folder's files, SKILL.md's
front matter, skill.toml's shape against the package's copy of
docs/skill-format.schema.json, and the bounds of its moves and sounds. The
rules between keys (a trigger or a tool, permissions that cover every read
and call) are the lamp's own load check, which this doesn't repeat; a
folder that passes here can still be refused there.
"""

from __future__ import annotations

import json
import os
import re
import stat
import sys
import wave
from dataclasses import dataclass, field
from functools import lru_cache
from importlib import resources
from pathlib import Path
from typing import Any

from .moves import MOVE_FASTEST, MOVE_LASTS_MS, MOVE_STEP_MS, SKILL_FARTHEST

if sys.version_info >= (3, 11):
    import tomllib
else:  # pragma: no cover - Python 3.10
    import tomli as tomllib

NAME = re.compile(r"^[a-z0-9-]{1,64}$")
# A script is refused, found by its suffix, its executable bit or a `#!` line, except in `scripts/` of a skill
# whose `do.task` hands one to the lamp's agent (format 2; docs/skills.md, "A skill's task").
SCRIPTS = {".py", ".sh", ".js", ".mjs", ".ts", ".rb", ".pl", ".lua", ".exe", ".bin"}
# The files the lamp reads, never through a link (`O_NOFOLLOW`, lamp-skills).
READ_ON_THE_LAMP = ("SKILL.md", "skill.toml", "moves", "sounds", "lights", "shows")
# A `do.task`, as lamp-skills holds it (crates/skills task.rs: `MOST_TASK_BYTES`, `run_ok`, `grants_of`;
# lamp_voice::skill_task_yes::GRANTS and NEVER).
TASK_SCRIPTS = "scripts"
TASK_MOST_BYTES = 500
TASK_GRANTS = ("body", "light", "speak", "look", "hear", "sound", "air", "device", "camera", "microphone", "notes", "speech", "volume")
# A linked service's grants (`gmail-read`, `github-write`): a Store or made skill's task may name them with
# `LAMP_AGENT_SERVICES=on` (lamp_voice::made_skill SERVICE_GRANT_CODES, service_grant); a push from a computer is
# always refused for one (package.rs, #6432), by `asks_beyond`. The check itself only warns: the folder is a valid
# skill, only not one a computer may push.
SERVICE_CODES = (
    "gmail", "google_calendar", "google_drive", "figma", "github", "linear", "asana",
    "ahrefs", "facebook", "slack", "mondaydotcom", "hubspot", "amplitude", "notion",
)
SOUND_MOST_S = 3.0
SOUND_RATE = 24_000
# A move, as lamp-body's `moves::check` holds it (crates/body/src/moves.rs).
MOVE_MOST_BYTES = 256 * 1024
MOVE_NAME = re.compile(r"^[a-z0-9_-]{1,32}$")
# The body's own clips besides the protocol's gestures (clips.rs, idle.rs).
BODY_OWN = ("idle", "scanning", "called", "dip", "look_up", "settle", "tilt_left", "tilt_right", "two")


@dataclass
class Report:
    """What the check found: `errors` refuse the folder, `warnings` don't."""

    folder: Path
    errors: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    # The format skill.toml says, or 1 when it names none.
    format: int = 1

    @property
    def ok(self) -> bool:
        return not self.errors


@lru_cache(maxsize=1)
def format_schema() -> dict[str, Any]:
    text = resources.files("lampos").joinpath("skill-format.schema.json").read_text("utf-8")
    return json.loads(text)


def _read(folder: Path, name: str, report: Report) -> str | None:
    """A file the lamp reads, as its text, or None with the reason kept: a
    file that can't be read is the folder's error, never a raise."""
    path = folder / name
    if path.is_symlink():
        report.errors.append(f"{name}: a link; the lamp never reads through one")
        return None
    if not path.exists():
        report.errors.append(f"{name}: missing")
        return None
    if not path.is_file():
        report.errors.append(f"{name}: not a file")
        return None
    try:
        data = path.read_bytes()
    except OSError as error:
        report.errors.append(f"{name}: can't be read: {error.strerror or error}")
        return None
    if data.startswith(b"\xef\xbb\xbf"):
        report.errors.append(f"{name}: starts with a byte-order mark; the lamp reads plain UTF-8")
        return None
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        report.errors.append(f"{name}: not UTF-8 text (saved as UTF-16, say)")
        return None


def _front_matter(text: str) -> tuple[dict[str, str], str | None]:
    """The lamp's own reading (lamp-skills' `front_matter`): exactly `---\n`
    first, the body up to the next `\n---`, and a key at a line's start
    followed at once by `:`, its value trimmed and taken as it is, quotes
    and all."""
    if not text.startswith("---\n") or "\n---" not in text[4:]:
        return {}, "SKILL.md: begins with front matter between two --- lines, the first exactly ---"
    body = text[4:].split("\n---", 1)[0]
    keys: dict[str, str] = {}
    for key in ("name", "description"):
        for line in body.split("\n"):
            line = line.removesuffix("\r")
            if line.startswith(key) and line[len(key) :].startswith(":"):
                # The first such line is the key's, empty or not, as the
                # lamp's `find_map` takes it.
                value = line[len(key) + 1 :].strip()
                if value:
                    keys[key] = value
                break
    return keys, None


def _skill_md(folder: Path, report: Report) -> None:
    text = _read(folder, "SKILL.md", report)
    if text is None:
        return
    keys, wrong = _front_matter(text)
    if wrong:
        report.errors.append(wrong)
        return
    name, description = keys.get("name", ""), keys.get("description", "")
    if not name:
        report.errors.append("SKILL.md: the front matter has no name (a line `name: ...`)")
    elif not NAME.match(name):
        report.errors.append("SKILL.md: name must be 1 to 64 characters of a-z, 0-9 and -")
    elif name != folder.name:
        report.errors.append(f"SKILL.md: name {name!r} isn't the folder's name {folder.name!r}")
    if not description:
        report.errors.append("SKILL.md: the front matter has no description (a line `description: ...`)")


def _where(path: Any) -> str:
    return "".join(f"[{part}]" if isinstance(part, int) else f".{part}" for part in path).lstrip(".") or "(top)"


def _skill_toml(folder: Path, report: Report, shape_required: bool = True) -> dict[str, Any] | None:
    text = _read(folder, "skill.toml", report)
    if text is None:
        return None
    try:
        rules = tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        report.errors.append(f"skill.toml: not TOML: {error}")
        return None
    try:
        from jsonschema import Draft202012Validator
    except ImportError:
        if shape_required:
            report.errors.append("skill.toml: its shape needs jsonschema: pip install 'lampos[check]'")
        else:
            # A push without the check extra: the lamp checks the shape itself,
            # so this computer is never stricter than the lamp.
            report.warnings.append("skill.toml: its shape not checked here (pip install 'lampos[check]'); the lamp checks it")
        return rules
    validator = Draft202012Validator(format_schema())
    for error in sorted(validator.iter_errors(rules), key=lambda e: list(map(str, e.absolute_path))):
        unknown = _unknown_keys(error)
        if unknown and not error.absolute_path:
            report.errors.append(f"skill.toml: {unknown} isn't a key of format 1")
        elif unknown:
            report.errors.append(f"skill.toml: {_where(error.absolute_path)}: {unknown} isn't a key there")
        else:
            report.errors.append(f"skill.toml: {_where(error.absolute_path)}: {error.message}")
    return rules


def _unknown_keys(error: Any) -> str:
    """The keys an `additionalProperties: false` refused, as `[a], [b]`."""
    if error.validator != "additionalProperties" or not isinstance(error.instance, dict):
        return ""
    known = set(error.schema.get("properties", {}))
    patterns = [re.compile(p) for p in error.schema.get("patternProperties", {})]
    names = [k for k in error.instance if k not in known and not any(p.search(k) for p in patterns)]
    return ", ".join(f"[{name}]" for name in sorted(names))


def _is_script(path: Path) -> bool:
    if path.suffix.lower() in SCRIPTS:
        return True
    try:
        if path.stat().st_mode & (stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH):
            return True
        with path.open("rb") as file:
            return file.read(2) == b"#!"
    except OSError:
        return False


def _walk(folder: Path, report: Report, task_scripts: bool = False) -> None:
    """Every entry, links not followed: a link the lamp would read is an
    error, any other a warning; a script is refused, but under `scripts/`
    of a skill with a `do.task`."""
    for root, dirs, files in os.walk(folder, followlinks=False):
        for name in sorted(dirs + files):
            path = Path(root) / name
            where = path.relative_to(folder)
            if path.is_symlink():
                read = where.parts[0] in READ_ON_THE_LAMP
                line = f"{where}: a link; the lamp never reads through one"
                if read and str(where) not in ("SKILL.md", "skill.toml"):  # those two say it themselves
                    report.errors.append(line)
                elif not read:
                    report.warnings.append(f"{where}: a link; the lamp won't follow it, and the Store won't pack it")
            elif name in files and _is_script(path):
                if task_scripts and where.parts[0] == TASK_SCRIPTS and len(where.parts) > 1:
                    continue
                report.errors.append(f"{where}: a script; script skills are a later format")


def _move(path: Path, where: Path, report: Report) -> None:
    """One move, held as lamp-body's `moves::read` and `moves::check` hold it."""
    if path.is_symlink():
        return  # said by _walk
    if not path.is_file():
        report.errors.append(f"{where}: not a file")
        return
    try:
        if path.stat().st_size > MOVE_MOST_BYTES:
            report.errors.append(f"{where}: larger than 256 KiB")
            return
        move = json.loads(path.read_bytes().decode("utf-8"))
    except OSError as error:
        report.errors.append(f"{where}: can't be read: {error.strerror or error}")
        return
    except (ValueError, UnicodeDecodeError) as error:
        report.errors.append(f"{where}: not JSON: {error}")
        return
    if not isinstance(move, dict) or set(move) != {"name", "step_ms", "frames"}:
        report.errors.append(f"{where}: a move is JSON of exactly name, step_ms and frames")
        return
    name, step_ms, frames = move["name"], move["step_ms"], move["frames"]
    if not isinstance(name, str) or not MOVE_NAME.match(name):
        report.errors.append(f"{where}: name {name!r}: 1 to 32 of a-z, 0-9, - and _")
        return
    if name != path.stem:
        report.errors.append(f"{where}: its name {name!r} isn't {path.stem!r}")
    from . import schema

    if name in schema.gestures() or name in BODY_OWN:
        report.errors.append(f"{where}: {name!r} is one of the body's own gestures")
    if not isinstance(step_ms, int) or isinstance(step_ms, bool) or not MOVE_STEP_MS[0] <= step_ms <= MOVE_STEP_MS[1]:
        report.errors.append(f"{where}: step_ms {step_ms!r} is not from 40 to 1000")
        return
    if not isinstance(frames, list) or not all(
        isinstance(f, list) and len(f) == 5 and all(isinstance(c, int) and not isinstance(c, bool) for c in f)
        for f in frames
    ):
        report.errors.append(f"{where}: frames are lists of five whole counts")
        return
    lasts = max(len(frames) - 1, 0) * step_ms
    if not MOVE_LASTS_MS[0] <= lasts <= MOVE_LASTS_MS[1]:
        report.errors.append(f"{where}: it lasts {lasts} ms, not 1500 to 10000")
    if not frames or frames[0] != [0] * 5 or frames[-1] != [0] * 5:
        report.errors.append(f"{where}: it does not begin and end at nothing")
    step = step_ms / 1_000
    for at, (before, after) in enumerate(zip(frames, frames[1:]), start=1):
        for joint in range(5):
            if abs(after[joint]) > SKILL_FARTHEST[joint]:
                report.errors.append(
                    f"{where}: frame {at} takes joint {joint} {after[joint]} counts, farther than {SKILL_FARTHEST[joint]}"
                )
                return
            speed = abs(after[joint] - before[joint]) / step
            if speed > MOVE_FASTEST[joint] + 2 / step:
                report.errors.append(
                    f"{where}: frame {at} asks joint {joint} for {speed:.0f} counts a second, "
                    f"faster than {MOVE_FASTEST[joint]:.0f}"
                )
                return


def _referenced_moves(rules: object) -> set[str]:
    """The moves a skill's own rules play (`do.body.move`): the lamp loads
    these with the skill and refuses the skill if one fails."""
    found: set[str] = set()

    def walk(node: object) -> None:
        if isinstance(node, dict):
            for key, value in node.items():
                if key == "move" and isinstance(value, str):
                    found.add(value)
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(rules)
    return found


def _files(folder: Path, report: Report, referenced: frozenset[str] | set[str] = frozenset(), task_scripts: bool = False) -> None:
    _walk(folder, report, task_scripts)
    for path in sorted((folder / "moves").glob("*.json")):
        # lamp-body's `moves::load` passes over dot-names (a Mac's `._x.json`).
        if path.name.startswith("."):
            continue
        where = path.relative_to(folder)
        if path.stem in referenced:
            _move(path, where, report)
            continue
        # A recorded move for `play`, not played by the skill's own rules: the
        # lamp installs the skill and leaves a move it refuses out, and says
        # so (`push_skill`'s answer, `moves.left_out`), so here it is a
        # warning, never stricter than the lamp.
        scratch = Report(folder)
        _move(path, where, scratch)
        for error in scratch.errors:
            report.warnings.append(f"{error} (a recorded move for `play`: the lamp leaves it out and installs the skill all the same)")
    for path in sorted((folder / "sounds").glob("*")):
        where = path.relative_to(folder)
        if path.is_symlink():
            continue  # said by _walk
        if not path.is_file():
            report.errors.append(f"{where}: not a file")
            continue
        if path.suffix.lower() != ".wav":
            report.errors.append(f"{where}: sounds are .wav files")
            continue
        try:
            with wave.open(str(path), "rb") as sound:
                shape = (sound.getsampwidth(), sound.getnchannels(), sound.getframerate())
                seconds = sound.getnframes() / max(sound.getframerate(), 1)
        except (wave.Error, EOFError, OSError) as error:
            report.errors.append(f"{where}: not a WAV the lamp reads: {error}")
            continue
        if shape != (2, 1, SOUND_RATE):
            report.errors.append(f"{where}: must be 16-bit mono PCM at 24 kHz")
        if seconds > SOUND_MOST_S:
            report.errors.append(f"{where}: {seconds:.1f} s, longer than 3 s")


def _look_steps(value: Any, inside_do: bool = False) -> int:
    """How many steps ask `look = true`: a table in a `do` list, anywhere."""
    if isinstance(value, dict):
        own = 1 if inside_do and value.get("look") is True else 0
        return own + sum(_look_steps(v, key == "do") for key, v in value.items())
    if isinstance(value, list):
        return sum(_look_steps(item, inside_do) for item in value)
    return 0


def _permissions(rules: dict[str, Any], report: Report) -> None:
    """As lamp-skills reads them: `format` 1 or 2 (any other is refused),
    and the picture as `sees_picture` = camera, or format 1's look."""
    fmt = rules.get("format", 1)
    # The lamp reads `format` as a whole number (u32): 2.0 or true is refused.
    if not isinstance(fmt, int) or isinstance(fmt, bool) or fmt not in (1, 2):
        report.errors.append(f"skill.toml: format {fmt} is not one this lamp reads (1 or 2)")
        return
    report.format = fmt
    permissions = rules.get("permissions") if isinstance(rules.get("permissions"), dict) else {}
    camera, look = permissions.get("camera") is True, permissions.get("look") is True
    sees_picture = camera or (look and fmt != 2)
    if _look_steps(rules) and not sees_picture:
        report.errors.append(
            "skill.toml: a look = true step takes the camera's picture, which needs camera = true in [permissions]"
        )
    if fmt == 1 and look and not camera:
        # Format 1's `look = true` alone gives the picture (lamp-skills'
        # `sees_picture`); `camera` is that grant's own name, and format 1's
        # presence is the presence topics (docs/skill-format.md).
        report.warnings.append(
            "skill.toml: permissions.look = true alone gives the model the full picture, as format 1 reads it; "
            "ask camera = true for the picture; in format 1, presence is the topics"
        )


# A first-run line (#7814), as lamp_msgs::installed::say_ok and the Store hold it.
FIRST_RUN_MOST_CHARS = 140
FIRST_RUN_MARKUP = set('<>`*[]{}"“”\\()（）')


def first_run_errors(first_run: object) -> list[str]:
    """`first_run: {say, ask}`, either or both and no other key. `say`: plain text of 1 to 140 characters
    with no space at either end, one line (no control character), no markup or quotes, at most one
    question. `ask`: true or false; false marks an item that runs on its own, which says it is on and
    asks nothing (#9027). Each line is one refusal, in lamp_msgs::installed's words."""
    if not isinstance(first_run, dict) or not first_run or not set(first_run) <= {"say", "ask"}:
        return ["first_run: say, ask or both, and no other key"]
    if "ask" in first_run and not isinstance(first_run["ask"], bool):
        return ["first_run.ask: true or false"]
    if "say" not in first_run:
        return []
    say = first_run["say"]
    if not isinstance(say, str) or not 1 <= len(say) <= FIRST_RUN_MOST_CHARS or say.strip() != say:
        return [f"first_run.say: 1 to {FIRST_RUN_MOST_CHARS} characters of plain text, no space at either end"]
    # Rust's char::is_control: the C0 and C1 controls and DEL.
    if any(ord(c) < 32 or 127 <= ord(c) < 160 for c in say):
        return ["first_run.say: one line, no control characters"]
    found = next((c for c in say if c in FIRST_RUN_MARKUP), None)
    if found is not None:
        return [f"first_run.say: no markup or quotes (found {found!r})"]
    if sum(c in "?\uff1f" for c in say) > 1:
        return ["first_run.say: at most one question"]
    return []


def _first_run(rules: dict[str, Any], report: Report) -> None:
    """`[first_run] say`, as lamp-skills' load holds it."""
    if "first_run" in rules:
        report.errors.extend(f"skill.toml: [first_run] {why}" for why in first_run_errors(rules["first_run"]))


def _stop(rules: dict[str, Any], report: Report) -> None:
    """As lamp-skills holds `[stop] group` (#7401): only in a skill with no
    `[budget]`, whose group shares the stop already; its shape (lowercase
    letters, digits and hyphens) is the format schema's."""
    stop = rules.get("stop")
    if isinstance(stop, dict) and "group" in stop and "budget" in rules:
        report.errors.append("skill.toml: [stop] group is for a skill in no [budget] group: its group shares it already")
    if isinstance(stop, dict) and "apart" in stop:
        if "group" not in stop:
            report.errors.append("skill.toml: [stop] apart goes with [stop] group")
        apart = _duration_us(stop["apart"])
        if apart is not None and not 1_000_000 <= apart <= 3_600_000_000:
            report.errors.append("skill.toml: [stop] apart is 1s to 1h")
    if isinstance(stop, dict) and "per_day" in stop and "apart" not in stop:
        # A day's most for the `apart` group (#9053), its range the schema's.
        report.errors.append("skill.toml: [stop] per_day goes with [stop] apart")
    apart = rules.get("apart")
    if isinstance(apart, dict):
        # `[apart]` (#9053): a group's gap joined from outside its [stop].
        if "budget" in rules:
            report.errors.append("skill.toml: [apart] is for a skill in no [budget] group")
        if isinstance(stop, dict) and "apart" in stop:
            report.errors.append("skill.toml: [apart] or [stop] apart, not both")
        apart_us = _duration_us(apart.get("for"))
        if apart_us is not None and not 1_000_000 <= apart_us <= 3_600_000_000:
            report.errors.append("skill.toml: [apart] for is 1s to 1h")


_DURATION = re.compile(r"^([0-9]+)(ms|s|m|h)$")
_PER_UNIT_US = {"ms": 1_000, "s": 1_000_000, "m": 60_000_000, "h": 3_600_000_000}


def _duration_us(text: object) -> int | None:
    """A duration as lamp-skills reads it (`duration_us`), in microseconds;
    None when it is no duration (the format schema says why)."""
    if not isinstance(text, str):
        return None
    found = _DURATION.match(text)
    if not found:
        return None
    return int(found.group(1)) * _PER_UNIT_US[found.group(2)]


def is_service_grant(grant: object) -> bool:
    """A linked service's grant: `<code>-read` or `<code>-write` for a catalog code."""
    if not isinstance(grant, str):
        return False
    for suffix in ("-read", "-write"):
        if grant.endswith(suffix):
            return grant[: -len(suffix)] in SERVICE_CODES
    return False


def _task(folder: Path, rules: dict[str, Any], report: Report) -> bool:
    """A skill's `do.task` and its `grants`, held as lamp-skills holds them
    (lib.rs, task.rs): at most one task, alone in its `[[do]]` table, in an
    installable skill; `grants` only beside one, each a grant a script may
    hold, once; the task's words 1 to 500 bytes; its `run` a plain file in the
    skill's own `scripts/`. True when the skill has a task step."""
    steps = rules.get("do") if isinstance(rules.get("do"), list) else []
    # A `run` step (#8158) is a task too: its script run with no agent.
    tasks = [step for step in steps if isinstance(step, dict) and ("task" in step or "run" in step)]
    grants = rules.get("grants")
    if len(tasks) > 1:
        report.errors.append("skill.toml: do.task: a skill hands over one task, so it has one do.task step")
    if tasks and rules.get("kind", "installable") != "installable":
        report.errors.append(f'skill.toml: do.task: only an installable skill hands a task over, never kind = "{rules.get("kind")}"')
    if grants is not None and not tasks:
        report.errors.append("skill.toml: grants: what a do.task's script may reach, only beside one")
    if isinstance(grants, list):
        seen: list[str] = []
        for grant in grants:
            if grant == "skills":
                report.errors.append('skill.toml: grants: "skills" is never a script\'s: it never puts skills on the lamp')
            elif is_service_grant(grant):
                if grant in seen:
                    report.errors.append(f"skill.toml: grants: {grant!r} is listed twice")
                else:
                    report.warnings.append(f"skill.toml: grants: {grant!r} is a linked service's grant (a skill run's alone): a push from a computer is refused for it, only a Store or made skill carries one, and then only with LAMP_AGENT_SERVICES on")
            elif grant not in TASK_GRANTS:
                report.errors.append(f"skill.toml: grants: {str(grant)[:32]!r} is not a grant: one of {list(TASK_GRANTS)}")
            elif grant in seen:
                report.errors.append(f"skill.toml: grants: {grant!r} is listed twice")
            seen.append(grant)
    for step in tasks:
        if "run" in step:
            if set(step) != {"run"}:
                report.errors.append("skill.toml: do.run is alone in its [[do]] table: the light, a cue or a say are steps of their own")
            run = step.get("run")
            if isinstance(run, str):
                if not run.endswith(".py"):
                    report.errors.append(f'skill.toml: do.run: {run!r} is a Python file, like "{TASK_SCRIPTS}/main.py"')
                _task_run(folder, run, report)
            continue
        if set(step) != {"task"}:
            report.errors.append("skill.toml: do.task is alone in its [[do]] table: the light, a cue or a say are steps of their own")
        task = step.get("task")
        if not isinstance(task, dict):
            continue
        words = task.get("task")
        text = words.strip() if isinstance(words, str) else ""
        if not text or len(text.encode()) > TASK_MOST_BYTES or any(ord(c) < 32 or 127 <= ord(c) < 160 for c in text):
            report.errors.append(f"skill.toml: do.task: task is 1 to {TASK_MOST_BYTES} bytes of words, with no control characters")
        run = task.get("run")
        if isinstance(run, str):
            _task_run(folder, run, report)
    return bool(tasks)


def _task_run(folder: Path, run: str, report: Report) -> None:
    """`run_ok`: a plain file inside `scripts/`: relative, at most four parts,
    none hidden or `..`, no backslash, and no link on the way."""
    inside = f'skill.toml: do.task: run {run!r} is a file inside the skill\'s own {TASK_SCRIPTS}/, like "{TASK_SCRIPTS}/main.py"'
    # As Rust's `Path::components`: empty and "." parts after the first collapse (`scripts//main.py` is
    # `scripts/main.py`); a leading "./" or "/" never does.
    raw = run.split("/")
    parts = raw[:1] + [p for p in raw[1:] if p not in ("", ".")]
    if run.startswith("/") or "\\" in run or not 2 <= len(parts) <= 4 or parts[0] != TASK_SCRIPTS or any(p == ".." or p.startswith(".") for p in parts):
        report.errors.append(inside)
        return
    at = folder
    for part in parts:
        at = at / part
        if at.is_symlink():
            report.errors.append(f"skill.toml: do.task: run {run!r}: a link, never followed")
            return
        if not at.exists():
            report.errors.append(f"skill.toml: do.task: run {run!r} is not in the skill's folder")
            return
    if not at.is_file():
        report.errors.append(f"skill.toml: do.task: run {run!r} is not a plain file")


def check(folder: str | Path, *, shape_required: bool = True) -> Report:
    """Check one skill folder; never raises for what's in it. With
    `shape_required=False` (a push), a missing `jsonschema` is a warning,
    not an error: the lamp checks skill.toml's shape again."""
    folder = Path(folder).resolve()
    report = Report(folder)
    if not folder.is_dir():
        report.errors.append("not a folder")
        return report
    _skill_md(folder, report)
    rules = _skill_toml(folder, report, shape_required)
    task = _task(folder, rules, report) if isinstance(rules, dict) else False
    _files(folder, report, _referenced_moves(rules), task)
    if isinstance(rules, dict):
        _permissions(rules, report)
        _stop(rules, report)
        _first_run(rules, report)
    return report
