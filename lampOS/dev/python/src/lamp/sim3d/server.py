"""The simulated lamp in 3D (lm sim --3d): MuJoCo's body behind the bridge's protocol, with a
page that shows it, on one local port. It answers as lm sim (lamp.testing) and a lamp's bridge do."""

import argparse
import asyncio
import base64
import contextlib
import http.client
import json
import logging
import math
import mimetypes
import os
import shutil
import socket
import sys
import tempfile
import threading
import time
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit

from websockets.asyncio.server import serve
from websockets.datastructures import Headers
from websockets.exceptions import InvalidMessage
from websockets.http11 import Response

from ..testing import (
    AGENT_PACE,
    ANSWER,
    LIGHT_COLOUR_TOOL,
    PROGRESS,
    RING_REPEAT,
    RING_TICK,
    SAY_SECONDS,
    SAY_SECONDS_A_CHARACTER,
    STORE,
    _think_fast,
)
from .apps import Apps
from .camera import View
from .camera import stream as stream_camera
from .protocol import SUBPROTOCOL, Bridge
from .ring import Ring
from .scene import activity, music_playing, sound_classes
from .world import COLOURS, Desk, move_refusal

VIEW_PAGE = Path(__file__).with_name("view.html").read_bytes()

AIR = {
    "pm1_0": 2.0,
    "pm2_5": 3.0,
    "pm4_0": 4.0,
    "pm10": 5.0,
    "humidity": 46.0,
    "temperature": 24.0,
    "co2_ppm": 540,
    "feel": "fresh",
}

def local_reply(prompt):
    """An explicit deterministic stand-in, never a model-quality claim."""
    words = prompt.casefold()
    if any(word in words for word in ("goodbye", "leaving", "see you", "farewell")):
        return "See you later. Take care!"
    if any(word in words for word in ("stretch", "break", "rest")):
        return "Time for a short stretch."
    if any(word in words for word in ("hello", "greet", "welcome", "return")):
        return "Hello! It's good to see you at the desk."
    return "Simulated reply: " + " ".join(prompt.split())[:120]


class IgnoreEmptyProbe(logging.Filter):
    def filter(self, record):
        error = record.exc_info[1] if record.exc_info else None
        cause = error.__cause__ if isinstance(error, InvalidMessage) else None
        # lm find/doctor connect and close without an HTTP request. Keep all other errors.
        return not (isinstance(cause, EOFError)
                    and str(cause) == "connection closed while reading HTTP request line")


def model_reply(prompt, system, key):
    body = {
        "model": os.environ.get("LAMP_SIM_MODEL", "gpt-4o-mini"),
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
    }
    connection = http.client.HTTPSConnection("api.openai.com", timeout=12)
    try:
        connection.request(
            "POST",
            "/v1/chat/completions",
            json.dumps(body).encode(),
            {"Content-Type": "application/json", "Authorization": "Bearer " + key},
        )
        reply = connection.getresponse()
        if reply.status != 200:
            raise ValueError(f"model returned HTTP {reply.status}")
        data = json.loads(reply.read(1024 * 1024))
        text = data["choices"][0]["message"]["content"]
        if not isinstance(text, str) or not text.strip():
            raise ValueError
        return text
    except (KeyError, TypeError, IndexError, http.client.HTTPException, OSError, ValueError) as exc:
        raise ValueError("could not obtain a think/fast model reply") from exc
    finally:
        connection.close()


class Simulator:
    def __init__(self, silent=False, moves=(), fast=False):
        self.desk = Desk(moves)
        self.fast = fast  # the stubs answer at once (say, think slow, the ring's word); the body keeps its time
        self.view = View()
        self.task = 41  # think slow's task numbers, from lm sim's 42 on
        self.jobs = set()
        self.apps = None
        self.apps_error = "apps require lampos-kit installed in the simulator interpreter"
        self.bridge = Bridge(self.call, self.receive)
        self.ring = Ring("sim-" + self.bridge.session, self.desk.light)
        self.sequence = 0
        self.thinking = 0
        self.speaking = False
        self.listening_until = 0
        self.voice = "resting"
        self.speech_lock = asyncio.Lock()
        self.speech_program = (
            None if silent else shutil.which("say" if sys.platform == "darwin" else "espeak-ng")
        )
        if not self.speech_program and not silent and sys.platform != "darwin":
            self.speech_program = shutil.which("espeak")
        self.bridge.publish("body/limits", self.desk.body_limits)
        self.bridge.publish("air/state", AIR)
        self.bridge.publish("light/state", self.ring.person)
        self.bridge.publish("light/drawn", self.desk.light)
        self.bridge.publish("room/presence", {"someone": False, "nobody_s": 60})
        self.bridge.publish("expression/sleep_claim", {"skill": "night-sleep", "on": True})
        self.bridge.publish("tasks/status", {"store_id": STORE, "run": 1, "tasks": []})
        self.bridge.publish("body/joint_states", self.desk.joints())

    def draw(self, now_us, heartbeat=False):
        light = self.ring.drawn(now_us)
        if light != self.desk.light or heartbeat:
            self.desk.set_light(light)
            self.bridge.publish("light/drawn", light)

    def receive(self, topic, value):
        if topic in ("light/command", "light/request"):
            if not isinstance(value, dict):
                raise ValueError(f"{topic} needs an object")
            now_us = time.monotonic_ns() // 1000
            if topic == "light/command":
                self.ring.command(value)
                self.bridge.publish("light/state", self.ring.person)
            else:
                self.ring.request(value, now_us)
                source = value["claim"]["source"]
                if source in self.ring.held:  # held, not given back: the ring's word follows
                    asyncio.get_running_loop().call_later(0.05 if self.fast else 0.35, self.ring_word, source)
            self.draw(now_us)

    def ring_word(self, source):
        """The ring's word on a light it holds, as lm sim's ring says it: light/reached once it
        shows it, light/outranked (by the source over it, or the person) while it doesn't."""
        shown = self.ring.shown(time.monotonic_ns() // 1000)
        if source not in self.ring.held:
            return
        if shown is not None and shown[0] == source:
            self.bridge.publish("light/reached", {"source": source, "light": shown[1]})
        else:
            self.bridge.publish("light/outranked", {"source": source, "by": shown[0] if shown else "person"})

    def action(self, request):
        """actions/call as lm sim answers it (lamp.testing's FakeRing, from crates/actions):
        light_colour sets the person's own light; anything else it can't do."""
        args = request.get("args", {})
        if request.get("name") != "light_colour":
            return {"ok": False, "error": "I can't do that."}
        colour = args.get("colour") if isinstance(args, dict) and len(args) == 1 else None
        if not isinstance(colour, str) or colour not in COLOURS:
            return {"ok": False, "error": "That is not a colour my light can show."}
        spoken = "warm white" if colour == "warm" else colour
        now_us = time.monotonic_ns() // 1000
        base = self.ring.person
        if base["on"] and base["colour"] == colour and self.ring.shown(now_us) is None:
            return {"ok": True, "result": {"result": f"My light is already {spoken}."}}
        self.ring.command({"on": True, "colour": colour, "level": base["level"]})
        self.bridge.publish("light/state", self.ring.person)
        self.draw(now_us)
        return {"ok": True, "result": {"result": f"My light is {spoken} now."}}

    async def agent(self, task_id):
        """think/slow's task as lm sim's agent goes (lamp.testing's FakeAgent): queued, starting,
        a progress line about every second, then its answer, on think/slow/events."""
        def say(state, **more):
            self.bridge.publish("think/slow/events", {
                "task_id": task_id, "store": STORE, "state": state, "completion": "unverified", **more})

        pace = 0.0 if self.fast else AGENT_PACE
        await asyncio.sleep(0.01)  # queued once the call has answered
        say("queued")
        await asyncio.sleep(pace / 2)
        say("starting")
        for n, about in enumerate(PROGRESS):
            await asyncio.sleep(pace)
            say("working", untrusted=True, step={
                "task": int(task_id), "store_id": STORE, "kind": "progress", "n": n, "run": 1, "tool": "",
                "at_unix_ms": int(time.time() * 1000), "about": about, "untrusted": True})
        await asyncio.sleep(pace / 2)
        say("finished", answer=ANSWER, untrusted=True)

    def update_voice(self, heartbeat=False):
        if self.speaking:
            state = "speaking"
        elif self.thinking:
            state = "thinking"
        elif time.monotonic() < self.listening_until:
            state = "listening"
        else:
            state = "resting"
        if state != self.voice or heartbeat:
            self.voice = state
            self.bridge.publish("voice/state", {"state": state})

    def heard(self, text):
        if text.strip():
            self.listening_until = time.monotonic() + 1
            self.update_voice()
            self.bridge.publish("voice/heard", {"text": text, "finished": True})

    def app_log(self, topic, value):
        if self.apps is None or topic.split("/")[1] not in self.apps.apps:
            return  # A queued line cannot recreate a removed app's log channel.
        self.bridge.advertise(topic, kind="event")
        self.bridge.publish(topic, value)

    async def call(self, service, request):
        if service and service.startswith("apps/"):
            if self.apps is None:
                raise RuntimeError(self.apps_error)
            result = await self.apps.call(service, request)
            if service == "apps/remove":
                self.bridge.forget(f"apps/{request['name']}/log")
            return result
        if service == "body/mood":
            self.desk.mood(request)
            return {"sent": True}
        if service == "body/gaze":
            self.desk.gaze(request)
            return {"sent": True}
        if service == "voice/say":
            text = request.get("text")
            if (not isinstance(text, str) or not text.strip() or len(text.encode()) > 900
                    or any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in text)):
                raise ValueError("expected 1 to 900 speech bytes, with no control characters")
            async with self.speech_lock:
                self.speaking = True
                self.update_voice()
                try:
                    print(f"Lamp: {text!s}", flush=True)
                    self.bridge.publish("voice/said", {"text": text, "finished": True})
                    if not self.speech_program and not self.fast:
                        # A lamp's time for a say, as lm sim takes it.
                        await asyncio.sleep(SAY_SECONDS + SAY_SECONDS_A_CHARACTER * len(text))
                    if self.speech_program:
                        proc = await asyncio.create_subprocess_exec(
                            self.speech_program,
                            stdin=asyncio.subprocess.PIPE,
                            stdout=asyncio.subprocess.DEVNULL,
                            stderr=asyncio.subprocess.DEVNULL,
                        )
                        try:
                            await asyncio.wait_for(proc.communicate(text.encode() + b"\n"), 90)
                            if proc.returncode:
                                raise ValueError("computer speech failed")
                        finally:
                            if proc.returncode is None:
                                proc.kill()
                                await proc.wait()
                finally:
                    self.speaking = False
                    self.update_voice()
            return {"outcome": "spoken"}
        if service == "think/fast":
            refused = _think_fast(request)  # as lamp-tasks' think socket: its own answer, not a failed call
            if "error" in refused:
                return refused
            prompt, system = request["prompt"], request.get("system") or "Answer in one short sentence."
            key = os.environ.get("LAMP_SIM_OPENAI_KEY")
            self.thinking += 1
            self.update_voice()
            try:
                text = await asyncio.to_thread(model_reply, prompt, system, key) if key else local_reply(prompt)
                return {"text": text}
            finally:
                self.thinking -= 1
                self.update_voice()
        if service == "think/slow":
            if set(request) != {"task"} or not isinstance(request["task"], str):
                raise RuntimeError("expected {task: string}")
            self.task += 1
            job = asyncio.create_task(self.agent(str(self.task)))
            self.jobs.add(job)
            job.add_done_callback(self.jobs.discard)
            return {"task_id": str(self.task), "store": STORE}
        if service == "actions/tools":
            return {"tools": [LIGHT_COLOUR_TOOL]}
        if service == "actions/call":
            return self.action(request)
        raise ValueError("not in the sim")

    async def tick(self):
        loop = asyncio.get_running_loop()
        previous = loop.time()
        next_body = next_room = next_sound = previous
        camera = asyncio.create_task(stream_camera(self.desk, self.bridge, self.view))
        next_reached = next_claim = previous
        next_limits = previous + 10
        next_air = previous + 5
        next_mic = previous
        mic_sequence = 0
        next_expression = next_classes = previous
        was_present = False
        clap = -1
        try:
            while True:
                now = loop.time()
                self.bridge.expire_topics()
                self.desk.advance(now - previous)
                previous = now
                for event in self.desk.events:
                    self.bridge.publish("body/gesture", event)
                self.desk.events.clear()
                t = self.desk.data.time
                now_us = time.monotonic_ns() // 1000
                self.draw(now_us, heartbeat=now >= next_room)
                self.update_voice(heartbeat=now >= next_room)
                if now >= next_expression:
                    self.sequence += 1
                    self.bridge.publish("expression/state", {
                        "stamp": {"clock_id": self.ring.clock_id, "at_us": now_us, "sequence": self.sequence},
                        "enabled": True, "behaviours": ["breathing"], "missing": [], "warnings": [],
                        "body": True, "light": True, "asleep": False,
                    })
                    next_expression = now + 0.2
                if now >= next_classes:
                    self.bridge.publish("ears/classes", sound_classes(t, now_us, self.speaking))
                    next_classes = now + 0.5
                if now >= next_reached:  # again about every 4 s while a program's light shows
                    shown = self.ring.shown(now_us)
                    if shown is not None and not self.fast:
                        self.bridge.publish("light/reached", {"source": shown[0], "light": shown[1]})
                    next_reached = now + RING_TICK * RING_REPEAT
                if now >= next_claim:
                    self.bridge.publish("expression/sleep_claim", {"skill": "night-sleep", "on": True})
                    self.bridge.publish("tasks/status", {"store_id": STORE, "run": 1, "tasks": []})
                    next_claim = now + 60
                if now >= next_air:
                    self.bridge.publish("air/state", AIR)
                    next_air = now + 5
                if now >= next_mic:
                    skipped = int((now - next_mic) / 0.02)
                    mic_sequence += skipped
                    audio = {"audio": {"sample_rate": 16000, "channels": 1,
                                       "sample_format": "S16LE", "sequence": mic_sequence},
                             "pcm_b64": base64.b64encode(bytes(640)).decode("ascii")}
                    for topic in ("mic1/audio", "mic2/audio"):
                        if self.bridge.listening(topic):
                            self.bridge.publish(topic, audio)
                    mic_sequence += 1
                    next_mic += (skipped + 1) * 0.02
                if now >= next_limits:
                    self.bridge.publish("body/limits", self.desk.body_limits)
                    next_limits = now + 10
                if now >= next_body:
                    self.bridge.publish("body/joint_states", self.desk.joints())
                    self.bridge.publish("humans/faces/tracked", self.desk.faces())
                    next_body += (1 + int((now - next_body) * 12.5)) / 12.5  # 12.5 a second, every 80 ms
                if now >= next_room:
                    room = activity(t)
                    self.bridge.publish("room/activity", room)
                    if was_present and not self.desk.present:
                        self.bridge.publish("room/stood_up", {"sitting_s": 21, "side": "left"})
                    was_present = self.desk.present
                    presence = ({"someone": True, "nobody_s": 0, "by": "face"} if was_present
                                else {"someone": False, "nobody_s": room["for_s"]})
                    self.bridge.publish("room/presence", presence)
                    self.bridge.publish("light/state", self.ring.person)
                    next_room = now + 1
                if now >= next_sound:
                    self.bridge.publish(
                        "ears/level",
                        {
                            "level_db": -43 + 9 * math.sin(2 * math.pi * t / 0.6) if music_playing(t) else -49 + 13 * math.sin(t / 2),
                            "floor_db": -63.0,
                            "own_voice": self.speech_lock.locked(),
                        },
                    )
                    cycle = int(t // 16) * 2 + int(t % 16 >= 7.6)
                    if t % 16 >= 7 and cycle != clap:
                        self.bridge.publish(
                            "ears/sudden",
                            {
                                "peak_db": -24.0,
                                "floor_db": -63.0,
                                "loud_ms": 90,
                                "short": True,
                                "ago_ms": 0,
                            },
                        )
                        clap = cycle
                    next_sound = now + 0.1
                await asyncio.sleep(0.012)
        finally:
            for job in (camera, *self.jobs):
                job.cancel()
            with contextlib.suppress(asyncio.CancelledError):
                await camera
            self.desk.close()


def served(content, kind):
    headers = Headers({"Content-Length": str(len(content)), "Cache-Control": "no-store", "Content-Type": kind})
    return Response(200, "OK", headers, content)


async def picture(view, query):
    """The 3D view's newest picture, from where the page looks: az, el (degrees) and d (metres)."""
    for at, (key, low, high) in enumerate((("az", -3600.0, 3600.0), ("el", -89.0, 30.0), ("d", 0.3, 3.0))):
        with contextlib.suppress(KeyError, IndexError, ValueError):
            value = float(query[key][0])
            if math.isfinite(value):
                view.orbit[at] = min(high, max(low, value))
    view.asked = asyncio.get_running_loop().time()
    view.fresh.clear()
    with contextlib.suppress(asyncio.TimeoutError):
        await asyncio.wait_for(view.fresh.wait(), 3)
    if view.jpeg is None:
        content = b"no picture: the renderer is not running (see the simulator's terminal)\n"
        return Response(503, "Service Unavailable", Headers({"Content-Length": str(len(content))}), content)
    return served(view.jpeg, "image/jpeg")


def mirror_files(directory, view=None):
    """The pages on the simulator's port: the 3D view (/3d, and / when there is no Mirror build),
    its picture (/view.jpg), and Mirror's files from ``directory``."""
    root = directory.resolve()

    async def respond(connection, request):
        if request.headers.get("Upgrade", "").lower() == "websocket":
            return None
        url = urlsplit(request.path)
        path = unquote(url.path).lstrip("/")
        if view is not None and path == "view.jpg":
            return await picture(view, parse_qs(url.query))
        if view is not None and (path == "3d" or (not path and not (root / "index.html").is_file())):
            return served(VIEW_PAGE, "text/html; charset=utf-8")
        path = path or "index.html"
        file = (root / path).resolve()
        if not file.is_relative_to(root) or not file.is_file():
            return connection.respond(
                404, "Mirror file not found. Supply the kit's dev/mirror/dist with --mirror-dir.\n"
            )
        content = file.read_bytes()
        headers = Headers(
            {
                "Content-Length": str(len(content)),
                "Cache-Control": "no-cache",
                "Content-Type": mimetypes.guess_type(file.name)[0] or "application/octet-stream",
            }
        )
        return Response(200, "OK", headers, content)

    return respond


def mirror_directory():
    for folder in (
        Path(__file__).resolve().parents[2] / "mirror/dist",
        Path(__file__).with_name("mirror"),
        Path.cwd() / "lampOS/dev/mirror/dist",
        Path.cwd() / "dev/mirror/dist",
        Path.cwd() / "../mirror/dist",
    ):
        if (folder / "index.html").is_file():
            return folder
    return Path(__file__).resolve().parents[2] / "mirror/dist"


def load_moves(folder):
    """The native bounded file loader: refuse bad files, keep other valid moves."""
    if folder is None:
        return []
    files = []
    for index, path in enumerate(folder.iterdir()):
        if index >= 1024:
            print(f"{folder}: more than 1024 entries: none taken", file=sys.stderr)
            return []
        if not path.name.startswith(".") and path.suffix == ".json":
            files.append(path)
        if len(files) > 64:
            print(f"{folder}: more than 64 moves: none taken", file=sys.stderr)
            return []
    moves, names = [], set()
    for path in sorted(files):
        try:
            if not path.is_file():
                raise ValueError("not a file")
            with path.open("rb") as stream:
                data = stream.read(256 * 1024 + 1)
            if len(data) > 256 * 1024:
                raise ValueError("longer than 262144 bytes")
            move = json.loads(data)
            why = move_refusal(move)
            if why:
                raise ValueError(why)
            if move["name"] in names:
                raise ValueError("already another file's move")
            names.add(move["name"])
            moves.append(move)
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
    return moves


async def run(args):
    sim = Simulator(args.silent, load_moves(args.moves), getattr(args, "fast", False))
    # One IPv4 socket, so port 0 (a free one) is one port, known before anything is said of it.
    listener = socket.create_server(("127.0.0.1", args.port))
    args.port = listener.getsockname()[1]

    def read_stdin(loop):
        for line in sys.stdin:
            if loop.is_closed():
                return
            loop.call_soon_threadsafe(sim.heard, line.rstrip("\r\n"))

    origin_hosts = ("localhost", "127.0.0.1", "[::1]")
    origins = [None, *(f"http://{host}:{args.port}" for host in origin_hosts)]
    logger = logging.getLogger("lamp.sim3d.websocket")
    if not any(isinstance(f, IgnoreEmptyProbe) for f in logger.filters):
        logger.addFilter(IgnoreEmptyProbe())
    temporary = tempfile.TemporaryDirectory(prefix="lamp-sim-apps-") if args.apps is None else None
    try:
        sim.apps = Apps(Path(temporary.name) if temporary else args.apps, f"127.0.0.1:{args.port}", sim.app_log)
    except RuntimeError as error:
        sim.apps_error = str(error)
        print(f"Apps unavailable: {error}", file=sys.stderr)
    try:
        async with serve(
            sim.bridge.connection,
            sock=listener,
            subprotocols=[SUBPROTOCOL],
            origins=origins,
            process_request=mirror_files(args.mirror_dir, sim.view),
            max_size=8 * 1024 * 1024,
            logger=logger,
        ):
            if sim.apps is not None:
                await sim.apps.start_all()
                for name in sim.apps.apps:
                    sim.bridge.advertise(f"apps/{name}/log", kind="event")
            started = getattr(args, "started", None)
            if started is not None:
                started(args.port)
            else:
                print(f"Mirror: http://localhost:{args.port}  |  Type a line to publish voice/heard.", flush=True)
            threading.Thread(target=read_stdin, args=(asyncio.get_running_loop(),), daemon=True).start()
            await sim.tick()
    finally:
        if sim.apps is not None:
            await sim.apps.close()
        sim.desk.close()
        if temporary is not None:
            await asyncio.to_thread(temporary.cleanup)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--mirror-dir", type=Path, default=mirror_directory())
    parser.add_argument("--silent", action="store_true", help="print spoken lines without computer speech")
    parser.add_argument("--fast", action="store_true", help="say, think slow and the ring's word answer at once")
    parser.add_argument("--moves", type=Path, help="folder of custom move JSON files")
    parser.add_argument("--apps", type=Path, help="private app storage to retain across simulator runs")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535:
        parser.error("port must be between 1 and 65535")
    with contextlib.suppress(KeyboardInterrupt):
        asyncio.run(run(args))


def start(port=0, *, fast=False, speak=False, started=None):
    """lm sim --3d: the simulated lamp on 127.0.0.1:``port`` (0: a free one) until Ctrl-C.
    ``started(port)`` is called once it listens. An OSError means the port could not be had."""
    args = argparse.Namespace(port=port, mirror_dir=mirror_directory(), silent=not speak, fast=fast,
                              moves=None, apps=None, started=started)
    with contextlib.suppress(KeyboardInterrupt):
        asyncio.run(run(args))


if __name__ == "__main__":
    main()
