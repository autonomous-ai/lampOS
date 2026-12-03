"""lamp: your lamp from a terminal, in short commands on the `lamp` library (`lampctl` is the
same command by a longer name).

    lamp find lamp-1a2b                             your lamp, by the name on its label
    lamp doctor                                     check the way to your lamp; say how to fix it
    lamp mirror                                     open Mirror in your browser
    lamp sim                                        no lamp yet: the simulated lamp here; export LAMP as it says
    lamp forward lamp-1a2b.local                    your lamp on this computer, for Python that can't reach it; export LAMP
    lamp ls [--topics | --services]                 every topic (with its type) and service
    lamp echo room/presence [--once]                each message as it comes (Ctrl-C ends it)
    lamp hz body/joint_states                       how often a topic says something
    lamp pub my/hello '{"n": 1}'                    put a message on the lamp's bus
    lamp call voice/say '{"text": "Hi"}'            call a service, and print its answer
    lamp fast "A warm one-line hello"               think fast: the voice's chat model, as the lamp
    lamp slow "Check tomorrow's weather"            think slow: the lamp's agent, step by step
    lamp move '[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]'
                                                  a move in degrees from standing: a look right, then left
    lamp deploy nudge.py                            run a program on the lamp (a file, or a folder)
    lamp apps | logs nudge -f | start | stop | rm nudge   the programs on the lamp

Which lamp: --lamp host[:port], or the LAMP environment variable. Plain lines by default; --json
for scripts, failures too. Exit codes: 0 ok, 1 the call failed, 2 usage, 3 can't connect, 130 stopped
by Ctrl-C before it finished (a stream, echo, hz or logs -f, ends that way with 0).
"""

from __future__ import annotations

import argparse
import errno
import itertools
import json
import math
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
import webbrowser
from collections import deque
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any, NoReturn
from urllib.parse import urlsplit

from . import client
from .. import __version__

DISTRIBUTION = "lampos"
from .errors import LampError, NotConnected, ServiceError, Timeout

OK, FAILED, USAGE, UNREACHABLE = 0, 1, 2, 3
INTERRUPTED = 130  # Ctrl-C, as a shell says it: 128 + SIGINT
# How long `lamp echo --once` waits for its message unless --timeout says otherwise.
_ONCE_WITHIN = 5.0
# How long `lamp pub` waits for its message to go out whole, and then listens for the bridge to say
# it refused it.
_OUT_WITHIN = 5.0
_REFUSAL_WITHIN = 0.5
# A lamp's own name, as its label says and avahi announces it (lampOS docs/setup.md).
_LAMP_NAME = re.compile(r"lamp-[0-9a-z]{4}")
_NO_NAME = (
    "Lamps answer to their own name, lamp-xxxx.local, printed on the lamp's label. "
    "Try: lamp doctor --lamp lamp-xxxx.local"
)
# `lamp call` prints a text whole up to this long; a longer one (an image's base64) is said by its length.
_WHOLE_TEXT = 4000
# A list that fits in a line this long prints on it; a longer one an item a line.
_LINE = 100


class _Usage(Exception):
    """A command line that can't be run as given: exit 2."""


def main(argv: Sequence[str] | None = None) -> int:
    given = list(sys.argv[1:] if argv is None else argv)
    if "--version" in given and "--json" in given:  # JSON Lines throughout: --version too
        _print_json({"lamp": __version__, "distribution": DISTRIBUTION})
        return OK
    # argparse says what's wrong and exits 2 itself; with --json anywhere, as JSON too.
    args = _parser(json_errors="--json" in given).parse_args(given)
    as_json = bool(getattr(args, "json", False))
    try:
        return args.run(args)
    except _Usage as error:
        return _fail(USAGE, str(error), as_json)
    except ValueError as error:  # a value the library refused before sending anything
        return _fail(USAGE, str(error), as_json)
    except NotConnected as error:
        return _fail(UNREACHABLE, str(error), as_json)
    except LampError as error:  # a call failed, timed out, or named nothing on the lamp
        return _fail(FAILED, _in_lm_words(str(error)), as_json)
    except KeyboardInterrupt:
        if _streams(args):  # Ctrl-C is how echo, hz and logs -f end
            return OK
        # Anything else stopped before it finished: never said as done (exit 130, as a shell's).
        if args.command in ("deploy", "start", "stop", "rm"):
            next_step = "run lamp apps before retrying; lamp logs NAME shows errors and lamp stop NAME stops it"
        elif args.command == "slow":
            next_step = "check lamp echo tasks/status --once before submitting another task"
        elif args.command == "echo":
            return _fail(INTERRUPTED, "interrupted before a message arrived; run the command again to wait", as_json)
        else:
            next_step = "check the lamp's state before trying again"
        return _fail(INTERRUPTED, "interrupted before it finished: what was already sent may still be done on the lamp; "
                     + next_step, as_json)
    except BrokenPipeError:  # `lamp echo ... | head`: the reader has gone
        sys.stdout = open(os.devnull, "w")  # noqa: SIM115 - nothing more is written to it
        return OK


def _streams(args: argparse.Namespace) -> bool:
    """Whether the command is a stream, which Ctrl-C ends as it should: echo, hz, logs -f. Not
    echo --once, which waits for one message: stopped before it came, it didn't finish (130; the
    RC1 developer's run: it exited 0)."""
    if args.command == "echo":
        return not args.once
    return args.command == "hz" or (args.command == "logs" and (args.follow or args.seconds is not None))


def _parser(json_errors: bool = False) -> argparse.ArgumentParser:
    class Parser(argparse.ArgumentParser):
        """argparse's, saying a command line it can't run as lamp says any failure: one line on
        stderr, and with --json anywhere, {"error", "exit"} on stdout."""

        def error(self, message: str) -> NoReturn:
            if json_errors:
                _print_json({"error": message, "exit": USAGE})
            self.print_usage(sys.stderr)
            self.exit(USAGE, f"{self.prog}: error: {message}\n")

    common = Parser(add_help=False)
    # On the subcommands too, so they go anywhere; SUPPRESS keeps a value given before them.
    common.add_argument("--lamp", default=argparse.SUPPRESS, help="host[:port] of the lamp (default: $LAMP)")
    common.add_argument(
        "--json", action="store_true", default=argparse.SUPPRESS,
        help="JSON Lines, for scripts: one document a line, a failure {\"error\", \"exit\"} too",
    )
    name = os.path.basename(sys.argv[0]) if sys.argv and sys.argv[0] else "lamp"
    parser = Parser(
        prog="lamp",
        description="Your lamp from a terminal, ROS style: topics, services, think, move.",
        epilog="Which lamp: --lamp host[:port], or LAMP. Exit codes: 0 ok, 1 the call failed, 2 usage, 3 can't connect, 130 stopped by Ctrl-C.",
    )
    parser.add_argument("--lamp", default=None, help="host[:port] of the lamp (default: $LAMP)")
    parser.add_argument("--json", action="store_true", default=False, help="JSON, for scripts")
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__} ({DISTRIBUTION})")
    commands = parser.add_subparsers(dest="command", required=True, metavar="command")

    def command(name: str, run: Callable[[argparse.Namespace], int], text: str) -> argparse.ArgumentParser:
        sub = commands.add_parser(name, parents=[common], help=text, description=text)
        sub.set_defaults(run=run)
        return sub

    ls = command("ls", _ls, "every topic, with its type, and every service")
    only = ls.add_mutually_exclusive_group()
    only.add_argument("--topics", action="store_true", help="the topics alone")
    only.add_argument("--services", action="store_true", help="the services alone")
    echo = command("echo", _echo, "each message on a topic as it comes; Ctrl-C ends it")
    echo.add_argument("topic")
    echo.add_argument("--once", action="store_true", help="print one message, then end")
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
        "put one message on the lamp's bus; a listener that subscribes after it misses it, unless --latest",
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
    fast = command("fast", _fast, "think fast: a line from the voice's chat model, as the lamp, in about a second")
    fast.add_argument("prompt")
    fast.add_argument("--system", default=None, help="your own instructions, after the lamp's character")
    fast.add_argument("--no-persona", action="store_true", help="a plain model call, not as the lamp (for JSON, labels)")
    fast.add_argument("--timeout", type=_seconds, default=30.0, help="seconds to wait (default 30)")
    slow = command("slow", _slow, "think slow: a task for the lamp's agent, each step, then its answer")
    slow.add_argument("task")
    slow.add_argument("--timeout", type=_seconds, default=600.0, help="seconds to wait (default 600)")
    move = command("move", _move, "play a move: frames of degrees from standing, and say whether it played")
    move.add_argument(
        "frames",
        help="JSON frames of head pitch (up), head roll, base yaw (right), shoulder, elbow, such as "
        "'[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]': a look right, then left",
    )
    move.add_argument("--step-ms", type=int, default=600, help="milliseconds between frames, 40 to 1000 (default 600)")
    move.add_argument(
        "--name", default="move",
        help="the move's name, like a file's: reuse it; new frames under it replace the move (default move)",
    )
    move.add_argument("--timeout", type=_seconds, default=30.0, help="seconds to wait (default 30)")
    move.add_argument("--no-wait", action="store_true", help="don't wait for the body's word on whether it played")
    move.add_argument("--priority", choices=client.PRIORITIES, default=None, help="how much it matters to the body, lowest first: a skill gives way to talk")
    move.add_argument("--source", default=None, help="who asks, such as skill:my-dance (1 to 64 bytes)")
    return parser


# The commands.




# A name lookup this slow is said, with the address to use instead.
_SLOW_LOOKUP = 1.0
_UNRESOLVED_FIX = "check the name on the lamp's label, lamp- and four letters or digits; or use its IP address, from your router's list of devices"
# How long doctor and mirror take to find the lamp's port: its name's lookups and every address.
_TRY_SECONDS = 3.0
























class _Reached:
    """Where a name's port was reached: every address tried, in turn, the one that took the
    connection (else the first tried, with its error), and how long the name's lookups took."""

    def __init__(self) -> None:
        self.tried: list[str] = []
        self.address = ""
        self.error: OSError | None = None
        self.looked = 0.0




# The one way to turn the kit on: the app's Connect SDK (the owner, 3 Dec, 05:3x; #9438 takes it).
_KIT_OFF_FIX = (
    "check the address and turn on Connect SDK in the lamp's app; "
    "for lamp sim or lamp forward, keep it running and copy its export LAMP line"
)
# macOS's Local Network privacy, said as the start page says it (the Mac 3 tester: "open a new
# terminal" here, "a new tab isn't enough" there).
_LOCAL_NETWORK_FIX = (
    "allow your terminal (or IDE) in System Settings > Privacy & Security > Local Network, then quit the app "
    "and open it again; a new tab or window isn't enough"
)












_SIM_PAGE = """<!doctype html><meta charset="utf-8"><title>Simulated lamp</title>
<body style="font: 16px/1.5 system-ui; max-width: 34em; margin: 3em auto; padding: 0 1em">
<h1>The simulated lamp</h1>
<p>It is running. Mirror, the live page, comes with a real lamp.</p>
<p>Watch a topic in your terminal: <code>lamp echo room/presence</code>. List them all: <code>lamp ls</code>.</p>
<p>With the lampOS repository, Mirror works here too: <code>lamp sim --mirror lampOS/dev/mirror/dist</code>.</p>
"""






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
    if not args.services:
        if both:
            print("topics:")
        for each in topics:
            print(f"{indent}{each['topic']:<{width}}  {each['type']}")
    if not args.topics:
        if both:
            print("services:")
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
    runs: list[int] = []

    def echo(lamp: client.Lamp) -> int:
        # After a reconnect, --once's one wait goes on from where it was.
        wait = timeout if until is None or not runs else max(0.01, until - time.monotonic())
        runs.append(1)
        with lamp.listen(args.topic, timeout=wait) as messages:
            for message in messages:
                if args.json:
                    _print_json(message)
                else:
                    print(_readable(message))
                    print("---", flush=True)
                if args.once:
                    break
        return OK

    return _streaming(args, echo, until=until, idle=None if args.once else timeout)


def _hz(args: argparse.Namespace) -> int:
    if args.window < 2:
        raise _Usage("--window is at least 2 messages")
    times: deque[float] = deque(maxlen=args.window)
    started = time.monotonic()

    def hz(lamp: client.Lamp) -> int:
        # The topic may come later (lamp hz first, then the program that says it): --timeout, never
        # past --seconds.
        left = None if args.seconds is None else max(0.01, started + args.seconds - time.monotonic())
        within = min((each for each in (args.timeout, left) if each is not None), default=None)
        lamp._wait_for_topic(args.topic, within)
        with lamp._cond:
            kept = lamp._kind(args.topic) == "latest"
        with lamp.listen(args.topic, timeout=0.2, queue_size=10_000) as messages:
            report = time.monotonic() + 1.0
            if args.seconds is not None:  # a bounded run says its rate by its end at the latest, however late it began to listen
                report = min(report, started + args.seconds)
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
    # that fails first fails the command; so does a refusal the bridge says in a status within a
    # moment: any warning or error, as this connection does nothing else (the door's refusals of
    # a rate, a count or a size name no topic: sim-2's run of sync9 saw "sent" after one).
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
            refused = lamp._said_since(sent_at)
            time.sleep(0.02)
    if refused:
        return _fail(FAILED, f"the bridge refused it: {refused[0]}", args.json)
    _print_json({"sent": args.topic}) if args.json else print(f"sent on {args.topic}")
    if made and not args.latest:  # the Mac 1 team: a listener that came a moment later missed it
        _note(f"{args.topic} is new: nobody listened to it yet, and one who does later won't get this "
              "message; --latest keeps it for them")
    return OK


def _call(args: argparse.Namespace) -> int:
    request = _json_arg(args.request, "the request")
    if not isinstance(request, dict):
        raise _Usage("the request is a JSON object, such as '{\"text\": \"Hello\"}'")
    name = _body_name(request) if args.service == "body/mood" and not args.no_wait else None
    with _connect(args) as lamp:
        if name is None:
            answer = lamp.call(args.service, request, timeout=_call_timeout(args))
            _print_answer(answer, args)
            unsaid = _unsaid(answer) if args.service == "voice/say" else None
            if unsaid is not None:  # the lamp answered, and didn't say it: not done (the RC2 auditor)
                return _fail(FAILED, unsaid, args.json)
            return OK
        # A gesture or a move: the answer says only that the body has it, which is printed at
        # once; its word on body/gesture, whether it played, may come seconds later.
        event = _await_body(lamp, request, name, args, on_sent=lambda answer: _print_answer(answer, args))
    _print_json(event) if args.json else print(f"played {name}")
    return OK


def _unsaid(answer: Any) -> str | None:
    """Why voice/say's answer isn't the words said ({"outcome": "spoken"}): dropped, refused,
    muted or expired, with its why; None when they were."""
    outcome = answer.get("outcome") if isinstance(answer, dict) else None
    if outcome == "spoken":
        return None
    why = answer.get("why") if isinstance(answer, dict) else None
    return f"the lamp didn't say it: {outcome or 'no outcome'}" + (f" ({why})" if why else "")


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
    for a drop, saying why. A lamp asleep drops what it's asked: said first, as it may take a while."""
    if args.timeout is None:  # lamp call's default, for a gesture or a move
        args.timeout = 30.0
    asleep = lamp._asleep()
    if asleep:
        _note(f"{asleep}: it may drop {name}")
    return lamp._played(request, name, args.timeout, on_sent=on_sent)


def _fast(args: argparse.Namespace) -> int:
    client._check_sentence(args.prompt, "a prompt", "A warm one-line hello")  # before connecting
    with _connect(args) as lamp:
        text = lamp.think_fast(args.prompt, args.system, persona=not args.no_persona, timeout=args.timeout)
    _print_json({"text": text}) if args.json else print(text)
    return OK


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

    with _connect(args) as lamp:
        answer = lamp.think_slow(args.task, on_step=step, timeout=args.timeout, on_state=state)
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
        # A frame past what a move may take a joint, where the lamp says, is refused (ValueError:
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










# Linux's signals (the lamp's), by number: a laptop's own may number them otherwise.
_SIGNALS = {1: "SIGHUP", 2: "SIGINT", 3: "SIGQUIT", 4: "SIGILL", 6: "SIGABRT", 7: "SIGBUS", 8: "SIGFPE",
            9: "SIGKILL", 11: "SIGSEGV", 13: "SIGPIPE", 14: "SIGALRM", 15: "SIGTERM"}












# The most lines of a program kept to know a reconnect's overlap: the bridge keeps 200.
_SAID_LINES = 256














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


# The longest an agent's words (untrusted) are printed: past it, cut with "...".
_MOST_SAID = 200


def _printable(value: Any) -> str:
    """Untrusted text (an agent's progress, a tool's name) as a terminal may show it: every
    control or format character (escape sequences, carriage returns, bidi overrides) a space,
    spaces run together, and at most _MOST_SAID characters."""
    text = " ".join("".join(each if each.isprintable() else " " for each in str(value)).split())
    return text if len(text) <= _MOST_SAID else text[: _MOST_SAID - 3] + "..."


def _in_lm_words(text: str) -> str:
    """The library's hints, as lamp's commands give them."""
    text = text.replace("lamp.topics() lists them", "lamp ls --topics lists them").replace(
        "lamp.services() lists them", "lamp ls --services lists them"
    )
    if text.startswith("apps/") and "no app " in text and " is deployed" in text:
        text += "; run lamp apps for deployed names, or lamp deploy PATH to install it"
    return text






# Waits between tries to reach the lamp again once a stream's connection was lost, the last
# repeated: the bridge restarting takes a few seconds.
_BACKOFF = (0.5, 1.0, 2.0, 4.0, 8.0, 10.0)


def _streaming(
    args: argparse.Namespace, run: Callable[[client.Lamp], int], *, until: float | None = None, idle: float | None = None
) -> int:
    """``run`` a stream (echo, hz, logs -f) on a connection to the lamp, and on a new one each time
    the last is lost, as when its bridge restarts: the lamp is tried again after 0.5 s, then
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




def _connect(args: argparse.Namespace, timeout: float = 5.0) -> client.Lamp:
    """A paired lamp's ROS-style door: `--lamp` is its id, or its address (a kit habit); `LAMP` the same; else the only one paired."""
    from . import connect

    return connect(args.lamp or None, timeout=timeout)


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
    messages (lamp echo: a camera frame is its length), unless ``whole``, for a service's answer
    (lamp call): then a list that won't fit a line is an item a line, and only a very long text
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


def _name() -> str:
    name = os.path.basename(sys.argv[0]) if sys.argv and sys.argv[0] else ""
    return name if name in ("lamp", "lampctl") else "lamp"


def _note(sentence: str) -> None:
    """A word on the side, on stderr: the command goes on."""
    print(f"{_name()}: {sentence}", file=sys.stderr, flush=True)


def _fail(code: int, sentence: str, as_json: bool = False) -> int:
    """The one sentence a failure says, on stderr; with --json, also on stdout as {"error", "exit"},
    so a script reads it as it reads the rest."""
    if as_json:
        _print_json({"error": sentence, "exit": code})
    print(f"{_name()}: {sentence}", file=sys.stderr)
    return code


if __name__ == "__main__":
    sys.exit(main())
