"""pai: control a robot from a terminal with the Python `pai` library.

    pai hello lamp-1a2b                            your robot nods; with no name, only says what is here
    pai find lamp-1a2b                             your robot, by the name on its label
    pai doctor                                     check the way to your robot; say how to fix it
    pai mirror                                     open Mirror in your browser
    pai sim                                        run a virtual lamp on this computer
    pai forward lamp-1a2b.local                    your robot on this computer, for Python that can't reach it; export ROBOT
    pai ls [--topics | --services]                 every topic (with its type) and service
    pai echo room/presence [--once]                each message as it comes (Ctrl-C ends it)
    pai hz body/joint_states                       how often a topic says something
    pai pub my/hello '{"n": 1}'                    put a message on the robot's bus
    pai call voice/say '{"text": "Hi"}'            call a service, and print its answer
    pai fast "A warm one-line hello"               think fast: the voice's chat model, as the robot
    pai slow "Check tomorrow's weather"            think slow: the robot's agent, step by step
    pai move '[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]'
                                                  a move in degrees from standing: a look right, then left
    pai deploy nudge.py                            run a program on the robot (a file, or a folder)
    pai apps | logs nudge -f | start | stop | rm nudge   the programs on the robot
    pai app check my-app | pack my-app | submit my-app   an app for the Store (pai login first to submit)

Which robot: --robot host[:port], or the ROBOT environment variable. Plain lines by default; --json
for scripts, failures too. Exit codes: 0 ok, 1 the call failed, 2 usage, 3 can't connect, 130 stopped
by Ctrl-C before it finished (a stream, echo, hz or logs -f, ends that way with 0).
"""

from __future__ import annotations

import argparse
import difflib
import contextlib
import getpass
import errno
import ipaddress
import itertools
import json
import math
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import warnings
import webbrowser
from collections import deque
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any, NoReturn
from urllib.parse import urlsplit

from . import client, robots, terminal
from ._version import DISTRIBUTION, __version__, install_line
from .errors import LampError, LampWarning, NotConnected, ServiceError, Timeout

OK, FAILED, USAGE, UNREACHABLE = 0, 1, 2, 3
INTERRUPTED = 130  # Ctrl-C, as a shell says it: 128 + SIGINT
# How long `pai echo --once` waits for its message unless --timeout says otherwise.
_ONCE_WITHIN = 5.0
# How long `pai pub` waits for its message to go out whole, and then listens for the bridge to say
# it refused it.
_OUT_WITHIN = 5.0
_REFUSAL_WITHIN = 0.5
# A robot's own name, as its label says and avahi announces it (PhysicalAI docs/setup.md).
_LAMP_NAME = re.compile(r"lamp-[0-9a-z]{4}")
_NO_NAME = (
    "Use the name on your robot's label or run pai robots. "
    "Try: pai doctor --robot lamp-xxxx.local"
)
# `pai call` prints a text whole up to this long; a longer one (an image's base64) is said by its length.
_WHOLE_TEXT = 4000
# A list that fits in a line this long prints on it; a longer one an item a line.
_LINE = 100


_FIRST_ACTIONS = {
    "hello": "Saying hello",
    "sim": "Starting your virtual lamp",
    "mirror": "Opening Mirror",
    "robots": "Looking for robots",
    "use": "Selecting your robot",
    "doctor": "Checking your robot",
    "ls": "Listing topics and services",
}


class _Usage(Exception):
    """A command line that can't be run as given: exit 2."""


def main(argv: Sequence[str] | None = None) -> int:
    given = list(sys.argv[1:] if argv is None else argv)
    if "--version" in given and "--json" in given:  # JSON Lines throughout: --version too
        _print_json({"pai": __version__, "distribution": DISTRIBUTION})
        return OK
    # argparse says what's wrong and exits 2 itself; with --json anywhere, as JSON too.
    args = _parser(json_errors="--json" in given, moving="move" in given).parse_args(given)
    as_json = bool(getattr(args, "json", False))

    def failure(code: int, message: str) -> int:
        action = _FIRST_ACTIONS.get(args.command)
        if as_json or not action or (args.command == "sim" and args.what not in (None, "status", "stop")):
            return _fail(code, message, as_json)
        if message.startswith("which robot?"):
            return terminal.problem(code, action, "No robot selected.", "pai sim --background")
        if args.command == "sim":
            command = "pai sim --help"
        elif code == USAGE or args.command in ("use", "robots", "doctor"):
            command = "pai robots"
        else:
            command = "pai doctor"
            if args.target and re.fullmatch(r"[a-zA-Z0-9.:-]+", args.target):
                command += " " + args.target
        if code == UNREACHABLE and message.startswith(("could not connect", "no answer from")):
            message = "Could not reach your robot.\nCheck that it is on and connected to the same network."
        return terminal.problem(code, action, message.partition("; ")[0], command)

    try:
        _explicit_target(args)
        return args.run(args)
    except (_Usage, ValueError) as error:
        return failure(USAGE, str(error))
    except NotConnected as error:
        return failure(UNREACHABLE, str(error))
    except LampError as error:
        return failure(FAILED, _in_lm_words(str(error)))
    except KeyboardInterrupt:
        if _streams(args):  # Ctrl-C is how echo, hz and logs -f end
            return OK
        # Anything else stopped before it finished: never said as done (exit 130, as a shell's).
        if args.command in ("deploy", "start", "stop", "rm"):
            next_step = f"run pai apps before retrying; pai logs NAME shows errors and pai stop NAME stops it"
        elif args.command == "slow":
            next_step = f"check pai echo tasks/status --once before submitting another task"
        elif args.command == "echo":
            wanted = "a message arrived" if args.count is None else f"all {args.count} messages arrived"
            return _fail(INTERRUPTED, f"interrupted before {wanted}; run the command again to wait", as_json)
        else:
            next_step = "check the robot's state before trying again"
        return _fail(INTERRUPTED, "interrupted before it finished: what was already sent may still be done on the robot; "
                     + next_step, as_json)
    except BrokenPipeError:  # `pai echo ... | head`: the reader has gone
        sys.stdout = open(os.devnull, "w")  # noqa: SIM115 - nothing more is written to it
        return OK


def _explicit_target(args: argparse.Namespace) -> None:
    """The robot a command names plainly (pai doctor lamp-340d), as --robot: one robot, said once."""
    plain = getattr(args, "plain_robot", None) or getattr(args, "to", None)
    if args.command == "find" and args.names and args.target and args.names != [args.target]:
        raise _Usage("give one robot option or a list of names, not both")
    if args.command in ("robots", "use") and args.target:
        raise _Usage("list robots or select a name without a target option")
    if plain is None:
        return
    if args.target is not None and args.target != plain:
        raise _Usage(f"two robots: {plain} and --robot {args.target}; name one")
    args.target = plain


def _robot_argument(sub: argparse.ArgumentParser) -> None:
    """The robot as a command's plain argument, for a command that takes no other (doctor, mirror, ls,
    apps, skill ls), as find and forward take it: pai doctor lamp-340d is pai doctor --robot lamp-340d."""
    sub.add_argument("plain_robot", nargs="?", default=None, metavar="robot",
                     help="your robot's name or address (default: --robot, ROBOT, saved selection, then a single local simulator)")


def _streams(args: argparse.Namespace) -> bool:
    """Whether the command is a stream, which Ctrl-C ends as it should: echo, hz, logs -f. Not
    echo --once or --count, which wait for their messages: stopped before they came, it didn't
    finish (130; the RC1 developer's run: it exited 0)."""
    if args.command == "echo":
        return not args.once and args.count is None
    return args.command in ("hz", "mcp") or (args.command == "logs" and (args.follow or args.seconds is not None))


# A command someone guesses that pai has none of, and the line that does it.
_INSTEAD = {
    "light": """pai pub light/command '{"on": true, "colour": "orange", "level": 2}' (pai info light/command: its fields)""",
    "mood": """pai call body/mood '{"gesture": "nod"}' (pai info body/mood: its fields)""",
    "gesture": """pai call body/mood '{"gesture": "nod"}' (pai info body/mood: its fields)""",
}


def _parser(json_errors: bool = False, moving: bool = False) -> argparse.ArgumentParser:
    class Parser(argparse.ArgumentParser):
        """argparse's, saying a command line it can't run as pai says any failure: one line on
        stderr, and with --json anywhere, {"error", "exit"} on stdout."""

        def error(self, message: str) -> NoReturn:
            for guessed, line in _INSTEAD.items():
                if message.startswith(f"argument command: invalid choice: '{guessed}'"):
                    message = f"no command {guessed!r}; use {line}"
            if json_errors:
                _print_json({"error": message, "exit": USAGE})
            if message == "the following arguments are required: command":  # a bare pai: what there is
                self.print_help(sys.stderr)
                self.exit(USAGE, f"\n{self.prog}: name a command from the list; {self.prog} hello is the first\n")
            self.print_usage(sys.stderr)
            if moving and "unrecognized arguments" in message:  # frames typed unquoted
                message += "; the frames are one quoted JSON list, such as '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]'"
            self.exit(USAGE, f"{self.prog}: error: {message}\n")

    # The parser and its subparsers share the same explicit target.
    targets: set[str] = set()

    class Target(argparse.Action):
        def __call__(self, parser, namespace, values, option_string=None):
            if not values.strip():
                parser.error("empty robot name")
            targets.add(values.strip())
            if len(targets) > 1:
                parser.error("conflicting robot targets; name one")
            setattr(namespace, self.dest, values.strip())

    common = Parser(add_help=False)
    # On the subcommands too, so they go anywhere; SUPPRESS keeps a value given before them.
    common.add_argument("--robot", dest="target", action=Target, metavar="ROBOT", default=argparse.SUPPRESS,
                        help="robot name or host[:port] (default: $ROBOT, saved selection, then a single local simulator)")
    common.add_argument(
        "--json", action="store_true", default=argparse.SUPPRESS,
        help="JSON Lines, for scripts: one document a line, a failure {\"error\", \"exit\"} too",
    )
    parser = Parser(
        prog="pai",
        description="Your robot from a terminal: topics, services, think, move, Mirror.",
        epilog="Which robot: --robot NAME, ROBOT or pai use NAME; a command that takes nothing else (find, "
        "forward, doctor, mirror, ls, apps, skill ls) takes it plainly too: pai doctor lamp-340d. Exit codes: 0 ok, "
        "1 the call failed, 2 usage, 3 can't connect, 130 stopped by Ctrl-C.",
    )
    parser.add_argument("--robot", dest="target", action=Target, metavar="ROBOT", default=None,
                        help="robot name or host[:port] (default: $ROBOT, saved selection, then a single local simulator)")
    parser.add_argument("--json", action="store_true", default=False, help="JSON, for scripts")
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__} ({DISTRIBUTION})")
    commands = parser.add_subparsers(dest="command", required=True, metavar="command")

    def command(name: str, run: Callable[[argparse.Namespace], int], text: str) -> argparse.ArgumentParser:
        sub = commands.add_parser(name, parents=[common], help=text, description=text)
        sub.set_defaults(run=run)
        return sub

    command("robots", _robots, "list nearby robots with their kind and address")
    use = command("use", _use, "remember a verified robot for future commands")
    choice = use.add_mutually_exclusive_group(required=True)
    choice.add_argument("robot", nargs="?", metavar="NAME")
    choice.add_argument("--clear", action="store_true", help="forget the saved robot")
    hello = command("hello", _hello, "connect to a named robot and nod if supported; try a sole simulator before listing nearby robots")
    _robot_argument(hello)
    find = command("find", _find, "your robot by its name: where it is, and whether its bridge answers")
    find.add_argument("names", nargs="*", help="robot names or addresses (default: --robot, $ROBOT, saved selection, then a single local simulator)")
    find.add_argument(
        "--seconds", type=_seconds, default=3.0,
        help="the time for each robot, its name's lookups and every address all told (default 3)",
    )
    doctor = command("doctor", _doctor, "check the way to your robot, and say how to fix what fails")
    _robot_argument(doctor)
    doctor.add_argument(
        "--features", action="store_true",
        help="also what this robot's bridge says it does, and what a page leans on that it doesn't",
    )
    forward = command(
        "forward", _forward,
        "your robot on this computer, 127.0.0.1, until Ctrl-C: for Python a Mac keeps from the network "
        "(under tmux, SSH or an agent); export ROBOT as it says",
    )
    forward.add_argument("to", nargs="?", default=None, metavar="robot", help="your robot's name or address (default: --robot, ROBOT, saved selection, then a single local simulator)")
    forward.add_argument("--port", type=_port, default=0, help="its port here (default: a free one)")
    sim = command("sim", _sim, "run a virtual lamp on this computer until Ctrl-C")
    sim.add_argument("what", nargs="?", choices=["status", "stop", "scene", "play", "people", "touch", "hear", "air", "programs"],
                     help="check or stop the simulator, choose a scene, play a moment or change a sense; "
                          "programs SOCKET: run a simulator's programs as this user (see --programs-by)")
    sim.add_argument("value", nargs="?", help="scene or moment name, a value for the simulated sense, or a socket")
    sim.add_argument("--example", action="store_true", help="run the bundled example for a moment")
    sim.add_argument("--check", action="store_true", help="wait for the moment and require every goal")
    sim.add_argument("--speed", type=float, help="play a moment at this multiple of real time (0.1 to 100)")
    sim.add_argument("--port", type=_port, default=None,
                     help=f"its port (default: {client.DEFAULT_PORT}, or a free one if that is taken; 0: a free one)")
    sim.add_argument("--background", action="store_true",
                     help="start it and return: it outlives this terminal, until pai sim stop (macOS, Linux, Windows)")
    sim.add_argument("--fast", action="store_true", help="answer at once, for unit tests (default: a robot's time)")
    sim.add_argument("--drop", action="store_true",
                     help="drop every gesture and move, as a held lamp does: test your except pai.ServiceError")
    sim.add_argument("--mirror", metavar="DIR", help="serve this Mirror build for pai mirror (default: the PhysicalAI SDK's own)")
    sim.add_argument("--programs-by", metavar="SOCKET",
                     help="run programs through the host at SOCKET (pai sim programs), as its user, not this one: "
                          "the simulator's files, environment and memory out of their reach")
    sim.add_argument("--from-user", metavar="USER",
                     help="pai sim programs: the one user whose simulator may start programs here (default: this one)")
    mcp = command("mcp", _mcp, "your robot as MCP tools for an agent on this computer (stdio): looking only, unless allowed")
    _robot_argument(mcp)
    mcp.add_argument("--allow-actions", action="store_true", help="also the tools that move, speak, light, deploy, remove or write")
    mcp.add_argument("--allow-private", action="store_true", help="also heard and said words, pictures, faces and reminders")
    mcp.add_argument("--try", dest="try_words", nargs="*", metavar="TOOL [JSON]",
                     help="no agent: call one tool yourself and read its answer (no tool: list them)")
    mirror = command("mirror", _mirror, "open Mirror, the robot's own page, in your browser")
    _robot_argument(mirror)
    mirror.add_argument("--no-open", action="store_true", help="print its address only (with --json, too)")
    ls = command("ls", _ls, "every topic, with its type, and every service")
    _robot_argument(ls)
    only = ls.add_mutually_exclusive_group()
    only.add_argument("--topics", action="store_true", help="the topics alone")
    only.add_argument("--services", action="store_true", help="the services alone")
    echo = command("echo", _echo, "each message on a topic as it comes; Ctrl-C ends it")
    echo.add_argument("topic")
    ends_after = echo.add_mutually_exclusive_group()
    ends_after.add_argument("--once", action="store_true", help="print one message, then end")
    ends_after.add_argument("--count", type=_count, default=None, metavar="N", help="print N messages, then end")
    echo.add_argument("--seconds", type=_seconds, default=None, help="end after this long")
    echo.add_argument(
        "--timeout", type=_seconds, default=None,
        help="wait this long for the topic to appear and for each message, then end as a failure "
        f"(default: for ever, a topic not there yet too, until it comes; with --once, {_ONCE_WITHIN:g} s)",
    )
    hz = command("hz", _hz, "how many messages a second a topic says; Ctrl-C ends it")
    hz.add_argument("topic")
    hz.add_argument("--window", type=int, default=100, help="how many messages the rate is taken over")
    hz.add_argument("--seconds", type=_seconds, default=None, help="end after this long")
    hz.add_argument("--timeout", type=_seconds, default=None, help="wait this long for the topic to appear (default: until it does)")
    pub = command(
        "pub", _pub,
        "put one message on the robot's bus; a listener that subscribes after it misses it, unless --latest",
    )
    pub.add_argument("topic")
    pub.add_argument("message", help="the message, as JSON")
    pub.add_argument(
        "--latest", action="store_true",
        help="a topic you make keeps its newest message, given at once to who listens later: use it for "
        "a value later listeners must see (default: an event, seen only by who already listens)",
    )
    call = command("call", _call, "call a service and print its answer")
    call.add_argument("service")
    call.add_argument("request", nargs="?", default="{}", help="the request, a JSON object (default {})")
    call.add_argument(
        "--timeout", type=_seconds, default=None,
        help="seconds to wait (default 30; voice/say 35, past the 30 s after which the voice gives up a line)",
    )
    call.add_argument(
        "--no-wait", action="store_true",
        help="a gesture or move on body/mood: don't wait for the body's word on whether it played",
    )
    say = command("say", _say, "have the robot say a sentence: pai say 'Time for a walk'")
    say.add_argument("text", nargs="+", help="the words, said as written (voice/say)")
    say.add_argument(
        "--timeout", type=_seconds, default=35.0,
        help="seconds to wait (default 35, past the 30 s after which the voice gives up a line)",
    )
    fast = command("fast", _fast, "think fast: a line from the voice's chat model, as the robot, in about a second")
    fast.add_argument("prompt")
    fast.add_argument("--system", default=None, help="your own instructions, after the robot's character")
    fast.add_argument("--no-persona", action="store_true", help="a plain model call, not as the robot (for JSON, labels)")
    fast.add_argument("--say", action="store_true", help="the robot says the answer too, word for word, once it is printed (default: it doesn't)")
    fast.add_argument("--timeout", type=_seconds, default=30.0, help="seconds to wait (default 30)")
    slow = command("slow", _slow, "think slow: a task for the robot's agent, each step, then its answer")
    slow.add_argument("task")
    slow.add_argument("--timeout", type=_seconds, default=600.0, help="seconds to wait (default 600)")
    slow.add_argument(
        "--say", action="store_true",
        help="the robot says the finished answer, as its task news does: at a quiet moment, someone there "
        "(default: it doesn't; a robot from before the 3 Dec evening build says it anyway, and pai slow says so first)",
    )
    move = command("move", _move, "play a move: frames of degrees from standing, and say whether it played")
    move.add_argument(
        "frames",
        help="JSON frames of degrees: head pitch (up), head roll, base yaw (right), shoulder, elbow; the first "
        "and last all zero. The whole move, (frames - 1) x --step-ms, lasts 1.5 to 10 s, such as "
        "'[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]': a look right, then left "
        "(body/joint_states lists the joints in another order: base_yaw, shoulder, elbow, head_roll, head_pitch)",
    )
    move.add_argument("--step-ms", type=int, default=600, help="milliseconds from one frame to the next, 40 to 1000 (default 600); a longer move needs more frames")
    move.add_argument(
        "--name", default="move",
        help="the move's name, like a file's: reuse it; new frames under it replace the move (default move)",
    )
    move.add_argument("--timeout", type=_seconds, default=30.0, help="seconds to wait (default 30)")
    move.add_argument("--no-wait", action="store_true", help="don't wait for the body's word on whether it played")
    move.add_argument("--priority", choices=client.PRIORITIES, default=None, help="how much it matters to the body, lowest first: a skill gives way to talk")
    move.add_argument("--source", default=None, help="who asks, such as skill:my-dance (1 to 64 bytes)")
    deploy = command("deploy", _deploy, "run a program on the robot: a file, or a folder with main.py")
    deploy.add_argument("path", help="the program: a .py file, or a folder")
    deploy.add_argument("--name", default=None, help="its name on the robot (default: the file's or folder's)")
    deploy.add_argument("--entry", default=None, help="the file to run (default: the file itself, or main.py)")
    deploy.add_argument(
        "--always", action="store_true",
        help="start it again after any exit, for a program that should keep running "
        "(default: only after a failure; an exit 0 is the program done)",
    )
    deploy.add_argument(
        "--timeout", type=_seconds, default=60.0,
        help="seconds each of the robot's two answers may take, once the files have gone out (default 60)",
    )
    _robot_argument(command("apps", _apps, "the programs on the robot, and how each is"))
    logs = command("logs", _logs, "a program's output: its last 200 lines, then, with -f, each new one")
    logs.add_argument("name")
    logs.add_argument("-f", "--follow", action="store_true", help="go on with each new line until Ctrl-C")
    logs.add_argument("--seconds", type=_seconds, default=None, help="go on with each new line for this long")
    for verb, run, text in (
        ("start", _start, "start a program on the robot"),
        ("stop", _stop, "stop a program on the robot; it stays there"),
        ("rm", _rm, "stop a program and remove it from the robot"),
    ):
        command(verb, run, text).add_argument("name")
    from . import info_cli  # pai info <name>, from catalog.json

    info_cli.add(command)
    from . import skill_cli  # pai skill check|push|ls|rm, in a module of its own

    skill_cli.add(command, common)
    from . import app_cli  # pai app check|pack|submit, pai login|logout: the Store, in a module of its own

    app_cli.add(command, common)
    return parser


# The commands.


# How long each address has to take a connection on the bridge's port, and how many are asked at once.
_KNOCK_SECONDS = 1.0
_KNOCKS_AT_ONCE = 128


def _own_address() -> str | None:
    """This computer's address on the network its traffic leaves by; None without one. Connecting a
    UDP socket picks the route and sends nothing."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        try:
            probe.connect(("192.0.2.1", 9))  # an address for documentation: never answered
        except OSError:
            return None
        return probe.getsockname()[0]


def _own_prefix(own: str) -> int:
    """How long the prefix of ``own``'s network is, as the system says it (ip on Linux, ifconfig on a
    Mac); 24 where neither says."""
    for command in (["ip", "-4", "-o", "addr", "show"], ["ifconfig"]):
        try:
            said = subprocess.run(command, capture_output=True, text=True, timeout=2, check=False).stdout
        except (OSError, subprocess.SubprocessError):
            continue
        linux = re.search(rf"\binet {re.escape(own)}/(\d+)", said)
        if linux:
            return int(linux.group(1))
        mac = re.search(rf"\binet {re.escape(own)} netmask 0x([0-9a-f]{{8}})", said)
        if mac:
            return bin(int(mac.group(1), 16)).count("1")
    return 24


# Never looked along: the shared range, which carriers and some VPNs use.
_SHARED = ipaddress.ip_network("100.64.0.0/10")
# The widest network looked along whole: 1,022 addresses. A wider one is looked along only that far
# around this computer's own address.
_WIDEST_PREFIX = 22


def _neighbours(own: str | None) -> list[str]:
    """The other addresses of the network this computer is on, by its own prefix, a /22 at most.
    Whatever its numbers: a network need not be numbered in the private ranges, nor be a /24.
    None for loopback, link-local, shared or point-to-point addresses."""
    if own is None:
        return []
    address = ipaddress.ip_address(own)
    if address.is_loopback or address.is_link_local or address in _SHARED:
        return []
    prefix = _own_prefix(own)
    if prefix > 30:  # a VPN's one address: no neighbours to ask
        return []
    network = ipaddress.ip_network(f"{own}/{max(prefix, _WIDEST_PREFIX)}", strict=False)
    return [str(each) for each in network.hosts() if each != address]


def _is_bridge(address: str, port: int) -> bool:
    """Whether a robot's bridge answers there: something takes the connection and says it is one."""
    try:
        socket.create_connection((address, port), timeout=_KNOCK_SECONDS).close()
        with client.connect(_hostport(address, port), timeout=3) as lamp:
            return str(lamp.server_info.get("name", "")).endswith("lamp-bridge")
    except (OSError, LampError):
        return False


def _lamp_name(address: str, port: int = 5353) -> str:
    """The robot's own name, lamp-xxxx.local, as it answers mDNS when asked at its address who that
    address is (a system's own reverse lookup does not say it on every network); else the address."""
    reverse = ipaddress.ip_address(address).reverse_pointer.split(".")
    asked = b"".join(bytes([len(label)]) + label.encode() for label in reverse) + b"\0"
    query = b"\0\1\0\0\0\1\0\0\0\0\0\0" + asked + b"\0\x0c\0\1"  # one question: PTR, IN
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        probe.settimeout(1.0)
        try:
            probe.connect((address, port))  # only this address's answer is read
            probe.send(query)
            answer = probe.recv(1500)
        except OSError:
            return address
    for match in re.finditer(rb"([\x01-\x3f])([a-zA-Z0-9][a-zA-Z0-9-]{0,62})\x05local\0", answer):
        if match[1][0] == len(match[2]) and not match[2].endswith(b"-"):
            return match[2].decode() + ".local"
    return address


def _lamps_here(port: int = client.DEFAULT_PORT) -> list[tuple[str, str]]:
    """The robots answering on this network, as (name or address, address)."""
    addresses = _neighbours(_own_address())
    if not addresses:
        return []
    with ThreadPoolExecutor(max_workers=_KNOCKS_AT_ONCE) as knocks:
        answered = [address for address, yes in zip(addresses, knocks.map(lambda each: _is_bridge(each, port), addresses)) if yes]
    return [(_lamp_name(address), address) for address in answered]


def _robots(args: argparse.Namespace) -> int:
    found = []
    seen = set()
    for name, address in _lamps_here():
        if address in seen:
            continue
        seen.add(address)
        try:
            kind = robots.identify(address)
        except (LampError, OSError):
            continue  # A bridge that went away is not a selectable target.
        found.append({"name": name, "kind": kind, "address": address})
    if args.json:
        _print_json(found)
    elif not found:
        return terminal.problem(OK, "Looking for robots", "No robots found on this network.\nCheck setup and Wi-Fi.",
                                "pai sim --background")
    else:
        print("Looking for robots... done\n")
        names = [row["name"].removesuffix(".local") for row in found]
        if len(names) == 1:
            print(f"Found {terminal.bold(names[0], sys.stdout)} on your network.")
        else:
            print(f"Found {len(names)} robots on your network:\n")
            for name in names:
                terminal.detail(terminal.bold(name, sys.stdout), sys.stdout)
        example = names[0] if len(names) == 1 else "lamp-xxxx"
        terminal.step("Connect to yours (its name is on the label)", f"pai use {example}", sys.stdout)
    return OK


def _use(args: argparse.Namespace) -> int:
    if args.clear:
        robots.save(None)
        target = kind = None
    else:
        target, kind = robots.choose(args.robot)
    override = robots.environment()
    if args.json:
        _print_json({"robot": target, "kind": kind, "overridden": bool(override)})
    else:
        if target:
            name = _display_name(target)
            print(f"Selecting {name}... done")
        else:
            print("Clearing your saved robot... done")
        if override:
            print("\nThis terminal still uses the robot set by ROBOT.")
        elif target:
            terminal.step("Watch it in your browser", "pai mirror", sys.stdout)
    return OK


def _display_name(target: str) -> str:
    """Use a label where possible. A connection address is not a robot name."""
    host = urlsplit(client._url(target, client.DEFAULT_PORT)).hostname or ""
    if host in ("127.0.0.1", "localhost", "::1"):
        return "your virtual lamp"
    try:
        ipaddress.ip_address(host)
    except ValueError:
        return terminal.bold(host.removesuffix(".local"), sys.stdout)
    return "your robot"


def _destination(args: argparse.Namespace) -> str:
    if args.target:
        return robots.local(args.target)
    value, _ = robots.default()
    return robots.local(value)


def _hello(args: argparse.Namespace) -> int:
    """Nod on an explicitly named robot or the only simulator when nothing is selected.
    Without an explicit name, never move a saved or discovered physical robot."""
    target = args.target or robots.environment()
    if not target and not robots.selected():
        target = robots.simulator()
    if target:
        name = address = robots.local(target)
    else:
        found = _lamps_here()
        if not args.json:
            if not found:
                return terminal.problem(UNREACHABLE, "Saying hello", "No robot found on this network.\nCheck your robot's Wi-Fi.",
                                        "pai sim --background")
            names = [each.removesuffix(".local") for each, _ in found]
            listed = "\n".join(terminal.bold(each, sys.stderr) for each in names)
            example = names[0] if len(names) == 1 else "lamp-xxxx"
            return terminal.problem(USAGE, "Saying hello", f"No robot moved.\nMatch the name on your label:\n{listed}",
                                    f"pai hello {example}")
        if not found:
            mac = "; on a Mac, allow your terminal in System Settings > Privacy & Security > Local Network" if sys.platform == "darwin" else ""
            return _fail(UNREACHABLE, "no robot found. Check that setup is complete and this computer is on the "
                         f"robot's Wi-Fi (a VPN can hide it){mac}. Or name it: pai hello lamp-xxxx (from its label). "
                         f"No robot: pai sim", args.json)
        if len(found) > 1:
            listed = ", ".join(each if each == at else f"{each} ({at})" for each, at in found)
            return _fail(USAGE, f"{len(found)} robots here, so none was moved: {listed}. No robot of your own "
                         f"(these may be someone else's)? Run pai sim. Yours is one of them? Say which, by the "
                         f"name on its label: pai hello lamp-xxxx", args.json)
        name, address = found[0]
        shown = name if name == address else f"{name} ({address})"
        return _fail(USAGE, f"one robot here, {shown}, and it was not moved. No robot of your own (this may be "
                     f"someone else's)? Run pai sim. Yours (see the name on its label)? pai hello {name}", args.json)
    with client.connect(address, timeout=5) as lamp:
        bodiless = "body/mood" not in lamp.services()
        if not bodiless:
            asleep = lamp._asleep()
            try:
                lamp.gesture("nod", timeout=15)
            except ServiceError as error:
                # The product's bridge offers body/mood on every robot; on one with no body part
                # (an Intern) the socket isn't there (#11086). A lamp has a body, and so may a robot
                # that doesn't say its kind: there the same answer means its body program has
                # stopped, failed or is restarting, which is an error, never "cannot nod".
                if "no such socket" not in str(error):
                    raise
                if robots.kind(lamp.server_info) in ("lamp", "unknown"):
                    raise ServiceError(f"its body program isn't answering ({error}); see pai ls --services") from error
                bodiless = True
        if bodiless:
            if args.json:
                _print_json({"robot": name, "address": address, "moved": False})
            else:
                return terminal.problem(OK, "Saying hello", "Connected, but this robot cannot nod.", "pai ls --services")
            return OK
    if args.json:
        _print_json({"robot": name, "address": address, "moved": True})
        return OK
    print(f"Saying hello to {_display_name(name)}... done")
    if asleep:
        terminal.detail(f"It says it is asleep: {asleep}.", sys.stdout)
    watch = "pai mirror"
    if args.target and re.fullmatch(r"[a-zA-Z0-9.:-]+", target):
        if not target.startswith("127.0.0.1:") or target != robots.simulator():
            watch += " " + target.removesuffix(".local")
    terminal.step("Watch it in your browser", watch, sys.stdout)
    if not sys.stdout.isatty():
        print(_robot_line(name))
    return OK


def _find(args: argparse.Namespace) -> int:
    """Your robot by its name: where it is, and whether its bridge's port answers. The names given
    (lamp-1a2b, or lamp-1a2b.local), else --robot or $ROBOT, else the robot names the
    system's mDNS cache holds, where it has one to read (avahi's). A robot announces no service to
    browse for yet: it answers to its name."""
    named = args.names or [each for each in [_destination(args)] if each]
    names = list(dict.fromkeys(robots.local(each) for each in named)) or _cached_lamps()
    if not names:
        return _fail(FAILED, _NO_NAME, args.json)
    found: list[dict[str, Any]] = []
    failed: list[tuple[str, str]] = []
    for name in names:
        parts = urlsplit(client._url(name, client.DEFAULT_PORT))  # ValueError: not an address (exit 2)
        host, port = parts.hostname or "", parts.port or client.DEFAULT_PORT
        try:
            reached = _reach(host, port, args.seconds)
        except client._LookupTookAll as slow:
            failed.append(_looked_too_long(slow, port, args.seconds))
            continue
        except OSError as error:
            failed.append((f"{host} doesn't resolve ({error})", _UNRESOLVED_FIX + _linux_mdns(host)))
            continue
        if reached.error is not None:  # the OS's own words, and what fixes them
            said, fix = _port_trouble(reached.error, args.seconds, reached.address, port)
            where = _hostport(reached.address, port)
            # An address given is said once (the Mac 3 tester: "192.0.2.10 is 192.0.2.10").
            named_as = "" if reached.tried == [host] else f"{host} is {' or '.join(reached.tried)}, but "
            failed.append((f"{named_as}{where} {said}", fix))
            continue
        found.append({"name": host, "address": reached.address, "port": port})
    if args.json:  # JSON Lines: the robots found, then each failure as its own document
        if found:
            _print_json(found)
        for said, fix in failed:
            _print_json({"error": said, "fix": fix, "exit": UNREACHABLE})
    else:
        width = max((len(each["name"]) for each in found if each["name"] != each["address"]), default=0)
        for each in found:
            at = each["address"] if each["port"] == client.DEFAULT_PORT else _hostport(each["address"], each["port"])
            print(at if each["name"] == each["address"] else f"{each['name']:<{width}}  {at}")
    for said, fix in failed:
        print(f"pai: {said}\n      fix: {fix}", file=sys.stderr)
    return OK if found else UNREACHABLE


# A name lookup this slow is said, with the address to use instead.
_SLOW_LOOKUP = 1.0
_UNRESOLVED_FIX = "check the name on the robot's label; or use its IP address, from your router's list of devices"
# How long doctor and mirror take to find the robot's port: its name's lookups and every address.
_TRY_SECONDS = 3.0


def _looked_too_long(slow: client._LookupTookAll, port: int, within: float) -> tuple[str, str]:
    """A lookup that took all the time, so no address it found was tried, said with its fix: the
    address it found, which needs no lookup."""
    at = slow.found[0] if port == client.DEFAULT_PORT else _hostport(slow.found[0], port)
    return (
        f"{slow.host} is {' or '.join(slow.found)}, but looking it up took {slow.looked:.1f} s, all of the "
        f"{within:g} s given, so it wasn't tried",
        f"use its address, which needs no lookup: --robot {at}, or export ROBOT={at}",
    )


def _linux_mdns(host: str) -> str:
    return "; on Linux, .local names need avahi and nss-mdns" if host.endswith(".local") and sys.platform.startswith("linux") else ""


def _cached_lamps() -> list[str]:
    """The robot names the system's mDNS cache holds now, read without asking the
    network: avahi's (avahi-browse), on Linux; none where there is no cache to read."""
    browse = shutil.which("avahi-browse")
    if browse is None:
        return []
    try:
        ran = subprocess.run(
            [browse, "--all", "--cache", "--parsable", "--no-db-lookup"],
            capture_output=True, text=True, timeout=3, check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return []
    named = set()
    for line in ran.stdout.lower().splitlines():
        fields = line.split(";")
        if len(fields) < 6 or fields[5] != "local":
            continue
        name, service = fields[3:5]
        if _LAMP_NAME.fullmatch(name) or (service == "_autonomous._tcp" and robots.local(name) == name + ".local"):
            named.add(name)
    return sorted(f"{name}.local" for name in named)


def _doctor(args: argparse.Namespace) -> int:
    """Each check on the way to the robot, and a one-line fix for each that fails;
    then notes on the robot itself (asleep), which fail nothing."""
    from importlib.metadata import PackageNotFoundError, version

    checks: list[dict[str, Any]] = []

    def check(ok: bool, said: str, fix: str = "", *, note: bool = False) -> bool:
        checks.append({"ok": ok, "said": said, **({"fix": fix} if fix and (note or not ok) else {}), **({"note": True} if note else {})})
        return ok

    def done(code: int) -> int:
        _report(checks, args.json)
        return code

    try:
        sockets = version("websockets")
    except PackageNotFoundError:
        sockets = "missing"
    major = int(sockets.split(".")[0]) if sockets[:1].isdigit() else 0
    python = ".".join(str(part) for part in sys.version_info[:3])

    code = OK
    if not check(
        sys.version_info >= (3, 10) and 15 <= major < 17,
        f"python {python}, websockets {sockets}, {DISTRIBUTION} {__version__}",
        "in this venv: pip install 'websockets>=15,<17' (Python 3.10 or newer)",
    ):
        code = FAILED
    target = _destination(args)
    if not check(bool(target), f"the robot: {target}" if target else "no robot given",
                 "your robot's name is on its label: --robot lamp-xxxx.local, or export ROBOT=lamp-xxxx.local"):
        return done(USAGE)
    try:
        parts = urlsplit(client._url(target, client.DEFAULT_PORT))
    except ValueError as error:
        check(False, str(error), "a name, lamp-xxxx.local, or an IP address, with :port if it has its own")
        return done(USAGE)
    host, port = parts.hostname or "", parts.port or client.DEFAULT_PORT
    try:
        reached = _reach(host, port, _TRY_SECONDS)
    except client._LookupTookAll as slow:
        check(False, *_looked_too_long(slow, port, _TRY_SECONDS))
        return done(UNREACHABLE)
    except OSError as error:
        check(False, f"{host} doesn't resolve ({error})", _UNRESOLVED_FIX + _linux_mdns(host))
        return done(UNREACHABLE)
    address, said_all = reached.address, " or ".join(reached.tried)
    if reached.looked >= _SLOW_LOOKUP:  # every command by name pays it: the address is quicker
        at = address if port == client.DEFAULT_PORT else _hostport(address, port)
        check(True, f"{host} is {said_all}, but looking it up took {reached.looked:.1f} s",
              f"export ROBOT={at}, and open Mirror at {_page(address, port)}", note=True)
    else:
        check(True, f"{host} is {said_all}" if reached.tried != [host] else f"the address is {host}")
    if reached.error is not None:
        said, fix = _port_trouble(reached.error, _TRY_SECONDS, reached.address, port)
        check(False, f"{_hostport(address, port)} {said}", fix)
        return done(UNREACHABLE)
    check(True, f"{_hostport(address, port)} takes connections")
    try:
        with client.connect(_hostport(address, port), timeout=5) as lamp:
            name, protocol = lamp.server_info.get("name", "a bridge"), lamp.protocol
            topics, services = lamp.topics(), lamp.services()
            theirs = _lamps_library(lamp, address, port)
            asleep = lamp._asleep()
            stance = lamp._stance()
            hand = lamp._kept("body/hand")
            thinking = _think_fast(lamp)
            features = lamp.features()
    except LampError as error:
        check(False, f"the bridge doesn't answer: {error}", "port 8765 must be the robot's bridge: pai mirror opens its page")
        return done(UNREACHABLE)
    check(True, f"the bridge answers: {name}, {protocol}, {len(topics)} topics, {len(services)} services")
    said, fix = thinking
    check(True, said, fix, note=not said.startswith("think fast is on"))
    if theirs is not None:
        if client._older(__version__, theirs) and ".dev" in theirs:
            # A development robot carries main's library, numbered for the next release: PyPI has no
            # such build, so there's nothing to install, and an older kit here is expected.
            check(True, f"your robot carries a development build of {DISTRIBUTION}, {theirs}, newer than "
                  f"{__version__} here: no published build matches it yet", note=True)
        elif client._older(__version__, theirs):
            upgrade = install_line(theirs)
            check(False, f"{DISTRIBUTION} {__version__} here is older than your robot's {theirs}", upgrade)
            code = FAILED
        elif client._older(theirs, __version__):
            check(True, f"{DISTRIBUTION} {__version__} here is newer than your robot's {theirs}: pai deploy takes it along", note=True)
        else:
            check(True, f"{DISTRIBUTION} {__version__} here, as on your robot")
    if asleep:
        check(True, f"{asleep}: it drops gestures and moves until it wakes", 'say "Hey Lamp" to wake it', note=True)
    for said, fix in stance:
        check(True, said, fix, note=True)
    if args.features:
        _features(features, check)
    if isinstance(hand, dict) and hand.get("pushed") is True:  # body/hand, as the body feels it
        check(True, "the body thinks a hand holds it: moves will be dropped until it lets go",
              "let go of the robot; if nobody holds it, move it gently back to standing", note=True)
    return done(code)


def _features(features: frozenset[str] | None, check: Callable[..., bool]) -> None:
    """What the robot's bridge says it does (serverInfo's metadata ``features``), each said, and
    plainly what a page of the kit leans on that it doesn't: notes, which fail nothing."""
    if features is None:
        check(True, "an older bridge: features unknown", "what a page says of deploy restarts and kept topics may not hold here", note=True)
        return
    for name in sorted(features):
        does = client.FEATURES.get(name, ("",))[0]
        check(True, f"feature {name}" + (f": {does}" if does else ""))
    for name, (_, without) in client.FEATURES.items():
        if name not in features:
            check(True, f"no {name}: {without}", "a newer bridge, from an update of the robot, does it", note=True)


def _forward(args: argparse.Namespace) -> int:
    """Your robot's bridge on this computer, 127.0.0.1, until Ctrl-C: each connection here is
    carried to the robot's port as it is, bytes both ways (the standard library only). For Python
    a Mac keeps from the network: Local Network allows apps one by one, and Python under tmux,
    SSH or an agent isn't one; run this from an allowed terminal, and the others reach the robot
    at the address it says."""
    target = _target(args)
    try:
        parts = urlsplit(client._url(target, client.DEFAULT_PORT))
    except ValueError as error:
        raise _Usage(str(error)) from None
    host, port = parts.hostname or "", parts.port or client.DEFAULT_PORT
    try:
        reached = _reach(host, port, _TRY_SECONDS)
    except OSError as error:
        return _fail(UNREACHABLE, f"{host} doesn't resolve ({error}); {_UNRESOLVED_FIX}", args.json)
    if reached.error is not None:
        said, fix = _port_trouble(reached.error, _TRY_SECONDS, reached.address, port)
        return _fail(UNREACHABLE, f"{_hostport(reached.address, port)} {said}; {fix}", args.json)
    lamp_at = (reached.address, port)
    try:
        here = socket.create_server(("127.0.0.1", args.port))
    except OSError as error:
        return _fail(FAILED, f"no forward on port {args.port}: {error}", args.json)
    here.settimeout(0.25)  # Ctrl-C is acted on between waits (it may come to another thread)
    at = f"127.0.0.1:{here.getsockname()[1]}"
    try:
        if args.json:
            _print_json({"robot": at, "to": _hostport(*lamp_at)})
        else:
            print(f"export ROBOT={at}", flush=True)
            _note(f"forwarding {at} to {host} ({_hostport(*lamp_at)}); Ctrl-C ends it")
        while True:
            try:
                near, _ = here.accept()
            except socket.timeout:
                continue
            threading.Thread(target=_carry, args=(near, lamp_at), name="pai forward", daemon=True).start()
    except KeyboardInterrupt:  # how it ends
        return OK
    finally:
        here.close()


def _carry(near: socket.socket, lamp_at: tuple[str, int]) -> None:
    """One connection here, carried to the robot and back until either side ends it."""
    try:
        far = socket.create_connection(lamp_at, timeout=_TRY_SECONDS)
    except OSError:
        near.close()
        return
    far.settimeout(None)
    near.settimeout(None)

    def pump(source: socket.socket, sink: socket.socket) -> None:
        try:
            while data := source.recv(65536):
                sink.sendall(data)
        except OSError:
            pass
        finally:
            for each in (source, sink):
                try:
                    each.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass

    back = threading.Thread(target=pump, args=(far, near), daemon=True)
    back.start()
    pump(near, far)
    back.join()
    near.close()
    far.close()


def _think_fast(lamp: client.Lamp) -> tuple[str, str]:
    """Whether think fast runs on the robot, by its socket (the RC1 developer's run: "no such
    socket" was found only by asking it a question). A request without a prompt asks nothing of
    the model: pai-tasks' think socket refuses it ("invalid_request"), and the bridge says "no
    such socket" when that isn't there."""
    if "think/fast" not in lamp.services():
        return "think fast: this robot's bridge has none", ""
    try:
        lamp.call("think/fast", {}, timeout=3)
    except ServiceError as error:
        if "no such socket" in str(error):
            return ("think fast is off: the robot's think socket isn't there, so pai fast and pai.think_fast fail",
                    "think slow still answers: pai slow, pai.think_slow")
        return f"think fast: not known ({error})", ""
    except LampError as error:
        return f"think fast: not known ({error})", ""
    return "think fast is on: pai fast, pai.think_fast", ""


def _lamps_library(lamp: client.Lamp, address: str, port: int) -> str | None:
    """The library the robot's bridge carries, by its version: as its serverInfo says it
    (metadata's ``library_version``, with ``library`` its distribution, as the bridge's
    version.rs gives them and GET /version too; an earlier draft's ``lamp_library`` after), or as
    the wheel it serves at /pip/ is named; None from a bridge that says none of these."""
    return client.lamps_library(lamp.server_info.get("metadata") or {}, _hostport(address, port))


class _Reached:
    """Where a name's port was reached: every address tried, in turn, the one that took the
    connection (else the first tried, with its error), and how long the name's lookups took."""

    def __init__(self) -> None:
        self.tried: list[str] = []
        self.address = ""
        self.error: OSError | None = None
        self.looked = 0.0


def _reach(host: str, port: int, within: float) -> _Reached:
    """Try ``host``'s port at each address it resolves to, in turn, as connecting does, until one
    takes a connection, every connection within one deadline, ``within`` seconds. A .local
    name's IPv4 addresses are asked for first, alone (a robot answers mDNS's A question and not
    AAAA, and a system asking both waits 5 s for the second); only when every one of them fails,
    or there are none, and time is left, is the name asked for all its addresses, IPv6 too, and
    those not tried yet are. A name lookup itself can't be cut short; none starts once the time
    is spent. OSError when the name resolves to nothing at all, as its lookup said it, though
    that took all the time (on a Mac an unanswered name takes about 5 s); client._LookupTookAll
    when a lookup found addresses only once the time was spent, so none was tried: never a
    silence of the robot's where nothing was asked of it (the second reader's P2 on #9468 at
    0f3be47d99). ``tried`` holds only addresses tried."""
    deadline = time.monotonic() + within
    reached = _Reached()
    failures: list[tuple[str, OSError]] = []
    untried: list[str] = []  # found with no time left to try them

    def lookup(family: int) -> list[str]:
        started = time.monotonic()
        try:
            return list(dict.fromkeys(each[4][0] for each in socket.getaddrinfo(host, port, family, socket.SOCK_STREAM)))
        finally:
            reached.looked += time.monotonic() - started

    def attempt(addresses: list[str]) -> bool:
        for address in addresses:
            if address in reached.tried or address in untried:
                continue
            left = deadline - time.monotonic()
            if left <= 0:
                untried.append(address)
                continue
            reached.tried.append(address)
            try:
                socket.create_connection((address, port), timeout=left).close()
            except OSError as error:
                failures.append((address, error))
                continue
            reached.address = address
            return True
        return False

    def failed() -> _Reached:
        if not failures:
            if untried:  # the lookup took the time, not the robot: nothing was asked of it
                raise client._LookupTookAll(host, untried, reached.looked)
            raise OSError(f"{host} has no address")  # as getaddrinfo itself would say
        reached.address, reached.error = failures[0]  # the first tried, as connecting would say
        return reached

    if host.lower().endswith(".local"):
        unresolved: OSError | None = None
        try:
            if attempt(lookup(socket.AF_INET)):
                return reached
        except OSError as error:
            unresolved = error  # no IPv4 address: the usual way, while time is left
        if time.monotonic() >= deadline:  # the time is spent: no fallback lookup starts
            if unresolved is not None:
                raise unresolved  # the name doesn't resolve, as its lookup said
            return failed()
    try:
        everything = lookup(socket.AF_UNSPEC)
    except OSError:
        if failures or untried:  # IPv4 addresses there were, and none took a connection
            return failed()
        raise
    if attempt(everything):
        return reached
    return failed()


_CLOSED_PORT_FIX = (
    "check the address and make sure both devices are on the same network. "
    "For pai sim or pai forward, keep it running and copy its export ROBOT line"
)
# macOS's Local Network privacy, said as the start page says it (the Mac 3 tester: "open a new
# terminal" here, "a new tab isn't enough" there).
_LOCAL_NETWORK_FIX = (
    "allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network, then quit the app "
    "and open it again; a new tab or window isn't enough"
)


def _port_trouble(
    error: OSError, within: float = _TRY_SECONDS, address: str | None = None, port: int = client.DEFAULT_PORT
) -> tuple[str, str]:
    """What a refused or failed connection to the bridge's port says, and its fix."""
    if isinstance(error, ConnectionRefusedError):
        return "refuses connections: nothing listens there", _CLOSED_PORT_FIX
    if isinstance(error, TimeoutError):
        return f"doesn't answer within {within:g} s", "check that the robot is on, and on the same network as this computer"
    if error.errno == errno.EHOSTUNREACH and _on_macos():
        if _under_tmux_or_ssh():
            return "is out of reach: No route to host", _tunnel_fix(address, port)
        return "is out of reach: No route to host", _LOCAL_NETWORK_FIX
    if error.errno in (errno.EHOSTUNREACH, errno.ENETUNREACH):
        return f"is out of reach: {error.strerror}", "this computer and the robot are on different networks: join the robot's Wi-Fi"
    return f"can't be reached: {error}", "check that the robot is on, and on the same network as this computer"


def _on_macos() -> bool:
    return sys.platform == "darwin"


def _under_tmux_or_ssh() -> bool:
    """Whether this shell runs under tmux or SSH (an agent's shell often does): macOS's Local
    Network can't be granted to a tmux server, nor to what SSH starts."""
    return any(os.environ.get(each) for each in ("TMUX", "SSH_CONNECTION", "SSH_TTY"))


def _tunnel_fix(address: str | None, port: int = client.DEFAULT_PORT) -> str:
    """The way round Local Network for a shell under tmux or SSH: the robot's port through SSH, the
    same port at both ends (a bridge on 9876 is 127.0.0.1:9876 here: Tests' HOLD on #9566)."""
    return (
        "this shell runs under tmux or SSH, which macOS's Local Network can't be allowed for: in another "
        f"terminal run ssh -N -L {port}:127.0.0.1:{port} <user>@{address or '<robot address>'}, then here "
        f"export ROBOT=127.0.0.1:{port} (or run pai forward from a terminal Local Network allows)"
    )


def _hostport(address: str, port: int) -> str:
    return f"[{address}]:{port}" if ":" in address else f"{address}:{port}"


def _page(address: str, port: int) -> str:
    """The robot's page by an address: an IPv6 one's zone (fe80::1%en0) written %25 in the URL, as
    RFC 6874 has it, never a bare % no browser takes (the second reader's P3 on #9468)."""
    return f"http://{_hostport(address.replace('%', '%25'), port)}/"


def _report(checks: list[dict[str, Any]], as_json: bool) -> None:
    if as_json:
        _print_json(checks)
        return
    failed = any(not each["ok"] for each in checks)
    print("Checking your robot... " + ("failed" if failed else "done"))
    print("\nConnection details:")
    retry = ""
    for each in checks:
        said = each["said"]
        if said.startswith("the robot: "):
            said = "the robot: " + terminal.bold(said.removeprefix("the robot: "), sys.stdout)
        terminal.detail(said, sys.stdout)
        fix = each.get("fix", "")
        if fix == _CLOSED_PORT_FIX:
            fix = "Check the address and Wi-Fi.\nIf you use a virtual lamp, make sure it is running."
        if not each["ok"] and not retry:
            if fix.startswith("pip install "):
                retry = fix
                continue
            if fix.startswith("in this venv:"):
                retry = "pip install 'websockets>=15,<17'"
                continue
            retry = "pai robots"
        if fix and said != "no robot given":
            terminal.detail(fix, sys.stdout)
    if retry:
        terminal.step("Try", retry, sys.stdout)
    else:
        terminal.step("Explore topics and services", "pai ls", sys.stdout)


_SIM_PAGE = """<!doctype html><meta charset="utf-8"><title>Simulated lamp</title>
<body style="font: 16px/1.5 system-ui; max-width: 34em; margin: 3em auto; padding: 0 1em">
<h1>The simulated robot</h1>
<p>It is running. This install has no Mirror, the 3D view: install the PhysicalAI SDK's wheel from GitHub, or run <code>pai sim --mirror DIR</code>.</p>
<p>Watch a topic in your terminal: <code>pai echo room/presence</code>. List them all: <code>pai ls</code>.</p>
"""


def _sim_trust() -> str | None:
    """The token of this simulator's trusted clients (testing.FakeBridge's trust), or None: every client is.
    PAI_SIM_TRUST_FILE names a file that holds it, read once and then removed, so that a program running beside the
    simulator as the same user can't read it in the simulator's environment; PAI_SIM_TRUST holds it itself."""
    path = os.environ.get("PAI_SIM_TRUST_FILE", "").strip()
    if path:
        try:
            token = Path(path).read_text().strip()
        except OSError as error:
            raise _Usage(f"PAI_SIM_TRUST_FILE: {error}") from error
        try:
            os.unlink(path)
        except OSError:
            pass
        if not token:
            raise _Usage("PAI_SIM_TRUST_FILE names an empty file")
        return token
    return os.environ.get("PAI_SIM_TRUST", "").strip() or None


def _sim_programs(args: argparse.Namespace) -> int:
    """pai sim programs SOCKET: the host a simulator started with --programs-by runs its programs through,
    as this user (sim_programs), until Ctrl-C."""
    from . import sim_programs

    if not args.value:
        raise _Usage("pai sim programs SOCKET: the socket to listen at")
    if not hasattr(socket, "AF_UNIX") or os.name != "posix":
        raise _Usage("pai sim programs runs on macOS and Linux")
    try:
        allowed = sim_programs.user_id(args.from_user)
    except KeyError:
        raise _Usage(f"no user {args.from_user}") from None
    try:
        sim_programs.serve(args.value, allowed)
    except KeyboardInterrupt:
        pass
    return 0


def _sim(args: argparse.Namespace) -> int:
    """The simulated robot, pai.testing's, on this computer until Ctrl-C: the bridge with a robot's
    topics and services, the body (gestures and moves, said on body/gesture; body/limits; the
    lamp's clock), the ring's word on each light and what it draws, the agent (think slow) and
    the apps (pai deploy's programs, run here as the bridge runs them, ended with it), each taking
    a robot's time unless --fast. Mirror shows its words and can read them aloud. It prints the line that
    points pai and programs at it (the Mac 3 teams' run: a game and a focus buddy built against
    it before any robot; the owner, 3 Dec: "pai fake sounds weird")."""
    if (args.check or args.example) and (args.what != "play" or not args.value or args.value=="stop"):
        raise _Usage("use --example and --check with pai sim play NAME")
    if args.speed is not None and (args.what != "play" or not args.value or not 0.1 <= args.speed <= 100):
        raise _Usage("use pai sim play NAME --speed with a number from 0.1 to 100")
    if args.what == "programs":
        return _sim_programs(args)
    if args.what not in (None, "status", "stop"):
        return _change_room(args)
    if args.value is not None:
        raise _Usage("only scene, play, people, touch, hear and air take a value")
    if args.what or args.background:
        return _sim_background(args)
    from . import sim_background, sim_browser, sim_relay, sim_senses, sim_services, sim_shows, testing  # websockets' server: only here

    # It may run for days: nothing kept. A fixed port, so ROBOT stays true from one start to the next.
    port = client.DEFAULT_PORT if args.port is None else args.port
    trust = _sim_trust()
    try:
        bridge = testing.lamp_bridge(port=port, record=False, fast=args.fast, trust=trust)
    except OSError as error:
        if args.port is not None:
            if not args.json:
                return terminal.problem(FAILED, "Starting your virtual lamp", f"Port {args.port}: {error}", "pai sim")
            return _fail(FAILED, f"no simulated robot on port {args.port}: {error}; "
                         "run pai sim without --port to choose a free port, then copy its ROBOT line", args.json)
        bridge = testing.lamp_bridge(port=0, record=False, fast=args.fast, trust=trust)
    if args.mirror and not (Path(args.mirror) / "index.html").is_file():
        raise _Usage(f"no Mirror build in {args.mirror}: it has no index.html")
    if args.drop:  # as a hand holding the robot: the body's why, and its reason (#9484)
        testing.FakeBody(bridge, drop=True, why="dropped: held by a hand", reason="a hand holds it")
    else:
        testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    # --fast is for tests and CI: it never spends a key's allowance.
    relay, relay_notes = (None, []) if args.fast else sim_relay.find()
    if args.fast:
        pass
    elif relay is None:
        relay_notes.append(sim_relay.NO_KEY)
    else:
        bridge.remove_service("think/fast")
        bridge.add_service("think/fast", relay.think_fast)
    testing.FakeAgent(bridge, ask=relay.think_slow if relay else None)
    bridge.metadata["robot_kind"] = "lamp"
    testing.SimApps(bridge, programs_by=args.programs_by)  # pai deploy runs a program here, as on a robot
    testing.seed_catalog(bridge)  # last: every other topic of the reference, with its example
    sim_services.SimServices(bridge)  # last: every other service in the reference
    sim_senses.room(bridge)
    browser = sim_browser.install(bridge, relay)
    sim_senses.camera(bridge, card=not args.fast)
    if not args.fast:
        sim_senses.ears_and_light(bridge)
    # seed_catalog already declares ears/sudden. A second channel would send two claps.
    bridge.add_topic("room/stood_up", "pai_msgs/StoodUp", kind="event")  # See you's first leave, too
    # What pai mirror opens: Mirror, the kit's own unless --mirror, so it shows the robot in 3D (the
    # product owner, 3 Dec: "how do i see the 3d sim lamp?"); else a page saying why not.
    bridge.pages, bridge.front_page = (Path(args.mirror) if args.mirror else testing.mirror_pages()), _SIM_PAGE
    at = f"127.0.0.1:{bridge.port}"
    with contextlib.suppress(ValueError):  # not the main thread: whoever runs it ends it
        signal.signal(signal.SIGTERM, signal.default_int_handler)  # pai sim stop ends it as Ctrl-C does
    try:
        # Noted for pai sim stop; the background one is held by its own lock, so not noted twice.
        with sim_background.session(at) as stop:
            from . import sim_voice  # the fake bridge and the voice: where a simulator runs

            if args.json:
                ready = {"robot": at}
                if os.name == "nt" and sim_voice.in_background(os.environ):
                    ready["pid"] = os.getpid()  # a venv launcher may have its own PID
                _print_json(ready)
            else:
                _sim_ready(at, background=False, drop=args.drop)
            for note in relay_notes:
                print(note, file=sys.stderr, flush=True)
            if relay is not None:  # off to the side: a slow relay holds nothing up
                threading.Thread(target=lambda: print(relay.check(), file=sys.stderr, flush=True),
                                 name="relay key check", daemon=True).start()
            sim_shows.show(bridge, sys.stderr)  # after the lines above: they stay first
            if not args.fast:
                sim_voice.speak(bridge, relay, sys.stderr, browser)
            if relay is not None:
                if sys.stdin is not None and sys.stdin.isatty() and not sim_voice.in_background(os.environ):
                    threading.Thread(target=sim_voice.talk, name="simulated robot's ears", daemon=True,
                                     args=(bridge, relay, iter(sys.stdin.readline, ""), sys.stderr,
                                           sim_voice.microphone())).start()
            # Wake the main thread regularly for Ctrl-C and Windows stop requests.
            while stop is None or not stop.exists():
                time.sleep(0.25)
        return OK
    except KeyboardInterrupt:  # how it ends
        return OK
    finally:
        bridge.close()


def _change_room(args: argparse.Namespace) -> int:
    from . import sim_background, sim_senses

    scenes = args.what in ("scene", "play")
    if scenes:
        service = f"sim/{args.what}"
        request = {}
        if args.what == "scene" and args.value:
            if args.value.endswith(".json"):
                from .sim_files import read

                try:
                    request = read(Path(args.value))
                    if not isinstance(request, dict) or request.get("scene") != 1:
                        raise ValueError("Expected a scene file.")
                except (OSError, ValueError, RecursionError) as error:
                    return _fail(FAILED, str(error), args.json)
            else:
                request = {"scene": args.value}
        elif args.value:
            request = {"stop": True} if args.value == "stop" else {"moment": args.value, "example": args.example}
        if args.speed is not None:
            request["speed"] = args.speed
    else:
        values = sim_senses.CHANGES[args.what]
        if args.value not in values and not (args.what == "hear" and args.value):
            raise _Usage(f"try pai sim {args.what} {' or '.join(values)}")
        service = "sim/sense"
        request = {"sense": args.what, "value": args.value}
    if args.background or args.fast or args.drop or args.mirror or args.target:
        raise _Usage("use --port to select a running simulator")
    # Never use the configured robot for a simulator command.
    try:
        addresses = {row["robot"] for row in sim_background.running(args.port)}
    except (sim_background.SimFailed, OSError) as error:
        return _fail(FAILED, str(error), args.json)
    if not addresses:
        if scenes and not args.json:
            return terminal.problem(
                FAILED, "Finding your virtual lamp", "No matching simulator is running.", "pai sim --background"
            )
        return _fail(FAILED, "no matching pai sim running; start one with pai sim --background", args.json)
    if len(addresses) != 1:
        raise _Usage("several simulators are running; choose one with --port from pai sim status")
    address = addresses.pop()
    match = re.fullmatch(r"127\.0\.0\.1:([0-9]{1,5})", address)
    if not match or not 0 < int(match[1]) <= 65535:
        raise _Usage("invalid local simulator address")
    with client.connect(address) as here:
        if here.server_info.get("name") != client.SIMULATED_BRIDGE or service not in here.services():
            raise _Usage(
                "this bridge does not support the requested simulator control; restart pai sim with the updated PhysicalAI SDK"
            )
        try:
            result = here.call(service, request)
        except ServiceError as error:
            if not scenes or args.json:
                raise
            return terminal.problem(
                FAILED,
                "Changing your virtual room",
                str(error).partition(". Choose from")[0],
                f"pai sim {args.what}",
            )
        if args.what == "play" and args.value and args.value != "stop" and (args.check or not args.json):
            run = result["run"]
            seen = 0
            while True:
                if not result or result["run"] != run:
                    return _fail(FAILED, "Playback stopped.", args.json)
                if not args.json:
                    for line in result["lines"][seen:]:
                        print("room:", line, flush=True)
                    seen = len(result["lines"])
                if not result["playing"]:
                    break
                time.sleep(0.1)
                result = here.latest("sim/stage")
            if args.json:
                _print_json(result)
            else:
                for goal in result["goals"]:
                    print(f"goal {goal['status']}: {goal['say']}")
            if args.check and any(g["status"] != "met" for g in result["goals"]):
                return FAILED
            return OK
    if args.json:
        _print_json(result)
    elif not scenes:
        print(f"{args.what} {args.value}")
    elif not args.value:
        key = "scenes" if args.what == "scene" else "moments"
        print(f"Available {key}:\n")
        for item in result[key]:
            command = terminal.bold(f"pai sim {args.what} {item['name']}", sys.stdout)
            marker = (
                " (current)" if item["name"] == result.get("scene" if args.what == "scene" else "moment") else ""
            )
            print(f"  {command}  {item['title']}{marker}")
    else:
        if args.what == "play":
            print("Stopping playback... done")
            return OK
        action = "Switching to"
        print(f"{action} {terminal.bold(args.value, sys.stdout)}... done")
        terminal.step("Watch it in your browser", _sim_mirror(address), sys.stdout)
    return OK


def _sim_background(args: argparse.Namespace) -> int:
    from . import sim_background

    try:
        if args.what == "status":
            running = sim_background.running(args.port)
            if args.json:
                _print_json({"running": running})
            elif not running:
                print("No virtual lamp is running.")
            for each in [] if args.json else running:
                where = "in the background" if each["where"] == "background" else "in a terminal"
                print(f"Your virtual lamp is running {where}.")
                if len(running) > 1:
                    port = each["robot"].rsplit(":", 1)[1]
                    terminal.step("Stop it", f"pai sim stop --port {port}", sys.stdout)
            return OK
        if args.what == "stop":
            ended = sim_background.stop(args.port)
            if args.json:
                _print_json({"stopped": ended})
            else:
                print("Stopping your virtual lamp... done" if ended else "No virtual lamp is running.")
            return OK
        options = [] if args.port is None else ["--port", str(args.port)]
        options += ["--fast"] * args.fast + ["--drop"] * args.drop
        if args.mirror:
            options += ["--mirror", str(Path(args.mirror).resolve())]
        if args.programs_by:
            options += ["--programs-by", str(Path(args.programs_by).resolve())]
        said, started = sim_background.start(options)
        if started and not args.fast:  # its own lines go to its log
            from . import sim_relay

            found = sim_relay.find()
            for note in found.notes:
                print(note, file=sys.stderr)
            if found.relay:  # without a key, a background start says nothing more; its log does
                print(f"pai: relay key set (from {found.relay.where}): think fast and slow ask the relay", file=sys.stderr, flush=True)
                trouble = found.relay.trouble()
                if trouble:
                    print(trouble, file=sys.stderr)
    except sim_background.SimFailed as error:
        if not args.json:
            if args.what:
                action = "Stopping your virtual lamp" if args.what == "stop" else "Checking your virtual lamp"
                return terminal.problem(FAILED, action, str(error), "pai sim status")
            reason = f"Log: {error.log}" if isinstance(error, sim_background.StartFailed) else str(error)
            return terminal.problem(FAILED, "Starting your virtual lamp", reason, "pai sim")
        said = "can't say what runs" if args.what == "status" else "no background simulated robot"
        return _fail(FAILED, f"{said}: {error}", args.json)
    if args.json:
        _print_json(said)
    else:
        _sim_ready(said["robot"], background=True, started=started, drop=started and args.drop)
    return OK


def _sim_ready(address: str, *, background: bool, started: bool = True, drop: bool = False) -> None:
    stream = sys.stdout
    if not stream.isatty():
        print(_robot_line(address), flush=True)
        stream = sys.stderr
    print("Starting your virtual lamp... done" if started else "Your virtual lamp is already running.", file=stream)
    if drop:
        terminal.detail("Gestures and moves are disabled.", stream)
    terminal.step("Watch it in your browser", _sim_mirror(address), stream)
    terminal.step("Stop it", "pai sim stop" if background else "Ctrl-C", stream)


def _sim_mirror(address: str) -> str:
    # A saved or explicit robot takes precedence over the local simulator.
    try:
        selected, _ = robots.default()
    except ValueError:  # An unreadable saved choice must not break simulator startup.
        selected = ""
    return "pai mirror" if selected == address else f"pai mirror {address}"


def _robot_line(address: str) -> str:
    if os.name == "nt":
        return "$env:ROBOT = '" + address.replace("'", "''") + "'"
    return f"export ROBOT={address}"


def _mcp(args: argparse.Namespace) -> int:
    from . import mcp_server

    target = _target(args)
    client._url(target, client.DEFAULT_PORT)  # a name that is none fails here, not at the first call
    if args.try_words is not None:
        return mcp_server.try_once(target, args.try_words, actions=args.allow_actions,
                                   private=args.allow_private, as_json=bool(args.json))
    mcp_server.run(target, actions=args.allow_actions, private=args.allow_private)
    return 0


def _mirror(args: argparse.Namespace) -> int:
    target = _target(args)
    parts = urlsplit(client._url(target, client.DEFAULT_PORT))
    host, port = parts.hostname or "", parts.port or client.DEFAULT_PORT
    # Only a name that doesn't resolve fails it (exit 3): a robot Python here can't reach, the
    # browser may (the Mac 3 tester: macOS's Local Network allows each app on its own), so its page
    # is given by address all the same, with why Python couldn't, and the fix.
    note: tuple[str, str] | None = None
    try:
        reached = _reach(host, port, _TRY_SECONDS)
        address = reached.address
        if reached.error is not None:
            said, fix = _port_trouble(reached.error, _TRY_SECONDS, reached.address, port)
            if args.json:
                note = (f"Python here couldn't reach {_hostport(address, port)}: it {said}; your browser may still open the page", fix)
            else:
                note = (f"Could not reach {_hostport(address, port)} from this terminal.\nYour browser may still connect.", fix)
    except client._LookupTookAll as slow:
        address, note = slow.found[0], _looked_too_long(slow, port, _TRY_SECONDS)
    except OSError as error:
        raise NotConnected(f"can't find the robot {host}: it doesn't resolve ({error}); {_UNRESOLVED_FIX}") from None
    # By the address that took the connection: a browser may find no .local name (Chrome says
    # NXDOMAIN) where pai does.
    page = _page(address, port) if host.lower().endswith(".local") else f"http://{parts.netloc}/"
    opened = not (args.no_open or args.json) and webbrowser.open(page)
    tunnel = None if args.json else _tunnel(host, port)
    if tunnel:  # first: over SSH the address below opens only once this line runs
        print(tunnel, file=sys.stderr, flush=True)
    if args.json:
        _print_json({"mirror": page, **({"note": note[0], "fix": note[1]} if note else {})})
    elif sys.stdout.isatty():
        if opened:
            print(f"Opening Mirror for {_display_name(target)}... done")
            print("\nIf your browser didn't open, go to:")
        else:
            print("Open Mirror in your browser:")
        terminal.detail(page, sys.stdout)
    else:
        print(page, flush=True)
    if note is not None:
        if args.json:
            print(f"pai: {note[0]}\n      fix: {note[1]}", file=sys.stderr)
        else:
            detail = note[0]
            if note[1] != _CLOSED_PORT_FIX:
                detail += "\n" + note[1]
            terminal.problem(UNREACHABLE, "Connecting to your robot", detail, "pai doctor " + _hostport(host, port))
    return OK


def _tunnel(host: str, port: int) -> str | None:
    """Over SSH, a page on this computer's own address is out of the browser's reach: the line to
    run on your own computer, with this port and this computer's address as SSH came to it, or
    <this-host> where that is only its own (SSH through a jump host or a tunnel)."""
    came = os.environ.get("SSH_CONNECTION", "").split()
    if host not in ("127.0.0.1", "localhost", "::1") or len(came) != 4:
        return None
    to = came[2]
    try:
        address = ipaddress.ip_address(to.split("%")[0])
        address = getattr(address, "ipv4_mapped", None) or address
        if address.is_loopback or address.is_unspecified:
            to = "<this-host>"
    except ValueError:
        to = "<this-host>"
    named = "" if to == came[2] else " (<this-host>: the name you ssh to)"
    return (f"pai: over SSH, run this on your own computer, then open http://127.0.0.1:{port}/ there:\n"
            f"      ssh -L {port}:127.0.0.1:{port} {getpass.getuser()}@{to}{named}")


def _ls(args: argparse.Namespace) -> int:
    with _connect(args) as lamp:
        topics = [] if args.services else lamp.topics()
        services = [] if args.topics else lamp.services()
    if args.json:
        _print_json(topics if args.topics else services if args.services else {"topics": topics, "services": services})
        return OK
    both = not (args.topics or args.services)
    indent = "  " if both else ""
    width = max((len(each["topic"]) for each in topics), default=0)
    if not both and sys.stdout.isatty():
        what = "topics" if args.topics else "services"
        print(f"Listing {what}... done\n\n{what.title()}:")
        indent = "  "
    if not args.services:
        if both:
            print("Listing topics and services... done\n\nTopics:")
        for each in topics:
            print(f"{indent}{each['topic']:<{width}}  {each['type']}")
    if not args.topics:
        if both:
            print()
            print("Services:")
        for each in services:
            print(f"{indent}{each}")
    return OK


def _echo(args: argparse.Namespace) -> int:
    # --once never waits for ever: a topic that keeps no value, or a bridge that doesn't send it,
    # may say nothing for a long time.
    timeout = args.timeout if args.timeout is not None else (_ONCE_WITHIN if args.once else None)
    # --once is one wait for one message, through a reconnect too; without it, --timeout is each
    # message's, and a reconnect's.
    until = time.monotonic() + timeout if args.once and timeout is not None else None
    ends = None if args.seconds is None else time.monotonic() + args.seconds  # --seconds: a clean end
    runs: list[int] = []
    left_to_print = 1 if args.once else args.count  # None: no end of its own

    def echo(lamp: client.Lamp) -> int:
        nonlocal left_to_print
        # After a reconnect, --once's one wait goes on from where it was.
        wait = timeout if until is None or not runs else max(0.01, until - time.monotonic())
        runs.append(1)
        left = None if ends is None else max(0.01, ends - time.monotonic())
        there = {each["topic"] for each in lamp.topics()}
        # With a name near it, listen() says so itself: one line, not two.
        near = difflib.get_close_matches(args.topic, list(there), n=1, cutoff=0.6)
        if timeout is None and not runs[1:] and args.topic not in there and not near:
            _note(f"no topic {args.topic!r} on this robot yet: waiting for a program to say it "
                  "(pai ls --topics lists what there is; Ctrl-C ends)")
        with lamp.listen(args.topic, seconds=left, timeout=wait) as messages:
            for message in messages:
                if args.json:
                    _print_json(message)
                else:
                    print(_readable(message))
                    print("---", flush=True)
                if left_to_print is not None:  # counted through a reconnect too
                    left_to_print -= 1
                    if left_to_print == 0:
                        break
        return OK

    bound = min((each for each in (until, ends) if each is not None), default=None)
    return _streaming(args, echo, until=bound, idle=None if args.once else timeout)


def _hz(args: argparse.Namespace) -> int:
    if args.window < 2:
        raise _Usage("--window is at least 2 messages")
    times: deque[float] = deque(maxlen=args.window)
    started = time.monotonic()

    def hz(lamp: client.Lamp) -> int:
        # The topic may come later (pai hz first, then the program that says it): --timeout, never
        # past --seconds.
        left = None if args.seconds is None else max(0.01, started + args.seconds - time.monotonic())
        within = min((each for each in (args.timeout, left) if each is not None), default=None)
        lamp._wait_for_topic(args.topic, within)
        with lamp._cond:
            kept = lamp._kind(args.topic) == "latest"
        with lamp.listen(args.topic, timeout=0.2, queue_size=10_000) as messages:
            report = time.monotonic() + 1.0
            new = 0
            while args.seconds is None or time.monotonic() < started + args.seconds:
                try:
                    next(messages)
                    if kept:  # the value the topic kept, sent first on subscribing: not a new one
                        kept = False
                    else:
                        times.append(time.monotonic())
                        new += 1
                except Timeout:
                    pass
                if time.monotonic() >= report:
                    report += 1.0
                    rate = (len(times) - 1) / (times[-1] - times[0]) if len(times) > 1 and times[-1] > times[0] else None
                    if new and rate is None:  # one message so far: a rate takes two
                        continue
                    new = 0
                    if args.json:
                        _print_json({"topic": args.topic, "rate_hz": None if rate is None else round(rate, 3), "window": len(times)})
                    elif rate is None:
                        print("no new messages", flush=True)
                    else:
                        print(f"average rate: {rate:.2f} a second (window: {len(times)})", flush=True)
        return OK

    return _streaming(args, hz, until=None if args.seconds is None else started + args.seconds)


def _pub(args: argparse.Namespace) -> int:
    # The protocol never confirms a message: it is "sent" once it has gone out whole. A connection
    # that fails first fails the command; so does a refusal the bridge says in a status (one
    # naming the topic, within a moment).
    message = _json_arg(args.message, "the message")
    why = client.topic_problem(args.topic)
    if why is not None:
        raise _Usage(why)
    with _connect(args) as lamp:
        made = args.topic not in lamp._channel_of  # a topic this message makes
        sent_at = time.monotonic()
        lamp._went_out(lamp._publish(args.topic, message, latest=args.latest), _OUT_WITHIN)
        refused: list[str] = []
        deadline = time.monotonic() + _REFUSAL_WITHIN
        while time.monotonic() < deadline and not refused:
            refused = [text for text in lamp._said_since(sent_at) if args.topic in text or "not advertised" in text]
            time.sleep(0.02)
    if refused:
        return _fail(FAILED, f"the bridge refused it: {refused[0]}", args.json)
    _print_json({"sent": args.topic}) if args.json else print(f"sent on {args.topic}")
    if made and not args.latest:  # the Mac 1 team: a listener that came a moment later missed it
        _note(f"{args.topic} is new: nobody listened to it yet, and one who does later won't get this "
              "message; --latest keeps it for them")
    return OK


def _call(args: argparse.Namespace) -> int:
    fields = f"; its fields: pai info {args.service}"
    try:
        request = _json_arg(args.request, "the request")
    except _Usage as error:
        raise _Usage(f"{error}{fields}") from None
    if not isinstance(request, dict):
        raise _Usage("the request is a JSON object, such as '{\"text\": \"Hello\"}'" + fields)
    name = _body_name(request) if args.service == "body/mood" and not args.no_wait else None
    with _connect(args) as lamp:
        inside = _namespace(lamp, args.service)
        if inside:  # skills, not a service: its services, and how to call one
            if args.json:
                _print_json({"namespace": args.service.strip("/"), "services": inside})
            else:
                print("\n".join(inside))
                print(f"{args.service.strip('/')} is a group of services, not one: call one by its whole name, as pai call {inside[0]}")
            return OK
        if name is None:
            answer = lamp.call(args.service, request, timeout=_call_timeout(args))
            _print_answer(answer, args)
            unsaid = _unsaid(answer) if args.service == "voice/say" else None
            if unsaid is not None:  # the robot answered, and didn't say it: not done (the RC2 auditor)
                return _fail(FAILED, unsaid, args.json)
            if isinstance(answer, dict) and answer.get("ok") is False:  # exit 1 is "the call failed"
                if args.json:  # the answer, already printed, is this call's one document
                    return FAILED
                return _fail(FAILED, f"{args.service} answered ok: false" + (f": {answer['error']}" if answer.get("error") else ""))
            return OK
        # A gesture or a move: the answer says only that the body has it, which is printed at
        # once; its word on body/gesture, whether it played, may come seconds later.
        event = _await_body(lamp, request, name, args, on_sent=lambda answer: _print_answer(answer, args))
    _print_json(event) if args.json else print(f"played {name}")
    return OK


def _say(args: argparse.Namespace) -> int:
    with _connect(args) as lamp:
        answer = lamp.call("voice/say", {"text": " ".join(args.text)}, timeout=args.timeout)
    _print_answer(answer, args)
    unsaid = _unsaid(answer)
    return _fail(FAILED, unsaid, args.json) if unsaid is not None else OK


def _namespace(lamp: client.Lamp, name: str) -> list[str]:
    """The services under ``name`` when it is a namespace (skills, for skills/call ...) and no
    service of its own; none otherwise."""
    base = name.strip("/")
    services = lamp.services()
    if not base or name in services:
        return []
    return sorted(each for each in services if each.startswith(base + "/"))


def _unsaid(answer: Any) -> str | None:
    """Why voice/say's answer isn't the words said ({"outcome": "spoken"}): dropped, refused,
    muted or expired, with its why; None when they were."""
    outcome = answer.get("outcome") if isinstance(answer, dict) else None
    if outcome == "spoken":
        return None
    why = answer.get("why") if isinstance(answer, dict) else None
    return f"the robot didn't say it: {outcome or 'no outcome'}" + (f" ({why})" if why else "")


def _call_timeout(args: argparse.Namespace) -> float:
    """--timeout, or 30 s; voice/say's 35 s, past the bridge's own 30 s expiry of a line, so its
    outcome ("expired") comes back rather than a timeout here (and no retry says it twice)."""
    if args.timeout is not None:
        return args.timeout
    return client._SAY_WITHIN if args.service == "voice/say" else 30.0


def _print_answer(answer: Any, args: argparse.Namespace) -> None:
    _print_json(answer) if args.json else print(_readable(answer, whole=True), flush=True)


def _body_name(request: dict[str, Any]) -> str | None:
    """The gesture's or the move's name in a body/mood request; None for a mood."""
    gesture, move = request.get("gesture"), request.get("move")
    if isinstance(gesture, str) and gesture:
        return gesture
    if isinstance(move, dict) and isinstance(move.get("name"), str) and move["name"]:
        return str(move["name"])
    return None


def _await_body(
    lamp: client.Lamp, request: dict[str, Any], name: str, args: argparse.Namespace, on_sent: Callable[[Any], Any] | None = None
) -> dict[str, Any]:
    """Ask the body for a gesture or a move, and wait for its word: the over event, or ServiceError
    for a drop, saying why. A robot asleep drops what it's asked: said first, as it may take a while."""
    if args.timeout is None:  # pai call's default, for a gesture or a move
        args.timeout = 30.0
    asleep = lamp._asleep()
    if asleep:
        _note(f"{asleep}: it may drop {name}")
    return lamp._played(request, name, args.timeout, on_sent=on_sent)


def _fast(args: argparse.Namespace) -> int:
    client._check_sentence(args.prompt, "a prompt", "A warm one-line hello")  # before connecting
    with _connect(args) as lamp:
        text = lamp.think_fast(args.prompt, args.system, persona=not args.no_persona, timeout=args.timeout)
        if not args.say:
            _print_json({"text": text}) if args.json else print(text)
            return OK
        if not args.json:
            print(text, flush=True)  # first, then the robot says it
        said = lamp.say(text) if text.strip() else {"outcome": "not said", "why": "the answer is empty"}
    if args.json:
        _print_json({"text": text, "said": said})
    unsaid = _unsaid(said)
    return _fail(FAILED, unsaid, args.json) if unsaid is not None else OK


def _slow(args: argparse.Namespace) -> int:
    client._check_sentence(args.task, "a task", "Check tomorrow's weather")  # before connecting

    def step(each: dict[str, Any]) -> None:
        if args.json:
            _print_json({"step": each})
        elif each.get("kind") == "progress" and isinstance(each.get("about"), str):
            print(f"step {_printable(each.get('n'))}: {_printable(each['about'])}", flush=True)
        else:
            said = f"{_printable(each.get('kind'))} {_printable(each.get('tool') or '')}".rstrip()
            print(f"step {_printable(each.get('n'))}: {said}", flush=True)

    said: list[str] = []

    def state(each: str, seconds: float) -> None:  # as it changes, and every 10 s it stays
        if args.json:
            _print_json({"state": each, "seconds": round(seconds, 1)})
        else:
            print(f"{each}, {seconds:.0f} s" if said and said[-1] == each else each, flush=True)
        said.append(each)

    shown = warnings.showwarning

    def note(message: Any, category: type[Warning], *rest: Any, **more: Any) -> None:
        # The library's word before the task starts (a robot that will say an answer it wasn't asked
        # to say: Tests' HOLD on #9566), said first, here as pai says things.
        if not issubclass(category, LampWarning):
            shown(message, category, *rest, **more)
        elif args.json:
            _print_json({"note": str(message)})
        else:
            print(f"note: {message}", flush=True)

    with warnings.catch_warnings():
        warnings.simplefilter("always", LampWarning)
        warnings.showwarning = note
        with _connect(args) as lamp:
            answer = lamp.think_slow(args.task, on_step=step, timeout=args.timeout, on_state=state, say=args.say)
    if args.json:
        _print_json({"answer": answer})
    else:
        print(answer if answer is not None else "(finished, with no answer)")
    return OK


def _move(args: argparse.Namespace) -> int:
    frames = _json_arg(args.frames, "the frames")
    try:
        request = client.move_request(frames, args.step_ms, args.name, priority=args.priority, source=args.source)  # all the body asks, before connecting
    except (TypeError, ValueError) as error:
        raise _Usage(f"{error}") from None
    with _connect(args) as lamp:
        profile = robots.kind(lamp.server_info)
        if profile not in ("lamp", "unknown") or "body/mood" not in lamp.services():
            raise _Usage("this robot does not offer the lamp's five-joint move; check pai ls --services")
        # A frame past what a move may take a joint, where the robot says, is refused (ValueError:
        # exit 2) and nothing sent; one past a joint's least or most goes only as far as it reaches.
        notes = lamp._reach_notes(request["move"]["frames"])
        for note in notes:
            _note(note)
        if args.no_wait:
            _print_answer(lamp.call("body/mood", request, timeout=args.timeout), args)
            return OK
        event = _await_body(lamp, request, args.name, args)
    if args.json:
        _print_json(event)
    else:
        print(f"played {args.name}" + (", each joint as far as it reaches" if notes else ""))
    return OK


def _deploy(args: argparse.Namespace) -> int:
    try:  # read once, here, before anything connects: what is checked is what is sent
        files, entry, size = client.app_files(args.path, args.entry)
        # A _ in --name becomes -, as one in a file's name does.
        name = client.app_name(args.path) if args.name is None else args.name.replace("_", "-")
    except (OSError, ValueError) as error:
        raise _Usage(str(error)) from None
    if not client._APP_NAME.fullmatch(name):
        raise _Usage(f"an app's name is 1 to 32 of a-z, 0-9 and -, not {name!r}")
    with _connect(args) as lamp:
        was = None if args.json else _deployed_already(lamp, name)
        done = lamp._deploy(name, entry, files, size, timeout=args.timeout, always=args.always)
    if was is not None:
        print(f"replaced the program {name} that was there ({was}); for both, deploy one with --name OTHER", flush=True)
    if args.json:
        _print_json(done)
    else:
        print(f"deployed {name}: {len(files)} file{'s' if len(files) != 1 else ''}, {_size(size)}, runs {entry}", flush=True)
        library = done.get("library") or {}
        if library.get("shipped"):
            print(f"shipped {DISTRIBUTION} {library['shipped']} with the program; the robot has {library['robot']}", flush=True)
        elif library.get("why"):
            theirs = library["robot"] if " " in library["robot"] else f"{DISTRIBUTION} {library['robot']}"  # a former distribution's says its name
            print(f"runs with the robot's {theirs}, older than this {__version__}: {library['why']}", flush=True)
    # Its files are there; whether it runs is the bridge's answer to start it, said as it is.
    trouble = _not_running(done.get("started"), name)
    if trouble is not None:
        return _fail(FAILED, trouble, args.json)
    if args.json:
        return OK
    if _finished(done.get("started")):
        print(f"started {name}, and it has finished already (exit 0); pai logs {name} shows what it said")
    else:
        print(f"started {name}; pai logs {name} -f shows what it says")
    return OK


def _deployed_already(lamp: client.Lamp, name: str) -> str | None:
    """The state of the program ``name`` already on the robot; None when there is none, or the robot
    doesn't say in time (a deploy never waits or fails for this)."""
    try:
        listed = lamp.call("apps/list", {}, timeout=3)
    except client.LampError:
        return None
    for each in listed if isinstance(listed, list) else []:
        if isinstance(each, dict) and each.get("name") == name:
            return str(each.get("state") or "deployed")
    return None


def _finished(status: Any) -> bool:
    """Whether the bridge says a program ended with exit 0, its work done, not to start again
    until asked (#9447): no failure."""
    return isinstance(status, dict) and status.get("state") == "finished"


def _not_running(status: Any, name: str) -> str | None:
    """Why a program the bridge was asked to start isn't running, by the status it answered with
    ({state, pid, last_exit}); None when it runs, has finished (exit 0), or when the answer says
    nothing of it."""
    if not isinstance(status, dict) or "state" not in status:
        return None
    state, pid, last = status.get("state"), status.get("pid"), status.get("last_exit")
    if (state == "running" and pid is not None) or _finished(status):
        return None
    see = f"see pai logs {name}; pai stop {name} stops it while you fix and redeploy"
    then = {"restarting": "the bridge will start it again", "stopped": "it is stopped"}.get(_cell(state), f"it is {_cell(state)}")
    if isinstance(last, dict) and last.get("error"):
        return f"the robot couldn't start {name}: {last['error']}; {then}; {see}"
    if isinstance(last, dict):
        return f"{name} exited as it started ({_last_exit(last, _now())}); {then}; {see}"
    return f"{name} isn't running: it is {_cell(state) or 'in no state said'}, with no process yet; {see}"


def _apps(args: argparse.Namespace) -> int:
    with _connect(args) as lamp:
        found = lamp.apps()
    if args.json or not isinstance(found, list):
        _print_json(found) if args.json else print(_readable(found))
        return OK
    if not found:
        print("no programs on this robot: pai deploy puts one there")
        return OK
    now = _now()  # the robot's times are seconds since 1970 by its clock: close to this one
    columns = ("name", "state", "pid", "restarts", "last exit")
    rows = [
        [
            _cell(each.get("name")),
            _app_state(each, now),
            _cell(each.get("pid")),
            _cell(each.get("restarts")),
            _last_exit(each.get("last_exit"), now),
        ]
        for each in found
        if isinstance(each, dict)
    ]
    widths = [max(len(column), *(len(row[at]) for row in rows)) for at, column in enumerate(columns)]
    for row in [list(columns), *rows]:
        print("  ".join(cell.ljust(width) for cell, width in zip(row, widths)).rstrip())
    for each in found:
        if isinstance(each, dict) and each.get("state") == "restarting":
            name = _printable(each.get("name", "NAME"))
            _note(f"{name} is restarting: run pai logs {name} to see why; "
                  f"pai stop {name} stops restarts while you fix and redeploy")
    return OK


# Linux's signals (the robot's), by number: a laptop's own may number them otherwise.
_SIGNALS = {1: "SIGHUP", 2: "SIGINT", 3: "SIGQUIT", 4: "SIGILL", 6: "SIGABRT", 7: "SIGBUS", 8: "SIGFPE",
            9: "SIGKILL", 11: "SIGSEGV", 13: "SIGPIPE", 14: "SIGALRM", 15: "SIGTERM"}


def _app_state(app: dict[str, Any], now: float) -> str:
    state, started = _cell(app.get("state")), app.get("started")
    if state == "running" and isinstance(started, (int, float)) and not isinstance(started, bool):
        return f"running {_ago(now - started)}"
    return state


def _last_exit(last: Any, now: float) -> str:
    """How a program last ended, as a person says it: "SIGTERM, 3 s ago", "code 3, 1 min ago"."""
    if not isinstance(last, dict):
        return _cell(last)
    at = last.get("at")
    when = f", {_ago(now - at)} ago" if isinstance(at, (int, float)) and not isinstance(at, bool) else ""
    if last.get("error"):
        return f"could not start: {last['error']}{when}"
    signal = last.get("signal")
    if isinstance(signal, int) and not isinstance(signal, bool):
        return f"{_SIGNALS.get(signal, f'signal {signal}')}{when}"
    code = last.get("code")
    return f"code {code}{when}" if code is not None else f"ended{when}"


def _now() -> float:
    return time.time()


def _ago(seconds: float) -> str:
    """A span as a person says it: 14 s, 3 min, 2 h, 3 days."""
    whole = max(0, int(seconds))  # a robot's clock a little ahead of this one's is no time at all
    if whole < 90:
        return f"{whole} s"
    if whole < 90 * 60:
        return f"{round(whole / 60)} min"
    if whole < 36 * 3600:
        return f"{round(whole / 3600)} h"
    return f"{round(whole / 86400)} days"


def _logs(args: argparse.Namespace) -> int:
    # As docker logs: the lines the bridge keeps, then, following, each new one.
    follow = args.follow or args.seconds is not None
    until = None if args.seconds is None else time.monotonic() + args.seconds  # it bounds -f too
    # The lines said lately, by stream, time and text: after a reconnect the bridge gives its kept
    # lines again, and those already said, a run at their start, are left out; nothing else is.
    said: deque[tuple[Any, ...]] = deque(maxlen=_SAID_LINES)
    runs: list[int] = []

    def logs(lamp: client.Lamp) -> int:
        overlap = bool(runs)  # a reconnect: what it gives first was said already
        runs.append(1)
        with lamp.logs(args.name, follow=follow, timeout=0.2 if follow else None) as lines:
            while until is None or time.monotonic() < until:
                try:
                    line = next(lines)
                except Timeout:
                    continue
                except StopIteration:
                    break
                identity = _line_identity(line)
                if overlap:
                    if identity in said:
                        continue
                    overlap = False  # past what was said before: every line from here is new
                said.append(identity)
                _print_json(line) if args.json else print(_log_line(line), flush=True)
        return OK

    return _streaming(args, logs, until=until) if follow else _once(args, logs)


# The most lines of a program kept to know a reconnect's overlap: the bridge keeps 200.
_SAID_LINES = 256


def _line_identity(line: Any) -> tuple[Any, ...]:
    if isinstance(line, dict):
        return (line.get("stream"), line.get("ts"), line.get("line"))
    return (repr(line),)


def _log_line(line: Any) -> str:
    """A program's line as pai prints it: its own stdout plain; the rest marked, [stderr] and the
    bridge's own lines (started, exited, restarting) as [bridge]."""
    if isinstance(line, dict) and "line" in line:
        stream = line.get("stream")
        return ("" if stream in (None, "stdout") else f"[{stream}] ") + str(line["line"])
    return line if isinstance(line, str) else _readable(line)


def _start(args: argparse.Namespace) -> int:
    return _app_verb(args, "start_app", "started")


def _stop(args: argparse.Namespace) -> int:
    return _app_verb(args, "stop_app", "stopped")


def _rm(args: argparse.Namespace) -> int:
    return _app_verb(args, "remove_app", "removed")


def _app_verb(args: argparse.Namespace, method: str, done: str) -> int:
    with _connect(args) as lamp:
        answer = getattr(lamp, method)(args.name)
    if args.json:
        _print_json(answer)
    trouble = _not_running(answer, args.name) if method == "start_app" else None
    if method == "stop_app" and isinstance(answer, dict) and answer.get("state") not in (None, "stopped", "finished"):
        trouble = (f"{args.name} isn't stopped yet: it is {_cell(answer['state'])}; "
                   f"run pai apps to check again, and pai logs {args.name} to see why")
    if trouble is not None:  # asked to run it is not running: said as the bridge answered
        return _fail(FAILED, trouble, args.json)
    if not args.json:
        finished = method == "start_app" and _finished(answer)
        print(f"{done} {args.name}" + (", and it has finished already (exit 0)" if finished else ""))
    return OK


# Helpers.


def _seconds(text: str) -> float:
    """argparse's type for a number of seconds: above 0 (exit 2 otherwise)."""
    try:
        value = float(text)
    except ValueError:
        value = math.nan
    if not math.isfinite(value) or value <= 0:
        raise argparse.ArgumentTypeError(f"{text!r} is not a number of seconds above 0")
    return value


def _port(text: str) -> int:
    """argparse's type for a port: a whole number from 0 (a free one) to 65535 (exit 2 otherwise)."""
    if not text.isdecimal() or int(text) > 65535:
        raise argparse.ArgumentTypeError(f"{text!r} is not a port: a whole number from 0 (a free one) to 65535")
    return int(text)


def _count(text: str) -> int:
    """argparse's type for a number of messages: a whole number above 0 (exit 2 otherwise)."""
    if not text.isdecimal() or int(text) == 0:
        raise argparse.ArgumentTypeError(f"{text!r} is not a number of messages above 0")
    return int(text)


# The longest an agent's words (untrusted) are printed: past it, cut with "...".
_MOST_SAID = 200


def _printable(value: Any) -> str:
    """Untrusted text (an agent's progress, a tool's name) as a terminal may show it: every
    control or format character (escape sequences, carriage returns, bidi overrides) a space,
    spaces run together, and at most _MOST_SAID characters."""
    text = " ".join("".join(each if each.isprintable() else " " for each in str(value)).split())
    return text if len(text) <= _MOST_SAID else text[: _MOST_SAID - 3] + "..."


def _in_lm_words(text: str) -> str:
    """The library's hints, as pai's commands give them."""
    text = text.replace("pai.topics() lists them", f"pai ls --topics lists them").replace(
        "pai.services() lists them", f"pai ls --services lists them"
    )
    if text.startswith("apps/") and "this virtual lamp deploys no programs" in text:
        return ("this virtual lamp cannot host programs. Start pai sim in another terminal, "
                "copy its export ROBOT line here and run pai deploy again")
    if text.startswith("apps/") and "no app " in text and " is deployed" in text:
        text += f"; run pai apps for deployed names, or pai deploy PATH to install it"
    return text


def _size(size: int) -> str:
    return f"{size} bytes" if size < 1024 else f"{size / 1024:.1f} KiB" if size < 1024 * 1024 else f"{size / 1048576:.1f} MiB"


def _cell(value: Any) -> str:
    return "" if value is None else value if isinstance(value, str) else json.dumps(value)


# Waits between tries to reach the robot again once a stream's connection was lost, the last
# repeated: the bridge restarting takes a few seconds.
_BACKOFF = (0.5, 1.0, 2.0, 4.0, 8.0, 10.0)


def _streaming(
    args: argparse.Namespace, run: Callable[[client.Lamp], int], *, until: float | None = None, idle: float | None = None
) -> int:
    """``run`` a stream (echo, hz, logs -f) on a connection to the robot, and on a new one each time
    the last is lost, as when its bridge restarts: the robot is tried again after 0.5 s, then
    longer, to 10 s, saying so, and "reconnected" once it answers. Never past the command's own
    bounds: ``until`` (time.monotonic(), its --seconds, or --once's one wait) and ``idle`` (its
    --timeout, from the loss); past them it fails as the loss did (exit 3). Ctrl-C ends it. The
    first connection failing fails it at once, as a one-shot command does."""
    lamp = _connect(args)
    while True:
        try:
            with lamp:
                return run(lamp)
        except NotConnected as error:
            lost = error
            _note(f"{error}; reconnecting")
        bounds = [each for each in (until, None if idle is None else time.monotonic() + idle) if each is not None]
        lamp = _reconnect(args, min(bounds) if bounds else None, lost)
        _note(f"reconnected to {lamp.url}")


def _reconnect(args: argparse.Namespace, by: float | None, lost: NotConnected) -> client.Lamp:
    for wait in itertools.chain(_BACKOFF, itertools.repeat(_BACKOFF[-1])):
        if by is not None:
            wait = min(wait, by - time.monotonic())
            if wait <= 0:
                raise NotConnected(str(lost))
        time.sleep(wait)
        left = None if by is None else by - time.monotonic()
        if left is not None and left <= 0:
            raise NotConnected(str(lost))
        try:
            return _connect(args, timeout=5.0 if left is None else min(5.0, left))
        except NotConnected:
            continue
    raise AssertionError("never: the waits go on")


def _once(args: argparse.Namespace, run: Callable[[client.Lamp], int]) -> int:
    with _connect(args) as lamp:
        return run(lamp)


def _target(args: argparse.Namespace) -> str:
    target = _destination(args)
    if not target:
        raise _Usage("which robot? Use --robot NAME, set ROBOT or run pai use NAME; "
                     "with none, start the simulated one: pai sim --background")
    return target


def _connect(args: argparse.Namespace, timeout: float = 5.0) -> client.Lamp:
    return client.connect(_target(args), timeout=timeout)


def _json_arg(text: str, what: str) -> Any:
    try:
        value = json.loads(text)
    except RecursionError:
        raise _Usage(f"{what} is nested too deeply; use fewer nested arrays or objects") from None
    except ValueError as error:
        raise _Usage(f"{what} is not JSON ({error}); quote it, such as '{{\"n\": 1}}'") from None
    try:
        # json.loads accepts NaN, Infinity and overflowing exponents. Reject these before
        # connecting, including numbers nested inside arrays or objects.
        client._encode(value, what)
    except RecursionError:
        raise _Usage(f"{what} is nested too deeply; use fewer nested arrays or objects") from None
    except ValueError:
        raise _Usage(f"{what} must be JSON: use finite numbers or null instead of NaN or Infinity") from None
    return value


def _print_json(value: Any) -> None:
    print(json.dumps(value, ensure_ascii=False), flush=True)


def _readable(value: Any, indent: str = "", *, whole: bool = False) -> str:
    """A message as plain lines: `key: value`, nested keys indented. Cut short, for a topic's
    messages (pai echo: a camera frame is its length), unless ``whole``, for a service's answer
    (pai call): then a list that won't fit a line is an item a line, and only a very long text
    (base64) is cut."""
    return "\n".join(_lines(value, indent, whole))


def _lines(value: Any, indent: str, whole: bool) -> list[str]:
    if isinstance(value, dict) and value:
        lines = []
        for key, item in value.items():
            if (isinstance(item, dict) and item) or (whole and _listed(item)):
                lines.append(f"{indent}{key}:")
                lines.extend(_lines(item, indent + "  ", whole))
            else:
                lines.append(f"{indent}{key}: {_scalar(item, whole)}")
        return lines
    if whole and _listed(value):
        lines = []
        for item in value:
            inner = _lines(item, indent + "  ", whole)
            lines.append(f"{indent}- {inner[0][len(indent) + 2:]}")
            lines.extend(inner[1:])
        return lines
    return [indent + _scalar(value, whole)]


def _listed(value: Any) -> bool:
    """A list said an item a line: one with a dict or a list in it, or one too long for a line."""
    return (
        isinstance(value, list)
        and bool(value)
        and (any(isinstance(item, (dict, list)) and item for item in value) or len(json.dumps(value, ensure_ascii=False)) > _LINE)
    )


def _scalar(value: Any, whole: bool = False) -> str:
    if isinstance(value, str):
        return f"<{len(value)} characters>" if len(value) > (_WHOLE_TEXT if whole else 120) else (value if value else '""')
    text = json.dumps(value, ensure_ascii=False)
    if len(text) > 160 and not whole:
        return f"<{len(value)} values>" if isinstance(value, list) else text[:160] + "..."
    return text


def _note(sentence: str) -> None:
    """A word on the side, on stderr: the command goes on."""
    print(f"pai: {sentence}", file=sys.stderr, flush=True)


def _fail(code: int, sentence: str, as_json: bool = False) -> int:
    """The one sentence a failure says, on stderr; with --json, also on stdout as {"error", "exit"},
    so a script reads it as it reads the rest."""
    if as_json:
        _print_json({"error": sentence, "exit": code})
    print(f"pai: {sentence}", file=sys.stderr)
    return code


if __name__ == "__main__":
    sys.exit(main())
