"""pai pair, and the paired robot's half of pai app and pai skill, in the words of the SDK's `lamp` command line.

    pai pair 12345678 --pin <64 hex> [--host lamp-1a2b.local] [--name "Dev's laptop"]
    pai app push FOLDER|TAR [LAMP_ID]      pai skill push FOLDER [LAMP_ID]
    pai app list [LAMP_ID]                 pai skill list [LAMP_ID]
    pai app remove NAME [LAMP_ID]          pai skill remove NAME [LAMP_ID]
    pai app status [ID]                    pai app request-public ID      (the Store: the sign-in, no robot)
"""

from __future__ import annotations

import argparse
import asyncio
import functools
import sys
import warnings
from collections.abc import Callable, Coroutine
from typing import Any

Run = Callable[[argparse.Namespace], int]


def _door(run: Callable[[argparse.Namespace], Coroutine[Any, Any, int]]) -> Run:
    @functools.wraps(run)
    def command(args: argparse.Namespace) -> int:
        from .. import cli
        from ..store.errors import AppError
        from .errors import LampError

        try:
            return asyncio.run(run(args))
        except (LampError, AppError) as error:
            return cli._fail(cli.FAILED, str(error), args.json)
        except ImportError as error:
            if (error.name or "").split(".")[0] != "cryptography":
                raise
            return cli._fail(cli.FAILED, "pairing needs cryptography, part of the PhysicalAI SDK: reinstall it (pip install --force-reinstall physical-ai-sdk)", args.json)

    return command


def _say(args: argparse.Namespace, document: Any, line: str | None) -> None:
    from .. import cli

    if args.json:
        cli._print_json(document)
    elif line is not None:
        print(line)


@_door
async def _pair(args: argparse.Namespace) -> int:
    from .. import cli
    from . import schema
    from .client import Lamp
    from .discovery import find

    host, port = args.host, args.port or schema.PORT
    if host is None:
        pin = args.pin.replace(" ", "").replace(":", "").lower()
        # mDNS only finds where the robot is; its pin, checked before anything is sent, is what says it is the one.
        lamps = [lamp for lamp in await find() if pin.startswith(lamp.fp)]
        if len(lamps) != 1:
            return cli._fail(cli.USAGE, f"found {len(lamps)} lamps with that pin; say which with --host", args.json)
        host, port = lamps[0].host, lamps[0].port
    pairing = await Lamp.pair(args.code, host, pin=args.pin, port=port, name=args.name)
    _say(args, {"lamp": pairing.lamp, "name": pairing.name, "client": pairing.client, "grants": pairing.grants},
         f"paired with {pairing.lamp} ({pairing.name}) as {pairing.client}: {', '.join(pairing.grants)}")
    return cli.OK


@_door
async def skill_push(args: argparse.Namespace) -> int:
    from .client import Lamp

    with warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        async with await Lamp.connect(_chosen(args)) as lamp:
            skill = await lamp.push_skill(args.folder)
    for warning in said:
        print(f"pai: warning: {warning.message}", file=sys.stderr)
    held = f", held: {skill['held']}" if skill.get("held") else ""
    lines = [f"{skill.get('name')} {skill.get('version')} pushed, {'on' if skill.get('on') else 'off'}{held}"]
    lines += [f"  {shown}" for shown in skill.get("shown", [])]
    _say(args, skill, "\n".join(lines))
    return 0


@_door
async def _skill_list(args: argparse.Namespace) -> int:
    from .client import Lamp

    async with await Lamp.connect(_chosen(args)) as lamp:
        skills = await lamp.skills()
    lines = []
    for skill in skills:
        state = "on" if skill.get("on") else "off"
        held = f" (held: {skill['held']})" if skill.get("held") else ""
        lines.append(f"{skill.get('name')}\t{skill.get('version')}\t{state}{held}")
    _say(args, skills, "\n".join(lines) if lines else None)
    return 0


@_door
async def _skill_remove(args: argparse.Namespace) -> int:
    from .client import Lamp

    async with await Lamp.connect(_chosen(args)) as lamp:
        await lamp.remove_skill(args.name)
    _say(args, {"removed": args.name}, f"{args.name} removed")
    return 0


def _running(app: dict) -> str:
    """What the robot says of an app, no more: its list carries only `stopped` (its owner stopped it), and a
    push says whether it `started`. Whether it is still running or has finished, the robot doesn't say yet
    (#11396, Builder 4's list), so a listed app that isn't stopped is "installed", never "running"."""
    if app.get("stopped"):
        return "stopped by its owner"
    if "started" in app:
        return "started" if app["started"] else "not started"
    return "installed"


def _chosen(args: argparse.Namespace) -> str:
    """The paired robot a command means: its id (the LAMP argument) or --robot, by id, name or address;
    with neither, the only one paired. Several paired and none named: say which there are and how to choose."""
    from .errors import LampError, NotPaired
    from .keys import Keyring

    pairings = Keyring().pairings()
    named = args.lamp if args.lamp is not None else getattr(args, "target", None)
    ids = ", ".join(sorted(pairings)) or "none"
    if named:
        bare = named.removesuffix(".local")
        for lamp, pairing in pairings.items():
            if bare in (lamp, pairing.name, pairing.host.removesuffix(".local"), pairing.host.split(".")[0]):
                return lamp
        raise NotPaired(f"not paired with {named} here (paired: {ids}); pair with it first: pai pair CODE --pin PIN")
    if len(pairings) == 1:
        return next(iter(pairings))
    if not pairings:
        raise NotPaired("this computer isn't paired with a robot: pai pair CODE --pin PIN")
    raise LampError(f"paired with {len(pairings)} robots ({ids}): say which, such as --robot {sorted(pairings)[0]}",
                    code="bad_request")


@_door
async def _app_push(args: argparse.Namespace) -> int:
    from .client import Lamp

    async with await Lamp.connect(_chosen(args)) as lamp:
        app = await lamp.push_app(args.package)
    again = ", replacing the one before" if app.get("updated") else ""
    _say(args, app, f"{app.get('name')} {app.get('version')} pushed{again}, {_running(app)}")
    return 0


@_door
async def _app_list(args: argparse.Namespace) -> int:
    from .client import Lamp

    async with await Lamp.connect(_chosen(args)) as lamp:
        apps = await lamp.apps()
    lines = [f"{app.get('name')}\t{app.get('version')}\t{_running(app)}" for app in apps]
    _say(args, apps, "\n".join(lines) if lines else None)
    return 0


@_door
async def _app_remove(args: argparse.Namespace) -> int:
    from .client import Lamp

    async with await Lamp.connect(_chosen(args)) as lamp:
        await lamp.remove_app(args.name)
    _say(args, {"removed": args.name}, f"{args.name} removed")
    return 0


def _app_status(args: argparse.Namespace) -> int:
    from .. import app_cli, cli
    from ..store import Store, describe
    from ..store.errors import AppError, StoreError

    try:
        store = Store.signed_in(where=app_cli._where(args))
        if args.id:
            app = store.app(args.id)
            _say(args, app, describe(app))
            return cli.OK
        apps, total = store.apps()
    except (AppError, StoreError) as error:
        return cli._fail(cli.FAILED, str(error), args.json)
    lines = [describe(app) for app in apps]
    if not apps:
        lines.append("no apps yet: `pai app submit` sends one")
    elif total > len(apps):
        lines.append(f"({len(apps)} of {total})")
    _say(args, {"apps": apps, "total": total}, "\n".join(lines))
    return cli.OK


def _app_request_public(args: argparse.Namespace) -> int:
    from .. import app_cli, cli
    from ..store import Store
    from ..store.errors import AppError, StoreError

    try:
        Store.signed_in(where=app_cli._where(args)).request_public(args.id)
    except (AppError, StoreError) as error:
        return cli._fail(cli.FAILED, str(error), args.json)
    _say(args, {"id": args.id, "requested": True}, f"{args.id}: asked to go public; staff decide, and `pai app status` shows it")
    return cli.OK


# The control door's "forget me" op: the paired computer removing only itself (#11396, Builder 4's list).
FORGET_OP = "pair.forget"


@_door
async def _unpair(args: argparse.Namespace) -> int:
    """Tell the robot to forget this computer, then drop the pairing here. Until the robot's door has the
    forget-me op, only this computer's side goes, and it says so: the owner removes it in the app."""
    from .. import cli
    from . import schema
    from .client import Lamp
    from .keys import Keyring

    keyring = Keyring()
    pairing = keyring.pairing(_chosen(args))
    if pairing is None:
        return cli._fail(cli.USAGE, "not paired with that robot here", args.json)
    told = False
    if FORGET_OP in schema.ops():
        async with await Lamp.connect(pairing.lamp, keyring=keyring) as lamp:
            await lamp.request(FORGET_OP)
        told = True
    keyring.forget(pairing.lamp)
    line = (f"unpaired from {pairing.lamp}: it forgot this computer" if told else
            f"unpaired here from {pairing.lamp}; the robot can't be told yet, so it still lists this computer "
            "until its owner removes it in the app")
    _say(args, {"lamp": pairing.lamp, "told_robot": told}, line)
    return cli.OK


@_door
async def find_paired(args: argparse.Namespace) -> int:
    """pai robots --paired: the robots on this network that take a pairing."""
    from .discovery import find

    found = await find()
    lines = [f"{lamp.id}\t{lamp.name}\t{lamp.host}:{lamp.port}\tpin starts {lamp.fp}" for lamp in found]
    _say(args, [vars(lamp) for lamp in found], "\n".join(lines) if lines else None)
    return 0


@_door
async def hello_paired(args: argparse.Namespace) -> int:
    """pai hello --paired [LAMP_ID]: connect to the paired robot and show its grants. It moves nothing."""
    from .client import Lamp

    async with await Lamp.connect(args.target) as lamp:
        build = f"build {lamp.build}, " if lamp.build else ""
        _say(args, {"id": lamp.info.get("id"), "build": lamp.build, "grants": lamp.grants},
             f"{lamp.info.get('id')}: {build}grants {', '.join(lamp.grants)}")
    return 0


@_door
async def say_wav(args: argparse.Namespace) -> int:
    """pai say --wav FILE|-: a WAV, or raw mono S16LE from stdin, through the paired robot's speaker in real time."""
    import wave

    from .. import cli
    from .client import Lamp

    if len(args.text) > 1:
        return cli._fail(cli.USAGE, "pai say --wav FILE takes no words: at most the paired robot's id after it", args.json)
    robot = args.text[0] if args.text else None
    if args.wav == "-":
        rate, pcm = args.rate or 16_000, sys.stdin.buffer.read()
    else:
        try:
            with wave.open(args.wav, "rb") as clip:
                rate = clip.getframerate()
        except (OSError, EOFError, wave.Error) as error:
            return cli._fail(cli.USAGE, f"{args.wav}: not a WAV that can be read: {error}", args.json)
        pcm = b""
        if args.rate not in (None, rate):
            return cli._fail(cli.USAGE, f"{args.wav} is {rate} Hz, not {args.rate}", args.json)
    if rate not in (16_000, 24_000):
        return cli._fail(cli.USAGE, f"{rate} Hz; a speaker stream takes 16000 or 24000 (--rate for stdin)", args.json)
    async with await Lamp.connect(robot) as lamp:
        async with lamp.speaker_stream(rate) as out:
            if args.wav == "-":
                await out.play_pcm(pcm)
            else:
                await out.play_wav(args.wav)
        if out.ended not in (None, "finished"):
            return cli._fail(cli.FAILED, f"the lamp ended the stream: {out.ended}", args.json)
    return 0


@_door
async def _fake(args: argparse.Namespace) -> int:
    """A fake robot's door on this computer, paired here at once, that says a person arrived, a phrase heard and
    the person left every `--every` seconds, and prints what it is asked."""
    import json

    from . import schema
    from .client import Lamp
    from .keys import Keyring
    from .testing import LAMP_CONTROL_REFUSES, FakeLamp, hand_track

    refuses = {} if args.everything else dict(LAMP_CONTROL_REFUSES)
    async with FakeLamp(grants=schema.grants(), name="Fake lamp (pai sim --door)", refuses=refuses) as fake:
        pairing = await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=Keyring())
        print(f"a fake lamp at {fake.host}:{fake.port}, paired as {pairing.client} in {Keyring().folder}", flush=True)
        print("run an example in another terminal with the same LAMPOS_HOME; Ctrl-C ends this", flush=True)
        shown = 0
        cycle = 0
        while args.cycles is None or cycle < args.cycles:
            cycle += 1
            for event, fields in (
                ("person.arrived", {"count": 1, "near": 0.3}),
                ("phrase.heard", {"phrase": "good night lamp"}),
                ("person.left", {"count": 0}),
            ):
                await asyncio.sleep(args.every / 3)
                await fake.emit(event, **fields)
                print(f"said {event}", flush=True)
                if args.hands and event == "person.arrived":
                    await fake.emit_hand_track(hand_track("wave", seconds=3, seed=cycle), realtime=True)
                    print("said a hand waving for 3 s, then gone", flush=True)
                for request in fake.requests[shown:]:
                    print("  asked", json.dumps({k: v for k, v in request.items() if k != "id"}), flush=True)
                shown = len(fake.requests)
    return 0


@_door
async def _studio(args: argparse.Namespace) -> int:
    from .. import app_cli
    from .studio import Studio

    studio = Studio(app_cli._where(args), port=args.port)
    print(f"the app studio is at {studio.url} (this computer only); Ctrl-C ends it", flush=True)
    if not args.no_open:
        import webbrowser

        webbrowser.open(studio.url)
    try:
        await asyncio.to_thread(studio.serve_forever)
    except asyncio.CancelledError:
        pass
    finally:
        studio.close()
    return 0


def check_offline(args: argparse.Namespace) -> int:
    """pai skill check --offline FOLDER...: the skill format's check, here, with no robot."""
    from .. import cli
    from ..store.skillcheck import check

    failed = 0
    for folder in args.folders:
        report = check(folder)
        if args.json:
            cli._print_json({"path": folder, "ok": report.ok, "errors": report.errors, "warnings": report.warnings})
        else:
            for line in report.errors:
                print(f"{report.folder.name}: error: {line}")
            for line in report.warnings:
                print(f"{report.folder.name}: warning: {line}")
            if report.ok:
                print(f"{report.folder.name}: ok, format {report.format}")
        failed += not report.ok
    return cli.FAILED if failed else cli.OK


def paired_here(args: argparse.Namespace) -> bool:
    """Whether `pai skill push` goes to a paired robot's door: a robot's id was given, or nothing names a robot
    with the kit on (--robot, ROBOT, pai use, a running simulator) and this computer is paired."""
    from .. import robots
    from .keys import Keyring

    if args.lamp is not None:
        return True
    if args.target or robots.default()[0]:
        return False
    try:
        return bool(Keyring().pairings())
    except (OSError, ValueError, TypeError):
        return False


def add_pair(command: Callable[[str, Run, str], argparse.ArgumentParser]) -> None:
    pair = command("pair", _pair, "pair this computer with a robot, with the owner's code")
    pair.add_argument("code", help="the 8 digits the app shows")
    pair.add_argument("--pin", required=True, help="the robot's pin the app shows with the code (64 hex)")
    pair.add_argument("--host", help="the robot's address; without it, found by mDNS")
    pair.add_argument("--port", type=int, help="the door's port (7731)")
    pair.add_argument("--name", help="this computer's name in the app")
    unpair = command("unpair", _unpair, "forget a paired robot: tells it when it can be told, and drops the pairing here")
    _lamp(unpair)


def add_sim_door(sim: argparse.ArgumentParser) -> None:
    """pai sim --door: the control door's fake, in the simulator's command."""
    sim.add_argument("--door", action="store_true", help="simulate the robot's paired control door instead: paired here at once, saying an arrival now and then")
    sim.add_argument("--every", type=float, default=10.0, help="with --door: seconds between arrivals (10)")
    sim.add_argument("--cycles", type=int, help="with --door: stop after this many (default: until Ctrl-C)")
    sim.add_argument("--everything", action="store_true", help="with --door: answer every op; by default it refuses what a robot doesn't route yet")
    sim.add_argument("--hands", action="store_true", help="with --door: a hand waves for 3 s after each arrival")


def sim_door(args: argparse.Namespace) -> int:
    from ..cli import OK

    try:
        return _fake(args)
    except KeyboardInterrupt:  # Ctrl-C is how it ends
        return OK


def _lamp(sub: argparse.ArgumentParser) -> None:
    sub.add_argument("lamp", nargs="?", help="the paired robot's id; omit when only one is paired")


def add_skill_verbs(verb: Callable[[str, Run, str], argparse.ArgumentParser]) -> None:
    _lamp(verb("list", _skill_list, "the skills this computer has pushed to its paired robot"))
    remove = verb("remove", _skill_remove, "take one of this computer's pushed skills off its paired robot")
    remove.add_argument("name")
    _lamp(remove)


def add_app_verbs(verb: Callable[[str, Run, str], argparse.ArgumentParser], store_options: Callable[[argparse.ArgumentParser], argparse.ArgumentParser]) -> None:
    push = verb("push", _app_push, "check an app folder or packed tar, and put it on your paired robot, unsigned (the skills grant)")
    push.add_argument("package", help="the app's folder (app.json, src/, ...) or its packed tar")
    _lamp(push)
    _lamp(verb("list", _app_list, "the apps this computer has pushed"))
    remove = verb("remove", _app_remove, "take one of this computer's pushed apps off the robot")
    remove.add_argument("name")
    _lamp(remove)
    status = store_options(verb("status", _app_status, "your apps' reviews in the Store, or one's"))
    status.add_argument("id", nargs="?")
    studio = store_options(verb("studio", _studio, "a page on this computer to check, submit and follow an app"))
    studio.add_argument("--port", type=int, default=0, help="the port on 127.0.0.1 (any free one)")
    studio.add_argument("--no-open", action="store_true", help="print the page's address, don't open a browser")
    public = store_options(verb("request-public", _app_request_public, "ask staff to make an approved app public"))
    public.add_argument("id")
