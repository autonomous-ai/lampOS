"""The connection to a lamp's bridge (lamp-bridge): Foxglove's WebSocket protocol v1 with JSON
payloads, the contract in lampOS/dev's DESIGN.

One thread reads everything the bridge sends and one writes everything this client sends, in order.
Messages wait for their reader in a bounded queue per listener, so a slow reader never holds up the
connection, and callbacks run on threads of their own, never the reading one, so a callback may call
the lamp.
"""

from __future__ import annotations

import collections
import difflib
import ipaddress
import itertools
import json
import logging
import math
import numbers
import threading
import time
from collections.abc import Callable, Iterable, Mapping
from typing import Any

from websockets.exceptions import ConnectionClosed, ConnectionClosedOK, WebSocketException
from websockets.sync.client import connect as _ws_connect

from . import wire
from .errors import LampError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic

log = logging.getLogger("lamp")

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
# think_slow(): how long a finished task's reply step may trail its finished status.
_REPLY_GRACE = 1.0
# How long listen(), subscribe() and latest() wait for a topic the bridge has not advertised yet:
# it rescans the bus every 2 s.
_RESCAN_WAIT = 2.5
_LEVELS = {0: logging.INFO, 1: logging.WARNING, 2: logging.ERROR}
_STEPS, _STATUS = "tasks/step", "tasks/status"

# A move's joints, in the order of its frames (crates/body/src/moves.rs).
MOVE_JOINTS = ("head_pitch", "head_roll", "base_yaw", "shoulder", "elbow")
# Which way each joint's degrees go against its encoder counts, the body's own signs (docs/control.md,
# "One convention for every joint's degrees"; lamp-school's body.ts WAY): the head's pitch is positive
# up, which is fewer counts; the roll, the base's yaw (to the lamp's right), the shoulder and the
# elbow are positive with more.
_MOVE_WAY = (-1, 1, 1, 1, 1)
# Degrees a count: a servo counts 4,096 to a turn.
_DEGREES_A_COUNT = 360 / 4096

# A message as it waits for its reader: (topic, encoding, payload).
Item = tuple[str, str, bytes]


def connect(host: str, port: int = DEFAULT_PORT, *, timeout: float = 5.0) -> Lamp:
    """Connect to the bridge on the lamp at ``host``: ws://host:8765.

    ``timeout`` bounds the start: reaching the lamp, the WebSocket handshake and the bridge's
    serverInfo. Raises NotConnected when the lamp can't be reached or doesn't answer as a bridge.
    """
    return Lamp(_url(host, port), timeout=timeout)


class Lamp:
    """A connection to one lamp's bridge. Use it in a ``with`` block, or close() it when done."""

    def __init__(self, url: str, *, timeout: float = 5.0) -> None:
        self.url = url
        self._cond = threading.Condition()  # guards the state below; notified on every change
        self._open = True
        self._closing = False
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
        self._calls: dict[int, _Call] = {}
        self._next_subscription = itertools.count(1)
        self._next_channel = itertools.count(1)
        self._next_call = itertools.count(1)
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
            self._ws = _ws_connect(
                url,
                subprotocols=[wire.SUBPROTOCOL],
                open_timeout=timeout,
                close_timeout=2,
                max_size=_MAX_MESSAGE,
                compression=None,
                proxy=None,  # the lamp is on this network: never through a proxy
            )
        except TimeoutError as e:
            raise NotConnected(
                f"no answer from {url} within {timeout:g} s: is the lamp on, on this network, "
                "and its bridge started?"
            ) from e
        except (OSError, WebSocketException, ValueError) as e:
            raise NotConnected(f"could not connect to the lamp's bridge at {url}: {e}") from e
        if self._ws.subprotocol != wire.SUBPROTOCOL:
            self._ws.close()
            raise NotConnected(
                f"{url} answered, but not as a lamp's bridge: it did not take the "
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
            raise NotConnected(f"{url} sent no serverInfo within {timeout:g} s: is it a lamp's bridge?")
        # The bridge advertises its topics and services right after its serverInfo: wait for them, so
        # topics() and services() are whole at once. A server that never sends them costs _SETTLE.
        with self._cond:
            self._wait(
                lambda: self._advertised and (self._services_advertised or not self._offers("services")),
                time.monotonic() + _SETTLE,
            )
            if not self._open:
                raise self._gone()

    # What a developer calls.

    @property
    def closed(self) -> bool:
        """Whether this connection has ended, closed here or lost."""
        with self._cond:
            return not self._open

    @property
    def server_info(self) -> dict[str, Any]:
        """The bridge's serverInfo: name, capabilities, supportedEncodings, metadata, sessionId."""
        with self._cond:
            return dict(self._info or {})

    def topics(self) -> list[dict[str, str]]:
        """Every topic on the lamp now, with its type: [{"topic": "room/presence", "type": ...}]."""
        with self._cond:
            self._check_open()
            found = [
                {"topic": topic, "type": str(self._channels[channel].get("schemaName") or "json")}
                for topic, channel in self._channel_of.items()
            ]
        return sorted(found, key=lambda each: each["topic"])

    def services(self) -> list[str]:
        """Every service on the lamp now, by name: ["voice/say", ...]."""
        with self._cond:
            self._check_open()
            return sorted(self._service_of)

    def listen(self, topic: str, *, timeout: float | None = None, queue_size: int = 100) -> Listener:
        """The messages on ``topic``, oldest first, as a blocking iterator of payload dicts.

        A topic that keeps its value (the bridge's kind ``latest``) gives it first; an event topic
        gives only what comes after. ``timeout`` raises Timeout
        when no message comes for that long (None waits for ever). At most ``queue_size`` messages
        wait unread; past that the oldest are dropped and counted in ``.dropped``. Close it, or use
        it in a ``with`` block; one dropped in a ``for`` loop's ``break`` lets go at its next message.
        """
        return Listener(self, self._attach((topic,), queue_size), timeout)

    def subscribe(self, topic: str, fn: Callable[[Any], Any], *, queue_size: int = 100) -> Subscription:
        """Call ``fn(message)`` for each message on ``topic``, oldest first, on a thread of its own.

        ``fn`` may call the lamp. An exception in it is logged and the next message still comes.
        Returns a Subscription; close() it to stop.
        """
        if not callable(fn):
            raise TypeError("subscribe() takes a function to call with each message")
        return Subscription(self, topic, self._attach((topic,), queue_size), fn)

    def latest(self, topic: str, *, timeout: float = 1.0) -> Any:
        """The topic's kept value, or None.

        Only a topic of the bridge's kind ``latest`` keeps one: listened to here, its newest message
        comes at once; else the bridge is asked, and sends it first on subscribing. An ``event``
        topic keeps nothing: None at once. A topic whose kind the bridge doesn't say is asked the
        same way, and answers with what comes first within ``timeout`` seconds, or None.
        """
        with self._cond:
            self._check_open()
            kind = self._kind(topic)
            listened = self._topics.get(topic)
            item = listened.last if listened is not None and kind == "latest" else None
        if kind == "event":
            return None
        if item is not None:
            return _decode(item)
        inbox = self._attach((topic,), 1)
        try:
            item = inbox.take(timeout)
        except Timeout:
            return None
        finally:
            self._detach(inbox)
        return None if item is None else _decode(item)

    def publish(self, topic: str, msg: Any) -> None:
        """Publish ``msg`` (a dict, or any JSON value) on ``topic``, as the lamp's own programs do.

        The bridge puts it on the lamp's bus as source ``bridge``. Any topic: a new one is made.
        """
        if not isinstance(topic, str) or not topic:
            raise ValueError("a topic is a name such as 'my/topic'")
        payload = _encode(msg, "the message")
        with self._cond:
            self._check_open()
            self._require("clientPublish", "takes no messages from clients")
            channel = self._publishing.get(topic)
            if channel is None:
                channel = next(self._next_channel)
                self._publishing[topic] = channel
                known = self._channels.get(self._channel_of.get(topic, -1), {})
                self._control(
                    {
                        "op": "advertise",
                        "channels": [
                            {
                                "id": channel,
                                "topic": topic,
                                "encoding": "json",
                                "schemaName": str(known.get("schemaName") or "json"),
                                "schemaEncoding": "jsonschema",
                                "schema": "{}",
                            }
                        ],
                    },
                    "advertise",
                    channel,
                )
        self._send(wire.client_message_data(channel, payload))

    def call(
        self, service: str, request: Mapping[str, Any] | None = None, *, timeout: float | None = 30.0
    ) -> Any:
        """Call ``service`` with ``request`` (a dict) and return its answer (a dict).

        Raises UnknownService, ServiceError when the bridge says the call failed, Timeout when it
        isn't sent and answered within ``timeout`` seconds (None waits for ever), NotConnected
        when the connection ends first.
        """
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
            service_id = self._service_of.get(service)
            if service_id is None:
                raise UnknownService(_unknown("service", service, self._service_of, "lamp.services()"))
            encoding = _request_encoding(self._services[service_id])
            if encoding != "json":
                raise LampError(f"{service} takes {encoding}; this library speaks JSON")
            call_id = next(self._next_call)
            pending = self._calls[call_id] = _Call(service, service_id)
        try:
            # One deadline for both: waiting for room to send it, then for its answer.
            sent = self._outbox.put_data(wire.service_call_request(service_id, call_id, "json", payload), deadline)
            if sent is None:
                raise Timeout(f"{service} could not be sent within {timeout:g} s: the connection is backed up")
            if not sent:
                raise self._gone()
            if not pending.wait_until(deadline):
                raise Timeout(f"{service} did not answer within {timeout:g} s")
        finally:
            with self._cond:
                self._calls.pop(call_id, None)
        return pending.outcome()

    def think_fast(self, prompt: str, system: str | None = None, *, timeout: float | None = 30.0) -> str:
        """Think fast: the voice's own chat model answers ``prompt`` in about a second (think/fast)."""
        request: dict[str, Any] = {"prompt": prompt}
        if system is not None:
            request["system"] = system
        answer = self.call("think/fast", request, timeout=timeout)
        text = answer.get("text") if isinstance(answer, dict) else None
        if not isinstance(text, str):
            why = answer.get("error") if isinstance(answer, dict) else None
            raise ServiceError(f"think/fast: {why}" if why else f"think/fast answered no text: {answer!r}")
        return text

    def think_slow(
        self,
        task: str,
        on_step: Callable[[dict[str, Any]], Any] | None = None,
        timeout: float | None = 600.0,
    ) -> str | None:
        """Think slow: hand ``task`` to the lamp's agent (think/slow) and wait for its answer.

        Like a ROS action client: ``on_step(step)`` is called with each step the agent takes, the
        lamp's own ``tasks/step`` message (``n``, ``kind`` call, reply or error, ``tool``, ``ok``),
        and the agent's answer is returned once ``tasks/status`` says the task settled. Returns the
        answer text, or None when the lamp gave none. An agent that stopped to ask returns its
        question. Raises ServiceError when the task failed or was stopped, and Timeout after
        ``timeout`` seconds (the task goes on on the lamp).
        """
        if not isinstance(task, str) or not task.strip():
            raise ValueError("a task is a sentence, such as \"Check tomorrow's weather\"")
        deadline = None if timeout is None else time.monotonic() + timeout
        # Follow both topics before the task starts, so no step and no end is missed. Either may not
        # exist yet (lamp-tasks makes tasks/step at a lamp's first step): it is followed once it does.
        inbox = self._attach((_STEPS, _STATUS), 1000, must_exist=False)
        try:
            started = self.call("think/slow", {"task": task}, timeout=max(0.0, _left(deadline, cap=30.0) or 0.0))
            task_id = started.get("task_id") if isinstance(started, dict) else None
            if task_id is None:
                why = started.get("error") if isinstance(started, dict) else None
                raise ServiceError(f"think/slow: {why}" if why else f"think/slow started no task: {started!r}")
            # The task's store, kept from start to finish: lamp-tasks numbers tasks per store, and a
            # store made again counts from 1, so a number alone may name another store's task.
            # think/slow names it ("store", #9419); else the task's settled status does.
            store = started.get("store") or started.get("store_id")
            reply: str | None = None  # the last reply step's words, when the bus carries them
            wordless = False  # a reply step came without its words: the bus keeps them off (#9231)
            settled: dict[str, Any] | None = None
            grace = 0.0
            while settled is None or (reply is None and _settled_answer(settled) is None):
                if settled is not None and wordless:
                    break  # its words will not come on the bus: ask lamp-tasks below, at once
                limit = deadline if settled is None else grace
                left = _left(limit)
                if left is not None and left <= 0:
                    if settled is not None and not _past(deadline):
                        break  # finished with no reply step seen: ask lamp-tasks below
                    if settled is not None:
                        raise Timeout(f"the lamp's agent finished task {task_id}, but its answer did not come within {timeout:g} s")
                    raise Timeout(
                        f"the lamp's agent did not finish task {task_id} within {timeout:g} s; "
                        "it goes on on the lamp"
                    )
                try:
                    item = inbox.take(left)
                except Timeout:
                    continue
                if item is None:
                    raise self._gone()
                topic, _, payload = item
                try:
                    message = json.loads(payload)
                except ValueError:
                    continue
                if not isinstance(message, dict):
                    continue
                if topic == _STEPS:
                    if not _same_task(message, task_id, store) or message.get("kind") == "prompt":
                        continue  # another task's step, or step 0, the task as handed over
                    if message.get("kind") == "reply":
                        if _text(message.get("result")):
                            reply = _text(message.get("result"))
                        else:
                            wordless = True
                    if on_step is not None:
                        on_step(message)
                elif settled is None and (store is None or message.get("store_id") in (None, store)):
                    for each in message.get("settled") or []:
                        if isinstance(each, dict) and each.get("task") == task_id:
                            settled = each
                            store = store or message.get("store_id")
                            # A reply step may trail the status a little: wait for it, never
                            # past the caller's own deadline.
                            grace = time.monotonic() + _REPLY_GRACE
                            if deadline is not None:
                                grace = min(grace, deadline)
        finally:
            self._detach(inbox)
        state = settled.get("state")
        answer = _settled_answer(settled) or reply
        if answer is None and state in ("idle", "needs_input"):
            try:
                answer = self._observed_answer(task_id, store, deadline)
            except Timeout:
                if deadline is not None:
                    raise Timeout(
                        f"the lamp's agent finished task {task_id}, but its answer did not come within {timeout:g} s"
                    ) from None
                answer = None  # no deadline of the caller's: lamp-tasks was only slow to say
        if state in ("failed", "stopped"):
            raise ServiceError(
                f"the lamp's agent {state} on task {task_id}" + (f": {answer}" if answer else "")
            )
        return answer

    def move(
        self, frames: Iterable[Iterable[float]], step_ms: int = 600, name: str = "move", *, timeout: float | None = 30.0
    ) -> Any:
        """Play a move of your own: ``frames`` of the five joints' degrees from the pose a standing
        lamp is in (head pitch, head roll, base yaw, shoulder, elbow; the pitch positive up, the yaw
        to the lamp's right), ``step_ms`` apart.

        Sent to body/mood in the body's encoder counts; its answer is {"sent": true}. The body plays
        a move only as it plays its own gestures: one that begins and ends standing ([0, 0, 0, 0, 0]),
        lasts 1.5 to 10 s, keeps to each joint's reach and speed, and has a name not one of its own
        gestures (1 to 32 of a-z, 0-9, - and _). One it can't play it refuses on body/gesture.
        """
        if isinstance(step_ms, bool) or not isinstance(step_ms, numbers.Integral) or step_ms <= 0:
            raise ValueError(f"step_ms is a whole number of milliseconds between frames, not {step_ms!r}")
        if not isinstance(name, str):
            raise TypeError(f"a move's name is a string, not {type(name).__name__}")
        request = {"move": {"name": name, "step_ms": int(step_ms), "frames": move_counts(frames)}}
        return self.call("body/mood", request, timeout=timeout)

    def close(self) -> None:
        """End the connection, after what was published has gone out. Listeners end; calls fail."""
        with self._cond:
            if self._closing:
                return
            self._closing = True
        self._outbox.flush(_FLUSH)
        self._outbox.close()
        try:
            self._ws.close()
        except Exception:  # already gone: nothing to close
            pass
        if threading.current_thread() is not self._reader:
            self._reader.join(_FLUSH + 3)
        self._finish(None)

    def __enter__(self) -> Lamp:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()

    def __repr__(self) -> str:
        return f"<lamp.Lamp {self.url} {'closed' if self.closed else 'open'}>"

    # Listening: one bridge subscription per topic, shared by everything here that listens to it.

    def _attach(self, topics: Iterable[str], size: int, *, must_exist: bool = True) -> _Inbox:
        if size < 1:
            raise ValueError("queue_size is at least 1")
        topics = tuple(topics)
        with self._cond:
            self._check_open()
            if must_exist and any(topic not in self._channel_of for topic in topics):
                # A topic just made (a publish a moment ago) is found at the bridge's next rescan,
                # every 2 s: wait for it a little before calling it unknown.
                self._wait(lambda: all(topic in self._channel_of for topic in topics), time.monotonic() + _RESCAN_WAIT)
                self._check_open()
                for topic in topics:
                    if topic not in self._channel_of:
                        raise UnknownTopic(_unknown("topic", topic, self._channel_of, "lamp.topics()"))
            inbox = _Inbox(topics, size)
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
        try:
            self._ws.close()
        except Exception:  # already gone
            pass

    def _send(self, frame: bytes) -> None:
        """Queue a data frame, waiting for room: called without self._cond."""
        if not self._outbox.put_data(frame, None):
            raise self._gone()

    def _write(self) -> None:
        while True:
            frame = self._outbox.next()
            if frame is None:
                return
            try:
                self._ws.send(frame)
            except Exception as e:  # the connection is gone: the reader says why and ends it all
                log.debug("lamp: a send failed: %s", e)
                self._outbox.close()
                return
            finally:
                self._outbox.sent()

    # Reading: the reader thread handles each message the bridge sends.

    def _read(self) -> None:
        why: NotConnected | None = None
        try:
            while True:
                data = self._ws.recv()
                try:
                    if isinstance(data, str):
                        self._on_text(data)
                    else:
                        self._on_binary(data)
                except Exception:  # one bad message must not end the session
                    log.exception("lamp: could not read a message from the lamp")
        except ConnectionClosedOK:
            why = NotConnected(f"the lamp's bridge at {self.url} closed the connection")
        except ConnectionClosed as e:
            why = NotConnected(f"the connection to {self.url} was lost ({e})")
        except Exception as e:
            why = NotConnected(f"the connection to {self.url} failed: {e}")
        self._finish(None if self._closing else why)

    def _on_text(self, text: str) -> None:
        message = json.loads(text)
        if not isinstance(message, dict):
            log.warning("lamp: the lamp sent text that is not a JSON object")
            return
        handle = self._ops.get(message.get("op"))
        if handle is None:  # parameters, the connection graph, and ops newer than this client
            log.debug("lamp: ignoring %r from the lamp", message.get("op"))
            return
        handle(message)

    def _on_binary(self, data: bytes) -> None:
        if not data:
            return
        if data[0] == wire.MESSAGE_DATA:
            subscription, _, payload = wire.message_data(data)
            self._deliver(subscription, payload)
        elif data[0] == wire.SERVICE_CALL_RESPONSE:
            self._on_service_call_response(data)
        elif data[0] == wire.TIME:
            wire.server_time(data)  # a server clock: this library keeps none
        else:  # a fetched asset's answer, or an opcode newer than this client
            log.debug("lamp: ignoring binary opcode %d from the lamp", data[0])

    def _on_server_info(self, message: dict[str, Any]) -> None:
        with self._cond:
            self._info = message
            self._cond.notify_all()

    def _on_status(self, message: dict[str, Any]) -> None:
        level = _LEVELS.get(message.get("level"), logging.WARNING)  # type: ignore[arg-type]
        log.log(level, "the lamp says: %s", message.get("message", ""))

    def _on_remove_status(self, message: dict[str, Any]) -> None:
        log.debug("lamp: the lamp took back statuses %s", message.get("statusIds"))

    def _on_advertise(self, message: dict[str, Any]) -> None:
        with self._cond:
            touched: set[str] = set()
            for channel in message.get("channels") or []:
                try:
                    channel_id, topic = int(channel["id"]), str(channel["topic"])
                except (KeyError, TypeError, ValueError):
                    log.warning("lamp: ignoring a channel without an id and a topic: %r", channel)
                    continue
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
                    log.warning("lamp: ignoring a service without an id and a name: %r", service)
                    continue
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

    def _deliver(self, subscription: int, payload: bytes) -> None:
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
            inbox.offer(item)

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
            log.warning("lamp: %s", why)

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
            raise LampError(f"this lamp's bridge {missing} (no {capability} capability)")
        encodings = (self._info or {}).get("supportedEncodings")
        if encodings is not None and "json" not in encodings:
            raise LampError(f"this lamp's bridge takes {', '.join(map(str, encodings))}; this library speaks JSON")

    def _wait(self, ready: Callable[[], bool], deadline: float | None) -> bool:
        """Wait, holding self._cond, until ready(), the connection ends, or the deadline."""
        while not ready() and self._open:
            left = _left(deadline)
            if left is not None and left <= 0:
                break
            self._cond.wait(_SLICE if left is None else min(left, _SLICE))
        return ready()

    def _observed_answer(self, task_id: Any, store: str | None, deadline: float | None) -> str | None:
        """A finished task's answer from lamp-tasks itself, as lamp-control's task.done reads it
        (#9400): get_task's newest observation, then get_observation's data.answer, through the
        bridge's tasks/call, each within ``deadline`` (and 5 s), and each from the task's own
        ``store``: a read from another store (made again since) raises ServiceError, as its task
        of the same number is not this one. None when the lamp offers no tasks/call or says
        nothing; Timeout when the deadline comes first."""
        if "tasks/call" not in self.services():
            return None
        seen = self._tasks_read(task_id, store, deadline, {"op": "get_task", "id": task_id})
        observations = seen.get("observations") if seen is not None else None
        ids = [o.get("id") for o in observations or [] if isinstance(o, dict)]
        ids = [each for each in ids if isinstance(each, int) and not isinstance(each, bool)]
        if not ids:
            return None
        request = {"op": "get_observation", "id": task_id, "observation_id": max(ids)}
        observed = self._tasks_read(task_id, store, deadline, request)
        data = observed.get("data") if observed is not None else None
        return _text(data.get("answer")) if isinstance(data, dict) else None

    def _tasks_read(self, task_id: Any, store: str | None, deadline: float | None, request: dict[str, Any]) -> dict[str, Any] | None:
        """One read of lamp-tasks through tasks/call: its answer, or None when it has none to give."""
        try:
            answer = self.call("tasks/call", request, timeout=max(0.0, _left(deadline, cap=5.0)))
        except (ServiceError, UnknownService):
            return None  # no answer to be had; a timeout or a lost connection still says so
        if not isinstance(answer, dict):
            return None
        said = answer.get("store_id")
        if store is not None and said is not None and said != store:
            raise ServiceError(
                f"the lamp's tasks store was made again before task {task_id}'s answer was read "
                f"(it was in store {str(store)[:8]}, now {str(said)[:8]}): its answer is gone"
            )
        return answer


class Listener:
    """The messages of one topic, oldest first: iterate it, and close it (or leave its ``with``)."""

    def __init__(self, lamp: Lamp, inbox: _Inbox, timeout: float | None) -> None:
        self.topic = inbox.topics[0]
        self._lamp = lamp
        self._inbox = inbox
        self._timeout = timeout

    @property
    def dropped(self) -> int:
        """How many messages were dropped unread because more than queue_size waited."""
        return self._inbox.dropped

    def __iter__(self) -> Listener:
        return self

    def __next__(self) -> Any:
        while True:
            item = self._inbox.take(self._timeout)
            if item is None:
                raise StopIteration
            try:
                return _decode(item)
            except LampError as e:
                log.warning("lamp: %s", e)

    def close(self) -> None:
        """Stop listening: the bridge stops sending once nothing here listens to the topic."""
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


class Subscription:
    """A function called with each message of one topic, on a thread of its own. close() stops it."""

    def __init__(self, lamp: Lamp, topic: str, inbox: _Inbox, fn: Callable[[Any], Any]) -> None:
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
        """Stop: no new call starts once it returns, except one already taken from the queue."""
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
                return  # the connection ended; the lamp logged why
            if item is None:
                return
            try:
                message = _decode(item)
            except LampError as e:
                log.warning("lamp: %s", e)
                continue
            try:
                self._fn(message)
            except Exception:
                log.exception("lamp: the function subscribed to %s raised", self.topic)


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

    def offer(self, item: Item) -> None:
        with self._cond:
            if self.closed or self._ended:
                return
            if len(self._items) >= self._size:
                self._items.popleft()
                self.dropped += 1
                if self.dropped == 1:
                    log.warning(
                        "lamp: %s comes faster than it is read; the oldest messages are dropped "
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

    def close(self) -> None:
        with self._cond:
            self.closed = True
            self._items.clear()
            self._cond.notify_all()


class _Outbox:
    """Frames for the writer thread, sent in the order they were put, under two bounds: at most
    ``room`` data frames (publish, call) and at most ``controls`` control frames (subscribe,
    unsubscribe, advertise) wait. A subscribe still waiting is taken back by its unsubscribe, so a
    listen-and-close loop doesn't grow the queue while the writer stalls."""

    def __init__(self, room: int, controls: int) -> None:
        # (kind, key, frame): kind is None for a data frame, else the control's op and its id.
        self._frames: collections.deque[tuple[str | None, int, str | bytes]] = collections.deque()
        self._room = room
        self._controls_room = controls
        self._data = 0
        self._controls = 0
        self._cond = threading.Condition(threading.Lock())
        self._closed = False
        self._sending = False

    def put_data(self, frame: bytes, deadline: float | None) -> bool | None:
        """Queue a data frame, waiting for room until ``deadline`` (None: for ever). True once
        queued, False once closed, None when the deadline came first. The deadline is checked
        under the lock just before the frame goes in, room or not: a frame whose budget is spent
        (already, while it waited for the lock, or while it was made) is never queued."""
        with self._cond:
            while True:
                if self._closed:
                    return False
                left = _left(deadline)
                if left is not None and left <= 0:
                    return None
                if self._data < self._room:
                    break
                self._cond.wait(_SLICE if left is None else min(left, _SLICE))
            self._frames.append((None, 0, frame))
            self._data += 1
            self._cond.notify_all()
            return True

    def put_control(self, kind: str, key: int, frame: str) -> bool:
        """Queue a control frame, never waiting. False when the control queue is full."""
        with self._cond:
            if self._closed:
                return True  # the connection is ending: nothing more goes out
            if kind == "unsubscribe" and self._take_back("subscribe", key):
                return True  # the bridge never heard of it: neither goes
            if self._controls >= self._controls_room:
                return False
            self._frames.append((kind, key, frame))
            self._controls += 1
            self._cond.notify_all()
            return True

    def take_back(self, kind: str, key: int) -> bool:
        """Remove a control frame still waiting; True if it was."""
        with self._cond:
            return self._take_back(kind, key)

    def _take_back(self, kind: str, key: int) -> bool:
        for index, (queued, queued_key, _) in enumerate(self._frames):
            if queued == kind and queued_key == key:
                del self._frames[index]
                self._controls -= 1
                self._cond.notify_all()
                return True
        return False

    def next(self) -> str | bytes | None:
        """The next frame to send; None once closed."""
        with self._cond:
            while not self._frames and not self._closed:
                self._cond.wait()
            if self._closed:
                return None
            self._sending = True
            kind, _, frame = self._frames.popleft()
            if kind is None:
                self._data -= 1
            else:
                self._controls -= 1
            self._cond.notify_all()
            return frame

    def sent(self) -> None:
        with self._cond:
            self._sending = False
            self._cond.notify_all()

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


def move_counts(frames: Iterable[Iterable[float]]) -> list[list[int]]:
    """A move's frames of degrees from standing as the body takes them: whole encoder counts from
    standing, with the body's own signs, rounded as lamp-school's toCounts rounds (JavaScript's
    Math.round: a half goes up), so the same pose is the same counts on Mirror and here."""
    if isinstance(frames, (str, bytes, Mapping)):
        raise TypeError("a move's frames are a list of frames, each five joints' degrees")
    try:
        rows = [frame for frame in frames]
    except TypeError:
        raise TypeError("a move's frames are a list of frames, each five joints' degrees") from None
    if not rows:
        raise ValueError("a move has frames: it begins and ends standing, [0, 0, 0, 0, 0]")
    counts = []
    for index, frame in enumerate(rows):
        if isinstance(frame, (str, bytes, Mapping)):
            raise TypeError(f"frame {index} is not five numbers")
        try:
            values = list(frame)
        except TypeError:
            raise TypeError(f"frame {index} is not five numbers") from None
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


def _round_half_up(x: float) -> int:
    """JavaScript's Math.round: the nearest whole number, a half going up. Exact: x - floor(x) is."""
    whole = math.floor(x)
    return whole + 1 if x - whole >= 0.5 else whole


def _url(host: str, port: int) -> str:
    """ws://host:port from a lamp's name or address: "lamp-xxxx.local", "192.168.1.42",
    "127.0.0.1:18765" (a port of its own), "[::1]:8765", "::1", or a whole ws:// URL."""
    host = str(host).strip()
    if "://" in host:
        return host
    if host.startswith("["):  # [IPv6] or [IPv6]:port
        inside, _, rest = host[1:].partition("]")
        if rest[:1] == ":" and rest[1:].isdigit():
            return f"ws://[{inside}]:{int(rest[1:])}"
        return f"ws://[{inside}]:{int(port)}"
    if host.count(":") == 1:  # name:port
        name, _, number = host.partition(":")
        if not number.isdigit():
            raise NotConnected(f"{host!r} is not a lamp's address: a name or an IP, with :port if it has its own")
        return f"ws://{name}:{int(number)}"
    try:
        if ipaddress.ip_address(host).version == 6:
            host = f"[{host}]"
    except ValueError:
        pass
    return f"ws://{host}:{int(port)}"


def _past(deadline: float | None) -> bool:
    return deadline is not None and time.monotonic() >= deadline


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
    return f"no {kind} {name!r} on this lamp; {hint}"


def _same_task(step: dict[str, Any], task_id: Any, store: Any) -> bool:
    return step.get("task") == task_id and (store is None or step.get("store_id") in (None, store))


def _settled_answer(settled: dict[str, Any]) -> str | None:
    """The answer a finished status carries, if the lamp puts one there: DESIGN says the answer
    "comes with the finished status" without naming its field, so either name is read."""
    return _text(settled.get("answer")) or _text(settled.get("result"))


def _text(value: Any) -> str | None:
    return value.strip() if isinstance(value, str) and value.strip() else None


def _left(deadline: float | None, cap: float | None = None) -> float | None:
    left = None if deadline is None else deadline - time.monotonic()
    if cap is not None:
        return cap if left is None else min(left, cap)
    return left


def _fresh(error: LampError) -> Any:
    """A new exception like ``error``: one shared by many threads is never raised twice."""
    return type(error)(*error.args)
