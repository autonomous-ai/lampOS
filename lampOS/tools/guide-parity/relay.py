"""The recorder: a WebSocket relay between a guide program and a lamp (`lm sim` or a real one).

The program's LAMP points here. Every message goes on unchanged, both ways, and what the program
asks of the lamp is kept, in order: service calls and publishes, with the time since the first one.
What the lamp senses is never kept (it can hold heard speech, pictures or sound).

A scenario (scenarios.py) answers the topics it owns itself: the lamp's own messages on them are
dropped, the scripted ones go to the program only, and nothing is published onto the lamp's bus.
"""

from __future__ import annotations

import json
import struct
import threading
import time
from typing import Any

from websockets.exceptions import ConnectionClosed
from websockets.sync.client import connect
from websockets.sync.server import serve

SUBPROTOCOL = "foxglove.websocket.v1"
SCRIPTED_IDS = 900_000  # channel ids the relay makes for owned topics the lamp does not list
MOST_MESSAGE = 16 * 1024 * 1024


class Relay:
    def __init__(self, upstream: str, scenario: Any = None) -> None:
        self.upstream = upstream
        self.scenario = scenario
        self.actions: list[dict[str, Any]] = []
        self.model_texts: set[str] = set()  # what think/* answered, to know a model's words later
        self.heard: set[str] = set()  # words a sensed message carried: never written, even republished
        self.lock = threading.RLock()
        self.over = threading.Event()
        self._started: float | None = None
        self._scripting = False
        self._server = serve(self._handle, "127.0.0.1", 0, subprotocols=[SUBPROTOCOL],
                             compression=None, max_size=MOST_MESSAGE)
        self.port: int = self._server.socket.getsockname()[1]
        threading.Thread(target=self._server.serve_forever, daemon=True).start()

    def close(self) -> None:
        self.over.set()
        self._server.shutdown()

    def keep(self, kind: str, name: str, payload: Any) -> None:
        with self.lock:
            now = time.monotonic()
            if self._started is None:
                self._started = now
            self.actions.append({"t": round(now - self._started, 3), "kind": kind, "name": name, "payload": payload})

    def _handle(self, program: Any) -> None:
        with connect(f"ws://{self.upstream}", subprotocols=[SUBPROTOCOL], compression=None,
                     max_size=MOST_MESSAGE) as lamp:
            _Link(self, program, lamp).run()


class _Link:
    """One program connection and its own connection to the lamp."""

    def __init__(self, relay: Relay, program: Any, lamp: Any) -> None:
        self.relay, self.program, self.lamp = relay, program, lamp
        self.owned: dict[str, str] = dict(relay.scenario.owns) if relay.scenario else {}
        self.channels: dict[int, str] = {}  # the lamp's channel id -> topic
        self.services: dict[int, str] = {}  # service id -> name
        self.published: dict[int, str] = {}  # the program's channel id -> topic
        self.subs: dict[int, str] = {}  # the program's subscription id -> owned topic
        self.sending = threading.Lock()

    def run(self) -> None:
        down = threading.Thread(target=self._from_lamp, daemon=True)
        down.start()
        try:
            for message in self.program:
                forward = self._program_text(message) if isinstance(message, str) else self._program_binary(message)
                if forward is not None:
                    self.lamp.send(forward)
        except ConnectionClosed:
            pass

    def _to_program(self, message: str | bytes) -> None:
        with self.sending:
            self.program.send(message)

    def _from_lamp(self) -> None:
        try:
            for message in self.lamp:
                if isinstance(message, str):
                    self._to_program(self._lamp_text(message))
                elif not (message[:1] == b"\x01" and struct.unpack_from("<I", message, 1)[0] in self.subs):
                    self._note_words(message)
                    self._to_program(message)
        except ConnectionClosed:
            pass
        finally:
            self.program.close()

    def _note_words(self, message: bytes) -> None:
        if message[:1] == b"\x01":
            sensed = _json(message[13:])
            if isinstance(sensed, dict) and isinstance(sensed.get("text"), str) and sensed["text"].strip():
                self.relay.heard.add(sensed["text"])
            return
        if message[:1] != b"\x03":
            return
        service, _, length = struct.unpack_from("<III", message, 1)
        if self.services.get(service, "").startswith("think/"):
            reply = _json(message[13 + length:])
            text = reply.get("text") if isinstance(reply, dict) else None
            if isinstance(text, str) and text.strip():
                self.relay.model_texts.update({text, text.strip()})

    def _lamp_text(self, message: str) -> str:
        data = json.loads(message)
        if data.get("op") == "advertise":
            first = not self.channels
            for channel in data["channels"]:
                self.channels[channel["id"]] = channel["topic"]
            if first:  # owned topics this lamp does not list, so a program can still subscribe
                have = set(self.channels.values())
                for number, (topic, schema) in enumerate(self.owned.items()):
                    if topic not in have:
                        made = {"id": SCRIPTED_IDS + number, "topic": topic, "encoding": "json",
                                "schemaName": schema, "schemaEncoding": "jsonschema", "schema": "{}"}
                        self.channels[made["id"]] = topic
                        data["channels"].append(made)
        elif data.get("op") == "advertiseServices":
            for service in data["services"]:
                self.services[service["id"]] = service["name"]
        return json.dumps(data)

    def _program_text(self, message: str) -> str | None:
        data = json.loads(message)
        op = data.get("op")
        if op == "advertise":
            for channel in data["channels"]:
                self.published[channel["id"]] = channel["topic"]
        elif op == "subscribe":
            rest = []
            for each in data["subscriptions"]:
                topic = self.channels.get(each["channelId"])
                if topic in self.owned:
                    self.subs[each["id"]] = topic
                    self._script()
                else:
                    rest.append(each)
            if not rest:
                return None
            data["subscriptions"] = rest
        elif op == "unsubscribe":
            ids = data["subscriptionIds"]
            data["subscriptionIds"] = [i for i in ids if self.subs.pop(i, None) is None]
            if not data["subscriptionIds"]:
                return None
        return json.dumps(data)

    def _program_binary(self, message: bytes) -> bytes:
        if message[:1] == b"\x01":
            topic = self.published.get(struct.unpack_from("<I", message, 1)[0], "?")
            self.relay.keep("publish", topic, _json(message[5:]))
        elif message[:1] == b"\x02":
            service, _, length = struct.unpack_from("<III", message, 1)
            self.relay.keep("call", self.services.get(service, "?"), _json(message[13 + length:]))
        return message

    def _script(self) -> None:
        if self.relay._scripting:
            return
        self.relay._scripting = True

        def say(topic: str, payload: Any) -> None:
            for sub, subscribed in list(self.subs.items()):
                if subscribed == topic:
                    header = struct.pack("<BIQ", 0x01, sub, time.time_ns())
                    try:
                        self._to_program(header + json.dumps(payload).encode())
                    except ConnectionClosed:
                        pass

        def wait(seconds: float) -> bool:
            return not self.relay.over.wait(seconds)

        threading.Thread(target=self.relay.scenario.run, args=(say, wait), daemon=True).start()


def _json(data: bytes) -> Any:
    try:
        return json.loads(data)
    except ValueError:
        return {"bytes": len(data)}
