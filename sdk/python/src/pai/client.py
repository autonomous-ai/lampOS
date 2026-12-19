"""The connection to a robot's bridge (lamp-bridge): Foxglove's WebSocket protocol v1 with JSON
payloads, the contract in dev's DESIGN.

One thread reads everything the bridge sends and one writes everything this client sends, in order.
Messages wait for their reader in a bounded queue per listener, so a slow reader never holds up the
connection, and callbacks run on threads of their own, never the reading one, so a callback may call
the robot.
"""

from __future__ import annotations

import base64
import collections
import difflib
import errno
import functools
import ipaddress
import itertools
import json
import logging
import math
import numbers
import os
import re
import secrets
import socket
import stat
import sys
import threading
import time
import unicodedata
import warnings
import weakref
from collections.abc import Callable, Iterable, Mapping, Sequence
from pathlib import Path
from typing import Any, TypeVar
from urllib.parse import urlsplit

from websockets.exceptions import ConnectionClosed, ConnectionClosedOK, WebSocketException
from websockets.sync.client import connect as _ws_connect

from . import _compat, wire
from ._version import DISTRIBUTION, __version__ as _OWN_VERSION
from .errors import LampError, LampWarning, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic

log = logging.getLogger("pai")

DEFAULT_PORT = 8765

# Waits wake this often, so Ctrl-C stops a waiting script on Windows too.
_SLICE = 0.25
# How long connect() waits for the bridge's first advertisements after its serverInfo.
_SETTLE = 2.0
# Data frames (publish, call) waiting to go out before publish() and call() wait for room.
_OUTBOX = 256
# Control frames (subscribe, unsubscribe, advertise) waiting to go out: the reader queues these
# and never waits, so a queue this full means the writer has stalled, and the connection ends.
_CONTROLS = 4096
# The largest message taken: a camera frame in base64 fits many times over.
_MAX_MESSAGE = 64 * 1024 * 1024
# How long close() gives what was published to go out.
_FLUSH = 2.0
# How long listen(), subscribe() and latest() wait for a topic the bridge has not advertised yet,
# when not told how long: it rescans the bus every 2 s.
_RESCAN_WAIT = 2.5
# A big request (a program's files) is given this many bytes a second to go out, a slow Wi-Fi's,
# before its answer's own timeout starts.
_UPLOAD_FLOOR = 32 * 1024
# A program's lines a follower holds unread (the bridge keeps its last 200).
_LOG_LINES = 1000
# How long say() waits before saying again what the voice couldn't make in time; and how long it
# waits for the voice's outcome, past the bridge's own 30 s expiry of a line (SAY_EXPIRES_MS), so
# "expired" comes back rather than a timeout here.
_SAY_AGAIN_AFTER = 2.0
_SAY_WITHIN = 35.0
# How long publish() waits for room in the queue to go out.
_ROOM_WITHIN = 10.0
_LEVELS = {0: logging.INFO, 1: logging.WARNING, 2: logging.ERROR}
# The bridge's own channel of think slow's events (#9419), advertised from its start.
_THINK_SLOW_EVENTS = "think/slow/events"
# What a bridge from before think/slow's {task, say} answers a request with say (slow.rs: its
# request is exactly {task: string}), and what a silent think slow says, before the task starts,
# on such a bridge, whose lamp says every finished answer.
_SLOW_SHAPE = "expected {task: string}"
_SAYS_IT_ANYWAY = (
    "this robot is from before think slow's say (the 3 Dec evening build): it says every finished answer "
    "aloud, so it will say this one too; the task goes to it as before"
)
# The states of a task on its way that think_slow() says as they change, and how often it says a
# state again while the task stays in it (RD-8: a 168 s job said nothing).
_PROGRESS_STATES = ("queued", "starting", "working")
_PROGRESS_EVERY = 10.0

# A bus topic's name (crates/bus/src/name.rs): tokens of [a-z][a-z0-9_]{0,31} joined
# by /, 96 bytes at most, none of them the names a topic's own folder uses.
_TOKEN = re.compile(r"[a-z][a-z0-9_]{0,31}")
_FOLDER_NAMES = frozenset({"subs", "latest", "pubs", "declaration"})
_MOST_TOPIC_BYTES = 96
_TOPIC_RULE = "tokens of [a-z][a-z0-9_]{0,31} joined by /, 96 bytes at most, none of them subs, latest, pubs or declaration"

# A program to run on the robot (DESIGN, "Deploy"): its name, and all its files at most 5 MiB.
_APP_NAME = re.compile(r"[a-z0-9-]{1,32}")
_MOST_APP_BYTES = 5 * 1024 * 1024

# A move's joints, in the order of its frames (crates/body/src/moves.rs).
MOVE_JOINTS = ("head_pitch", "head_roll", "base_yaw", "shoulder", "elbow")
# Who asks for a move, as the body takes it (crates/body/src/moves.rs, Asker; msgs arbitration.rs,
# Priority): a source of 1 to 64 bytes of text, and a priority, lowest first.
PRIORITIES = ("idle", "skill", "conversation", "safety", "person")
_MOST_SOURCE_BYTES = 64
# What the body plays of a move sent whole, before its reach (crates/body/src/moves.rs, check_reach):
# a name of 1 to 32 of a-z, 0-9, - and _, frames 40 to 1,000 ms apart, 1.5 to 10 s from the first
# frame to the last, beginning and ending standing.
_MOVE_NAME = re.compile(r"[a-z0-9_-]{1,32}")
_STEP_MS = (40, 1000)
_MOVE_MS = (1500, 10000)
# The body's word on each gesture and move (pai_msgs/BodyGesture, an event): began, over or
# dropped, by name, with why when the body says one; at most this many wait unread in a wait for
# it (one lost fails the wait: it may have been the drop).
_GESTURES = "body/gesture"
_GESTURE_EVENTS = 1000
# How far past a joint's least or most a frame's goal may be, in counts, before it is said: a
# degree's rounding.
_PAST_REACH = 2
# The light a program may ask for (pai_msgs::Light): the ring's ten colours, and levels 1 to 5.
COLOURS = ("yellow", "red", "green", "blue", "cyan", "purple", "orange", "pink", "white", "warm")
# The gestures this product's body plays when asked by name (body/mood {"gesture"}), for a body
# whose body/limits names none (before #9484, which names its own there).
GESTURES = ("nod", "headshake", "greeting", "laugh", "shy", "stretching")
_BRIGHTEST = 5
# A light/request holds 30 s at most past the robot's now (Claim::MOST_US): one held longer is
# asked again, each time for _LIGHT_HOLD, every _LIGHT_RENEW, so it lapses soon after a program ends.
_LIGHT_HOLD = 10.0
_LIGHT_RENEW = 4.0
_LIGHT = "light/request"
# The ring's word on a light asked for (#1146, #940): shown on resting frames for 350 ms, or held
# under another; waited for this long.
_LIGHT_REACHED = "light/reached"
_LIGHT_OUTRANKED = "light/outranked"
_LIGHT_SEEN = 2.0


class _Process:
    """What the library keeps for one process, made there at its first use: this run's nonce, at
    random, and its lights' numbers (a light's claim on the ring is named for its owner, this run
    and its number, so two programs, or two runs of one, never share one: Builder #4's P2 on #9506
    at 3a32103ada, two processes both said skill:move, and one's give-back took the other's light);
    its open connections, for one owner of a light per program (Lamp._held_elsewhere), with the
    lock that makes a connection's check of an owner and its taking it one step (Builder #4's P2 on
    #9506 at 27b9bbe718); and the lock pai.connect() takes its default connection under.

    A process forked from one that used the library makes its own at its first use, found by its
    pid: a nonce of its own, its count from 1, and locks no other process ever held. So two
    children of one parent never share a claim (Reviewer-three's hold on #9566: both said
    skill:shared#1730d1-1), and neither waits on a lock its parent held as it forked. Nothing runs
    at the fork itself: a fork callback could hang the child before fork() returned (their P2 on
    #9548)."""

    def __init__(self, pid: int, run: str | None = None) -> None:
        self.pid = pid
        self.run = secrets.token_hex(3) if run is None else run
        self.numbers = itertools.count(1)
        self.lamps: weakref.WeakSet[Lamp] = weakref.WeakSet()
        self.sources = threading.Lock()
        self.default_lock = threading.Lock()


_processes: dict[int, _Process] = {}


def _this_process() -> _Process:
    """This process's _Process, made at its first use here: dict.setdefault keeps the first made,
    whichever thread made it, so a process has one."""
    pid = os.getpid()
    here = _processes.get(pid)
    return here if here is not None else _processes.setdefault(pid, _Process(pid))


def _here_first(method: Callable[..., Any]) -> Callable[..., Any]:
    @functools.wraps(method)
    def here_first(self: Any, *args: Any, **kwargs: Any) -> Any:
        self._here()
        return method(self, *args, **kwargs)

    return here_first


_Class = TypeVar("_Class", bound=type)


def _this_process_only(cls: _Class) -> _Class:
    """Each public method and property of ``cls`` (and its with, for and next) first asks _here()
    whether the connection it belongs to was made in this process, before anything touches its
    locks. In a process forked from the one that made it, the connection is that process's: its
    threads aren't here, and its locks are as that process held them as it forked. A use there
    fails at once, saying so (Reviewer-three's hold on #9566), and nothing is cleaned up in a fork
    callback (their P2 on #9548). What a class names in _ITS_OWN sees to a forked process itself."""
    own = getattr(cls, "_ITS_OWN", ())
    for name, value in list(vars(cls).items()):
        if name in own or (name.startswith("_") and name not in ("__enter__", "__iter__", "__next__")):
            continue
        if isinstance(value, property):
            setattr(cls, name, property(_here_first(value.fget), value.fset, value.fdel, value.__doc__))  # type: ignore[arg-type]
        elif callable(value) and not isinstance(value, (staticmethod, classmethod, type)):
            setattr(cls, name, _here_first(value))
    return cls


def _warn(message: str) -> None:
    """A LampWarning, said at the program's own line: the first frame outside this library."""
    frame, level = sys._getframe(1), 2  # the caller's frame is stacklevel 2 from here
    package = os.path.dirname(os.path.abspath(__file__))
    while frame is not None and os.path.dirname(os.path.abspath(frame.f_code.co_filename)) == package:
        frame, level = frame.f_back, level + 1
    warnings.warn(message, LampWarning, stacklevel=level)


def _not_here(what: str, pid: int) -> NotConnected:
    return NotConnected(
        f"{what} is the process's that made it (pid {pid}), not this one's (pid {os.getpid()}), forked from "
        "it: connect again in this process, with pai.connect() or pai.Lamp(url)"
    )
# The words for each way a joint goes, positive first; the others are said with a sign.
_WAYS = {"head_pitch": ("up", "down"), "base_yaw": ("right", "left")}
# The body keeps one sent move a name, and 64 names at most until it restarts (docs/body.md, "The
# body keeps one sent move a name"): a program that sends moves of this many names is told, once
# at each.
_MOST_MOVE_NAMES = 64
_MANY_MOVE_NAMES = (9, _MOST_MOVE_NAMES)
_move_names: set[str] = set()  # the names this program has sent moves of
_move_names_lock = threading.Lock()
_NAME_IS_KEPT = (
    "a move's name is like a file name: reuse it; changing the frames under the same name replaces "
    "the move"
)
# Which way each joint's degrees go against its encoder counts, the body's own signs (docs/control.md,
# "One convention for every joint's degrees"; lamp-school's body.ts WAY): the head's pitch is positive
# up, which is fewer counts; the roll, the base's yaw (to the robot's right), the shoulder and the
# elbow are positive with more.
_MOVE_WAY = (-1, 1, 1, 1, 1)
# Degrees a count: a servo counts 4,096 to a turn.
_DEGREES_A_COUNT = 360 / 4096
# What the simulated robot's bridge (pai sim, pai.testing) calls itself in its serverInfo.
SIMULATED_BRIDGE = "simulated lamp-bridge"

# A message as it waits for its reader: (topic, encoding, payload).
Item = tuple[str, str, bytes]


def _opening_headers(trust: str | None = None) -> dict[str, str]:
    """The headers a connection opens with: the current names, and a simulator's trust where it is given or this
    process holds it (PAI_SIM_TRUST: the simulator's own runner, never a program it runs: testing.TRUST_HEADER)."""
    headers = {"X-PAI-Names": "robot"}
    trust = (trust or os.environ.get("PAI_SIM_TRUST", "")).strip()
    if trust:
        headers["X-PAI-Sim-Trust"] = trust
    return headers


def connect(host: str, port: int = DEFAULT_PORT, *, timeout: float = 5.0, trust: str | None = None) -> Lamp:
    """Connect to the bridge on the robot at ``host``: ws://host:8765.

    ``timeout`` bounds the start: reaching the robot, the WebSocket handshake and the bridge's
    serverInfo. Raises NotConnected when the robot can't be reached or doesn't answer as a bridge,
    and ValueError for a ``host`` that is no name or address. ``trust``: a simulator's token, for its
    own runner (``pai sim`` with PAI_SIM_TRUST), else PAI_SIM_TRUST's.
    """
    if timeout is None:
        raise ValueError("timeout is a number of seconds above 0, not None")
    _check_timeout(timeout)
    return Lamp(_url(host, port), timeout=timeout, trust=trust)


@_this_process_only
class Lamp:
    """A connection to one robot's bridge. Use it in a ``with`` block, or close() it when done.

    It is the process's that made it: in a process forked from that one, using it fails at once
    (NotConnected, saying so; pai.connect() there makes that process's own), ``closed`` is True,
    and close() lets go of that process's copy of its socket only, sending nothing on it."""

    _ITS_OWN = ("close", "closed")

    def __init__(self, url: str, *, timeout: float = 5.0, trust: str | None = None) -> None:
        self._pid = os.getpid()  # the process it is used in, checked first at each use (_here)
        self.url = url
        self._cond = threading.Condition()  # guards the state below; notified on every change
        self._open = True
        self._closing = False
        self._closed_whole = False  # close() has done all it does
        self._order = threading.Lock()  # guards _received: the reader's count of what it received
        self._received = 0
        self._why: NotConnected | None = None  # why the connection ended, when it was lost
        self._info: dict[str, Any] | None = None  # the bridge's serverInfo
        self._advertised = False  # the first advertise came
        self._services_advertised = False  # the first advertiseServices came
        self._channels: dict[int, dict[str, Any]] = {}
        self._channel_of: dict[str, int] = {}  # topic -> the channel it is read from
        self._services: dict[int, dict[str, Any]] = {}
        self._service_of: dict[str, int] = {}  # service name -> its id
        self._topics: dict[str, _Topic] = {}  # topics something here listens to
        self._subscribed: dict[int, str] = {}  # subscription id -> topic
        self._publishing: dict[str, int] = {}  # topic -> the client channel that publishes it
        self._latest: dict[str, bool] = {}  # topic -> whether it was advertised as one that keeps its newest
        self._calls: dict[int, _Call] = {}
        self._said: collections.deque[tuple[float, int, str]] = collections.deque(maxlen=64)  # statuses
        self._next_subscription = itertools.count(1)
        self._next_channel = itertools.count(1)
        self._next_call = itertools.count(1)
        self._glows: dict[str, Glow] = {}  # the newest light held of each owner (light()'s source)
        self._replacing = threading.Lock()  # one light() replacement at a time, whole
        self._glows_lock = threading.Lock()
        self._outbox = _Outbox(_OUTBOX, _CONTROLS)
        self._ops: dict[str, Callable[[dict[str, Any]], None]] = {
            "serverInfo": self._on_server_info,
            "status": self._on_status,
            "removeStatus": self._on_remove_status,
            "advertise": self._on_advertise,
            "unadvertise": self._on_unadvertise,
            "advertiseServices": self._on_advertise_services,
            "unadvertiseServices": self._on_unadvertise_services,
            "serviceCallFailure": self._on_service_call_failure,
        }
        deadline = time.monotonic() + timeout
        try:
            sock = _ipv4_first(url, deadline)
            if sock is None and time.monotonic() >= deadline:
                # The time is spent: no fallback, whose own name lookup can't be cut short, starts.
                raise TimeoutError
            self._ws = _ws_connect(
                url,
                sock=sock,
                subprotocols=[wire.SUBPROTOCOL],
                additional_headers=_opening_headers(trust),
                open_timeout=max(0.001, deadline - time.monotonic()),  # what is left of the one deadline
                close_timeout=2,
                max_size=_MAX_MESSAGE,
                compression=None,
                proxy=None,  # the robot is on this network: never through a proxy
            )
        except _LookupTookAll as e:  # nothing was asked of the robot: its address is quicker
            raise NotConnected(f"{e}: connect by its address, {e.found[0]}, which needs no lookup") from e
        except TimeoutError as e:
            raise NotConnected(
                f"no answer from {url} within {timeout:g} s: is the robot on, on this network, "
                "and its bridge started?"
            ) from e
        except (OSError, WebSocketException, ValueError) as e:
            raise NotConnected(
                f"could not connect to the robot's bridge at {url}: {e}; "
                "check ROBOT, then run pai doctor with the same address; "
                "for pai sim, keep it running and copy its export ROBOT line"
            ) from e
        if self._ws.subprotocol != wire.SUBPROTOCOL:
            self._ws.close()
            raise NotConnected(
                f"{url} answered, but not as a robot's bridge: it did not take the "
                f"{wire.SUBPROTOCOL} subprotocol"
            )
        self._reader = threading.Thread(target=self._read, name="lamp reader", daemon=True)
        self._writer = threading.Thread(target=self._write, name="lamp writer", daemon=True)
        self._reader.start()
        self._writer.start()
        with self._cond:
            self._wait(lambda: self._info is not None, deadline)
            hello = self._info is not None
        if not hello:
            why = self._why
            self.close()
            if why is not None:
                raise _fresh(why)
            raise NotConnected(f"{url} sent no serverInfo within {timeout:g} s: is it a robot's bridge?")
        # The bridge advertises its topics and services right after its serverInfo: wait for them, so
        # topics() and services() are whole at once. A server that never sends them costs _SETTLE.
        with self._cond:
            self._wait(
                lambda: self._advertised and (self._services_advertised or not self._offers("services")),
                time.monotonic() + _SETTLE,
            )
            if not self._open:
                raise self._gone()
        _this_process().lamps.add(self)

    # What a developer calls.

    @property
    def closed(self) -> bool:
        """Whether this connection has ended, closed here or lost; True in a process forked from the
        one that made it, where it isn't open (it is that process's)."""
        if self._pid != os.getpid():
            return True
        with self._cond:
            return not self._open

    @property
    def protocol(self) -> str:
        """The protocol the bridge speaks, as the WebSocket handshake agreed it: foxglove.websocket.v1."""
        return str(self._ws.subprotocol)

    @property
    def server_info(self) -> dict[str, Any]:
        """The bridge's serverInfo: name, capabilities, supportedEncodings, metadata, sessionId."""
        with self._cond:
            return dict(self._info or {})

    def topics(self) -> list[dict[str, str]]:
        """Every topic on the robot now, with its type: [{"topic": "room/presence", "type": ...}]."""
        with self._cond:
            self._check_open()
            found = [
                {"topic": topic, "type": str(self._channels[channel].get("schemaName") or "json")}
                for topic, channel in self._channel_of.items()
            ]
        return sorted(found, key=lambda each: each["topic"])

    def services(self) -> list[str]:
        """Every service on the robot now, by name: ["voice/say", ...]."""
        with self._cond:
            self._check_open()
            return sorted(self._service_of)

    def listen(
        self, topic: str, *, seconds: float | None = None, timeout: float | None = None, queue_size: int = 100
    ) -> Listener:
        """The messages on ``topic``, oldest first, as a blocking iterator of payload dicts.

        A topic that keeps its value (the bridge's kind ``latest``) gives it first; an event topic
        gives only what comes after. ``seconds`` ends the listening that long after it began,
        messages or not; ``timeout`` raises Timeout when no message comes for that long (None
        waits for ever). A topic the bridge hasn't advertised yet is waited for: without
        ``timeout``, until it comes (a teammate's program starting later), saying once, as a
        warning, a name near it there is (a typo's likely fix); with one, up to it, never past
        ``seconds``, then UnknownTopic. A name no topic can
        have (a space, a capital) is a ValueError at once. At most ``queue_size`` messages wait
        unread; past that the oldest are dropped and counted in ``.dropped``. The first drop logs
        a warning, except with ``queue_size=1``, which asks for the newest only. Close it, or use
        it in a ``with`` block; one dropped in a ``for`` loop's ``break`` lets go at its next
        message.
        """
        _check_topic(topic)
        topic = _compat.current(topic)
        until = _deadline(seconds)
        if timeout is None:
            return Listener(self, self._attach_coming(topic, queue_size), timeout, until)
        appear_by = _deadline(timeout)
        if until is not None:
            appear_by = min(appear_by, until)
        return Listener(self, self._attach((topic,), queue_size, appear_by=appear_by), timeout, until)

    def subscribe(
        self, topic: str, fn: Callable[[Any], Any], *, queue_size: int = 100, timeout: float | None = None
    ) -> Subscription:
        """Call ``fn(message)`` for each message on ``topic``, oldest first, on a thread of its own.

        ``fn`` may call the robot. An exception in it is logged and the next message still comes.
        A topic the bridge hasn't advertised yet is waited for: without ``timeout``, until it
        comes, saying once a name near it there is, as listen() does; with one, up to it, then
        UnknownTopic. Returns a Subscription; close() it to stop.
        """
        if not callable(fn):
            raise TypeError("subscribe() takes a function to call with each message")
        _check_topic(topic)
        topic = _compat.current(topic)
        if timeout is None:
            return Subscription(self, topic, self._attach_coming(topic, queue_size), fn)
        return Subscription(self, topic, self._attach((topic,), queue_size, appear_by=_deadline(timeout)), fn)

    def _attach_coming(self, topic: str, size: int) -> _Inbox:
        """An inbox for ``topic``, advertised or not yet: one not there yet is subscribed to once
        it is (its program may start later; the RC1 developer's run, 3 Dec: a program
        listening for a teammate's topic failed after 2.5 s and was restarted again and again). A
        name near it that is there is said once, as a warning: a typo waits for ever otherwise."""
        with self._cond:
            self._check_open()
            near = [] if topic in self._channel_of else difflib.get_close_matches(topic, list(self._channel_of), n=3, cutoff=0.6)
        if near:
            log.warning(
                "pai: no topic %r on this robot yet, waiting for it; did you mean %s?", topic, " or ".join(repr(each) for each in near)
            )
        return self._attach((topic,), size, must_exist=False)

    def latest(self, topic: str, *, timeout: float = 1.0) -> Any:
        """The topic's kept value, or None.

        Only a topic of the bridge's kind ``latest`` keeps one: listened to here, its newest message
        comes at once; else the bridge is asked, and sends it first on subscribing. An ``event``
        topic keeps nothing: None at once. A topic whose kind the bridge doesn't say is asked the
        same way, and answers with what comes first within ``timeout`` seconds, or None. A topic
        not there within ``timeout`` raises UnknownTopic.
        """
        _check_topic(topic)
        _check_timeout(timeout)
        topic = _compat.current(topic)
        deadline = time.monotonic() + timeout
        with self._cond:
            self._check_open()
            kind = self._kind(topic)
            listened = self._topics.get(topic)
            item = listened.last if listened is not None and kind == "latest" else None
        if kind == "event":
            return None
        if item is not None:
            return _decode(item)
        inbox = self._attach((topic,), 1, appear_by=deadline)
        try:
            item = inbox.take(max(0.0, deadline - time.monotonic()))
        except Timeout:
            return None
        finally:
            self._detach(inbox)
        return None if item is None else _decode(item)

    def publish(self, topic: str, msg: Any, *, latest: bool = False) -> None:
        """Send ``msg`` (a dict, or any JSON value) on ``topic``, as the robot's own programs publish.

        The bridge puts it on the robot's bus as source ``bridge``. Any topic is made, if its name
        keeps the bus's rule (lower-case tokens joined by /), checked here first: ValueError
        otherwise. A topic a program makes is an event, kept nowhere; ``latest=True`` makes it keep
        its newest message, as a program's state, given at once to one that listens later (the
        bridge's ``lamp_kind``, #9491; a topic the bus declares the other way is refused). One
        connection publishes a topic as one kind. A topic programs made goes away about 10 s after
        none publishes it any more (each has ended, or let it go), and comes back with the next.
        It is queued and goes out in order; a connection that fails as it goes out ends, and the
        next call says why (NotConnected). The protocol never confirms a message: one the bridge
        refuses comes back as a status, logged on the ``lamp`` logger.
        """
        self._publish(topic, msg, latest=latest)

    def _publish(self, topic: str, msg: Any, *, latest: bool = False, marks: _SendMarks | None = None) -> int:
        """publish(), and the number of its frame, which _went_out() waits for; ``marks`` taken as
        it is written."""
        why = topic_problem(topic)
        if why is not None:
            raise ValueError(why)
        topic = _compat.current(topic)
        payload = _encode(msg, "the message")
        with self._cond:
            self._check_open()
            self._require("clientPublish", "takes no messages from clients")
            channel = self._publishing.get(topic)
            if channel is not None and self._latest.get(topic, False) != latest:
                kind = "latest" if self._latest.get(topic) else "an event"
                raise ValueError(f"{topic} is published here as {kind} topic: a connection publishes a topic as one kind")
            if channel is None:
                channel = next(self._next_channel)
                self._publishing[topic] = channel
                self._latest[topic] = latest
                known = self._channels.get(self._channel_of.get(topic, -1), {})
                self._control(
                    {
                        "op": "advertise",
                        "channels": [
                            {
                                "id": channel,
                                # RC3 servers only understand the old spelling. Both generations
                                # accept it, even before any publisher has declared this topic.
                                "topic": known.get("wire_topic", _compat.legacy(topic)),
                                "encoding": "json",
                                "schemaName": str(known.get("wire_schema") or "json"),
                                "schemaEncoding": "jsonschema",
                                "schema": "{}",
                                **({"lamp_kind": "latest"} if latest else {}),  # the default, an event, said by none
                            }
                        ],
                    },
                    "advertise",
                    channel,
                )
        number = self._outbox.put_data(wire.client_message_data(channel, payload), _deadline(_ROOM_WITHIN), marks)
        if number is None:
            raise Timeout(
                f"the message on {topic} waited {_ROOM_WITHIN:g} s for room to go out, and wasn't sent: the "
                "connection is backed up (has the robot stopped reading? its Wi-Fi?)"
            )
        if not number:
            raise self._gone()
        return number

    def flush(self, *, timeout: float | None = 10.0) -> None:
        """Wait until all sent so far has gone out whole, handed to the network: publish() only
        queues its message and returns, never waiting for the bridge (the second Mac 3 team: a
        readback right after publishing found nothing). A program that ends at once without
        close() (which flushes too), or reads back what it published, flushes first. Timeout past
        ``timeout`` (None: for ever), NotConnected when the connection ended first. Nothing
        confirms the bridge took a message, and a topic a program makes appears to listeners at
        the bridge's next rescan, within about 2 s."""
        with self._cond:
            self._check_open()
        newest = self._outbox.newest()
        if not newest:
            return
        settled = self._outbox.wait_settled(newest, _deadline(timeout))  # gone out, or taken back
        if settled is None:
            raise Timeout(f"what was sent waited more than {timeout:g} s to go out: the connection is backed up")
        if not settled:
            raise self._gone()

    def features(self) -> frozenset[str] | None:
        """What this robot's bridge says it does, by name, as its serverInfo's metadata
        ``features`` lists them (deploy.restart_policy, topics.lamp_kind ...); None from a bridge
        that says none, an older one, whose features are unknown. Read once, as it connected."""
        metadata = self.server_info.get("metadata")
        return _features_of(metadata.get("features")) if isinstance(metadata, dict) else None

    def _went_out(self, number: int, within: float) -> None:
        """Wait until the frame ``number`` has gone out whole, handed to the network: at most
        ``within`` seconds, then Timeout. NotConnected when the connection failed first."""
        gone_out = self._outbox.wait_sent(number, time.monotonic() + within)
        if gone_out is None:
            raise Timeout(f"it waited more than {within:g} s to go out: the connection is backed up")
        if not gone_out:
            raise self._gone()

    def call(
        self, service: str, request: Mapping[str, Any] | None = None, *, timeout: float | None = 30.0
    ) -> Any:
        """Call ``service`` with ``request`` (a dict) and return its answer (a dict).

        Raises UnknownService, ServiceError when the bridge says the call failed, Timeout when it
        isn't sent and answered within ``timeout`` seconds (None waits for ever), NotConnected
        when the connection ends first.
        """
        _check_timeout(timeout)
        return self._ask(service, request, timeout)

    def _ask(
        self,
        service: str,
        request: Mapping[str, Any] | None,
        timeout: float | None,
        *,
        upload: bool = False,
        marks: _SendMarks | None = None,
    ) -> Any:
        """call(). With ``upload``, a big request (a program's files): ``timeout`` is its answer's
        alone, from when it has gone out, and going out is given the time it needs at
        _UPLOAD_FLOOR bytes a second on top. ``marks`` are taken on the writer's thread just
        before the request is written and just after: where its sending falls among the messages
        of a numbered inbox."""
        deadline = None if timeout is None else time.monotonic() + timeout
        if request is None:
            request = {}
        if not isinstance(request, Mapping):
            raise TypeError(
                f"a service request is a dict, such as {{'text': 'Hello'}}, not {type(request).__name__}"
            )
        payload = _encode(dict(request), "the request")
        with self._cond:
            self._check_open()
            self._require("services", "offers no services")
            service_id = self._service_of.get(_compat.current(service))
            if service_id is None:
                raise UnknownService(_unknown("service", service, self._service_of, "pai.services()"))
            encoding = _request_encoding(self._services[service_id])
            if encoding != "json":
                raise LampError(f"{service} takes {encoding}; this library speaks JSON")
            call_id = next(self._next_call)
            pending = self._calls[call_id] = _Call(service, service_id)
        frame = wire.service_call_request(service_id, call_id, "json", payload)
        allowance = None if timeout is None else timeout + len(frame) / _UPLOAD_FLOOR
        number: int | None = None
        answered = False
        try:
            # One deadline for both, waiting for room to send it and then for its answer, unless
            # it's an upload: then it has its allowance to go out, and the answer its timeout after.
            sending_by = _deadline(allowance) if upload else deadline
            number = self._outbox.put_data(frame, sending_by, marks)
            if number is None:
                raise Timeout(f"{service} could not be sent within {timeout:g} s: the connection is backed up")
            if not number:
                raise self._gone()
            if upload:
                gone_out = self._outbox.wait_sent(number, sending_by)
                if gone_out is None:
                    withdrawn = self._outbox.withdraw(number)
                    raise Timeout(
                        f"{service}'s {len(frame):,} bytes didn't go out within {allowance:.0f} s: "
                        "the network is too slow, or the robot went away"
                        + ("; it was never sent, so nothing was done" if withdrawn else "")
                    )
                if not gone_out:
                    raise self._gone()
                deadline = _deadline(timeout)
            if not pending.wait_until(deadline):
                if self._outbox.withdraw(number):
                    raise Timeout(f"{service} did not answer within {timeout:g} s: it was never sent, so nothing was done")
                raise Timeout(f"{service} did not answer within {timeout:g} s")
            answered = True
        finally:
            with self._cond:
                self._calls.pop(call_id, None)
            if not answered and number:  # given up (a timeout, Ctrl-C): one not yet written never goes
                self._outbox.withdraw(number)
        return pending.outcome()

    def light(
        self,
        colour: str,
        level: int,
        seconds: float | None = None,
        *,
        source: str | None = None,
        priority: str = "skill",
        wait: bool = True,
    ) -> Glow:
        """Light the robot's ring: ``colour``, one of yellow, red, green, blue, cyan, purple, orange,
        pink, white and warm, at ``level`` 1 (the dimmest) to 5, for ``seconds`` (None: until
        released). It is asked for on light/request as the body's arbitration reads it (a claim:
        who asks, how much it matters, until when on the robot's own clock, read from
        expression/state); a claim holds 30 s at most, so one held longer is asked again while
        held, and lapses a few seconds after the program ends. ``source`` names the light's owner
        and ``priority`` how much it matters, one of idle, skill, conversation, safety and
        person: as a skill, it gives way to talk.

        The ring keeps one light a source, and shows the highest priority held, the newest of
        equal priority. Each light is its own claim there, named for its owner (``source``, else
        skill:NAME, the program's), this run of the program and the light's number, as
        skill:my-show#3fa9c1-2, so lights held at once never take each other's place (the newest
        shows, and releasing it shows the one under it again), and the ring's word on a light, or
        its give-back however late, is that light's alone, whatever else runs (Builder #4's P2s
        on #9506). ``source`` is its owner here: unless given, each light is its own; a
        light given an owner another light of this connection holds replaces that one, which is
        given back once this one is asked; one another connection of this program holds is a
        ValueError: one owner per program. The ring keeps 16 sources at once, the robot's own
        skills' among them.

        It waits, 2 s at most, for the ring's word on it, as a move waits for the body's: its
        Glow's ``shown`` is True once the ring shows it (light/reached, said after 350 ms shown),
        False when it holds it under another (light/outranked; ``outranked_by`` names that one,
        or person: the person's own light), and None when the ring said neither (while the robot
        talks it says nothing; a robot before #1146 has neither topic). Only a word naming this
        light's own claim that comes after its request went out counts, light/reached only when
        it names this light. ``wait=False`` asks and returns at once, ``shown`` None.

        Returns a Glow: ``.release()``, or leaving its ``with`` block, gives the light back to
        what it was. ValueError for another colour or level; ServiceError on a robot that says no
        clock (no expression/state)."""
        if colour not in COLOURS:
            raise ValueError(f"a colour is one of {', '.join(COLOURS)}; not {colour!r}")
        if isinstance(level, bool) or not isinstance(level, int) or not 1 <= level <= _BRIGHTEST:
            raise ValueError(f"a level is 1 (the dimmest) to {_BRIGHTEST}; not {level!r}")
        if seconds is not None and (isinstance(seconds, bool) or not isinstance(seconds, (int, float)) or not seconds > 0):
            raise ValueError(f"seconds is a number above 0, or None until released; not {seconds!r}")
        if priority not in PRIORITIES:
            raise ValueError(f"a priority is one of {', '.join(PRIORITIES)}, lowest first; not {priority!r}")
        if source is not None:
            _check_source(source)
        # Its own claim on the ring, every light (the second reader's P2 on #9479; Builder #4's
        # P2s on #9506): the ring's words and a late give-back name one claim, never another's.
        # This process's run and number: a forked process's own (#9566's hold), never its parent's.
        here = _this_process()
        claimed = _claim_name(f"skill:{program_move_name()}" if source is None else source, next(here.numbers), here.run)
        owner = claimed if source is None else source
        glow = Glow(self, {"source": claimed, "priority": priority}, {"on": True, "colour": colour, "level": level}, seconds, owner)
        with self._cond:
            words = [topic for topic in (_LIGHT_REACHED, _LIGHT_OUTRANKED) if wait and topic in self._channel_of]
        # One replacement at a time, whole: this light asked for, then the one of its owner it
        # replaces given back (its renewal in flight gone out first).
        with self._replacing:
            # The owner checked and taken as one step, across this program's connections: this
            # glow is registered, so held, before another connection's check can look.
            with here.sources:
                self._held_elsewhere(owner, here)
                with self._glows_lock:
                    older = self._glows.get(owner)
                    self._glows = {each: kept for each, kept in self._glows.items() if kept.held}  # those over, forgotten
                    self._glows[owner] = glow
            inbox: _Inbox | None = None
            marks: _SendMarks | None = None
            try:
                # Listening first (the ring's words are events), numbered as received, and the
                # request's write marked among them, as a move's is: what came before it is another's.
                inbox = self._attach(words, 64, numbered=True) if words else None
                marks = _SendMarks(self) if inbox is not None else None
                glow._ask(marks)
            except BaseException:  # never asked: the owner is let go, or the older holds on
                glow._done.set()
                with self._glows_lock:
                    if self._glows.get(owner) is glow:
                        if older is not None and older.held:
                            self._glows[owner] = older
                        else:
                            del self._glows[owner]
                if inbox is not None:
                    self._detach(inbox)
                raise
            if older is not None:
                older._replaced()
        try:
            if inbox is not None and marks is not None:
                assert isinstance(inbox, _NumberedInbox)
                self._ring_said(glow, inbox, claimed, marks)
        finally:
            if inbox is not None:
                self._detach(inbox)
        return glow

    def _held_elsewhere(self, owner: str, here: _Process) -> None:
        """Refuse a light owner another open connection of this program holds a light of: one
        owner of a light per program (an independent pre-read's P2). Under ``here.sources``: this
        process's connections only, never one a parent made before forking it."""
        for other in list(here.lamps):
            if other is self or other.closed:
                continue
            with other._glows_lock:
                held = other._glows.get(owner)
            if held is not None and held.held:
                raise ValueError(
                    f"another connection of this program holds a light of source {owner!r}: one source per "
                    "program, one light at a time; release that one, or give this one its own"
                )

    def _ring_said(self, glow: Glow, inbox: _NumberedInbox, claimed: str, marks: _SendMarks) -> None:
        """The ring's word on ``glow``, its light asked for a moment ago, within _LIGHT_SEEN: shown
        (light/reached) or held under another (light/outranked). The ring's words name a source,
        the claim's, and each light has its own (``claimed``), so a word naming it is this
        light's; and only one that came after this request went out counts (Reviewer-three's P2
        on #9493 at 95e769fbcb), light/reached only for the light asked."""
        deadline = time.monotonic() + _LIGHT_SEEN
        if not marks.done.wait(_left(deadline)):  # not seen written in time: nothing to bind a word to
            return
        while (left := deadline - time.monotonic()) > 0:
            try:
                taken = inbox.take_numbered(left)
                said = None if taken is None else _decode(taken[1])
            except LampError:  # no word in time, or the connection gone: not known
                return
            if taken is None:
                return
            number, item, _ = taken
            if number < marks.after:
                continue  # came before this request had gone out: an earlier one's
            if not isinstance(said, dict) or said.get("source") != claimed:
                continue  # another light's, of this program's or another's
            if item[0] == _LIGHT_REACHED:
                if not _same_light(said.get("light"), glow._light):
                    continue  # not the light asked: not a word on it
                glow.shown, glow.outranked_by = True, None
                return
            glow.shown, glow.outranked_by = False, said.get("by") if isinstance(said.get("by"), str) else None
            return

    def _forget_glow(self, glow: Glow) -> None:
        """A glow over: its source no longer this program's, unless a newer glow holds it."""
        with self._glows_lock:
            if self._glows.get(glow._owner) is glow:
                del self._glows[glow._owner]

    def _lamp_now(self) -> tuple[str, int]:
        """The robot's own clock now, (clock_id, microseconds), from expression/state's stamp, a
        moment old at most (said every 200 ms) and moved on by the time since it came."""
        received = time.monotonic()
        state = self._kept("expression/state")
        stamp = state.get("stamp") if isinstance(state, dict) else None
        clock, at = (stamp.get("clock_id"), stamp.get("at_us")) if isinstance(stamp, dict) else (None, None)
        if not isinstance(clock, str) or not _whole(at):
            raise ServiceError("this robot says no clock (no expression/state stamp), so its light can't be asked for")
        return clock, at + int((time.monotonic() - received) * 1e6)

    def say(self, text: str, *, retries: int = 1, timeout: float | None = _SAY_WITHIN) -> Any:
        """Say ``text`` aloud, word for word (voice/say, exact), and return its outcome:
        {"outcome": "spoken"}, or "dropped", "refused" or "muted", with "why".

        A refusal because the speech wasn't made in time ("not rendered", a slow night) is tried
        again after about 2 s, ``retries`` times; any other refusal (paused, muted, private) never
        is, nor a say that was dropped. Each try has its own ``timeout``: 35 s, past the bridge's
        30 s expiry of a line, so its "expired" outcome comes back, not a timeout here.
        """
        _check_sentence(text, "a text to say", "Hello from my laptop!")
        if isinstance(retries, bool) or not isinstance(retries, int) or retries < 0:
            raise ValueError(f"retries is a whole number, 0 or more, not {retries!r}")
        answer = self.call("voice/say", {"text": text, "exact": True}, timeout=timeout)
        for _ in range(retries):
            if not _not_rendered(answer):
                break
            time.sleep(_SAY_AGAIN_AFTER)
            answer = self.call("voice/say", {"text": text, "exact": True}, timeout=timeout)
        return answer

    def think_fast(
        self,
        prompt: str,
        system: str | None = None,
        *,
        persona: bool = True,
        say: bool = False,
        timeout: float | None = 30.0,
    ) -> str:
        """Think fast: the voice's own chat model answers ``prompt`` in about a second (think/fast).

        It answers as the robot: the robot's own character first, then ``system`` (add your own
        instructions there), then the prompt. ``persona=False`` makes it a plain model call, for
        JSON or labels: only ``system`` and the prompt. It returns the text and says nothing,
        unless ``say=True``: then the robot also says it, word for word, as say() does, before it
        is returned; a say the robot didn't make is logged as a warning, with why, and the text is
        returned all the same.
        """
        _check_sentence(prompt, "a prompt", "A warm one-line hello")
        if not isinstance(persona, bool):
            raise TypeError(f"persona is True (answer as the robot) or False (a plain model call), not {persona!r}")
        if not isinstance(say, bool):
            raise TypeError(f"say is True (the robot says the answer too) or False (text only), not {say!r}")
        request: dict[str, Any] = {"prompt": prompt}
        if system is not None:
            request["system"] = system
        if not persona:  # said only when turned off: a bridge from before it answers as it did
            request["persona"] = False
        answer = self.call("think/fast", request, timeout=timeout)
        text = answer.get("text") if isinstance(answer, dict) else None
        if not isinstance(text, str):
            why = answer.get("error") if isinstance(answer, dict) else None
            raise ServiceError(f"think/fast: {why}" if why else f"think/fast answered no text: {answer!r}")
        if say:
            said = self.say(text) if text.strip() else {"outcome": "not said", "why": "the answer is empty"}
            if not isinstance(said, dict) or said.get("outcome") != "spoken":
                log.warning("pai: think fast's answer wasn't said: %s", said)
        return text

    def think_slow(
        self,
        task: str,
        on_step: Callable[[dict[str, Any]], Any] | None = None,
        timeout: float | None = 600.0,
        on_state: Callable[[str, float], Any] | None = None,
        *,
        wait: bool = True,
        say: bool = False,
    ) -> Any:
        """Think slow: hand ``task`` to the robot's agent (think/slow) and wait for its answer.

        It listens to the bridge's ``think/slow/events`` before handing
        the task over, then follows its own task's events, matched by both ``task_id`` and
        ``store`` (#9419): ``on_step(step)`` receives observed progress lines (``kind: progress``,
        ``about`` untrusted text, ``run`` and ``n`` identifying the tracked change), plus any
        redacted ``tasks/step`` messages (``kind`` call/reply/error, ``tool``, ``ok``). Progress
        is sampled, not a replay of every tool call; older/disabled Tasks can have no steps.
        The answer comes with the ``finished`` event. Returns the answer, the
        agent's own words (untrusted text), or None when it finished without any. Raises
        ServiceError when the task failed, was stopped, stopped to ask for more, or was lost track
        of (it may still run on the robot: don't hand it over again), and Timeout after ``timeout``
        seconds, while the task goes on on the robot. ``on_state(state, seconds)`` is called as the
        task's state changes (queued, starting, working) and every 10 s it stays one, with the
        seconds since it was handed over: a job of minutes is never silent.

        The answer is a ``str`` (a SlowAnswer) that also says which task it was, ``.task_id`` and
        ``.store``. ``say=True`` has the robot say the finished answer aloud, as its own task news
        says things (a quiet moment, someone in the room: the bridge's {task, say} of #9418, 3
        Dec); by default it says nothing, and asks so (say false). A robot from before that refuses
        ``say`` either way, before anything is handed over, and says every answer anyway: the
        task is then asked again without it, and when the answer wasn't to be said, a LampWarning
        says first that this robot will say it.

        ``wait=False`` returns once the agent has the task: a SlowTask, followed here as it goes,
        whose ``.status()`` is its state now and ``.answer()`` waits for its end. It has no
        cancel: a task handed over can't be stopped from here.
        """
        _check_sentence(task, "a task", "Check tomorrow's weather")
        if not isinstance(say, bool):
            raise TypeError(f"say is True (the robot says the answer) or False (it doesn't), not {say!r}")
        deadline = None if timeout is None else time.monotonic() + timeout
        # Listen before the task is handed over: the events are a stream the bridge keeps nothing
        # of, and a task can be queued, or done, the moment it is taken. The bridge makes the
        # channel at its start: a rescan's wait at most, never past the caller's deadline.
        appear_by = time.monotonic() + _RESCAN_WAIT
        if deadline is not None:
            appear_by = min(appear_by, deadline)
        try:
            inbox = self._attach((_THINK_SLOW_EVENTS,), 1000, appear_by=appear_by)
        except UnknownTopic:
            if _left(deadline) is not None and _left(deadline) <= 0:  # the caller's time ran out first
                raise Timeout(
                    f"{_THINK_SLOW_EVENTS} wasn't there within {timeout:g} s; nothing was handed over"
                ) from None
            raise ServiceError(
                f"this robot's bridge has no {_THINK_SLOW_EVENTS}, so think slow can't be followed on it"
            ) from None
        following = False
        try:
            # say, either way: a bridge before {task, say} refuses even say false, so a silent task
            # is never handed, unsaid, to a robot that says every answer (Tests' HOLD on #9566).
            request: dict[str, Any] = {"task": task, "say": say}
            try:
                started = self.call("think/slow", request, timeout=max(0.0, _left(deadline, cap=30.0)))
            except ServiceError as error:
                # That bridge refuses the field before handing anything over, in its parser's own
                # words (slow.rs: "expected {task: string}"), and its lamp says the answer anyway:
                # asked again as {task}, as the product owner has it for now, and when the answer
                # wasn't to be said, said first (a LampWarning, before the task starts). Anything
                # else (no admission known, a newer bridge's refusal, Tasks away) is never resent.
                if str(error) != f"think/slow failed: {_SLOW_SHAPE}":
                    raise
                if not say:
                    _warn(_SAYS_IT_ANYWAY)
                started = self.call("think/slow", {"task": task}, timeout=max(0.0, _left(deadline, cap=30.0)))
            task_id = started.get("task_id") if isinstance(started, dict) else None
            store = started.get("store") if isinstance(started, dict) else None
            if task_id is None or store is None:
                why = started.get("error") if isinstance(started, dict) else None
                raise ServiceError(f"think/slow: {why}" if why else f"think/slow started no task: {started!r}")
            # Both, from start to finish: pai-tasks numbers tasks per store, and a store made
            # again counts from 1 again, so a number alone may name another store's task.
            handle = SlowTask(str(task_id), str(store))
            if wait:
                return self._follow_slow(inbox, handle, deadline, timeout, on_step, on_state)

            def follow() -> None:
                try:
                    handle._ended(self._follow_slow(inbox, handle, deadline, timeout, on_step, on_state), None)
                except BaseException as error:  # noqa: BLE001 - kept for answer() to raise
                    handle._ended(None, error)
                finally:
                    self._detach(inbox)

            threading.Thread(target=follow, name=f"lamp think slow {handle.task_id}", daemon=True).start()
            following = True
            return handle
        finally:
            if not following:
                self._detach(inbox)

    def _follow_slow(
        self,
        inbox: _Inbox,
        handle: SlowTask,
        deadline: float | None,
        timeout: float | None,
        on_step: Callable[[dict[str, Any]], Any] | None,
        on_state: Callable[[str, float], Any] | None,
    ) -> SlowAnswer | None:
        """Follow the task ``handle`` names on think/slow/events until its end: its answer, or
        what think_slow raises. Its state now is kept on ``handle``."""
        task_id, store = handle.task_id, handle.store
        handed = said_at = time.monotonic()
        state_said: str | None = None
        while True:
            if inbox.dropped:  # its end may have been among them: never wait for it on
                raise ServiceError(
                    f"lost track of task {task_id}: {inbox.dropped} of think slow's events were lost before "
                    "they could be read (a slow on_step, or a busy lamp), so how it ended can't be known here; "
                    "it may have finished on the robot: don't hand it over again"
                )
            left = _left(deadline)
            if left is not None and left <= 0:
                raise Timeout(
                    f"the robot's agent did not finish task {task_id} within {timeout:g} s; "
                    "it goes on on the robot"
                )
            wait = left
            if on_state is not None and state_said is not None:  # its next "still at it"
                tick = max(0.0, said_at + _PROGRESS_EVERY - time.monotonic())
                wait = tick if wait is None else min(wait, tick)
            try:
                item = inbox.take(wait)
            except Timeout:
                if on_state is not None and state_said is not None and time.monotonic() - said_at >= _PROGRESS_EVERY:
                    said_at = time.monotonic()
                    on_state(state_said, said_at - handed)
                continue
            if item is None:
                raise self._gone()
            try:
                event = json.loads(item[2])
            except ValueError:
                continue
            if not isinstance(event, dict) or str(event.get("task_id")) != task_id or event.get("store") != store:
                continue  # another task's, or another store's task of the same number
            state = event.get("state")
            if isinstance(state, str):
                handle._state = state
            done, answer = _think_slow_end(event, task_id)
            if done:
                return None if answer is None else SlowAnswer(answer, task_id=task_id, store=store)
            if on_state is not None and state in _PROGRESS_STATES and state != state_said:
                state_said, said_at = str(state), time.monotonic()
                on_state(state_said, said_at - handed)
            step = event.get("step")
            if on_step is not None and event.get("state") == "working" and isinstance(step, dict):
                on_step(step)

    def move(
        self,
        frames: Iterable[Iterable[float]],
        step_ms: int = 600,
        name: str | None = None,
        *,
        wait: bool = True,
        timeout: float | None = 30.0,
        priority: str | None = None,
        source: str | None = None,
    ) -> Any:
        """Play a move of your own: ``frames`` of the five joints' degrees from the pose a standing
        lamp is in (head pitch, head roll, base yaw, shoulder, elbow; the pitch positive up, the yaw
        to the robot's right), ``step_ms`` apart, and wait until it has played, as ``pai move`` does.

        Sent to body/mood in the body's encoder counts. The body plays a move only as it plays its own gestures: one
        that begins and ends standing ([0, 0, 0, 0, 0]), lasts 1.5 to 10 s, has frames 40 to 1,000
        ms apart and a name not one of its own gestures (1 to 32 of a-z, 0-9, - and _), all
        checked here first (ValueError); each joint's speed the body judges. Where this robot's
        body/limits say how far a move may take a joint (its ``reach``), a frame past that is
        refused here too (ValueError, naming the joint and the degrees), as the body would refuse
        it; a frame past a joint's least or most (body/limits) is logged as a warning: the joint
        goes only as far as it reaches.

        A move's name is like a file name: reuse it; changing the frames under the same name
        replaces the move. The body keeps one move a name, and 64 names until it restarts, past
        which it drops each new one: ``name``, unless given, is this program's, the same each run
        (``program_move_name()``): its app's name on the robot (PAI_APP), else its folder's when
        its file is main.py (moth/main.py: moth), else its file's (peek.py: peek), else "move".

        It waits for the body's word on body/gesture and returns it once
        the move is over ({"name": ..., "state": "over"}); ServiceError when the body dropped it,
        saying why (the robot asleep, busy, held by a hand), or when its word can't be told from an
        earlier send's ("not sure whether ... played"), and Timeout when the body said nothing of
        it within ``timeout``. The body may drop a move seconds after taking it. ``wait=False``
        sends it and returns body/mood's answer, {"sent": true}, which says only that the body
        has it.

        ``source`` names who asks ("skill:my-dance", 1 to 64 bytes) and ``priority`` how much it
        matters, one of idle, skill, conversation, safety and person, lowest first: a move asked as
        a skill gives way to the conversation. The body reads both as its arbitration does.
        """
        _check_timeout(timeout)
        name = program_move_name() if name is None else name
        request = move_request(frames, step_ms, name, priority=priority, source=source)
        _count_move_name(name)
        deadline = _deadline(timeout)  # one for all of it: the reach read first, then the move
        for note in self._reach_notes(request["move"]["frames"], deadline):
            log.warning("pai: %s", note)
        if not wait:
            left = _left(deadline)
            return self.call("body/mood", request, timeout=None if left is None else max(0.0, left))
        return self._played(request, name, timeout, deadline=deadline)

    def gesture(
        self,
        name: str,
        *,
        wait: bool = True,
        timeout: float | None = 30.0,
        priority: str | None = None,
        source: str | None = None,
    ) -> Any:
        """Play one of the body's own gestures, and wait until it has played, as move() does: the
        over event; ServiceError when the body dropped it, saying why; Timeout when it said
        nothing of it within ``timeout``. ``wait=False`` sends it and returns body/mood's
        {"sent": true}. The names are the body's own, as its body/limits says them (#9484), else
        this product's six, nod, headshake, greeting, laugh, shy and stretching (GESTURES); any
        other is a ValueError at once, with the name near it (a body before #9484 only noted it
        in its journal, and a wait for it lasted the whole timeout: the RC1 developer's run, 3
        Dec). ``source`` and ``priority`` as move()'s; a move of your own is move(). One deadline,
        ``timeout``, covers it all, the body's names read first: nothing is sent past it."""
        _check_timeout(timeout)
        deadline = _deadline(timeout)  # an independent pre-read's P2: the names' read had a second of its own
        known = self._gestures(deadline)
        if not isinstance(name, str) or name not in known:
            near = difflib.get_close_matches(name, known, n=1, cutoff=0.6) if isinstance(name, str) else []
            hint = f"; did you mean {near[0]!r}?" if near else "; a move of your own is pai.move()"
            raise ValueError(f"the body's gestures are {_listed(known)}, not {name!r}{hint}")
        if priority is not None and priority not in PRIORITIES:
            raise ValueError(f"a priority is one of {', '.join(PRIORITIES)}, lowest first; not {priority!r}")
        if source is not None:
            _check_source(source)
        request: dict[str, Any] = {"gesture": name}
        if source is not None:
            request["source"] = source
        if priority is not None:
            request["priority"] = priority
        left = _left(deadline)
        if left is not None and left <= 0:  # never sent past it
            raise Timeout(f"{name} wasn't sent: its {timeout:g} s went on reading the body's gestures (body/limits)")
        if not wait:
            return self.call("body/mood", request, timeout=left)
        return self._played(request, name, timeout, deadline=deadline)

    def _gestures(self, deadline: float | None = None) -> tuple[str, ...]:
        """The names this robot's body plays as gestures: its body/limits' ``gestures`` (its clips
        and its --moves, #9484), else this product's six (GESTURES), from a body before it. Read
        within a second, never past ``deadline``: with no time left, the six."""
        within = _left(deadline, cap=1.0)
        if within is not None and within <= 0:
            return GESTURES
        limits = self._kept("body/limits", 1.0 if within is None else within)
        said = limits.get("gestures") if isinstance(limits, dict) else None
        if isinstance(said, list) and said and all(isinstance(each, str) for each in said):
            return tuple(said)
        return GESTURES

    def _call_seeing_the_body(self, service: str, request: dict[str, Any], timeout: float) -> Any:
        """``call``, but for a gesture or a move on body/mood the body's word is waited for: its
        "sent" says only that the body has it, and a drop must reach who asked (ServiceError with
        the body's reason). Answers as the call does once it has played."""
        name = _gesture_or_move(request) if service == "body/mood" else None
        if name is None or not any(each["topic"] == _GESTURES for each in self.topics()):
            return self.call(service, request, timeout=timeout)
        sent: list[Any] = []
        self._played(request, name, timeout, on_sent=sent.append)
        return sent[0] if sent else {"sent": True}

    def _played(
        self,
        request: dict[str, Any],
        name: str,
        timeout: float | None,
        on_sent: Callable[[Any], Any] | None = None,
        *,
        deadline: float | None = None,
    ) -> dict[str, Any]:
        """Ask the body (body/mood) for a gesture or a move named ``name``, and wait for its word
        on body/gesture: the over event; ServiceError when it was dropped, saying why, or when its
        word can't be told apart from an earlier send's or was lost; Timeout when none came
        within ``timeout``. ``on_sent(answer)`` once the body has it.

        The body's events carry no request's id, only the name, so its word on this request is
        what comes after the request has gone out on the wire (events of an earlier send of the
        same name may arrive after the request was queued, and are left out), and an over only
        after a began since then. A message lost before it was read (more came than the inbox
        holds) may have been the drop: the wait then fails, never says played. ``deadline``, when
        given, is the one ``timeout`` began earlier (its reach read first)."""
        deadline = _deadline(timeout) if deadline is None else deadline
        appear_by = time.monotonic() + _RESCAN_WAIT
        if deadline is not None:
            appear_by = min(appear_by, deadline)
        try:  # listening first: the body's word is an event, kept nowhere
            inbox = self._attach((_GESTURES,), _GESTURE_EVENTS, appear_by=appear_by, numbered=True)
        except UnknownTopic:
            raise ServiceError(
                f"this robot says nothing of its gestures (no {_GESTURES}), so whether {name} played can't "
                "be known: send it without waiting"
            ) from None
        assert isinstance(inbox, _NumberedInbox)
        # Where the request's writing falls among the body's messages, marked on the writer's
        # thread under the inbox's lock (the Reviewer's P2s on #9427 at f57c8bf0e6 and b95db25c63):
        # one numbered below the first mark came before the request was written, so is an earlier
        # send's; one from the second mark on came after; one between came as it was written, or
        # before the writer could mark it, and is either. Nothing is erased.
        marks = _SendMarks(self)
        asker = request.get("source")

        def unsure(why: str) -> ServiceError:
            return ServiceError(f"not sure whether {name} played: {why}")

        try:
            left = _left(deadline)
            answer = self._ask("body/mood", request, None if left is None else max(0.0, left), marks=marks)
            if not (isinstance(answer, dict) and answer.get("sent") is True):
                raise ServiceError(f"the body didn't take {name}: {answer!r}")
            if not marks.done.wait(_left(deadline, cap=_FLUSH)):  # never past the move's own deadline
                waited = _FLUSH if timeout is None else min(timeout, _FLUSH)
                raise Timeout(f"not sure whether {name} played: its request wasn't seen written within {waited:g} s")
            if on_sent is not None:
                on_sent(answer)
            began: bool | None = None  # None: none yet; False: a began past doubt; True: one either way
            lost = unsure("the body's messages came faster than they were read, and one lost may have been its drop")
            while True:
                if inbox.lost_since(marks.before):  # one since it was written: maybe its drop
                    raise lost
                left = _left(deadline)
                if left is not None and left <= 0:
                    if began is not None:
                        raise Timeout(f"{name} began, and wasn't over within {timeout:g} s")
                    raise Timeout(f"the body said nothing of {name} within {timeout:g} s: it may not have played")
                try:
                    taken = inbox.take_numbered(left)
                except Timeout:
                    continue
                if taken is None:
                    raise self._gone()
                number, item, newest_lost = taken
                if newest_lost >= marks.before:  # lost before this one was taken: maybe its drop
                    raise lost
                if number < marks.before:
                    continue  # came before the request was written: an earlier send's
                try:
                    event = json.loads(item[2])
                except ValueError:
                    continue
                if not isinstance(event, dict) or event.get("name") != name:
                    continue  # another's gesture, or the body's own
                told = event.get("source")
                if asker is not None and told is not None and told != asker:
                    continue  # another asker's of the same name (the body says whose under its arbitration)
                either = number < marks.after
                state = event.get("state")
                if state == "dropped":  # this one's, or one as it was written: a failure either way, said as the body said it
                    raise ServiceError(f"the body dropped {name}: {self._why_dropped(event, 'move' in request, deadline)}")
                if state == "began":  # the first since the request, the name being fixed, is this one's
                    began = either if began is None else (began or either)
                elif state == "over" and began is not None:  # an over with no began since then is an earlier one's
                    if began or either:
                        raise unsure("the body's word on it came as the request went out, and may be an earlier one's")
                    if inbox.lost_since(marks.before):  # once more, just before saying it played
                        raise lost
                    return event
        finally:
            self._detach(inbox)

    def _why_dropped(self, event: dict[str, Any], move: bool = False, deadline: float | None = None) -> str:
        """Why the body dropped (or ended) a gesture or a move, in its own words: its ``reason``,
        the plain words it says of every drop and end whatever its switches (#9484: "a hand holds
        it", "paused", "asleep", "a move this body cannot play: ..."), else its ``why`` (a move it
        refused, #8999; the rest only under its arbitration, #940). "asleep" is said with the
        skill that holds the nights, and a name refused past the body's 64 with what to do. With
        neither, whether the robot sleeps, else that it gave none; for a move, only then, that its
        name may be one past the 64 the body keeps (a guess, said as one: a body before #9484
        said nothing of that drop)."""
        restarted = "reuse a move's name, or restart the body (a restarted body starts folded, and stands for its first gesture)"
        for field in ("reason", "why"):
            said = event.get(field)
            if not (isinstance(said, str) and said.strip()):
                continue
            said = said.strip()
            said = said[len("dropped: "):] if said.startswith("dropped: ") else said
            said = _in_degrees(said)
            if said == "asleep":
                return self._asleep(deadline) or "the robot is asleep"
            if not move and said.endswith("gesture this body has"):  # which ones it does have
                return f"{said}; its gestures are {_listed(self._gestures(deadline))}"
            return f"{said}: {restarted}" if "until the body restarts" in said else said
        asleep = self._asleep(deadline)
        if asleep:
            return asleep
        if move:
            return (
                f"the body gave no reason; maybe this name is new to it and it keeps {_MOST_MOVE_NAMES} move "
                f"names already, dropping each new one: if so, {restarted}"
            )
        return "the body gave no reason"

    def _asleep(self, deadline: float | None = None) -> str | None:
        """Whether the robot sleeps now according to Expression (expression/state:
        enabled and asleep), said with the skill that holds its nights (expression/sleep_claim);
        None while awake, or on a robot that doesn't say. Each read takes a second at most, and
        nothing past ``deadline``: with no time left, it isn't asked."""

        def within() -> float | None:
            left = _left(deadline, cap=1.0)
            return 1.0 if left is None else (None if left <= 0 else left)

        wait = within()
        state = self._kept("expression/state", wait) if wait is not None else None
        if not (isinstance(state, dict) and state.get("enabled") is True and state.get("asleep") is True):
            return None
        wait = within()
        claim = self._kept("expression/sleep_claim", wait) if wait is not None else None
        skill = claim.get("skill") if isinstance(claim, dict) and claim.get("on") is True else None
        return f"the robot is asleep ({skill} holds the body)" if isinstance(skill, str) and skill else "the robot is asleep"

    def _stance(self) -> list[tuple[str, str]]:
        """Notes on how the robot stands now, each with what to do: asked by voice to stand lower
        than made (body/stand_asked's share under 100: its moves play low, and some are dropped),
        or folded (its shoulder by its fold, in body/joint_states against body/limits: it stands
        for its first gesture or move)."""
        notes = []
        asked = self._kept("body/stand_asked")
        share = asked.get("share") if isinstance(asked, dict) else None
        if _whole(share) and 0 < share < 100:
            notes.append((
                f"your robot was asked to stand at {share}% of its height: its moves play low, and it may drop some",
                "ask it to stand up tall again, by voice",
            ))
        limits = self._kept("body/limits")
        joints = limits.get("joints") if isinstance(limits, dict) else None
        shoulder = next((each for each in joints if isinstance(each, dict) and each.get("name") == "shoulder"), None) if isinstance(joints, list) else None
        state = self._kept("body/joint_states")
        if shoulder and isinstance(state, dict) and isinstance(state.get("name"), list) and isinstance(state.get("position"), list):
            at = dict(zip(state["name"], state["position"])).get("shoulder")
            folded, stand = shoulder.get("folded"), shoulder.get("stand")
            if isinstance(at, (int, float)) and _whole(folded) and _whole(stand) and stand != folded:
                counted = 2048 + at * 4096 / (2 * math.pi)
                if abs(counted - folded) < abs(stand - folded) / 4:
                    notes.append(("your robot is folded: it stands up for its first gesture or move, which takes a moment", ""))
        return notes

    def _kept(self, topic: str, within: float = 1.0) -> Any:
        """A topic's kept value; None, at once, on a robot without the topic."""
        with self._cond:
            self._check_open()
            there = topic in self._channel_of
        if not there:
            return None
        try:
            return self.latest(topic, timeout=within)
        except UnknownTopic:  # gone as it was asked
            return None

    def _reach_notes(self, counts: list[list[int]], deadline: float | None = None) -> list[str]:
        """What a move (in the body's counts) asks past a joint's reach on this robot, by its
        body/limits. Where a joint says how far a move may take it (its ``reach``, counts each side
        of standing, ``low`` toward fewer: #9484's body, which holds a move to it), a frame past
        that is refused here, ValueError naming the joint and the degrees, as the body would refuse
        the move. Past a joint's least or most (``min`` and ``max``, around the pose its degrees
        count from: the head's and base's home, the arm's stand), warnings, since the body goes
        only as far as a joint reaches. Only a joint a frame drives past its reach: a robot at rest
        may sit outside a joint's window (folded), and moves from there as usual (the team's run,
        3 Dec)."""
        def within() -> float:  # each read a second at most, never past the caller's deadline
            left = _left(deadline, cap=1.0)
            return 1.0 if left is None else max(0.01, left / 2)

        limits = self._kept("body/limits", within())
        joints = limits.get("joints") if isinstance(limits, dict) else None
        if not isinstance(joints, list):
            return []
        bounds = {each.get("name"): each for each in joints if isinstance(each, dict)}
        notes, refused = [], []
        for column, joint in enumerate(MOVE_JOINTS):
            asked = [frame[column] for frame in counts]
            each = bounds.get(joint) or {}
            if not any(asked):
                continue
            reach = each.get("reach")
            fewer, more = (reach.get("low"), reach.get("high")) if isinstance(reach, dict) else (None, None)
            if _whole(fewer) and _whole(more) and fewer >= 0 and more >= 0:  # exactly as the body holds a move
                past = [(frame, offset) for frame, offset in enumerate(asked) if not -fewer <= offset <= more]
                if past:
                    frame, offset = max(past, key=lambda each: max(-fewer - each[1], each[1] - more))
                    refused.append(
                        f"frame {frame} asks {joint} for {_said(joint, offset)}, farther than a move may take it on "
                        f"this robot ({_said_range(joint, -fewer, more)} from standing)"
                    )
                    continue
            zero = each.get("home") if each.get("home") is not None else each.get("stand")
            low, high = each.get("min"), each.get("max")
            if not all(_whole(value) for value in (zero, low, high)):
                continue
            window = f"{_said_range(joint, low - zero, high - zero)} from standing"
            past = [(frame, offset) for frame, offset in enumerate(asked) if not low - _PAST_REACH <= zero + offset <= high + _PAST_REACH]
            if past:
                frame, offset = max(past, key=lambda each: max(low - zero - each[1], each[1] - (high - zero)))
                notes.append(f"frame {frame} asks {joint} for {_said(joint, offset)}, past its reach on this robot ({window}): it goes only as far as it reaches")
        if refused:
            raise ValueError("; ".join(refused) + ": the body refuses such a move, so it wasn't sent")
        return notes

    # Programs on the robot (DESIGN, "Deploy"): the bridge keeps them and runs them, supervised.

    def deploy(
        self,
        path: str | os.PathLike[str],
        name: str | None = None,
        entry: str | None = None,
        *,
        timeout: float | None = 60.0,
        always: bool = False,
    ) -> dict[str, Any]:
        """Run a program on the robot: a file, or a folder with its entry (main.py), 5 MiB at most.

        Its files go to the bridge (apps/deploy), which keeps them and starts it, once (apps/start
        only when its answer doesn't say it started, as a bridge that doesn't start on deploy):
        Python 3 on the robot, with ``pai`` importable and ROBOT set, so ``pai.connect()`` with no
        host reaches the robot it runs on, and PAI_APP its name (``deployed()``). It is started
        again after a failure (an exit code other than 0, a signal); an exit 0 is the program done
        (ask, speak, exit): "finished", not started again until ``start_app(name)`` or another
        deploy. With ``always``, for a program that should keep running, it is started again after
        any exit, an exit 0 too (``restart: "always"``; a bridge before it restarts every program).
        ``name`` is the file's or the folder's own, as a-z, 0-9 and -. Each file is read once, and
        the 5 MiB counts the bytes read. ``timeout`` is how long each of the bridge's two answers
        may take, counted from when the files have gone out: their upload is given the time it
        needs on a slow network. Returns what was sent and the bridge's two answers, each the
        program's status: it runs when ``["started"]["state"]`` is "running" with a ``pid``;
        "finished" is one that ended with exit 0 already; "restarting" with a ``last_exit`` says
        how it ended as it started (an ``error`` when it couldn't start), and ``logs(name)`` what
        it said.
        """
        files, entry, size = app_files(path, entry)
        name = app_name(path) if name is None else name.replace("_", "-")  # as a file name's _ becomes -
        if not _APP_NAME.fullmatch(name):
            raise ValueError(f"an app's name is 1 to 32 of a-z, 0-9 and -, not {name!r}")
        return self._deploy(name, entry, files, size, timeout=timeout, always=always)

    def _deploy(
        self, name: str, entry: str, files: dict[str, str], size: int, *, timeout: float | None, always: bool = False
    ) -> dict[str, Any]:
        """deploy() of files already read (app_files): sent as they are, never read again. Only
        ``always`` is said of restarting: without it the bridge's own default holds (on-failure)."""
        library = self._library_for(files, size)
        if library.get("shipped"):
            files = {**files, **library.pop("files")}
        request: dict[str, Any] = {"name": name, "entry": entry, "files": files}
        if always:
            request["restart"] = "always"
        deployed = self._ask("apps/deploy", request, timeout, upload=True)
        # The bridge starts a program as it deploys it, and answers with its status (apps.rs: its
        # state, and when it started): asked to start it again, one that had already finished ran
        # twice (the guide's own hello.py). apps/start only for an answer that doesn't say so.
        if _says_it_started(deployed):
            started = deployed
        else:
            started = self._ask("apps/start", {"name": name}, timeout)
        return {"name": name, "entry": entry, "files": len(request["files"]) - library.get("shipped_files", 0), "bytes": size,
                "library": library, "deployed": deployed, "started": started}

    def _library_for(self, files: dict[str, str], size: int) -> dict[str, Any]:
        """The library a program deployed here runs with: the robot's own (its bridge carries one,
        and says which, lamps_library), unless that is older than this one. Then this library's
        package and the websockets it runs on go with the program, in its folder, which the
        bridge's bootstrap puts on sys.path before the library it carries (apps.rs, BOOT): the
        program imports them. Not with a program that has a robot or websockets folder of its own,
        nor past the 5 MiB. {"robot": its version or None, "shipped": this version or None, "why"
        when it is older and wasn't shipped}; with "files" to send when shipped. A library of a former
        distribution (FORMER_DISTRIBUTIONS) counts as older, "robot" its name and version."""
        metadata = self.server_info.get("metadata") or {}
        former = metadata.get("library") in FORMER_DISTRIBUTIONS
        lamps = f"{metadata['library']} {metadata.get('library_version')}" if former else lamps_library(metadata, urlsplit(self.url).netloc)
        said: dict[str, Any] = {"robot": lamps, "shipped": None}
        if not former and not _older(lamps, _OWN_VERSION):
            return said
        if any(path.split("/", 1)[0] in ("pai", "websockets") for path in files):
            said["why"] = "the program has its own lamp or websockets folder"
            return said
        own = _own_library()
        more = sum(len(data) for data in own.values())
        if size + more > _MOST_APP_BYTES:
            said["why"] = f"with {DISTRIBUTION} {_OWN_VERSION} it would be over 5 MiB"
            return said
        said.update(shipped=_OWN_VERSION, shipped_files=len(own), shipped_bytes=more,
                    files={path: base64.b64encode(data).decode("ascii") for path, data in own.items()})
        return said

    def apps(self, *, timeout: float | None = 30.0) -> Any:
        """The programs on the robot: [{name, state, pid, started, restarts, last_exit}], each
        ``state`` starting, running, stopping, restarting, finished (it ended with exit 0, and
        waits for a start) or stopped."""
        return self.call("apps/list", {}, timeout=timeout)

    def logs(self, name: str, *, follow: bool = False, timeout: float | None = None) -> Listener:
        """A program's output, oldest first, a line a message: {"stream": "stdout", "stderr" or
        "bridge" (the bridge's own: started, exited, restarting), "line", "ts"} (seconds since 1970,
        by the robot's clock).

        It begins with the last 200 lines the bridge keeps (apps/logs) and ends there, like
        ``docker logs``; with ``follow`` it goes on with each new line as it comes, until closed,
        and ``timeout`` raises Timeout when none comes for that long. ServiceError when no program
        of that name is deployed.
        """
        name = _named(name)
        topic = f"apps/{name}/log"

        def items(lines: list[Any]) -> list[Item]:
            return [(topic, "json", json.dumps(line, separators=(",", ":")).encode()) for line in lines]

        if not follow:
            kept = items(self._kept_lines(name, follow))
            inbox = _Inbox((topic,), max(1, len(kept)))
            inbox.finish(kept)
            return Listener(self, inbox, timeout)
        # Following: listening first, and only then asking for what it said, so no line falls
        # between the two; a line in both comes once (put_first). A channel not there yet (a
        # program deployed a moment ago) is waited for before asking; one of no program fails at
        # once, by the bridge's own answer.
        with self._cond:
            self._check_open()
            there = topic in self._channel_of
        if not there:
            self._kept_lines(name, follow)
        inbox = self._attach((topic,), _LOG_LINES)
        try:
            kept = items(self._kept_lines(name, follow))
        except BaseException:
            self._detach(inbox)
            raise
        inbox.put_first(kept)
        return Listener(self, inbox, timeout)

    def _kept_lines(self, name: str, follow: bool) -> list[Any]:
        """The lines the bridge keeps of a program (apps/logs); none from a bridge before it, when
        following."""
        with self._cond:
            keeps = "apps/logs" in self._service_of
        if not keeps:
            if follow:
                return []
            raise UnknownService(
                "this robot's bridge keeps no lines of its programs (it has no apps/logs); "
                "logs(name, follow=True) gives each new one"
            )
        answer = self.call("apps/logs", {"name": name})
        lines = answer.get("lines") if isinstance(answer, dict) else None
        if not isinstance(lines, list):
            raise ServiceError(f"apps/logs answered no lines: {answer!r}")
        return lines

    def start_app(self, name: str, *, timeout: float | None = 30.0) -> Any:
        """Start a program deployed on the robot (apps/start): a stopped one, or one finished."""
        return self.call("apps/start", {"name": _named(name)}, timeout=timeout)

    def stop_app(self, name: str, *, timeout: float | None = 30.0) -> Any:
        """Stop a program on the robot; it stays deployed (apps/stop)."""
        return self.call("apps/stop", {"name": _named(name)}, timeout=timeout)

    def remove_app(self, name: str, *, timeout: float | None = 30.0) -> Any:
        """Stop a program on the robot and remove it, files and all (apps/remove)."""
        return self.call("apps/remove", {"name": _named(name)}, timeout=timeout)

    def close(self) -> None:
        """End the connection, after what was published has gone out. Listeners end; calls fail.
        Interrupted (Ctrl-C as it waits for what is published), it still ends the connection; and
        called again, it does what was left undone. In a process forked from the one that made it,
        it lets go of this process's copy of the socket only: nothing is sent or shut down on it,
        the connection staying that process's (Reviewer-three's P3 on #9548)."""
        if self._pid != os.getpid():
            self._let_go_here()
            return
        with self._cond:
            if self._closed_whole:
                return
            flush = not self._closing
            self._closing = True
        try:
            if flush:
                self._outbox.flush(_FLUSH)
        finally:
            self._outbox.close()
            self._close_socket()
            if threading.current_thread() is not self._reader:
                self._reader.join(_FLUSH + 3)
            self._finish(None)
            with self._cond:
                self._closed_whole = True

    def __enter__(self) -> Lamp:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __repr__(self) -> str:
        return f"<pai.Lamp {self.url} {'closed' if self.closed else 'open'}>"

    # Listening: one bridge subscription per topic, shared by everything here that listens to it.

    def _attach(
        self,
        topics: Iterable[str],
        size: int,
        *,
        must_exist: bool = True,
        appear_by: float | None = None,
        numbered: bool = False,
    ) -> _Inbox:
        """A new inbox for ``topics``, subscribed. A topic not advertised yet is waited for until
        ``appear_by`` (time.monotonic(); None: the bridge's next rescan), then UnknownTopic."""
        if size < 1:
            raise ValueError("queue_size is at least 1")
        topics = tuple(dict.fromkeys(_compat.current(t) for t in topics))
        with self._cond:
            self._check_open()
            if must_exist:
                self._appear(topics, appear_by)
            inbox = _NumberedInbox(topics, size) if numbered else _Inbox(topics, size)
            for topic in topics:
                listened = self._topics.setdefault(topic, _Topic())
                listened.inboxes.append(inbox)
                self._sync(topic)
                if listened.last is not None and self._kind(topic) == "latest":
                    # Already listened to here: the bridge sent its kept value once, to the first
                    # listener, so this one gets it now: the newest message of a topic that keeps
                    # its newest. An event topic's past messages are never replayed, nor those
                    # of a topic whose kind the bridge doesn't say.
                    inbox.offer(listened.last)
            if self._why is not None:  # its subscribe overflowed the control queue
                raise self._gone()
        return inbox

    def _appear(self, topics: tuple[str, ...], by: float | None) -> None:
        """Wait until every topic is advertised: a topic just made (a publish a moment ago, a
        program started) is found at the bridge's next rescan, every 2 s. At most until ``by``
        (None: _RESCAN_WAIT from now), then UnknownTopic. Holding self._cond."""
        if all(topic in self._channel_of for topic in topics):
            return
        self._wait(
            lambda: all(topic in self._channel_of for topic in topics),
            time.monotonic() + _RESCAN_WAIT if by is None else by,
        )
        self._check_open()
        for topic in topics:
            if topic not in self._channel_of:
                raise UnknownTopic(_unknown("topic", topic, self._channel_of, "pai.topics()"))

    def _mark(self) -> int:
        """The number the next message the reader receives will have."""
        with self._order:
            return self._received + 1

    def _wait_for_topic(self, topic: str, within: float | None) -> None:
        """Wait for ``topic`` to be advertised, ``within`` seconds (None: the bridge's rescan)."""
        with self._cond:
            self._check_open()
            self._appear((_compat.current(topic),), _deadline(within))

    def _detach(self, inbox: _Inbox) -> None:
        inbox.close()
        with self._cond:
            if self._open:
                for topic in inbox.topics:
                    self._sync(topic)

    def _sync(self, topic: str) -> None:
        """Make the bridge's subscription to ``topic`` match what listens here. Holding self._cond."""
        listened = self._topics.get(topic)
        if listened is None:
            return
        listened.inboxes = [inbox for inbox in listened.inboxes if not inbox.closed]
        channel = self._channel_of.get(topic)
        if listened.subscription is not None and (not listened.inboxes or listened.channel != channel):
            if listened.channel in self._channels:
                self._control(
                    {"op": "unsubscribe", "subscriptionIds": [listened.subscription]},
                    "unsubscribe",
                    listened.subscription,
                )
            else:  # an unadvertised channel took its subscriptions with it; one still queued stays
                self._outbox.take_back("subscribe", listened.subscription)
            del self._subscribed[listened.subscription]
            listened.subscription = listened.channel = None
            listened.last = None
        if listened.inboxes and channel is not None and listened.subscription is None:
            listened.subscription = next(self._next_subscription)
            listened.channel = channel
            self._subscribed[listened.subscription] = topic
            self._control(
                {"op": "subscribe", "subscriptions": [{"id": listened.subscription, "channelId": channel}]},
                "subscribe",
                listened.subscription,
            )
        if not listened.inboxes:
            del self._topics[topic]

    # Sending: every frame goes through one queue to the writer thread, in order.

    def _control(self, message: dict[str, Any], kind: str, key: int) -> None:
        """Queue a subscribe, unsubscribe or advertise, never waiting: the reader makes these too.
        Holding self._cond. With the control queue full, the connection ends (see _overflow)."""
        if not self._outbox.put_control(kind, key, json.dumps(message, separators=(",", ":"))):
            self._overflow()

    def _overflow(self) -> None:
        """The control queue is full, so the writer has stalled: end the connection, saying why,
        rather than drop a change or make the reader wait. Holding self._cond."""
        if self._why is not None or not self._open:
            return
        self._why = NotConnected(
            f"the connection to {self.url} fell behind: {_CONTROLS} subscription changes waited to "
            "be sent, so it was closed"
        )
        self._outbox.close()
        threading.Thread(target=self._abort, name="lamp abort", daemon=True).start()

    def _abort(self) -> None:
        self._finish(self._why)
        self._close_socket()

    def _close_socket(self) -> None:
        """Close the WebSocket, and always return: its closing handshake waits for the writer,
        which a robot that stopped reading (Wi-Fi gone) can leave stuck in sendall for ever; past
        a few seconds the socket itself is shut, which ends that send, and the reader."""

        def handshake() -> None:
            try:
                self._ws.close()
            except Exception:  # already gone: nothing to close
                pass

        closing = threading.Thread(target=handshake, name="lamp close", daemon=True)
        closing.start()
        closing.join(_FLUSH + 1)
        if closing.is_alive():
            for end in (lambda raw: raw.shutdown(socket.SHUT_RDWR), lambda raw: raw.close()):
                try:
                    end(self._ws.socket)
                except OSError:
                    pass
            closing.join(1)

    def _write(self) -> None:
        while True:
            taken = self._outbox.next()
            if taken is None:
                return
            frame, number, marks = taken
            if marks is not None:
                marks.writing()
            try:
                self._ws.send(frame)
            except ConnectionClosedOK:
                self._lost(NotConnected(f"the robot's bridge at {self.url} closed the connection"))
                return
            except ConnectionClosed as e:
                self._lost(NotConnected(f"the connection to {self.url} was lost ({e})"))
                return
            except Exception as e:
                self._lost(NotConnected(f"the connection to {self.url} failed as a message went out: {e}"))
                return
            if marks is not None:
                marks.written()
            self._outbox.sent(number)

    def _lost(self, why: NotConnected) -> None:
        """A frame couldn't go out, so this connection can carry nothing more: end it, saying why,
        and nothing still queued goes. Not holding self._cond."""
        with self._cond:
            if self._open and not self._closing and self._why is None:
                self._why = why
        self._outbox.close()  # before the end: what waits for its frame sees why at once
        self._abort()

    # Reading: the reader thread handles each message the bridge sends.

    def _read(self) -> None:
        why: NotConnected | None = None
        try:
            while True:
                data = self._ws.recv()
                with self._order:  # numbered as it is received, before anything else is done with it
                    self._received += 1
                    number = self._received
                try:
                    if isinstance(data, str):
                        self._on_text(data)
                    else:
                        self._on_binary(data, number)
                except Exception:  # one bad message must not end the session
                    log.exception("pai: could not read a message from the robot")
        except ConnectionClosedOK:
            why = NotConnected(f"the robot's bridge at {self.url} closed the connection")
        except ConnectionClosed as e:
            why = NotConnected(f"the connection to {self.url} was lost ({e})")
        except Exception as e:
            why = NotConnected(f"the connection to {self.url} failed: {e}")
        self._finish(None if self._closing else why)

    def _on_text(self, text: str) -> None:
        message = json.loads(text)
        if not isinstance(message, dict):
            log.warning("pai: the robot sent text that is not a JSON object")
            return
        handle = self._ops.get(message.get("op"))
        if handle is None:  # parameters, the connection graph, and ops newer than this client
            log.debug("pai: ignoring %r from the robot", message.get("op"))
            return
        handle(message)

    def _on_binary(self, data: bytes, number: int = 0) -> None:
        if not data:
            return
        if data[0] == wire.MESSAGE_DATA:
            subscription, _, payload = wire.message_data(data)
            self._deliver(subscription, payload, number)
        elif data[0] == wire.SERVICE_CALL_RESPONSE:
            self._on_service_call_response(data)
        elif data[0] == wire.TIME:
            wire.server_time(data)  # a server clock: this library keeps none
        else:  # a fetched asset's answer, or an opcode newer than this client
            log.debug("pai: ignoring binary opcode %d from the robot", data[0])

    def _on_server_info(self, message: dict[str, Any]) -> None:
        with self._cond:
            self._info = message
            self._cond.notify_all()

    def _on_status(self, message: dict[str, Any]) -> None:
        level = _LEVELS.get(message.get("level"), logging.WARNING)  # type: ignore[arg-type]
        text = str(message.get("message", ""))
        log.log(level, "the robot says: %s", text)
        with self._cond:
            self._said.append((time.monotonic(), level, text))
            self._cond.notify_all()

    def _said_since(self, since: float, level: int = logging.WARNING) -> list[str]:
        """What the bridge's statuses of ``level`` or worse said since ``since`` (time.monotonic)."""
        with self._cond:
            return [text for at, said_level, text in self._said if at >= since and said_level >= level]

    def _on_remove_status(self, message: dict[str, Any]) -> None:
        log.debug("pai: the robot took back statuses %s", message.get("statusIds"))

    def _on_advertise(self, message: dict[str, Any]) -> None:
        with self._cond:
            touched: set[str] = set()
            for channel in message.get("channels") or []:
                try:
                    channel_id, topic = int(channel["id"]), str(channel["topic"])
                except (KeyError, TypeError, ValueError):
                    log.warning("pai: ignoring a channel without an id and a topic: %r", channel)
                    continue
                raw_type = str(channel.get("schemaName") or "json")
                channel = dict(channel, wire_topic=topic, wire_schema=raw_type, schemaName=_compat.schema(raw_type))
                topic = _compat.current(topic)
                before = self._channels.get(channel_id)
                if before is not None and before["topic"] != topic:
                    touched.add(self._forget_channel(channel_id))
                self._channels[channel_id] = dict(channel, id=channel_id, topic=topic)
                self._channel_of[topic] = channel_id
                touched.add(topic)
            self._advertised = True
            for topic in touched:
                self._sync(topic)
            self._cond.notify_all()

    def _on_unadvertise(self, message: dict[str, Any]) -> None:
        with self._cond:
            touched = {
                self._forget_channel(channel_id)
                for channel_id in message.get("channelIds") or []
                if channel_id in self._channels
            }
            for topic in touched:
                self._sync(topic)
            self._cond.notify_all()

    def _kind(self, topic: str) -> str:
        """The bus kind the bridge says a topic's channel is (``lamp_kind``): ``latest`` (it keeps
        its newest value), ``event``, or ``unknown`` when not said. Holding self._cond."""
        channel = self._channels.get(self._channel_of.get(topic, -1))
        kind = channel.get("lamp_kind") if channel is not None else None
        return kind if kind in ("latest", "event") else "unknown"

    def _forget_channel(self, channel_id: int) -> str:
        """Drop a channel; another of its topic, if any, takes its place. Holding self._cond."""
        topic = self._channels.pop(channel_id)["topic"]
        if self._channel_of.get(topic) == channel_id:
            others = [other for other, channel in self._channels.items() if channel["topic"] == topic]
            if others:
                self._channel_of[topic] = max(others)
            else:
                del self._channel_of[topic]
        return topic

    def _on_advertise_services(self, message: dict[str, Any]) -> None:
        with self._cond:
            for service in message.get("services") or []:
                try:
                    service_id, name = int(service["id"]), str(service["name"])
                except (KeyError, TypeError, ValueError):
                    log.warning("pai: ignoring a service without an id and a name: %r", service)
                    continue
                name = _compat.current(name)
                before = self._services.get(service_id)
                if before is not None and self._service_of.get(before["name"]) == service_id:
                    del self._service_of[before["name"]]
                self._services[service_id] = dict(service, id=service_id, name=name)
                self._service_of[name] = service_id
            self._services_advertised = True
            self._cond.notify_all()

    def _on_unadvertise_services(self, message: dict[str, Any]) -> None:
        gone: list[_Call] = []
        with self._cond:
            for service_id in message.get("serviceIds") or []:
                service = self._services.pop(service_id, None)
                if service is None:
                    continue
                if self._service_of.get(service["name"]) == service_id:
                    del self._service_of[service["name"]]
                for call_id, pending in list(self._calls.items()):
                    if pending.service_id == service_id:
                        gone.append(self._calls.pop(call_id))
            self._cond.notify_all()
        for pending in gone:  # no answer will come
            pending.fail(ServiceError(f"{pending.service} went away before it answered"))

    def _on_service_call_failure(self, message: dict[str, Any]) -> None:
        with self._cond:
            pending = self._calls.pop(message.get("callId"), None)  # type: ignore[arg-type]
        if pending is not None:
            pending.fail(ServiceError(f"{pending.service} failed: {message.get('message') or 'no reason given'}"))

    def _on_service_call_response(self, data: bytes) -> None:
        _, call_id, encoding, payload = wire.service_call_response(data)
        with self._cond:
            pending = self._calls.pop(call_id, None)
        if pending is None:
            return  # answered after its caller gave up
        if encoding != "json":
            pending.answer(payload)
            return
        try:
            pending.answer(json.loads(payload) if payload else {})
        except ValueError as e:
            pending.fail(ServiceError(f"{pending.service} answered with something that is not JSON: {e}"))

    def _deliver(self, subscription: int, payload: bytes, number: int = 0) -> None:
        with self._cond:
            topic = self._subscribed.get(subscription)
            listened = self._topics.get(topic) if topic is not None else None
            if listened is None:
                return  # a late message of a subscription already ended
            encoding = str(self._channels.get(listened.channel, {}).get("encoding", "json"))  # type: ignore[arg-type]
            item: Item = (topic, encoding, payload)  # type: ignore[assignment]
            listened.last = item
            if any(inbox.closed for inbox in listened.inboxes):  # one was dropped without close()
                self._sync(topic)  # type: ignore[arg-type]
            inboxes = list(listened.inboxes)
        for inbox in inboxes:
            inbox.offer(item, number)

    # Ending.

    def _finish(self, why: NotConnected | None) -> None:
        with self._cond:
            if not self._open:
                return
            self._open = False
            self._why = why
            listened, self._topics = list(self._topics.values()), {}
            self._subscribed.clear()
            calls, self._calls = list(self._calls.values()), {}
            self._cond.notify_all()
        self._outbox.close()
        for each in listened:
            for inbox in each.inboxes:
                inbox.end(why)
        for pending in calls:
            pending.fail(why or NotConnected(f"the connection to {self.url} was closed"))
        if why is not None:
            log.warning("pai: %s", why)

    def _here(self) -> None:
        """NotConnected, saying why, in a process forked from the one that made this connection:
        it is that process's. Asked before anything of it is touched (_this_process_only)."""
        if self._pid != os.getpid():
            raise _not_here(f"this connection to {self.url}", self._pid)

    def _let_go_here(self) -> None:
        """In a process forked from the one that made this connection, close this process's copy of
        its socket's descriptor, and nothing else: no close frame, no shutdown, no lock of it taken;
        the other process's descriptor, and so the connection, stay open."""
        sock = getattr(getattr(self, "_ws", None), "socket", None)
        if sock is not None:
            try:
                sock.close()
            except OSError:
                pass

    def _check_open(self) -> None:
        if not self._open or self._closing:
            raise self._gone()

    def _gone(self) -> NotConnected:
        if self._why is not None:
            return _fresh(self._why)
        return NotConnected(f"the connection to {self.url} is closed")

    def _offers(self, capability: str) -> bool:
        return capability in ((self._info or {}).get("capabilities") or [])

    def _require(self, capability: str, missing: str) -> None:
        if not self._offers(capability):
            raise LampError(f"this robot's bridge {missing} (no {capability} capability)")
        encodings = (self._info or {}).get("supportedEncodings")
        if encodings is not None and "json" not in encodings:
            raise LampError(f"this robot's bridge takes {', '.join(map(str, encodings))}; this library speaks JSON")

    def _wait(self, ready: Callable[[], bool], deadline: float | None) -> bool:
        """Wait, holding self._cond, until ready(), the connection ends, or the deadline."""
        while not ready() and self._open:
            left = _left(deadline)
            if left is not None and left <= 0:
                break
            self._cond.wait(_SLICE if left is None else min(left, _SLICE))
        return ready()


@_this_process_only
class Listener:
    """The messages of one topic, oldest first: iterate it, and close it (or leave its ``with``)."""

    _ITS_OWN = ("close",)

    def _here(self) -> None:
        self._lamp._here()

    def __init__(self, lamp: Lamp, inbox: _Inbox, timeout: float | None, until: float | None = None) -> None:
        self.topic = inbox.topics[0]
        self._lamp = lamp
        self._inbox = inbox
        self._timeout = timeout  # no message for this long: Timeout
        self._until = until  # past this (time.monotonic): the listening ends

    @property
    def dropped(self) -> int:
        """How many messages were dropped unread because more than queue_size waited."""
        return self._inbox.dropped

    def __iter__(self) -> Listener:
        return self

    def __next__(self) -> Any:
        while True:
            wait, ends = self._timeout, False
            if self._until is not None:
                left = self._until - time.monotonic()
                if left <= 0:
                    self.close()
                    raise StopIteration
                if wait is None or left <= wait:
                    wait, ends = left, True
            try:
                item = self._inbox.take(wait)
            except Timeout:
                if not ends:
                    raise
                self.close()  # its seconds are over, in silence
                raise StopIteration from None
            if item is None:
                raise StopIteration
            try:
                return _decode(item)
            except LampError as e:
                log.warning("pai: %s", e)

    def close(self) -> None:
        """Stop listening: the bridge stops sending once nothing here listens to the topic. In a
        process forked from the one that listens, nothing: the listening is that process's."""
        if self._lamp._pid != os.getpid():
            return
        self._lamp._detach(self._inbox)

    def __enter__(self) -> Listener:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __del__(self) -> None:
        # Dropped without close(), as a for loop's break does: let go without a lock, here in
        # whatever thread collects it; the reader ends the subscription at the topic's next message.
        inbox = getattr(self, "_inbox", None)
        if inbox is not None:
            inbox.closed = True


@_this_process_only
class Subscription:
    """A function called with each message of one topic, on a thread of its own. close() stops it."""

    _ITS_OWN = ("close",)

    def _here(self) -> None:
        self._lamp._here()

    def __init__(self, lamp: Lamp, topic: str, inbox: _Inbox, fn: Callable[..., Any]) -> None:
        self.topic = topic
        self._lamp = lamp
        self._inbox = inbox
        self._fn = fn
        self._thread = threading.Thread(target=self._run, name=f"lamp {topic}", daemon=True)
        self._thread.start()

    @property
    def dropped(self) -> int:
        """How many messages were dropped uncalled because more than queue_size waited."""
        return self._inbox.dropped

    def close(self) -> None:
        """Stop: no new call starts once it returns, except one already taken from the queue. In a
        process forked from the one it calls in, nothing: its thread is that process's."""
        if self._lamp._pid != os.getpid():
            return
        self._lamp._detach(self._inbox)

    def __enter__(self) -> Subscription:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def _run(self) -> None:
        while True:
            try:
                item = self._inbox.take(None)
            except LampError:
                return  # the connection ended; the robot logged why
            if item is None:
                return
            try:
                message = _decode(item)
            except LampError as e:
                log.warning("pai: %s", e)
                continue
            try:
                self._fn(message)
            except Exception:
                log.exception("pai: the function subscribed to %s raised", self.topic)


class _Topic:
    """A topic something here listens to, and the bridge's subscription that feeds it."""

    __slots__ = ("inboxes", "subscription", "channel", "last")

    def __init__(self) -> None:
        self.inboxes: list[_Inbox] = []
        self.subscription: int | None = None
        self.channel: int | None = None
        self.last: Item | None = None  # the newest message, while subscribed


class _Inbox:
    """Messages waiting for one reader: the newest ``size``, oldest first."""

    def __init__(self, topics: tuple[str, ...], size: int) -> None:
        self.topics = topics
        self.closed = False  # its reader let it go (Listener.__del__ sets it without the lock)
        self.dropped = 0
        self._size = size
        self._items: collections.deque[Item] = collections.deque()
        self._cond = threading.Condition(threading.Lock())
        self._ended = False
        self._why: LampError | None = None
        self._overlap: set[str | None] = set()  # kept lines whose own copy may still come (put_first)
        self._newest_kept: float | None = None

    def offer(self, item: Item, number: int | None = None) -> None:
        with self._cond:
            if self.closed or self._ended:
                return
            if self._overlap and self._overlapped(item):
                return
            if len(self._items) >= self._size:
                self._items.popleft()
                self.dropped += 1
                if self.dropped == 1 and self._size > 1:  # queue_size=1 asks for the newest only
                    log.warning(
                        "pai: %s comes faster than it is read; the oldest messages are dropped "
                        "(queue_size=%d)",
                        " and ".join(self.topics),
                        self._size,
                    )
            self._items.append(item)
            self._cond.notify()

    def take(self, timeout: float | None) -> Item | None:
        """The oldest message; None once closed here or by Lamp.close(); raises when the connection
        was lost, after the messages that came before it, and Timeout after ``timeout`` seconds."""
        deadline = None if timeout is None else time.monotonic() + timeout
        with self._cond:
            while True:
                if self.closed:
                    return None
                if self._items:
                    return self._items.popleft()
                if self._ended:
                    if self._why is not None:
                        raise _fresh(self._why)
                    return None
                left = _left(deadline)
                if left is not None and left <= 0:
                    raise Timeout(f"no message on {' or '.join(self.topics)} within {timeout:g} s")
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))

    def end(self, why: LampError | None) -> None:
        with self._cond:
            self._ended = True
            self._why = why
            if why is None:  # closed here: stop at once
                self._items.clear()
            self._cond.notify_all()

    def finish(self, items: list[Item]) -> None:
        """These messages, and then the end: an inbox of what was, with nothing to come."""
        with self._cond:
            self._items.extend(items)
            self._ended = True
            self._cond.notify_all()

    def put_first(self, items: list[Item]) -> None:
        """Put ``items``, what was kept, before every message waiting, and give each message that
        is among them once: one waiting is left out now, and one still on its way (the bridge
        keeps a line, then sends it) is left out as it comes. A message newer than the newest kept
        one (by its "ts") ends that overlap, so it holds 200 at most, no longer than the lines in
        flight."""
        given = {_canonical(payload): _stamp(payload) for _, _, payload in items}
        with self._cond:
            if self.closed or self._ended:
                return
            here = [(item, _canonical(item[2])) for item in self._items]
            self._items = collections.deque([*items, *(item for item, said in here if said not in given)])
            self._overlap = set(given) - {said for _, said in here}
            self._newest_kept = max((stamp for stamp in given.values() if stamp is not None), default=None)
            self._cond.notify_all()

    def _overlapped(self, item: Item) -> bool:
        """Whether ``item`` is a kept line's own copy, come late. Holding self._cond."""
        said = _canonical(item[2])
        if said in self._overlap:
            self._overlap.discard(said)
            return True
        stamp = _stamp(item[2])
        if stamp is None or self._newest_kept is None or stamp > self._newest_kept:
            self._overlap.clear()  # past what was kept: no copy of it is still to come
        return False

    def close(self) -> None:
        with self._cond:
            self.closed = True
            self._items.clear()
            self._cond.notify_all()


class _NumberedInbox(_Inbox):
    """An inbox that keeps each message with the number the reader gave it as it was received
    (Lamp._received), one dropped for room too, so a wait can tell what was received before a
    moment (Lamp._mark()) from what was received after it."""

    def __init__(self, topics: tuple[str, ...], size: int) -> None:
        super().__init__(topics, size)
        self.newest_dropped = -1  # the number of the newest one dropped for room

    def offer(self, item: Item, number: int | None = None) -> None:
        with self._cond:
            if self.closed or self._ended:
                return
            if len(self._items) >= self._size:
                dropped, _ = self._items.popleft()  # type: ignore[misc]
                self.newest_dropped = max(self.newest_dropped, dropped)
                self.dropped += 1
            # One with no number (a kept value given again) was received before now: the oldest.
            self._items.append((0 if number is None else number, item))  # type: ignore[arg-type]
            self._cond.notify()

    def take_numbered(self, timeout: float | None) -> tuple[int, Item, int] | None:
        """The oldest message, its number, and the newest number lost for room by then, all
        taken under one lock (a loss between a check and a take can't pass unseen); None once
        closed, raising as take() raises."""
        deadline = None if timeout is None else time.monotonic() + timeout
        with self._cond:
            while True:
                if self.closed:
                    return None
                if self._items:
                    number, item = self._items.popleft()  # type: ignore[misc]
                    return number, item, self.newest_dropped
                if self._ended:
                    if self._why is not None:
                        raise _fresh(self._why)
                    return None
                left = _left(deadline)
                if left is not None and left <= 0:
                    raise Timeout(f"no message on {' or '.join(self.topics)} within {timeout:g} s")
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))

    def lost_since(self, number: int) -> bool:
        """Whether a message numbered ``number`` or later was lost for room."""
        with self._cond:
            return self.newest_dropped >= number


class _SendMarks:
    """Where a request's writing falls among what the reader receives, marked on the writer's
    thread: ``before`` just before the request is written, ``after`` just after, each the number
    the next message received will have."""

    def __init__(self, lamp: Lamp) -> None:
        self._lamp = lamp
        self.before = self.after = 0
        self.done = threading.Event()

    def writing(self) -> None:
        self.before = self._lamp._mark()

    def written(self) -> None:
        self.after = self._lamp._mark()
        self.done.set()


class _Outbox:
    """Frames for the writer thread, sent in the order they were put, under two bounds: at most
    ``room`` data frames (publish, call) and at most ``controls`` control frames (subscribe,
    unsubscribe, advertise) wait. A subscribe still waiting is taken back by its unsubscribe, so a
    listen-and-close loop doesn't grow the queue while the writer stalls."""

    def __init__(self, room: int, controls: int) -> None:
        # (kind, key, frame, number, marks): kind is None for a data frame, else the control's op
        # and its id; every frame is numbered as it is queued, and they go out in that order; a
        # data frame's marks are taken just before and just after it is written.
        self._frames: collections.deque[tuple[str | None, int, str | bytes, int, _SendMarks | None]] = collections.deque()
        self._room = room
        self._controls_room = controls
        self._data = 0
        self._controls = 0
        self._cond = threading.Condition(threading.Lock())
        self._closed = False
        self._sending = False
        self._sending_number = 0  # the frame being written, while one is
        self._lost_from: int | None = None  # once closed: the first frame that never went out
        self._queued = 0  # the number of the newest frame queued, gone out or not
        self._numbers = itertools.count(1)
        self._went_out = 0  # the number of the last frame handed whole to the network

    def put_data(self, frame: bytes, deadline: float | None, marks: _SendMarks | None = None) -> int | None:
        """Queue a data frame, waiting for room until ``deadline`` (None: for ever). Its number
        once queued (wait_sent() waits for it), 0 once closed, None when the deadline came first.
        The deadline is checked under the lock just before the frame goes in, room or not: a frame
        whose budget is spent (already, while it waited for the lock, or while it was made) is
        never queued."""
        with self._cond:
            while True:
                if self._closed:
                    return 0
                left = _left(deadline)
                if left is not None and left <= 0:
                    return None
                if self._data < self._room:
                    break
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))
            number = self._queued = next(self._numbers)
            self._frames.append((None, 0, frame, number, marks))
            self._data += 1
            self._cond.notify_all()
            return number

    def put_control(self, kind: str, key: int, frame: str) -> bool:
        """Queue a control frame, never waiting. False when the control queue is full."""
        with self._cond:
            if self._closed:
                return True  # the connection is ending: nothing more goes out
            if kind == "unsubscribe" and self._take_back("subscribe", key):
                return True  # the bridge never heard of it: neither goes
            if self._controls >= self._controls_room:
                return False
            self._queued = next(self._numbers)
            self._frames.append((kind, key, frame, self._queued, None))
            self._controls += 1
            self._cond.notify_all()
            return True

    def withdraw(self, number: int) -> bool:
        """Take the data frame ``number`` out of the queue if it still waits there: True when it
        did, so it is never sent; False once it is being written, or was."""
        with self._cond:
            for index, (kind, _, _, queued, _) in enumerate(self._frames):
                if kind is None and queued == number:
                    del self._frames[index]
                    self._data -= 1
                    self._cond.notify_all()
                    return True
            return False

    def take_back(self, kind: str, key: int) -> bool:
        """Remove a control frame still waiting; True if it was."""
        with self._cond:
            return self._take_back(kind, key)

    def _take_back(self, kind: str, key: int) -> bool:
        for index, (queued, queued_key, *_) in enumerate(self._frames):
            if queued == kind and queued_key == key:
                del self._frames[index]
                self._controls -= 1
                self._cond.notify_all()
                return True
        return False

    def next(self) -> tuple[str | bytes, int, _SendMarks | None] | None:
        """The next frame to send, its number, and its marks; None once closed."""
        with self._cond:
            while not self._frames and not self._closed:
                self._cond.wait()
            if self._closed:
                return None
            self._sending = True
            kind, _, frame, number, marks = self._frames.popleft()
            self._sending_number = number
            if kind is None:
                self._data -= 1
            else:
                self._controls -= 1
            self._cond.notify_all()
            return frame, number, marks

    def sent(self, number: int) -> None:
        """The frame ``number`` went out whole."""
        with self._cond:
            self._sending = False
            self._went_out = number
            self._cond.notify_all()

    def newest(self) -> int:
        """The number of the newest frame queued so far, gone out or not; 0 for none: what a flush
        waits to see settled. Never what is left in the queue, which a connection ending empties
        (Reviewer-three's P2 on #9506 at 3a32103ada: a flush that looked just after the peer
        went found nothing queued and said all had gone out): wait_settled says then whether
        any of it was lost."""
        with self._cond:
            return self._queued

    def wait_settled(self, number: int, deadline: float | None) -> bool | None:
        """Wait until every frame up to ``number`` is settled: gone out whole, or taken back, as a
        call given up is and a subscribe with its unsubscribe (Reviewer-three's P2 on #9506 at
        27b9bbe718: flush waited for ever on a frame taken back). True; False once closed with
        one of them never gone out; None at the deadline."""
        with self._cond:
            while True:
                if self._closed:
                    return self._lost_from is None or self._lost_from > number
                if not (self._sending and self._sending_number <= number) and not any(
                    frame[3] <= number for frame in self._frames
                ):
                    return True
                left = _left(deadline)
                if left is not None and left <= 0:
                    return None
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))

    def wait_sent(self, number: int, deadline: float | None) -> bool | None:
        """Wait until the frame ``number`` has gone out whole: True; False when the queue closed
        first (the connection ended, or a frame failed to go out); None at the deadline."""
        with self._cond:
            while self._went_out < number:
                if self._closed:
                    return False
                left = _left(deadline)
                if left is not None and left <= 0:
                    return None
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))
            return True

    def flush(self, timeout: float) -> None:
        """Wait until every queued frame was handed to the socket, or ``timeout``."""
        deadline = time.monotonic() + timeout
        with self._cond:
            while (self._frames or self._sending) and not self._closed:
                left = deadline - time.monotonic()
                if left <= 0:
                    return
                self._cond.wait(min(left, _SLICE))

    def close(self) -> None:
        with self._cond:
            if not self._closed:
                unsent = [frame[3] for frame in self._frames] + ([self._sending_number] if self._sending else [])
                self._lost_from = min(unsent) if unsent else None
            self._closed = True
            self._frames.clear()
            self._data = self._controls = 0
            self._cond.notify_all()


class _Call:
    """A service call waiting for its answer. Only the one who takes it out of Lamp._calls ends it."""

    def __init__(self, service: str, service_id: int) -> None:
        self.service = service
        self.service_id = service_id
        self._done = threading.Event()
        self._answer: Any = None
        self._error: LampError | None = None

    def answer(self, value: Any) -> None:
        self._answer = value
        self._done.set()

    def fail(self, error: LampError) -> None:
        self._error = error
        self._done.set()

    def wait_until(self, deadline: float | None) -> bool:
        """Wait for the answer until ``deadline`` (None: for ever); False if it didn't come."""
        while not self._done.is_set():
            left = _left(deadline)
            if left is not None and left <= 0:
                return False
            self._done.wait(_SLICE if left is None else min(left, _SLICE))
        return True

    def outcome(self) -> Any:
        if self._error is not None:
            raise _fresh(self._error)
        return self._answer


# What a topic a robot's bridge advertises may be named: its bus's (topic_problem) and its own,
# apps/<a program's name>/log among them (a-z, 0-9 and -, a digit first too).
_ANY_TOPIC = re.compile(r"[a-z0-9_-]+(/[a-z0-9_-]+)*")


def _same_light(said: Any, asked: dict[str, Any]) -> bool:
    """Whether the light a ring's receipt names (pai_msgs Light: on, colour, level) is the one
    asked for, a pattern included: one it names that wasn't asked for is another light."""
    if not isinstance(said, dict):
        return False
    return all(said.get(key) == asked.get(key) for key in ("on", "colour", "level", "pattern"))


def _claim_name(base: str, number: int, run: str | None = None) -> str:
    """A light's claim on the ring: ``base`` (its owner, or skill:NAME), this run's nonce (``run``,
    else this process's) and the light's number, as skill:red#3fa9c1-2, within the body's Source
    bounds (crates/body moves.rs: 1 to 64 bytes, no control characters): the base cut at a
    character's edge to leave room."""
    tail = f"#{_this_process().run if run is None else run}-{number}"
    room = _MOST_SOURCE_BYTES - len(tail.encode())
    return base.encode()[:room].decode("utf-8", "ignore") + tail


def _listed(names: Sequence[str]) -> str:
    """Names as a person lists them: "a", "a and b", "a, b and c"."""
    return names[0] if len(names) == 1 else f"{', '.join(names[:-1])} and {names[-1]}"


def _check_topic(name: Any) -> None:
    """Refuse at once a name no topic on a robot can have, which would be waited for in vain: one
    with a space or a capital, or not a name (the RC1 developer's run: listen("Bad Topic"))."""
    if not isinstance(name, str):
        raise TypeError(f"a topic is a name such as 'room/presence', not {type(name).__name__}")
    if not _ANY_TOPIC.fullmatch(name):
        raise ValueError(
            f"no topic can be named {name!r}: a topic's name is words of a-z, 0-9, _ and -, joined by /, "
            "such as 'room/presence'"
        )


def topic_problem(name: Any) -> str | None:
    """Why ``name`` can't be a bus topic, in the bus's own words, or None when it can."""
    if not isinstance(name, str):
        return f"a topic is a name such as 'my/topic', not {type(name).__name__}"
    if len(name.encode()) <= _MOST_TOPIC_BYTES and all(
        _TOKEN.fullmatch(part) and part not in _FOLDER_NAMES for part in name.split("/")
    ):
        return None
    shown = name[:48] + ("..." if len(name) > 48 else "")
    return f"topic {json.dumps(shown)} is not a topic: {_TOPIC_RULE}"


def app_files(path: str | os.PathLike[str], entry: str | None = None) -> tuple[dict[str, str], str, int]:
    """A program's files as the bridge takes them ({path in its folder: base64}), its entry, and its
    size: a file alone, or a folder's plain files, but hidden ones, __pycache__, .pyc and links.

    Each file is read once, into what is sent, and the 5 MiB holds on the bytes read: a file that
    grows as it is read is never sent past it, and the size said is what is sent."""
    root = Path(path)
    found: dict[str, Path] = {}
    if root.is_file():
        found[root.name] = root
        entry = entry or root.name
    elif root.is_dir():
        for folder, folders, names in os.walk(root):  # never into a linked folder
            folders[:] = sorted(each for each in folders if not each.startswith(".") and each != "__pycache__")
            for each in sorted(names):
                file = Path(folder, each)
                if each.startswith(".") or each.endswith(".pyc") or file.is_symlink() or not file.is_file():
                    continue
                found[file.relative_to(root).as_posix()] = file
        entry = entry or "main.py"
    else:
        raise FileNotFoundError(f"no file or folder {str(path)!r}")
    if entry not in found:
        if "app.json" in found and any(each.startswith("src/") for each in found):
            raise ValueError(
                f"{str(path)!r} is an app's folder (app.json and src/), and deploy takes programs. "
                f"The simulator (pai sim) runs no apps. An app goes on your robot with the SDK's command: lamp app push {path}; "
                "to try it with no robot, run it against lampos.testing.FakeLamp (the apps guide)"
            )
        raise ValueError(f"{entry!r} isn't among the program's files: say which to run (entry=, or pai deploy --entry)")
    files: dict[str, str] = {}
    size = 0
    for each, file in found.items():
        data = _read_plain(file, _MOST_APP_BYTES - size, follow=file is root)
        if data is None:  # since it was found, a link or a pipe took its place: never sent
            continue
        size += len(data)
        files[each] = base64.b64encode(data).decode("ascii")
    if entry not in files:
        raise ValueError(f"{entry!r} is no longer a plain file: say which to run (entry=, or pai deploy --entry)")
    return files, entry, size


def lamps_library(metadata: Mapping[str, Any], at: str) -> str | None:
    """The library version a robot's bridge carries for the programs it runs: as its serverInfo's
    metadata says it (``library_version``, with ``library`` its distribution, as the bridge's
    version.rs gives them; an earlier draft's ``lamp_library`` after), or as the wheel it serves at
    http://<at>/pip/ is named (a bridge from before it said its version); None when it says none
    of these (pai sim, a fake)."""
    named, said = metadata.get("library"), metadata.get("library_version")
    if isinstance(said, str) and said and named in (None, DISTRIBUTION):
        return said
    said = metadata.get("lamp_library")
    if isinstance(said, str) and said:
        return said
    import urllib.request

    try:  # never through a proxy: the robot is on this network
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(f"http://{at}/pip/", timeout=3) as page:
            text = page.read(65536).decode("utf-8", "replace")
    except Exception:  # no such page, an older bridge: it says nothing
        return None
    wheel = re.search(rf"{DISTRIBUTION.replace('-', '_')}-(\d+(?:\.\d+)*(?:rc\d+)?(?:\.dev\d+)?)-py3-none-any\.whl", text)
    return wheel.group(1) if wheel else None


# This library's distributions before the rename: a bridge carrying one gives its programs `lamp`
# and no `pai`, whatever its version (build 21233's says lampos-kit 0.1.110), so this one goes along.
FORMER_DISTRIBUTIONS = ("lampos-kit", "lampos", "physical-ai")


def _older(version: str | None, than: str) -> bool:
    """Whether ``version`` (as 0.1.23, 0.1.113rc8 or 0.1.113rc9.dev0) is older than ``than``, in
    PEP 440's order (a development build comes before its version); False when either isn't one."""
    def parts(text: str | None) -> tuple[int, ...] | None:
        match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)(?:rc(\d+))?(?:\.dev(\d+))?", text or "") if isinstance(text, str) else None
        if not match:
            return None
        major, minor, patch, rc, dev = match.groups()
        stage = (0, int(rc)) if rc else ((-1, 0) if dev else (1, 0))
        return int(major), int(minor), int(patch), *stage, int(dev is None), int(dev or 0)

    mine, theirs = parts(than), parts(version)
    return mine is not None and theirs is not None and theirs < mine


def _own_library() -> dict[str, bytes]:
    """This library's package and the websockets it runs on, as files in a program's folder
    ({pai/…, websockets/…: bytes}): their Python files and py.typed, never compiled ones (the robot
    is another machine), nor caches."""
    import websockets

    found: dict[str, bytes] = {}
    for package in (Path(__file__).resolve().parent, Path(websockets.__file__).resolve().parent):
        for file in sorted(package.rglob("*")):
            if "__pycache__" in file.parts or not file.is_file() or not (file.suffix == ".py" or file.name == "py.typed"):
                continue
            found[f"{package.name}/{file.relative_to(package).as_posix()}"] = file.read_bytes()
    return found


def _read_plain(file: Path, room: int, *, follow: bool) -> bytes | None:
    """A plain file's bytes, read once, at most ``room`` of them: ValueError past that. None for
    what isn't a plain file now: a pipe, a folder, or a link (unless ``follow``, for the one file a
    program names itself). Opened without waiting for a writer, then checked by what was opened."""
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NONBLOCK", 0)
    if not follow:
        flags |= getattr(os, "O_NOFOLLOW", 0)
    try:
        descriptor = os.open(file, flags)
    except OSError as error:
        if error.errno == errno.ELOOP:  # a link, opened without following it
            return None
        raise
    with open(descriptor, "rb") as opened:
        if not stat.S_ISREG(os.fstat(opened.fileno()).st_mode):
            return None
        data = opened.read(room + 1)
    if len(data) > room:
        raise ValueError(f"the program is over 5 MiB ({_MOST_APP_BYTES:,} bytes): 5 MiB at most")
    return data


def _named(name: Any) -> Any:
    """A program's name as a person types it: ``build_light`` and ``Build-Light`` are the
    ``build-light`` that pai deploy made of build_light.py (the same rule as app_name)."""
    if not isinstance(name, str):
        return name
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-") or name


def app_name(path: str | os.PathLike[str]) -> str:
    """A program's name from its file or folder: lower case, with - for what isn't a-z or 0-9."""
    place = Path(path)
    base = place.stem if place.is_file() else place.resolve().name
    name = re.sub(r"[^a-z0-9]+", "-", base.lower()).strip("-")[:32].strip("-")
    if not name:
        raise ValueError("give the program a name (name=, or pai deploy --name)")
    return name


def _gesture_or_move(request: dict[str, Any]) -> str | None:
    """The gesture's or the move's name in a body/mood request; None for a mood alone."""
    gesture, move = request.get("gesture"), request.get("move")
    if isinstance(gesture, str) and gesture:
        return gesture
    name = move.get("name") if isinstance(move, dict) else None
    return name if isinstance(name, str) and name else None


# What frames look like, for a refusal of ones that don't.
_FRAMES_LIKE = "such as [[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]"


def move_counts(frames: Iterable[Iterable[float]]) -> list[list[int]]:
    """A move's frames of degrees from standing as the body takes them: whole encoder counts from
    standing, with the body's own signs, rounded as lamp-school's toCounts rounds (JavaScript's
    Math.round: a half goes up), so the same pose is the same counts on Mirror and here."""
    if isinstance(frames, (str, bytes, Mapping)):
        raise TypeError(f"a move's frames are a list of frames, each five joints' degrees, {_FRAMES_LIKE}")
    try:
        rows = [frame for frame in frames]
    except TypeError:
        raise TypeError(f"a move's frames are a list of frames, each five joints' degrees, {_FRAMES_LIKE}") from None
    if not rows:
        raise ValueError("a move has frames: it begins and ends standing, [0, 0, 0, 0, 0]")
    counts = []
    for index, frame in enumerate(rows):
        if isinstance(frame, (str, bytes, Mapping)):
            raise TypeError(f"frame {index} is not five numbers: frames are lists, {_FRAMES_LIKE}")
        try:
            values = list(frame)
        except TypeError:
            raise TypeError(f"frame {index} is not five numbers: frames are lists, {_FRAMES_LIKE}") from None
        if len(values) != len(MOVE_JOINTS):
            raise ValueError(
                f"frame {index} has {len(values)} values, not 5: degrees of {', '.join(MOVE_JOINTS)}"
            )
        row = []
        for joint, (value, way) in enumerate(zip(values, _MOVE_WAY)):
            if isinstance(value, bool) or not isinstance(value, numbers.Real):
                raise TypeError(f"frame {index}'s {MOVE_JOINTS[joint]} is not a number: {value!r}")
            if not math.isfinite(value):
                raise ValueError(f"frame {index}'s {MOVE_JOINTS[joint]} is {value}, not a number of degrees")
            row.append(_round_half_up(float(value) * way / _DEGREES_A_COUNT))
        counts.append(row)
    return counts


def move_request(
    frames: Iterable[Iterable[float]],
    step_ms: int = 600,
    name: str = "move",
    *,
    priority: str | None = None,
    source: str | None = None,
) -> dict[str, Any]:
    """The body/mood request of a move, {"move": {name, step_ms, frames}} in the body's counts,
    with who asks when given ("source", "priority", as the body reads them), once it keeps what
    the body asks of every move it plays (check_reach in the body's moves.rs), but each joint's
    reach and speed, which only the robot knows: ValueError or TypeError, in the body's own words
    where it has them, before anything is sent."""
    if priority is not None and priority not in PRIORITIES:
        raise ValueError(f"a priority is one of {', '.join(PRIORITIES)}, lowest first; not {priority!r}")
    if source is not None:
        _check_source(source)
    if isinstance(step_ms, bool) or not isinstance(step_ms, numbers.Integral):
        raise ValueError(f"step_ms is a whole number of milliseconds between frames, not {step_ms!r}")
    if not _STEP_MS[0] <= step_ms <= _STEP_MS[1]:
        raise ValueError(f"step_ms {step_ms} is not from {_STEP_MS[0]} to {_STEP_MS[1]}: the milliseconds between frames")
    if not isinstance(name, str):
        raise TypeError(f"a move's name is a string, not {type(name).__name__}")
    if not _MOVE_NAME.fullmatch(name):
        raise ValueError(f"{name!r} is not a move's name: 1 to 32 of a-z, 0-9, - and _")
    counts = move_counts(frames)
    if counts[0] != [0] * 5 or counts[-1] != [0] * 5:
        raise ValueError("a move begins and ends standing: its first and last frames are [0, 0, 0, 0, 0]")
    lasts = (len(counts) - 1) * int(step_ms)
    if not _MOVE_MS[0] <= lasts <= _MOVE_MS[1]:
        change = "add frames or raise step_ms" if lasts < _MOVE_MS[0] else "use fewer frames or lower step_ms"
        raise ValueError(
            f"it lasts {lasts} ms ({len(counts)} frames, {step_ms} ms apart), not {_MOVE_MS[0]} to {_MOVE_MS[1]}: {change}"
        )
    request: dict[str, Any] = {"move": {"name": name, "step_ms": int(step_ms), "frames": counts}}
    if source is not None:
        request["source"] = source
    if priority is not None:
        request["priority"] = priority
    return request


def program_move_name() -> str:
    """The name this program's moves have when it gives none, the same each run, as a-z, 0-9, -
    and _: its name as an app on the robot (PAI_APP, which the bridge sets from #9447 on); else its file's
    (peek.py: peek), or its folder's when the file is main.py (moth/main.py: moth), as every
    deployed folder's is; "move" where there is none (python -c, a prompt, a notebook)."""

    def named(text: str) -> str:
        return re.sub(r"[^a-z0-9_-]+", "-", text.lower()).strip("-")[:32].strip("-")

    app = named(deployed() or "")
    if app:
        return app
    first = Path(sys.argv[0]) if sys.argv and sys.argv[0] else None
    stem = first.stem if first is not None else ""
    if stem in ("main", "__main__") and first is not None:
        stem = first.resolve().parent.name
    name = named(stem)
    return "move" if name in ("", "c", "__main__", "ipykernel_launcher") else name


def _count_move_name(name: str) -> None:
    """Keep count of the names this program sends moves of, and say so when they grow many: the
    body keeps 64, each until it restarts."""
    with _move_names_lock:
        new = name not in _move_names
        _move_names.add(name)
        count = len(_move_names)
    if new and count in _MANY_MOVE_NAMES:
        log.warning(
            "pai: this program has sent moves of %d names; the body keeps %d at most, each until it "
            "restarts, and drops a new one past that: %s",
            count,
            _MOST_MOVE_NAMES,
            _NAME_IS_KEPT,
        )


def _said(joint: str, counts: float) -> str:
    """Counts from a joint's standing pose as degrees, said its own way: 3.0° up, 15.0° right."""
    degrees = counts * _MOVE_WAY[MOVE_JOINTS.index(joint)] * _DEGREES_A_COUNT
    ways = _WAYS.get(joint)
    if ways is None:
        return f"{degrees:+.1f}°"
    return f"{abs(degrees):.1f}° {ways[0] if degrees >= 0 else ways[1]}"


# The body's refusals of a move, in encoder counts with joints by number (the body's moves.rs).
_TOO_FAR = re.compile(r"takes joint ([0-4]) (-?\d+) counts, farther than (\d+)(, this robot's (?:yaw )?reach)(?: \(--reach\))?")
_TOO_FAST = re.compile(r"asks joint ([0-4]) for (\d+) counts a second, faster than (\d+(?:\.\d+)?)")
_TOO_SHORT_OR_LONG = re.compile(r"(it lasts \d+ ms, not 1500 to 10000)")


def _in_degrees(why: str) -> str:
    """Why the body refused a move, with its joints by name and its counts as degrees too, since
    degrees are what a move is written in."""

    def far(found: re.Match[str]) -> str:
        joint, asked, most = MOVE_JOINTS[int(found[1])], int(found[2]), int(found[3])
        limit = most if asked >= 0 else -most
        return f"asks {joint} for {_said(joint, asked)}, farther than {most} counts, which is {_said(joint, limit)}{found[4]}"

    def fast(found: re.Match[str]) -> str:
        asked, most = (float(found[each]) * _DEGREES_A_COUNT for each in (2, 3))
        return (
            f"asks {MOVE_JOINTS[int(found[1])]} to turn {asked:.0f}° a second, faster than {most:.0f}° a second: "
            "raise step_ms or move less"
        )

    why = _TOO_FAST.sub(fast, _TOO_FAR.sub(far, why))
    return _TOO_SHORT_OR_LONG.sub(r"\1: it lasts (frames - 1) x step_ms", why)


def _said_range(joint: str, low: float, high: float) -> str:
    """A joint's reach, from its least to its most in counts from standing, as degrees in order."""
    way = _MOVE_WAY[MOVE_JOINTS.index(joint)]
    first, last = sorted((low, high), key=lambda counts: counts * way)
    return f"{_said(joint, first)} to {_said(joint, last)}"


def _whole(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _not_rendered(answer: Any) -> bool:
    """Whether a say was refused only because its speech wasn't made in time ("refused", why "not
    rendered: not within 6 s"): the one refusal worth trying again."""
    if not isinstance(answer, dict):
        return False
    outcome, why = str(answer.get("outcome") or ""), str(answer.get("why") or answer.get("reason") or "")
    said = f"{outcome}: {why}" if why else outcome
    return said.startswith("refused") and "not rendered" in said


def _check_source(source: Any) -> None:
    """Who asks, as the body takes it (moves.rs Source::new, arbitration's Claim): 1 to 64 bytes of
    text, and no character Rust's is_control calls a control (C0, DEL and C1)."""
    if (
        not isinstance(source, str)
        or not source
        or len(source.encode()) > _MOST_SOURCE_BYTES
        or any(unicodedata.category(each) == "Cc" for each in source)
    ):
        raise ValueError(f"a source names who asks, such as 'skill:my-dance': 1 to 64 bytes, no control characters; not {source!r}")


def deployed() -> str | None:
    """The name this program runs under as an app deployed on the robot (PAI_APP, which the
    bridge sets for what it runs from #9447, first/kit-deploy, on); None anywhere else, such as on
    a laptop, and on a robot whose bridge is older: there, a deployed program can't tell (the
    second reader's P2 on #9479), though its moves are still named after its folder or file."""
    # An explicit empty value also overrides an inherited legacy name.
    return os.environ.get("PAI_APP", os.environ.get("LAMP_APP")) or None


class SlowAnswer(str):
    """think_slow()'s answer: the agent's own words (untrusted text), a ``str`` as before, which
    also says which task it was: ``task_id`` and ``store`` (pai-tasks numbers tasks per store)."""

    task_id: str
    store: str

    def __new__(cls, text: str, *, task_id: str, store: str) -> SlowAnswer:
        answer = super().__new__(cls, text)
        answer.task_id, answer.store = task_id, store
        return answer


@_this_process_only
class SlowTask:
    """think_slow(wait=False)'s task: handed to the robot's agent, and followed as it goes.

    ``status()`` is its state now, as think/slow/events says it: queued, starting, working, then
    finished, failed, stopped, needs_input or unknown. ``answer(timeout=None)`` waits for its end
    and returns what think_slow would (its SlowAnswer, or None), or raises what it would. There is
    no cancel: once the agent has a task, it can't be stopped from here (the bridge's think/slow
    has none, and pai-tasks' own cancel holds only before the hand-over, which think/slow has
    already made by the time it answers)."""

    def __init__(self, task_id: str, store: str) -> None:
        self._pid = os.getpid()  # followed by this process's reader: a forked one's has none
        self.task_id, self.store = task_id, store
        self._state = "queued"  # handed over: at least queued
        self._done = threading.Event()
        self._answer: SlowAnswer | None = None
        self._error: BaseException | None = None

    def status(self) -> str:
        return self._state

    @property
    def done(self) -> bool:
        """Whether it has ended, or can no longer be followed."""
        return self._done.is_set()

    def answer(self, timeout: float | None = None) -> SlowAnswer | None:
        if not self._done.wait(timeout):
            raise Timeout(f"task {self.task_id} hasn't ended within {timeout:g} s; it goes on on the robot")
        if self._error is not None:
            raise self._error
        return self._answer

    def _ended(self, answer: SlowAnswer | None, error: BaseException | None) -> None:
        self._answer, self._error = answer, error
        self._done.set()

    def _here(self) -> None:
        if self._pid != os.getpid():
            raise _not_here(f"think_slow's task {self.task_id}", self._pid)

    def __repr__(self) -> str:
        return f"<pai.SlowTask {self.task_id} {self._state}>"


@_this_process_only
class Glow:
    """A light asked for with Lamp.light(): held (asked again while held) until its seconds are
    over, ``release()``, which gives the ring back to what it showed, or a newer light of its
    source. A ``with`` block releases it at its end. ``shown``: whether the ring showed it as it
    was asked for (True), held it under another (False; ``outranked_by`` names that one), or
    said neither (None)."""

    def __init__(
        self, lamp: Lamp, claim: dict[str, str], light: dict[str, Any], seconds: float | None, owner: str
    ) -> None:
        self.shown: bool | None = None
        self.outranked_by: str | None = None
        self._lamp = lamp
        self._claim = claim  # its source, its own claim on the ring, and its priority
        self._owner = owner  # light()'s source, or its claim's when none was given
        self._light = light
        self._ends = None if seconds is None else time.monotonic() + seconds
        self._done = threading.Event()
        self._lock = threading.Lock()  # an asking again and the giving back, one at a time
        self._renewing: threading.Thread | None = None

    def _here(self) -> None:
        self._lamp._here()

    def _ask(self, marks: _SendMarks | None = None) -> None:
        """Ask for it until the earlier of its end and _LIGHT_HOLD from now; renewed while held.
        ``marks``, the first time, mark its write among what the reader receives."""
        left = None if self._ends is None else self._ends - time.monotonic()
        if left is not None and left <= 0:
            self._done.set()
            self._lamp._forget_glow(self)
            return
        hold = _LIGHT_HOLD if left is None else min(left, _LIGHT_HOLD)
        with self._lock:
            if self._done.is_set():  # given back as it was about to be asked again
                return
            clock, now = self._lamp._lamp_now()
            claim = dict(self._claim, clock_id=clock, until_us=now + int(hold * 1e6))
            self._lamp._publish(_LIGHT, {"claim": claim, "light": self._light}, marks=marks)
        if (left is None or left > hold) and self._renewing is None:
            self._renewing = threading.Thread(target=self._renew, name="lamp light", daemon=True)
            self._renewing.start()

    def _renew(self) -> None:
        while not self._done.wait(_LIGHT_RENEW):
            try:
                self._ask()
            except LampError as error:  # the robot gone: the light lapses by itself
                if not self._lamp._closing:  # a program that closed it knows (the reader's P3 on #9479)
                    log.warning("pai: the light couldn't be asked for again: %s", error)
                return

    def _replaced(self) -> None:
        """A newer light of this one's owner is asked for: this one is given back, once a renewal
        of it in flight has gone out. Its give-back names its own claim, never the newer's."""
        self.release()

    @property
    def held(self) -> bool:
        """Whether it is still held: neither released, replaced nor over."""
        return not self._done.is_set() and (self._ends is None or time.monotonic() < self._ends)

    def release(self) -> None:
        """Give the light back: it is asked for until now, which no longer holds, so the ring shows
        what it would without it: a light held under it, or the person's own. Nothing once it is
        over (its seconds run out, released, or replaced by a newer light of its source): it holds
        nothing then, and giving back its source could take a newer light's (the second reader's
        P2 on #9479)."""
        with self._lock:
            if self._done.is_set():
                return
            self._done.set()
            if self._ends is None or time.monotonic() < self._ends:
                try:
                    clock, now = self._lamp._lamp_now()
                    self._lamp._publish(_LIGHT, {"claim": dict(self._claim, clock_id=clock, until_us=now), "light": self._light})
                except LampError as error:  # the robot gone: what was asked lapses by itself
                    log.warning("pai: the light couldn't be given back at once; it lapses by itself: %s", error)
        self._lamp._forget_glow(self)

    def __enter__(self) -> Glow:
        return self

    def __exit__(self, *exc: object) -> None:
        self.release()


def _check_sentence(text: Any, what: str, example: str) -> None:
    if not isinstance(text, str) or not text.strip():
        raise ValueError(f'{what} is a sentence, such as "{example}"')


def _canonical(payload: bytes) -> str | None:
    """A JSON payload in one spelling, to tell the same message sent two ways."""
    try:
        return json.dumps(json.loads(payload), sort_keys=True)
    except ValueError:
        return None


def _stamp(payload: bytes) -> float | None:
    """A program's line's "ts", seconds since 1970 by the robot's clock; None for one without."""
    try:
        stamp = json.loads(payload).get("ts")
    except (ValueError, AttributeError):
        return None
    return float(stamp) if isinstance(stamp, (int, float)) and not isinstance(stamp, bool) else None


def _round_half_up(x: float) -> int:
    """JavaScript's Math.round: the nearest whole number, a half going up. Exact: x - floor(x) is."""
    whole = math.floor(x)
    return whole + 1 if x - whole >= 0.5 else whole


class _LookupTookAll(TimeoutError):
    """A name's lookup took all the time given: it found addresses, and none could be tried. Not
    the robot's silence (nothing was asked of it), and not a name that doesn't resolve."""

    def __init__(self, host: str, found: list[str], looked: float) -> None:
        self.host, self.found, self.looked = host, found, looked
        super().__init__(f"looking up {host} took {looked:.1f} s, all the time given, so {' or '.join(found)} wasn't tried")


def _ipv4_first(url: str, deadline: float) -> socket.socket | None:
    """For a robot's .local name, a connection by its IPv4 address, asked for alone: the robot
    answers mDNS's A question but not AAAA, and a system asking both waits 5 s for the second
    (the laptop run of 3 Dec). None for any other host, or when that fails: then the usual way,
    while time is left. Each address gets what is left of ``deadline`` (time.monotonic()), never
    a fresh timeout; the name lookup itself can't be cut short. With the time spent, a lookup
    that failed is said as it failed (the name doesn't resolve: on a Mac an unanswered name
    takes about 5 s), and one that found addresses too late raises _LookupTookAll, never a
    silence of the robot's (the second reader's P2 on #9468 at 0f3be47d99)."""
    parts = urlsplit(url)
    host, port = parts.hostname or "", parts.port or DEFAULT_PORT
    if not host.lower().endswith(".local"):
        return None
    started = time.monotonic()
    try:
        found = list(dict.fromkeys(each[4][0] for each in socket.getaddrinfo(host, port, socket.AF_INET, socket.SOCK_STREAM)))
    except OSError:
        if time.monotonic() >= deadline:  # no fallback starts: what the lookup said is the answer
            raise
        return None
    tried = False
    for address in found:
        left = deadline - time.monotonic()
        if left <= 0:
            if not tried:
                raise _LookupTookAll(host, found, time.monotonic() - started)
            return None
        tried = True
        try:
            sock = socket.create_connection((address, port), timeout=left)
        except OSError:
            continue
        sock.settimeout(None)  # as websockets leaves a socket it made: its own deadlines from here
        return sock
    return None


def _url(host: str, port: int) -> str:
    """ws://host:port from a robot's name or address: "lamp-xxxx.local", "192.168.1.42",
    "127.0.0.1:18765" (a port of its own), "[::1]:8765", "::1", a whole ws:// URL, or Mirror's
    own, http://host:8765/, as a browser shows it (the RC1 developer's run: --robot with it exited
    3). ValueError for what is none of these."""
    host = str(host).strip()
    wrong = ValueError(f"{host!r} is not a robot's address: use a name or an IP, with :port if it has its own")
    if "://" in host:
        try:
            parts = urlsplit(host)
            if parts.scheme not in ("http", "https", "ws", "wss") or not parts.hostname:
                raise wrong
            if parts.username is not None or parts.password is not None:
                raise wrong
            if parts.port is not None and not 0 < parts.port < 65536:
                raise wrong
        except ValueError:
            raise wrong from None
        if parts.scheme in ("http", "https") and parts.hostname:  # the robot's page: its bridge, by WebSocket
            netloc = parts.netloc if parts.port else f"{parts.netloc}:{int(port)}"
            return f"{'ws' if parts.scheme == 'http' else 'wss'}://{netloc}"
        return host
    if host.startswith("["):  # [IPv6] or [IPv6]:port
        inside, _, rest = host[1:].partition("]")
        if not _is_ip(inside, 6) or (rest and not (rest[:1] == ":" and _is_port(rest[1:]))):
            raise wrong
        return f"ws://[{inside}]:{int(rest[1:]) if rest else int(port)}"
    if host.count(":") == 1:  # name:port
        name, _, number = host.partition(":")
        if not name or not _is_port(number):
            raise wrong
        return f"ws://{name}:{int(number)}"
    if ":" in host:
        if not _is_ip(host, 6):
            raise wrong
        host = f"[{host}]"
    elif not host or any(each.isspace() or each in "/?#@[]" for each in host):
        raise wrong
    return f"ws://{host}:{int(port)}"


def _is_ip(text: str, version: int) -> bool:
    try:
        return ipaddress.ip_address(text).version == version
    except ValueError:
        return False


def _is_port(text: str) -> bool:
    return text.isdigit() and 0 < int(text) < 65536


def _encode(value: Any, what: str) -> bytes:
    try:
        return json.dumps(value, separators=(",", ":"), allow_nan=False).encode()
    except (TypeError, ValueError) as e:
        raise type(e)(f"{what} must be JSON: {e}") from None


def _decode(item: Item) -> Any:
    topic, encoding, payload = item
    if encoding != "json":
        return payload
    try:
        return json.loads(payload)
    except ValueError as e:
        raise LampError(f"a message on {topic} is not JSON: {e}") from None


def _request_encoding(service: dict[str, Any]) -> str:
    request = service.get("request")
    if isinstance(request, dict) and request.get("encoding"):
        return str(request["encoding"])
    return "json"  # the older requestSchema form: the server's supportedEncodings, JSON here


def _unknown(kind: str, name: Any, known: Iterable[str], lister: str) -> str:
    near = difflib.get_close_matches(str(name), list(known), n=3, cutoff=0.6)
    hint = f"did you mean {' or '.join(repr(each) for each in near)}?" if near else f"{lister} lists them"
    return f"no {kind} {name!r} on this robot; {hint}"


# What a page of the kit leans on, by the bridge's own feature names, and what a robot without one
# does instead, in plain words (pai doctor --features).
FEATURES = {
    "deploy.restart_policy": (
        "a program that exits 0 is finished, started again only after a failure (or any exit, with --always)",
        "this robot's bridge restarts every exit: a program that ends is started again, and --always changes nothing",
    ),
    "topics.lamp_kind": (
        "publish(latest=True) and pai pub --latest make a topic that keeps its newest message",
        "this robot's bridge makes every topic you publish an event: publish(latest=True) keeps nothing",
    ),
}


def _features_of(said: Any) -> frozenset[str] | None:
    """The feature names a bridge's metadata says (serverInfo's metadata values are text): a
    list, its JSON, or names apart by commas or spaces, each maybe with =value; None for none."""
    if isinstance(said, str) and said.strip().startswith("["):
        try:
            said = json.loads(said)
        except ValueError:
            return None
    if isinstance(said, str):
        said = said.replace(",", " ").split()
    if not isinstance(said, list):
        return None
    return frozenset(each.split("=", 1)[0].strip() for each in said if isinstance(each, str) and each.split("=", 1)[0].strip())


# A deployed program's states once the bridge has started it (apps.rs status_json): it has a
# process, or had one, or is waiting to start again.
_STARTED_STATES = ("starting", "running", "stopping", "restarting", "finished")


def _says_it_started(answer: Any) -> bool:
    """Whether apps/deploy's answer says the bridge started the program: its status, with when it
    started or a state it has only once started."""
    return isinstance(answer, dict) and (answer.get("started") is not None or answer.get("state") in _STARTED_STATES)


def _think_slow_end(event: dict[str, Any], task_id: str) -> tuple[bool, str | None]:
    """Whether a think slow event ends its task (#9419's states), and its answer: the finished
    one's words, or None. Raises ServiceError for a task failed, stopped, stopped to ask for
    more, or lost track of. (False, None) while it goes on: queued, starting, working, and
    unknown with no error (pai-tasks has the task, not yet handed to the agent)."""
    state = event.get("state")
    why = event.get("error")
    said = f": {why}" if isinstance(why, str) and why else ""
    if state == "finished":
        return True, _text(event.get("answer"))
    if state in ("failed", "stopped"):
        raise ServiceError(f"the robot's agent {state} on task {task_id}{said}")
    if state == "needs_input":
        raise ServiceError(f"the robot's agent stopped on task {task_id} to ask for more, which think slow can't answer yet")
    if state == "unknown" and said:
        raise ServiceError(
            f"think slow lost track of task {task_id}{said}; it may still run on the robot, so don't hand it over again"
        )
    return False, None


def _text(value: Any) -> str | None:
    return value.strip() if isinstance(value, str) and value.strip() else None


def _check_timeout(timeout: float | None, what: str = "timeout") -> None:
    """A timeout is None (wait for ever, where that is allowed) or a number of seconds above 0:
    never 0, a negative, NaN, infinity or a bool, which would fail later with another cause."""
    if timeout is None:
        return
    if (
        isinstance(timeout, bool)
        or not isinstance(timeout, (int, float))
        or not math.isfinite(timeout)
        or timeout <= 0
    ):
        raise ValueError(f"{what} is a number of seconds above 0 (or None to wait for ever), not {timeout!r}")


def _deadline(timeout: float | None) -> float | None:
    return None if timeout is None else time.monotonic() + timeout


def _left(deadline: float | None, cap: float | None = None) -> float | None:
    left = None if deadline is None else deadline - time.monotonic()
    if cap is not None:
        return cap if left is None else min(left, cap)
    return left


def _fresh(error: LampError) -> Any:
    """A new exception like ``error``: one shared by many threads is never raised twice."""
    return type(error)(*error.args)
