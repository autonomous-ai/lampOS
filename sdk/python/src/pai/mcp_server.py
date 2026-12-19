"""``pai mcp``: one robot as MCP tools, on stdio, over the kit's door.

An agent on your computer (Claude Code, say) starts it and gets one tool per service in
``catalog.json``, and three to look at topics. Nothing beyond the kit: the stdio side of MCP is
newline-delimited JSON-RPC, written out here, so the wheel the robot serves needs nothing more.

Two things are off unless asked for:

* ``--allow-actions``: whatever moves, speaks, lights, deploys, removes, spends a model call or
  writes. Without it those tools are not listed, and a call of one is refused.
* ``--allow-private``: what holds the words heard and said, pictures, faces or what is known of
  the people at the robot, which an agent would send on to its model. Even then a picture or
  sound inside a message is given as its size; camera/jpeg's picture only when a call asks for it.

This keeps an agent from doing either by accident. It is not a lock: the kit's door itself asks
no password, and a program of yours deployed to the robot can read all of it.
"""

from __future__ import annotations

import json
import re
import sys
import threading
from concurrent.futures import ThreadPoolExecutor
from typing import Any, BinaryIO, Callable

from . import client
from ._catalog import catalog
from ._compat import current
from ._version import __version__
from .errors import LampError, NotConnected

PROTOCOL_VERSIONS = ("2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25")

# One result's text is at most this long: an agent reads every byte of it.
MOST_RESULT = 64 * 1024
MOST_MESSAGES = 20
MOST_SECONDS = 30.0
CALL_SECONDS = 60.0

# -- services: every one in the catalog is named here (tests/test_mcp.py) --------------------

# Looking only.
READ_SERVICES = frozenset({"actions/tools", "apps/list", "apps/logs", "skills/check", "skills/list", "skills/tools"})
# What each of the others does, said at the head of its description. A service named in neither
# counts as an action.
ACTION_SERVICES = {
    "actions/call": "Changes the robot (light, volume, timers)",
    "apps/deploy": "Deploys and runs a program on the robot",
    "apps/remove": "Removes a program",
    "apps/start": "Runs a program",
    "apps/stop": "Stops a program",
    "body/gaze": "Moves the robot",
    "body/mood": "Moves the robot",
    "eyes/who": "Reads or changes the faces the robot knows",
    "robot/socket": "Writes to one of the robot's sockets",
    "schedule/call": "Reads or changes timers and reminders",
    "skills/call": "Runs a skill, which may move, light or speak",
    "skills/push": "Deploys a skill to the robot",
    "skills/remove": "Removes a skill",
    "tasks/call": "Reads or changes work handed to the robot's agent",
    "think/fast": "Spends a model call",
    "think/slow": "Starts the robot's agent on a job",
    "voice/say": "Speaks aloud in the room",
}
# Their answers hold people's words, faces or what programs logged of them.
PRIVATE_SERVICES = frozenset({"apps/logs", "eyes/who", "robot/socket", "schedule/call", "tasks/call"})
# actions/call's functions that answer with nothing of a person's. Any other (the reminders
# read back, or one newer than this kit) needs --allow-private too.
PLAIN_FUNCTIONS = ("light_", "volume_")
PLAIN_FUNCTION_NAMES = frozenset({"set_reminder", "set_timer"})
# Cannot be undone by another call.
DESTRUCTIVE_SERVICES = frozenset({"apps/deploy", "apps/remove", "robot/socket", "skills/push", "skills/remove"})

# -- topics: every one in the catalog is in one of the two (tests/test_mcp.py) ---------------

PUBLIC_TOPICS = frozenset("""
account/state actions/coverage actions/done addon/ask addon/decision air/state apps/help apps/installed
apps/remembered apps/tools apps/took apps/triggers board/heat board/state body/gesture body/hand
body/joint_states body/limits body/stand_asked body/unplug_cancel body/unplug_request body/unplug_state
character/energy controls/gesture
controls/pet controls/state controls/touch controls/touch_state diagnostics ears/classes ears/level
ears/sudden expression/body expression/light expression/rest_request expression/rest_state
expression/sleep_claim expression/state expression/unplug_state eyes/camera_closed eyes/light eyes/near goals/set goals/state robot/health robot/online
robot/pause robot/selftest robot/shutdown_request light/command light/drawn light/mark light/mark_drawn
light/outranked light/reached light/request light/state light/test logs mood/nudge mood/state name/heard
name/near name/rising output/caps peek/monitor privacy/observation privacy/state privacy/switch reports/request
reports/state ring/unplug_state room/presence room/state selftest/speaker selftest/speaker/request skills/events
speaker/state speaker/volume stop/heard update/check update/engine_install update/status voice/activity
voice/camera_permit voice/link voice/mute voice/permission voice/playout voice/privacy voice/progress voice/remarked
voice/sound voice/state voice/timing voice/turn voice/turn_accounting voice/turn_record voice/turn_time
""".split())
PRIVATE_TOPICS = frozenset("""
body/gaze_command body/mood_command brain/events memory/forget_calls skills/holds skills/tools
addon/proposal apps/call apps/called apps/context apps/remember apps/said apps/trigger attachments/arrived consent/state
attention/addressed camera/image camera/jpeg chat/in chat/out devices/answer devices/ask devices/event
humans/bodies/tracked humans/doing humans/doing_more humans/doing_seen humans/faces/tracked humans/familiar humans/gestures humans/hands/tracked
humans/hands/wanted humans/posture memory/forgot memory/rules messages/out mic1/audio
mic2/audio mic2/sleep_audio onboarding/pending policy/decisions room/activity room/stood_up schedule/due seen/opt_in
skills/ask skills/tasks speaker/audio speaker1/play tasks/engines tasks/status tasks/step think/slow/events voice/arrival
voice/decision voice/exchange voice/heard voice/line voice/said voice/tone world/state
""".split())

# Publishing on these grants or takes away what the robot may see and hear.
PERMISSION_TOPICS = ("privacy/", "voice/permission", "voice/camera_permit")
# camera/jpeg is the one topic whose picture robot_read gives, and so many of them at most.
PICTURE_TOPIC = "camera/jpeg"
MOST_PICTURES = 4
# A long run of base64, bare or as a data: address, is a picture or a sound.
_MEDIA = re.compile(r"(data:[\w.+/-]+;base64,)?[A-Za-z0-9+/_-]{256,}={0,2}")

ACTIONS_FLAG = "--allow-actions"
PRIVATE_FLAG = "--allow-private"


class Refused(Exception):
    """A call this server won't make, or an argument it can't take: told to the agent."""


class NoSuchTool(Exception):
    """tools/call named no tool of this server."""


class WithPictures:
    """A tool's answer and the pictures that go beside its words."""

    def __init__(self, answer: Any, pictures: list[str]) -> None:
        self.answer = answer
        self.pictures = pictures


def _without_media(value: Any) -> Any:
    """``value`` with each picture or sound in it replaced by its size."""
    if isinstance(value, str):
        return {"omitted": "a picture or sound", "base64_characters": len(value)} if _MEDIA.fullmatch(value) else value
    if isinstance(value, dict):
        return {key: _without_media(each) for key, each in value.items()}
    if isinstance(value, list):
        return [_without_media(each) for each in value]
    return value


def is_private_topic(topic: str) -> bool:
    """A topic not known to be harmless is private: a program's own, or one newer than this kit."""
    return current(topic) not in PUBLIC_TOPICS


def tool_name(service: str) -> str:
    return service.replace("/", "_")


def _services() -> dict[str, dict[str, Any]]:
    return {name: entry for name, entry in catalog()["services"].items() if "refused" not in entry}


def _type_schema(said: str) -> dict[str, Any]:
    """The JSON Schema of a catalog field's type, such as "integer 0 to 9" or "object or null"."""
    said = said.strip()
    if said.startswith("JSON"):
        return {}
    kinds = [word for word in ("string", "object", "boolean", "integer", "number", "array") if re.search(rf"\b{word}\b", said)]
    if not kinds:
        return {}
    if said.endswith("or null"):
        return {"type": [kinds[0], "null"]}
    schema: dict[str, Any] = {"type": kinds[0]}
    bounds = re.search(r"(\d+) to (\d+)", said)
    if bounds:
        schema["minimum"], schema["maximum"] = int(bounds[1]), int(bounds[2])
    elif said.startswith("unsigned"):
        schema["minimum"] = 0
    return schema


def _input_schema(entry: dict[str, Any]) -> dict[str, Any]:
    fields = entry.get("request") or []
    properties = {}
    open_ended = False
    for field in fields:
        if field["name"] == "…":  # more fields, which depend on the op
            open_ended = True
            continue
        properties[field["name"]] = {**_type_schema(field.get("type", "")), "description": field.get("meaning", "")}
    schema: dict[str, Any] = {"type": "object", "properties": properties, "additionalProperties": open_ended}
    example = (entry.get("example") or {}).get("request")
    if open_ended and example:
        schema["examples"] = [example]
    return schema


def _object(properties: dict[str, Any], required: tuple[str, ...] = ()) -> dict[str, Any]:
    return {"type": "object", "properties": properties, "required": list(required), "additionalProperties": False}


class Server:
    def __init__(
        self,
        target: str,
        *,
        actions: bool = False,
        private: bool = False,
        connect: Callable[[str], client.Lamp] = client.connect,
    ) -> None:
        self.target = target
        self.actions = actions
        self.private = private
        self._connect = connect
        self._lamp: client.Lamp | None = None
        self._lock = threading.Lock()

    # -- the robot ------------------------------------------------------------------------

    def lamp(self) -> client.Lamp:
        """The one connection, made at the first call that needs it and again after one is lost."""
        with self._lock:
            if self._lamp is None or self._lamp.closed:
                self._lamp = self._connect(self.target)
            return self._lamp

    def close(self) -> None:
        with self._lock:
            if self._lamp is not None:
                self._lamp.close()
                self._lamp = None

    # -- the tools -----------------------------------------------------------------------

    def _why_not(self, service: str) -> str | None:
        """The flags ``service`` still needs, or None when it may be called."""
        need = []
        if service not in READ_SERVICES and not self.actions:
            need.append(ACTIONS_FLAG)
        if service in PRIVATE_SERVICES and not self.private:
            need.append(PRIVATE_FLAG)
        return " and ".join(need) or None

    def tools(self) -> list[dict[str, Any]]:
        """tools/list, from the packaged catalog alone: no robot is asked."""
        read = {"readOnlyHint": True, "openWorldHint": False}
        private = "" if self.private else f" Topics with people's words, pictures or faces need {PRIVATE_FLAG}."
        picture = {
            "picture": {
                "type": "boolean",
                "default": False,
                "description": f"Also the picture itself, for {PICTURE_TOPIC} only, {MOST_PICTURES} at most.",
            }
        } if self.private else {}
        found = [
            {
                "name": "robot_topics",
                "description": "The robot's topics (its live facts), each with what it is." + private,
                "inputSchema": _object({"filter": {"type": "string", "description": "Only names holding this."}}),
                "annotations": read,
            },
            {
                "name": "robot_describe",
                "description": "A topic's or service's fields and an example.",
                "inputSchema": _object({"name": {"type": "string", "description": "Such as light/state."}}, ("name",)),
                "annotations": read,
            },
            {
                "name": "robot_read",
                "description": "A topic's messages: its kept value at once, else what comes while listening. "
                "A picture or sound in one is given as its size." + private,
                "inputSchema": _object(
                    {
                        "topic": {"type": "string"},
                        "count": {"type": "integer", "minimum": 1, "maximum": MOST_MESSAGES, "default": 1},
                        "seconds": {"type": "number", "minimum": 0.1, "maximum": MOST_SECONDS, "default": 3},
                        **picture,
                    },
                    ("topic",),
                ),
                "annotations": read,
            },
        ]
        if self.actions:
            found.append(
                {
                    "name": "robot_publish",
                    "description": "Changes the robot. Publish one message on a topic, as a program on the robot does.",
                    "inputSchema": _object(
                        {"topic": {"type": "string"}, "message": {"description": "Any JSON, as robot_describe shows."}},
                        ("topic", "message"),
                    ),
                    "annotations": {"readOnlyHint": False, "destructiveHint": True, "openWorldHint": False},
                }
            )
        for service, entry in sorted(_services().items()):
            if self._why_not(service):
                continue
            does = ACTION_SERVICES.get(service, "Changes the robot") if service not in READ_SERVICES else ""
            found.append(
                {
                    "name": tool_name(service),
                    "description": (f"{does}. " if does else "") + f"{service}: {entry['summary']}",
                    "inputSchema": _input_schema(entry),
                    "annotations": read
                    if service in READ_SERVICES
                    else {"readOnlyHint": False, "destructiveHint": service in DESTRUCTIVE_SERVICES, "openWorldHint": False},
                }
            )
        return found

    def call(self, name: str, args: dict[str, Any]) -> Any:
        """One tool's answer. Raises NoSuchTool, Refused or LampError."""
        if name in {"lamp_topics", "lamp_describe", "lamp_read", "lamp_publish", "lamp_socket"}:
            name = "robot_" + name[5:]
        if name == "robot_topics":
            return self._topics(**self._take(args, ("filter",)))
        if name == "robot_describe":
            return self._describe(**self._take(args, ("name",), ("name",)))
        if name == "robot_read":
            return self._read(**self._take(args, ("topic", "count", "seconds", "picture"), ("topic",)))
        if name == "robot_publish":
            return self._publish(**self._take(args, ("topic", "message"), ("topic", "message")))
        service = next((each for each in _services() if tool_name(each) == name), None)
        if service is None:
            raise NoSuchTool(name)
        return self._service(service, args)

    @staticmethod
    def _take(args: dict[str, Any], known: tuple[str, ...], needed: tuple[str, ...] = ()) -> dict[str, Any]:
        unknown = sorted(set(args) - set(known))
        if unknown:
            raise Refused(f"unknown argument {', '.join(unknown)}; this tool takes {', '.join(known)}")
        missing = [each for each in needed if each not in args]
        if missing:
            raise Refused(f"missing argument {', '.join(missing)}")
        return args

    def _topics(self, filter: str = "") -> Any:
        if not isinstance(filter, str):
            raise Refused("filter is a string")
        known = {name: entry["summary"] for name, entry in catalog()["topics"].items()}
        try:  # a program's own topics are on the robot and not in the catalog
            for each in self.lamp().topics():
                known.setdefault(each["topic"], f"({each['type']}, not in this PhysicalAI SDK's reference)")
            note = None
        except LampError as error:
            note = f"the reference's topics only, the robot wasn't reached: {error}"
        shown = [
            {"topic": name, "summary": summary, **({"needs": PRIVATE_FLAG} if is_private_topic(name) and not self.private else {})}
            for name, summary in sorted(known.items())
            if filter in name
        ]
        return {"topics": shown, **({"note": note} if note else {})}

    def _describe(self, name: str) -> Any:
        for part in ("topics", "services"):
            entry = catalog()[part].get(current(name)) if isinstance(name, str) else None
            if entry is not None:
                return {"name": name, "is": part[:-1], **entry}
        raise Refused(f"no topic or service {name!r} in this PhysicalAI SDK's reference; robot_topics lists the topics")

    def _read(self, topic: str, count: int = 1, seconds: float = 3.0, picture: bool = False) -> Any:
        if not isinstance(topic, str):
            raise Refused("topic is a string")
        if type(count) is not int or not 1 <= count <= MOST_MESSAGES:
            raise Refused(f"count is a whole number, 1 to {MOST_MESSAGES}")
        if type(seconds) not in (int, float) or not 0.1 <= seconds <= MOST_SECONDS:
            raise Refused(f"seconds is a number, 0.1 to {MOST_SECONDS:g}")
        if is_private_topic(topic) and not self.private:
            raise Refused(
                f"{topic} may hold people's words, pictures or faces, which you would pass to your model; "
                f"the person starts pai mcp with {PRIVATE_FLAG} to allow it"
            )
        if type(picture) is not bool:
            raise Refused("picture is true or false")
        if picture and topic != PICTURE_TOPIC:
            raise Refused(f"picture is for {PICTURE_TOPIC} alone")
        if picture and count > MOST_PICTURES:
            raise Refused(f"count is {MOST_PICTURES} at most with picture")
        messages: list[Any] = []
        pictures: list[str] = []
        lamp = self.lamp()
        try:
            with lamp.listen(topic, seconds=seconds) as listening:
                for message in listening:
                    if isinstance(message, (bytes, bytearray)):
                        message = {"binary_bytes": len(message), "note": "not JSON: read it with the library"}
                    elif picture and isinstance(message, dict) and isinstance(message.get("data"), str):
                        pictures.append(message["data"])
                    messages.append(_without_media(message))
                    if len(messages) >= count:
                        break
        except ValueError as error:
            raise Refused(str(error)) from None
        if lamp.closed:
            raise NotConnected("the connection to the robot ended while reading")
        answer = {"topic": topic, "messages": messages}
        return WithPictures(answer, pictures) if pictures else answer

    def _publish(self, topic: str, message: Any) -> Any:
        if not self.actions:
            raise Refused(f"publishing changes the robot; the person starts pai mcp with {ACTIONS_FLAG} to allow it")
        if not isinstance(topic, str):
            raise Refused("topic is a string")
        if topic.startswith(PERMISSION_TOPICS) and not self.private:
            raise Refused(f"{topic} is about what the robot may see and hear; the person starts pai mcp with {PRIVATE_FLAG} to allow it")
        try:
            self.lamp().publish(topic, message)
        except ValueError as error:
            raise Refused(str(error)) from None
        return {"sent": True, "note": "a bridge refusal is not reported back; read the state to see it took"}

    def _service(self, service: str, args: dict[str, Any]) -> Any:
        need = self._why_not(service)
        if need:
            raise Refused(f"{service} is off: the person starts pai mcp with {need} to allow it")
        schema = _input_schema(_services()[service])
        if not schema["additionalProperties"]:
            self._take(args, tuple(schema["properties"]))
        if service == "actions/call" and not self.private:
            function = args.get("name")
            if not (isinstance(function, str) and (function.startswith(PLAIN_FUNCTIONS) or function in PLAIN_FUNCTION_NAMES)):
                raise Refused(
                    f"{function} may read back people's reminders or words; "
                    f"the person starts pai mcp with {PRIVATE_FLAG} to allow it"
                )
        try:
            lamp = self.lamp()
            played = client._gesture_or_move(args) if service == "body/mood" else None
            if played and any(each["topic"] == "body/gesture" for each in lamp.topics()):
                # "sent" says only that the body has it: its word says whether it played, and a drop
                # is a failure the agent must see (ServiceError, with the body's reason).
                return lamp._played(args, played, CALL_SECONDS)
            return lamp.call(service, args, timeout=CALL_SECONDS)
        except (TypeError, ValueError) as error:
            raise Refused(str(error)) from None

    # -- JSON-RPC ------------------------------------------------------------------------

    def instructions(self) -> str:
        return (
            f"One lamp ({self.target}). robot_topics and robot_read look; robot_describe gives fields. "
            + ("You may change it: it is in a room with people, so move and speak only as asked. "
               if self.actions else f"Read-only: nothing here moves or speaks ({ACTIONS_FLAG} would). ")
            + ("" if self.private else f"Words heard and said, pictures and faces are not given ({PRIVATE_FLAG} would).")
        )

    def result(self, name: str, args: dict[str, Any]) -> dict[str, Any]:
        """A tools/call result; a failure is one too, with isError, for the agent to read."""
        pictures: list[str] = []
        try:
            answer = self.call(name, args)
            if isinstance(answer, WithPictures):
                answer, pictures = answer.answer, answer.pictures
            said = json.dumps(answer, ensure_ascii=False)
            failed = False
        except Refused as error:
            said, failed = str(error), True
        except NotConnected as error:
            said, failed = f"the robot wasn't reached: {error}. Check the address and network with pai doctor.", True
        except LampError as error:
            said, failed = str(error), True
        if len(said) > MOST_RESULT:
            said = said[:MOST_RESULT] + f"\n(cut: {len(said)} characters in all)"
        images = [{"type": "image", "data": each, "mimeType": "image/jpeg"} for each in pictures]
        return {"content": [{"type": "text", "text": said}, *images], "isError": failed}

    def handle(self, message: Any) -> dict[str, Any] | None:
        """The reply to one message, or None for one that takes none."""
        if not isinstance(message, dict) or not isinstance(message.get("method"), str):
            if isinstance(message, dict) and ("result" in message or "error" in message):
                return None  # a reply to a request we never make
            return _error(None, -32600, "not a request")
        method, ident, params = message["method"], message.get("id"), message.get("params") or {}
        if "id" not in message:
            return None  # a notification: initialized, cancelled
        if not isinstance(params, dict):
            return _error(ident, -32602, "params is an object")
        if method == "initialize":
            asked = params.get("protocolVersion")
            return _reply(
                ident,
                {
                    "protocolVersion": asked if asked in PROTOCOL_VERSIONS else PROTOCOL_VERSIONS[-1],
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "pai-mcp", "version": __version__},
                    "instructions": self.instructions(),
                },
            )
        if method == "ping":
            return _reply(ident, {})
        if method == "tools/list":
            return _reply(ident, {"tools": self.tools()})
        if method == "tools/call":
            name, args = params.get("name"), params.get("arguments")
            args = {} if args is None else args
            if not isinstance(name, str) or not isinstance(args, dict):
                return _error(ident, -32602, "tools/call takes a name and an arguments object")
            try:
                return _reply(ident, self.result(name, args))
            except NoSuchTool:
                return _error(ident, -32602, f"no tool {name}")
        return _error(ident, -32601, f"no method {method}")


def _reply(ident: Any, result: Any) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": ident, "result": result}


def _error(ident: Any, code: int, message: str) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": ident, "error": {"code": code, "message": message}}


def serve(server: Server, reading: BinaryIO, writing: BinaryIO) -> None:
    """Answer ``reading``'s messages, one a line, until it ends. Tool calls run beside each
    other, four at most, so a long read holds up neither a ping nor the next call."""
    one_writer = threading.Lock()

    def send(reply: dict[str, Any] | None) -> None:
        if reply is not None:
            line = json.dumps(reply, ensure_ascii=True, separators=(",", ":")).encode() + b"\n"
            with one_writer:
                writing.write(line)
                writing.flush()

    def answer(message: Any) -> None:
        try:
            send(server.handle(message))
        except Exception as error:  # a bug answers its request and the server goes on
            print(f"pai mcp: {type(error).__name__}: {error}", file=sys.stderr)
            send(_error(message.get("id"), -32603, f"{type(error).__name__}: {error}"))

    with ThreadPoolExecutor(max_workers=4, thread_name_prefix="pai-mcp") as pool:
        for line in iter(reading.readline, b""):
            if not line.strip():
                continue
            try:
                message = json.loads(line)
            except (ValueError, RecursionError):
                send(_error(None, -32700, "not JSON"))
                continue
            if isinstance(message, dict) and message.get("method") == "tools/call":
                pool.submit(answer, message)
            elif isinstance(message, dict):
                answer(message)
            else:
                send(_error(None, -32600, "not a request"))
    server.close()


def try_once(target: str, words: list[str], *, actions: bool, private: bool, as_json: bool = False) -> int:
    """`pai mcp --try`: one tool as an agent would call it, its answer laid out for a person; with
    no tool named, the ones these flags offer. 1 when the tool says it failed."""
    server = Server(target, actions=actions, private=private)
    if not words:
        for tool in server.tools():
            print(json.dumps(tool) if as_json else tool["name"])
        return 0
    if len(words) > 2:
        raise ValueError("--try takes a tool and one quoted JSON object")
    try:
        args = json.loads(words[1]) if len(words) == 2 else {}
    except ValueError as error:
        raise ValueError(f"the tool's arguments aren't JSON: {error}") from None
    if not isinstance(args, dict):
        raise ValueError('the tool\'s arguments are a JSON object, such as {"text": "Hello"}')
    try:
        result = server.result(words[0], args)
    except NoSuchTool:
        raise ValueError(f"no tool {words[0]}; pai mcp --try lists them") from None
    finally:
        server.close()
    failed = result["isError"]
    if as_json:
        print(json.dumps(result, ensure_ascii=False))
        return int(failed)
    said = result["content"][0]["text"]
    try:
        said = json.dumps(json.loads(said), ensure_ascii=False, indent=2)
    except ValueError:
        pass  # a failure's words, or an answer cut short
    print(f"pai: {words[0]}: {said}" if failed else said, file=sys.stderr if failed else sys.stdout)
    if len(result["content"]) > 1:
        print(f"({len(result['content']) - 1} picture(s) an agent would get)", file=sys.stderr)
    return int(failed)


def run(target: str, *, actions: bool, private: bool) -> None:
    reading, writing = sys.stdin.buffer, sys.stdout.buffer
    # Only the protocol goes to stdout; anything else printed would break it.
    sys.stdout = sys.stderr
    try:
        serve(Server(target, actions=actions, private=private), reading, writing)
    finally:
        sys.stdout = sys.__stdout__
