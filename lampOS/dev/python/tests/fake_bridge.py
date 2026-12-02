"""A fake lamp-bridge for the tests: the server side of Foxglove's WebSocket protocol v1 with JSON
payloads, as lampOS/dev's DESIGN gives the bridge, in-process on a free local port.

It is written from the spec (https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md), apart
from the client's own framing, so the two check each other. Whatever a client does against the spec
is kept in ``violations`` (and answered with an error status, as a server would); every test's
teardown asserts there were none.
"""

from __future__ import annotations

import itertools
import json
import socket
import struct
import threading
import time
from collections.abc import Callable
from typing import Any

from websockets.exceptions import ConnectionClosed
from websockets.sync.server import ServerConnection, serve

SUBPROTOCOL = "foxglove.websocket.v1"
NO_ANSWER = object()  # a service handler's return for a call it never answers


class Client:
    """One connected client: its subscriptions and the channels it advertised."""

    def __init__(self, ws: ServerConnection) -> None:
        self.ws = ws
        self.subscriptions: dict[int, int] = {}  # subscription id -> channel id
        self.ended: set[int] = set()  # subscription ids the server dropped with their channel
        self.channels: dict[int, dict[str, Any]] = {}  # client channel id -> its advertisement
        self.refused: set[int] = set()  # client channel ids the bridge would not take
        self._lock = threading.Lock()

    def send(self, message: str | bytes) -> None:
        with self._lock:
            try:
                self.ws.send(message)
            except ConnectionClosed:
                pass

    def json(self, message: dict[str, Any]) -> None:
        self.send(json.dumps(message))


class FakeBridge:
    def __init__(
        self,
        *,
        capabilities: tuple[str, ...] = ("clientPublish", "services"),
        encodings: tuple[str, ...] = ("json",),
        subprotocol: str | None = SUBPROTOCOL,
        hello: bool = True,
        metadata: dict[str, Any] | None = None,
        pip_page: str | None = None,
        host: str = "127.0.0.1",
    ) -> None:
        self.capabilities = list(capabilities)
        self.encodings = list(encodings)
        self.hello = hello
        self.metadata = dict(metadata or {})  # serverInfo's
        self.pip_page = pip_page  # what a plain GET of /pip/ answers, as the bridge serves its wheels
        self.lock = threading.RLock()
        self._ids = itertools.count(1)
        self.channels: dict[int, dict[str, Any]] = {}
        self.kept: dict[str, Any] = {}  # topic -> its kept value, sent first on subscribe
        self.services: dict[int, dict[str, Any]] = {}
        self.clients: list[Client] = []
        self.ops: list[dict[str, Any]] = []  # every JSON message the clients sent, in order
        self.published: list[tuple[str, Any]] = []  # (topic, payload) the clients published
        self.on_publish: list[Any] = []  # each called with (topic, payload) as a client publishes, as a part of the lamp hears it
        self.calls: list[tuple[str, Any]] = []  # (service, request) the clients called
        self.violations: list[str] = []
        self.refused_topics: dict[str, str] = {}  # topic -> why the bus won't take a publisher there
        self._server = serve(
            self._handle,
            host,  # 127.0.0.1, or ::1 for a bridge reached over IPv6
            0,
            subprotocols=[subprotocol] if subprotocol else None,  # type: ignore[list-item]
            compression=None,
            max_size=16 * 1024 * 1024,  # as lamp-bridge takes (dev/bridge/src/lib.rs, MOST_MESSAGE)
            process_request=self._http,
            **({"family": socket.AF_INET6} if ":" in host else {}),
        )
        self.port: int = self._server.socket.getsockname()[1]
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()

    # The lamp's side: what a test makes happen.

    def add_topic(self, topic: str, schema_name: str = "json", *, kept: Any = None, kind: str | None = None) -> int:
        """A topic appears on the bus (the bridge's rescan found it): advertised to every client,
        with its bus kind as the bridge says it ("lamp_kind": "latest", "event" or "unknown"), or
        without one, as a bridge before it."""
        with self.lock:
            channel = {
                "id": next(self._ids),
                "topic": topic,
                "encoding": "json",
                "schemaName": schema_name,
                "schemaEncoding": "jsonschema",
                "schema": "{}",
            }
            if kind is not None:
                channel["lamp_kind"] = kind
            self.channels[channel["id"]] = channel
            if kept is not None:
                self.kept[topic] = kept
            for client in self.clients:
                client.json({"op": "advertise", "channels": [channel]})
            return channel["id"]

    def remove_topic(self, topic: str) -> None:
        """A topic goes from the bus: unadvertised, and every subscription to it dropped."""
        with self.lock:
            ids = [i for i, channel in self.channels.items() if channel["topic"] == topic]
            for i in ids:
                del self.channels[i]
            for client in self.clients:
                client.json({"op": "unadvertise", "channelIds": ids})
                for sub, channel in list(client.subscriptions.items()):
                    if channel in ids:
                        del client.subscriptions[sub]
                        client.ended.add(sub)

    def emit(self, topic: str, payload: Any, *, keep: bool = False) -> None:
        """A message on the bus: to every client subscribed to the topic."""
        data = json.dumps(payload).encode()
        with self.lock:
            if keep:
                self.kept[topic] = payload
            ids = {i for i, channel in self.channels.items() if channel["topic"] == topic}
            for client in self.clients:
                for sub, channel in client.subscriptions.items():
                    if channel in ids:
                        client.send(struct.pack("<BIQ", 0x01, sub, time.time_ns()) + data)

    def add_service(self, name: str, handler: Callable[[Any], Any], service_type: str = "json") -> int:
        with self.lock:
            service = {"id": next(self._ids), "name": name, "type": service_type, "handler": handler}
            self.services[service["id"]] = service
            for client in self.clients:
                client.json({"op": "advertiseServices", "services": [_advertised(service)]})
            return service["id"]

    def remove_service(self, name: str) -> None:
        with self.lock:
            ids = [i for i, service in self.services.items() if service["name"] == name]
            for i in ids:
                del self.services[i]
            for client in self.clients:
                client.json({"op": "unadvertiseServices", "serviceIds": ids})

    def send_all(self, message: dict[str, Any] | bytes) -> None:
        """Any message to every client: a status, a time, an op from a newer server."""
        with self.lock:
            for client in self.clients:
                client.send(message if isinstance(message, bytes) else json.dumps(message))

    def drop_clients(self) -> None:
        """The bridge goes away: every connection closes."""
        with self.lock:
            clients = list(self.clients)
        for client in clients:
            client.ws.close()

    def subscribed(self) -> list[str]:
        """The topics clients are subscribed to now, sorted, once per subscription."""
        with self.lock:
            return sorted(
                self.channels[channel]["topic"]
                for client in self.clients
                for channel in client.subscriptions.values()
                if channel in self.channels
            )

    def count(self, op: str) -> int:
        with self.lock:
            return sum(1 for message in self.ops if message.get("op") == op)

    def wait_for(self, ready: Callable[[], Any], timeout: float = 3.0) -> None:
        deadline = time.monotonic() + timeout
        while not ready():
            if time.monotonic() > deadline:
                raise AssertionError("the fake bridge waited in vain")
            time.sleep(0.005)

    def close(self) -> None:
        self.drop_clients()
        self._server.shutdown()
        self._thread.join(3)

    # The server's side of the protocol.

    def _http(self, connection: ServerConnection, request: Any) -> Any:
        """A plain GET on the same port, as the bridge serves pages: /pip/ when it has one."""
        if request.headers.get("Upgrade", "").lower() == "websocket":
            return None
        if request.path == "/pip/" and self.pip_page is not None:
            response = connection.respond(200, self.pip_page)
            response.headers["Content-Type"] = "text/html; charset=utf-8"
            return response
        return connection.respond(404, "not here\n")

    def _handle(self, ws: ServerConnection) -> None:
        client = Client(ws)
        with self.lock:  # nothing else reaches this client before its hello
            self.clients.append(client)
            if self.hello:
                client.json(
                    {
                        "op": "serverInfo",
                        "name": "fake lamp-bridge",
                        "capabilities": self.capabilities,
                        "supportedEncodings": self.encodings,
                        "metadata": self.metadata,
                        "sessionId": "1",
                    }
                )
                client.json({"op": "advertise", "channels": list(self.channels.values())})
                if "services" in self.capabilities:
                    client.json(
                        {"op": "advertiseServices", "services": [_advertised(s) for s in self.services.values()]}
                    )
        try:
            for message in ws:
                if isinstance(message, str):
                    self._on_text(client, message)
                else:
                    self._on_binary(client, message)
        except ConnectionClosed:
            pass
        finally:
            with self.lock:
                self.clients.remove(client)

    def _violation(self, client: Client, text: str) -> None:
        with self.lock:
            self.violations.append(text)
        client.json({"op": "status", "level": 2, "message": text})

    def _on_text(self, client: Client, text: str) -> None:
        try:
            message = json.loads(text)
            op = message["op"]
        except (ValueError, TypeError, KeyError):
            self._violation(client, f"not a JSON object with an op: {text[:80]!r}")
            return
        with self.lock:
            self.ops.append(message)
            if op == "subscribe":
                self._subscribe(client, message)
            elif op == "unsubscribe":
                for sub in message.get("subscriptionIds", []):
                    if sub in client.subscriptions:
                        del client.subscriptions[sub]
                    elif sub not in client.ended:  # one the server dropped is a fair race
                        self._violation(client, f"unsubscribe of unknown subscription {sub}")
            elif op == "advertise":
                self._client_advertise(client, message)
            elif op == "unadvertise":
                for channel in message.get("channelIds", []):
                    if client.channels.pop(channel, None) is None:
                        self._violation(client, f"unadvertise of unknown client channel {channel}")
            else:
                self._violation(client, f"unexpected op {op!r}")

    def _subscribe(self, client: Client, message: dict[str, Any]) -> None:
        for each in message.get("subscriptions", []):
            sub, channel = each.get("id"), each.get("channelId")
            if not isinstance(sub, int) or not isinstance(channel, int):
                self._violation(client, f"a subscription without integer ids: {each}")
            elif sub in client.subscriptions or sub in client.ended:
                self._violation(client, f"subscription id {sub} used twice")
            elif channel not in self.channels:
                self._violation(client, f"subscribe to unknown channel {channel}")
            elif channel in client.subscriptions.values():
                self._violation(client, f"a second subscription to channel {channel}")
            else:
                client.subscriptions[sub] = channel
                topic = self.channels[channel]["topic"]
                if topic in self.kept:  # the bridge sends the kept value first
                    data = json.dumps(self.kept[topic]).encode()
                    client.send(struct.pack("<BIQ", 0x01, sub, time.time_ns()) + data)

    def _client_advertise(self, client: Client, message: dict[str, Any]) -> None:
        if "clientPublish" not in self.capabilities:
            self._violation(client, "advertise without the clientPublish capability")
            return
        for channel in message.get("channels", []):
            cid = channel.get("id")
            if not isinstance(cid, int) or cid in client.channels:
                self._violation(client, f"a client channel id missing or used twice: {channel}")
            elif not isinstance(channel.get("topic"), str) or not channel["topic"]:
                self._violation(client, f"a client channel without a topic: {channel}")
            elif channel.get("encoding") not in self.encodings:
                self._violation(client, f"a client channel in an encoding not offered: {channel}")
            elif not isinstance(channel.get("schemaName"), str):
                self._violation(client, f"a client channel without a schemaName: {channel}")
            elif channel["topic"] in self.refused_topics:
                # As lamp-bridge (dev/bridge/src/client.rs, advertise): the bus would not take a
                # publisher there, so it says why in an error status and takes no channel.
                client.refused.add(cid)
                client.json({"op": "status", "level": 2, "message": f"{channel['topic']}: {self.refused_topics[channel['topic']]}"})
            elif (why := self._kind_refused(channel)) is not None:
                client.refused.add(cid)  # as lamp-bridge at 9df893894e (#9491): said, no channel
                client.json({"op": "status", "level": 2, "message": why})
            else:
                client.channels[cid] = channel

    def _kind_refused(self, channel: dict[str, Any]) -> str | None:
        """Why lamp-bridge refuses a client channel's ``lamp_kind`` (#9491, first/kit-topics at
        9df893894e, client.rs advertise): a word but latest or event, or the other kind than the
        bus declares the topic. None when it takes it (no lamp_kind: the bus's own, else event)."""
        asked = channel.get("lamp_kind")
        if asked is None:
            return None
        if asked not in ("latest", "event"):
            return f"channel {channel['id']}: lamp_kind is latest or event, not {asked}"
        declared = next((each.get("lamp_kind") for each in self.channels.values() if each["topic"] == channel["topic"]), None)
        if asked == "latest" and declared == "event":
            return f"{channel['topic']} is declared event: it keeps no value"
        if asked == "event" and declared == "latest":
            return f"{channel['topic']} is declared latest: it keeps its value"
        return None

    def _on_binary(self, client: Client, data: bytes) -> None:
        if not data:
            self._violation(client, "an empty binary message")
        elif data[0] == 0x01 and len(data) >= 5:  # client message data
            (channel,) = struct.unpack_from("<I", data, 1)
            advertised = client.channels.get(channel)
            if advertised is None and channel in client.refused:  # as the bridge warns
                client.json({"op": "status", "level": 1, "message": f"channel {channel} was not advertised"})
                return
            if advertised is None:
                self._violation(client, f"message data on unadvertised client channel {channel}")
                return
            try:
                payload = json.loads(data[5:])
            except ValueError:
                self._violation(client, "a published message that is not JSON")
                return
            topic = advertised["topic"]
            latest = advertised.get("lamp_kind") == "latest"  # a topic it keeps the newest of (#9491)
            with self.lock:
                self.published.append((topic, payload))
                # The bridge puts it on the bus; its next rescan finds a new topic (here at once).
                if not any(c["topic"] == topic for c in self.channels.values()):
                    self.add_topic(topic, advertised["schemaName"], kind=advertised.get("lamp_kind"))
            self.emit(topic, payload, keep=latest)
            for hear in list(self.on_publish):
                hear(topic, payload)
        elif data[0] == 0x02 and len(data) >= 13:  # service call request
            service_id, call_id, length = struct.unpack_from("<III", data, 1)
            encoding = data[13 : 13 + length].decode()
            service = self.services.get(service_id)
            failure = {"op": "serviceCallFailure", "serviceId": service_id, "callId": call_id}
            if service is None:
                self._violation(client, f"a call to unknown service {service_id}")
                client.json(dict(failure, message="no such service"))
                return
            if encoding not in self.encodings:
                self._violation(client, f"a call in an encoding not offered: {encoding}")
                client.json(dict(failure, message="encoding not supported"))
                return
            try:
                request = json.loads(data[13 + length :])
            except ValueError:
                self._violation(client, "a service request that is not JSON")
                client.json(dict(failure, message="not JSON"))
                return
            with self.lock:
                self.calls.append((service["name"], request))
            threading.Thread(
                target=self._answer, args=(client, service, call_id, encoding, request), daemon=True
            ).start()
        else:
            self._violation(client, f"a binary message the spec has no client opcode for: {data[:5]!r}")

    def _answer(self, client: Client, service: dict[str, Any], call_id: int, encoding: str, request: Any) -> None:
        try:
            response = service["handler"](request)
        except Exception as e:
            client.json({"op": "serviceCallFailure", "serviceId": service["id"], "callId": call_id, "message": str(e)})
            return
        if response is NO_ANSWER:
            return
        name = encoding.encode()
        header = struct.pack("<BIII", 0x03, service["id"], call_id, len(name))
        client.send(header + name + json.dumps(response).encode())


def _advertised(service: dict[str, Any]) -> dict[str, Any]:
    def schema(part: str) -> dict[str, Any]:
        name = f"{service['type']}_{part}"
        return {"encoding": "json", "schemaName": name, "schemaEncoding": "jsonschema", "schema": "{}"}

    return {
        "id": service["id"],
        "name": service["name"],
        "type": service["type"],
        "request": schema("Request"),
        "response": schema("Response"),
    }
