#!/usr/bin/env python3
"""Run the guide's programs through the recorder, and compare with the real lamp's recordings.

    python run.py                      each program on its own `pai sim`, compared with real/<id>.json
    python run.py --virtual HOST:8765  each program on a virtual lamp already running (the container)
    python run.py --lamp HOST:8765     the same on a real lamp, written into real/  (it moves and speaks)
    python run.py py03 py06            only these
    python run.py --out DIR            also keep this run's recordings there

Needs the kit (`pip install -e sdk/python`). A real recording keeps what the program asked
of the lamp, never what the lamp sensed.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import nullcontext
from pathlib import Path
from typing import Any

import pai

from compare import LINK_S, compare, normal, shape
from programs import DEV, KNOWN, KNOWN_STALE, KNOWN_VIRTUAL, NOT_RUN, PROGRAMS, SKILLS_LEFT_OUT, Program
from relay import Relay
from scenarios import SCENARIOS

HERE = Path(__file__).resolve().parent
REAL = HERE / "real"


def source(program: Program) -> str:
    text = (DEV / program.path).read_text()
    if not program.path.endswith(".md"):
        return text
    if program.cli:
        blocks = re.findall(r"^```sh\n(.*?)^```$", text, re.S | re.M)
        lines = [l for b in blocks for l in b.splitlines() if l.startswith("pai ") and l.strip() not in NOT_RUN]
        return "".join(f"{line}\n" for line in lines)
    found = re.search(r"^```python\n(.*?)^```$", text, re.S | re.M)
    if not found:
        raise RuntimeError(f"{program.path} has no Python block")
    return found.group(1)


ACTING = ("pub", "call", "move")  # the pai commands that make an action the recorder keeps; the others only read


def commands_in_gaps(program: Program) -> tuple[int, ...]:
    """For a CLI page: how many `pai` commands run between one kept action and the next (the one that makes the next
    action included), so a gap can be allowed what each command costs to reach a real lamp over a network."""
    if not program.cli:
        return ()
    lines = [line.split()[1] for line in source(program).splitlines() if line.startswith("pai ")]
    acting = [i for i, verb in enumerate(lines) if verb in ACTING]
    return tuple(b - a for a, b in zip(acting, acting[1:]))


def digest(program: Program) -> str:
    return hashlib.sha256(source(program).encode()).hexdigest()[:16]


def matches_recording(program: Program, recorded: str, current: str) -> bool:
    """Allow the pre-pai spelling only when it reproduces the recorded bytes.

    Always record the actual source hash. Keep the original device observations
    unchanged, including their hashes. A changed command or argument stays stale.
    """
    if recorded == current:
        return True
    text = source(program)
    if program.cli:
        earlier = re.sub(r"^pai ", "lm ", text, flags=re.M)
    else:
        earlier = re.sub(r"\bpai(?= (?:sim|pub|deploy|apps|logs|echo|doctor|call|ls)\b)", "lm", text)
        earlier = re.sub(r"\bpai\b", "lamp", earlier)
        earlier = re.sub(r"\bROBOT\b", "LAMP", earlier)
        if program.id == "p4-focus-buddy":
            # Its recorded docstring includes the checkout layout at recording time.
            recorded_workspace = "lampOS"
            earlier = earlier.replace("lm deploy sdk/examples/", f"lm deploy {recorded_workspace}/dev/showcase/")
            earlier = earlier.replace("the connection to the robot was lost", "the connection to the lamp was lost")
    return hashlib.sha256(earlier.encode()).hexdigest()[:16] == recorded


class Simulated:
    """`pai sim` on a free port, in a process of its own, as a reader starts it."""

    def __enter__(self) -> str:
        self.process = subprocess.Popen(
            [sys.executable, "-m", "pai.cli", "--json", "sim"], stdout=subprocess.PIPE, text=True)
        line = self.process.stdout.readline()
        return json.loads(line)["robot"]

    def __exit__(self, *_: Any) -> None:
        self.process.send_signal(signal.SIGINT)
        try:
            self.process.wait(10)
        except subprocess.TimeoutExpired:
            self.process.kill()


STILL_FOR = 2.0  # the end pose is read once no joint has moved this long,
STILL_WITHIN = 0.01  # by more than this (radians, about 0.6 degrees),
STILL_CAP = 30.0  # or after this long, as it is then


def still(poses: Any, clock: Any = time.monotonic) -> dict[str, float] | None:
    """The first of `poses` ({joint: radians}, as they arrive) from which no joint has moved for STILL_FOR."""
    start, since, held, pose = clock(), 0.0, None, None
    for pose in poses:
        now = clock()
        if held is None or any(abs(pose[name] - held.get(name, pose[name])) > STILL_WITHIN for name in pose):
            since, held = now, pose
        if now - since >= STILL_FOR or now - start >= STILL_CAP:
            break
    return pose


def end_state(address: str) -> dict[str, Any]:
    """Where the lamp is left: its joints (radians) once still, and the light it draws."""
    state: dict[str, Any] = {"joints": None, "light": None}
    with pai.connect(address, timeout=5) as here:
        try:
            said = here.listen("body/joint_states", timeout=3, queue_size=1)
            with said as messages:
                pose = still(dict(zip(m["name"], m["position"])) for m in messages)
            state["joints"] = pose and {n: round(p, 3) for n, p in pose.items()}
        except pai.LampError:
            pass
        try:
            state["light"] = here.latest("light/drawn", timeout=2)
        except pai.LampError:
            pass
    return state


def _part_of(value: str, answer: str) -> bool:
    """Four words or more of a model's answer: a program cuts it, or joins its lines, before using it."""
    words = " ".join(value.split())
    return len(words.split()) >= 4 and words in " ".join(answer.split())


def hide_words(value: Any, model: set[str], heard: set[str]) -> Any:
    """Words a model made are kept as their shape only; words the lamp heard are not kept at all."""
    if isinstance(value, dict):
        return {k: hide_words(v, model, heard) for k, v in value.items()}
    if isinstance(value, list):
        return [hide_words(v, model, heard) for v in value]
    if isinstance(value, str) and any(words in value for words in heard):  # on its own, or inside a longer line
        return "<heard>"
    if isinstance(value, str) and any(words in value or _part_of(value, words) for words in model):
        return shape(value)
    return value


def kept(actions: list[dict[str, Any]], heard: set[str]) -> list[dict[str, Any]]:
    """What is written. A model's words can only be in what was sent after the model said them: a prompt
    that happens to hold the answer stays as the program wrote it."""
    return [{"t": a["t"], "kind": a["kind"], "name": a["name"],
             "payload": hide_words(a["payload"], a["answered"], heard)} for a in actions]


def light(address: str, on: bool, colour: str | None) -> str | None:
    """The lamp's own light (light/state), set the way the guide sets it."""
    try:
        with pai.connect(address, timeout=5) as here:
            if "actions/call" not in here.services():
                return None
            if on:
                here.call("actions/call", {"name": "light_on", "args": {}}, timeout=5)
                if colour:
                    here.call("actions/call", {"name": "light_colour", "args": {"colour": colour}}, timeout=5)
            else:
                here.call("actions/call", {"name": "light_off", "args": {}}, timeout=5)
    except pai.ServiceError as error:  # listed but not working: said, and the program still runs
        return str(error)
    return None


def asked_to_sit(address: str) -> str | None:
    """Why this real lamp can't be recorded now: someone asked it by voice to stand lower than made, so
    every move plays low. That is its person's choice: nothing here changes it."""
    with pai.connect(address, timeout=5) as here:
        try:
            asked = here.latest("body/stand_asked", timeout=2)
        except pai.LampError:  # nothing kept: nobody asked
            return None
    share = asked.get("share") if isinstance(asked, dict) else None
    if isinstance(share, int) and 0 < share < 100:
        return (f"the lamp was asked to stand at {share}% of its height (body/stand_asked); "
                "its person can say \"back to normal\" to it")
    return None


STANDING_S = 4.0  # the move, and the lamp settling


def stand(address: str) -> str | None:
    """The lamp standing at its home pose: a move that stays at zero, which a folded lamp stands up for."""
    try:
        with pai.connect(address, timeout=5) as here:
            if "body/mood" not in here.services():
                return None
            here.move([[0] * 5] * 3, step_ms=750, name="parity-stand", wait=False, timeout=20)
        time.sleep(STANDING_S)  # not every virtual lamp says when a move ended
    except pai.LampError as error:
        return str(error)
    return None


def fill_room() -> str | None:
    """A person in the virtual room, as there was by the recorded lamp: with nobody it folds 90 s after talk."""
    try:
        done = subprocess.run(["bash", str(HERE.parent / "virtual-lamp-docker.sh"), "sim", "people", "1"],
                              capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.TimeoutExpired) as error:
        return str(error)
    return None if done.returncode == 0 else (done.stderr or done.stdout).strip()


def put_back(address: str, before: dict[str, Any]) -> None:
    """The lamp's light as it was: its colour, then its level a step at a time, then off if it was off."""
    light(address, True, before.get("colour"))
    wanted = before.get("level")
    for _ in range(10):
        now = own_light(address)
        if wanted is None or not now or now.get("level") in (None, wanted):
            break
        step = "light_brighter" if now["level"] < wanted else "light_dimmer"
        with pai.connect(address, timeout=5) as here:
            here.call("actions/call", {"name": step, "args": {}}, timeout=5)
    if not before.get("on"):
        light(address, False, None)


def own_light(address: str) -> dict[str, Any] | None:
    with pai.connect(address, timeout=5) as here:
        try:
            return here.latest("light/state", timeout=2)
        except pai.LampError:
            return None


OUTPUT_LINES = 20  # of a program's own output, kept from a virtual run to say why a row failed
OUTPUT_WIDTH = 300


def tail(output: Any) -> list[str]:
    """The last lines of what the programs of a row printed."""
    output.seek(0)
    lines = output.read().decode("utf-8", "replace").splitlines()
    return [line[:OUTPUT_WIDTH] for line in lines[-OUTPUT_LINES:]]


def launch(command: list[str], folder: str, env: dict[str, str], timeout: float, output: Any) -> Any:
    """Its exit code, or "running" for one that stays: ended here, as Ctrl-C ends it. What it prints goes to
    ``output``, a file or DEVNULL."""
    process = subprocess.Popen(command, cwd=folder, env=env, stdout=output, stderr=output,
                               start_new_session=True)
    try:
        return process.wait(timeout)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGINT)
        try:
            process.wait(5)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
        return "running"


REST_YAW = -0.044  # where the recorded lamp's base rests (radians)
YAW_WITHIN = 0.052  # 3 degrees, what compare allows a joint
REST_WAIT_S = 60.0


def turned_away(poses: Any, clock: Any = time.monotonic) -> float | None:
    """None once the base is at rest in one of `poses`; else where it still was after REST_WAIT_S."""
    start, yaw = clock(), None
    for pose in poses:
        yaw = pose["base_yaw"]
        if abs(yaw - REST_YAW) <= YAW_WITHIN:
            return None
        if clock() - start >= REST_WAIT_S:
            break
    return yaw


def not_at_rest(address: str) -> str | None:
    """Why this real lamp can't be recorded now: its base stays turned, as when it looks at a person."""
    with pai.connect(address, timeout=5) as here:
        with here.listen("body/joint_states", timeout=3, queue_size=1) as messages:
            yaw = turned_away(dict(zip(m["name"], m["position"])) for m in messages)
    if yaw is None:
        return None
    return f"its base stayed at {yaw:.3f} rad, not at rest ({REST_YAW}): it may be looking at someone"


class NotRecorded(Exception):
    """The real lamp can't be recorded now; the message says why."""


def record(program: Program, address: str, real: bool = False) -> dict[str, Any]:
    scenario = SCENARIOS[program.scenario] if program.scenario else None
    unset = light(address, True, "warm")  # every row starts from the same light, on both lamps
    if unset:
        print(f"{program.id}: its starting light was not set: {unset}", file=sys.stderr)
    unmoved = stand(address)  # and from the same pose
    if unmoved:
        print(f"{program.id}: its starting pose was not set: {unmoved}", file=sys.stderr)
    if real and (why := not_at_rest(address)):
        raise NotRecorded(why)
    relay = Relay(address, scenario)
    printed: list[str] = []
    try:
        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as output:
            env = {**os.environ, "ROBOT": f"127.0.0.1:{relay.port}", "PYTHONDONTWRITEBYTECODE": "1",
                   "PYTHONUNBUFFERED": "1"}  # in the order printed, and not lost when a program is killed
            # A real lamp's programs may print what it heard: nothing of theirs is kept.
            sink = subprocess.DEVNULL if real else output
            if program.cli:
                code: Any = [launch([sys.executable, "-m", "pai.cli", *shlex.split(line)[1:]],
                                    folder, env, program.timeout, sink) for line in source(program).splitlines()]
            else:
                script = Path(folder) / "program.py"
                script.write_text(source(program))
                # A file of its own runs beside its helpers; a lesson's block runs from the copy.
                run = script if program.path.endswith(".md") else DEV / program.path
                codes = [launch([sys.executable, str(run), *args], folder, env, program.timeout, sink)
                         for args in program.steps or (program.args,)]
                code = codes if program.steps else codes[0]
            if not real:
                printed = tail(output)
        time.sleep(1)  # what it sent last arrives
        actions = kept(relay.actions, relay.heard)
    finally:
        relay.close()
    return {"program": program.id, "source": digest(program), "exit": code,
            "actions": normal(actions), "end": end_state(address), **({} if real else {"output": printed})}


def failure(found: list[str], got: dict[str, Any], real: dict[str, Any], known: str | None, strict: bool) -> bool:
    """Whether a compared row fails the run: its program broke on the virtual side, or it differs and
    ``strict`` asked that every row match. A row in KNOWN never does."""
    codes = got["exit"] if isinstance(got["exit"], list) else [got["exit"]]
    broke = got["exit"] != real["exit"] and any(code not in (0, "running") for code in codes)
    return not known and (broke or (strict and bool(found)))


def name_failures(failing: list[tuple[Program, str]], printed: dict[str, list[str]] | None = None) -> None:
    """The rows that failed the run, said last, each with its program and what differed, so the end of the log
    says why it exited 1; on GitHub Actions each is also an error on the job and the pull request."""
    if not failing:
        return
    print(f"\n{len(failing)} row(s) failed this run:")
    for program, why in failing:
        said = f"{program.id} (sdk/{program.path}): {why}"
        print(f"  {said}")
        for line in (printed or {}).get(program.id, []):
            print(f"    | {line}")  # the bar keeps a printed "::" from being read as a GitHub command
        if os.environ.get("GITHUB_ACTIONS"):
            escaped = said.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
            print(f"::error title=guide parity {program.id}::{escaped}")


def report(rows: list[str], matched: int, chosen: int, side: str) -> None:
    """Every row, then the count; on GitHub the count and the rows that differ head the job's summary."""
    count = f"{matched} of {chosen} match"
    print("\n".join(rows))
    print(f"{count} ({side} against the recordings)")
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        others = "".join(f"- {row}\n" for row in rows if not row.endswith(": match"))
        with open(summary, "a", encoding="utf-8") as page:
            page.write(f"**{count}** ({side} against the recordings)\n\n{others}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("ids", nargs="*", help="program ids (default: all)")
    parser.add_argument("--lamp", help="a real lamp, HOST:PORT: record it into real/")
    parser.add_argument("--virtual", help="a virtual lamp already running, HOST:PORT (the container), instead of pai sim")
    parser.add_argument("--out", type=Path, help="keep this run's recordings here")
    parser.add_argument("--strict", action="store_true", help="a row that differs fails the run, not only a broken one")
    parser.add_argument("--real", type=Path, default=REAL, help="the references (default: real/)")
    args = parser.parse_args()
    unknown = set(args.ids) - {p.id for p in PROGRAMS}
    if unknown:
        parser.error(f"no such program: {', '.join(sorted(unknown))}")
    chosen = [p for p in PROGRAMS if not args.ids or p.id in args.ids]
    matched, failed, rows = 0, 0, []
    failing: list[tuple[Program, str]] = []
    printed: dict[str, list[str]] = {}
    side = f"the virtual lamp at {args.virtual}" if args.virtual else "pai sim"
    expected = {} if args.virtual else KNOWN  # pai sim's gaps; the container is held to every row
    before = own_light(args.lamp) if args.lamp else None
    try:
        for program in chosen:
            if args.lamp:
                if low := asked_to_sit(args.lamp):
                    rows.append(f"{program.id}: NOT RECORDED: {low}")
                    failed += 1
                    continue
                try:
                    got = record(program, args.lamp, real=True)
                except NotRecorded as why:
                    rows.append(f"{program.id}: NOT RECORDED: {why}")
                    failed += 1
                    continue
                args.real.mkdir(exist_ok=True)
                (args.real / f"{program.id}.json").write_text(json.dumps(got, indent=1) + "\n")
                rows.append(f"{program.id}: recorded, exit {got['exit']}, {len(got['actions'])} actions")
                continue
            if args.virtual and (empty := fill_room()):
                print(f"{program.id}: the virtual room was left empty: {empty}", file=sys.stderr)
            with (nullcontext(args.virtual) if args.virtual else Simulated()) as address:
                got = record(program, address)
            printed[program.id] = got.get("output", [])
            if args.out:
                args.out.mkdir(parents=True, exist_ok=True)
                (args.out / f"{program.id}.json").write_text(json.dumps(got, indent=1) + "\n")
            codes = got["exit"] if isinstance(got["exit"], list) else [got["exit"]]
            reference = args.real / f"{program.id}.json"
            if not reference.is_file():
                broke = any(code not in (0, "running") for code in codes) and program.id not in expected
                failed += broke
                if broke:
                    failing.append((program, f"broke (exit {got['exit']}) and has no real recording"))
                said = f"FAILS on {side}, " if broke else ""
                rows.append(f"{program.id}: {said}NO REAL RECORDING (virtual: exit {got['exit']}, {len(got['actions'])} actions)")
                continue
            real = json.loads(reference.read_text())
            if not matches_recording(program, real["source"], got["source"]):
                pinned, why = KNOWN_STALE.get(program.id, (None, ""))
                if pinned == real["source"]:
                    # The recording the mark names, until a staffed lamp records the row again.
                    rows.append(f"{program.id}: STALE (known: {why})")
                    continue
                rows.append(f"{program.id}: STALE: the program changed since its real recording")
                failing.append((program, "STALE: the program changed since its real recording"))
                failed += 1
                continue
            found = compare(got, real, program.tick, LINK_S, commands_in_gaps(program), program.edge)
            matched += not found
            known = expected.get(program.id)
            left = found
            if args.virtual:
                reasons = KNOWN_VIRTUAL.get(program.id, {})
                said_why = [next((why for begins, why in reasons.items() if re.match(begins, one)), None) for one in found]
                left = [one for one, why in zip(found, said_why) if why is None]
                if found and not left:
                    known = "; ".join(dict.fromkeys(why for why in said_why if why))
            if failure(left, got, real, known, args.strict):
                failed += 1
                failing.append((program, "; ".join(left) or f"exit: {got['exit']} virtual, {real['exit']} real"))
            said = "match" if not found else "DIFFERS" + (f" (known: {known})" if known else "") + ": " + "; ".join(found[:3])
            rows.append(f"{program.id}: {said}")
    finally:
        if before:  # the real lamp's light, however the run ended
            put_back(args.lamp, before)
    if args.lamp:
        print("\n".join(rows))
    else:
        report(rows, matched, len(chosen), side)
        print(f"left out (Physical Skills, which pai sim does not run): {', '.join(SKILLS_LEFT_OUT)}")
        print("sensing is scripted: this compares what each program does with it, not the lamp's own senses")
        name_failures(failing, printed)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
