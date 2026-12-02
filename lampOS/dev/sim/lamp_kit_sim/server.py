"""Serve Mirror and the simulated lamp on localhost with one port."""

import argparse
import asyncio
import contextlib
import http.client
import json
import math
import mimetypes
import os
import shutil
import sys
import threading
from pathlib import Path
from urllib.parse import unquote, urlsplit

from websockets.asyncio.server import serve
from websockets.datastructures import Headers
from websockets.http11 import Response

from .camera import stream as stream_camera
from .protocol import SUBPROTOCOL, Bridge
from .world import BODY_LIMITS, Desk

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
GREETING = "Hello! It's good to see you at the desk."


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
    def __init__(self, silent=False):
        self.desk = Desk()
        self.bridge = Bridge(self.call, self.receive)
        self.speech_lock = asyncio.Lock()
        self.speech_program = (
            None if silent else shutil.which("say" if sys.platform == "darwin" else "espeak-ng")
        )
        if not self.speech_program and not silent and sys.platform != "darwin":
            self.speech_program = shutil.which("espeak")
        self.bridge.publish("body/limits", BODY_LIMITS)
        self.bridge.publish("air/state", AIR)
        self.bridge.publish("light/state", self.desk.light)
        self.bridge.publish("room/presence", {"someone": False, "nobody_s": 0})
        self.bridge.publish("body/joint_states", self.desk.joints())

    def receive(self, topic, value):
        if topic == "light/command":
            if not isinstance(value, dict):
                raise ValueError("light/command needs an object")
            self.desk.set_light(value)
            self.bridge.publish("light/state", self.desk.light)

    def heard(self, text):
        if text.strip():
            self.bridge.publish("voice/heard", {"text": text, "finished": True})

    async def call(self, service, request):
        if service == "body/mood":
            self.desk.mood(request)
            return {"sent": True}
        if service == "body/gaze":
            self.desk.gaze(request)
            return {"sent": True}
        if service == "voice/say":
            text = request.get("text")
            if not isinstance(text, str) or not text.strip() or len(text.encode()) > 4096:
                raise ValueError("expected nonempty speech up to 4096 bytes")
            async with self.speech_lock:
                print(f"Lamp: {text!s}", flush=True)
                self.bridge.publish("voice/said", {"text": text, "finished": True})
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
            return {"outcome": "spoken"}
        if service == "think/fast":
            prompt, system = request.get("prompt"), request.get("system", "Answer in one short sentence.")
            if not isinstance(prompt, str) or not prompt.strip() or not isinstance(system, str):
                raise ValueError("expected a prompt and optional system string")
            key = os.environ.get("LAMP_SIM_OPENAI_KEY")
            text = await asyncio.to_thread(model_reply, prompt, system, key) if key else GREETING
            return {"text": text}
        raise ValueError("not in the sim")

    async def tick(self):
        loop = asyncio.get_running_loop()
        previous = loop.time()
        next_body = next_room = next_sound = previous
        camera = asyncio.create_task(stream_camera(self.desk, self.bridge))
        next_limits = previous + 10
        clap = -1
        try:
            while True:
                now = loop.time()
                self.desk.advance(now - previous)
                previous = now
                for event in self.desk.events:
                    self.bridge.publish("body/gesture", event)
                self.desk.events.clear()
                t = self.desk.data.time
                if now >= next_limits:
                    self.bridge.publish("body/limits", BODY_LIMITS)
                    next_limits = now + 10
                if now >= next_body:
                    self.bridge.publish("body/joint_states", self.desk.joints())
                    self.bridge.publish("humans/faces/tracked", self.desk.faces())
                    next_body += (1 + int((now - next_body) * 13)) / 13
                if now >= next_room:
                    phase = t % 36
                    nobody_s = int(phase - 25 if phase >= 25 else phase + (11 if t >= 36 else 0))
                    presence = (
                        {"someone": True, "nobody_s": 0, "by": "face"}
                        if self.desk.present
                        else {"someone": False, "nobody_s": nobody_s}
                    )
                    self.bridge.publish("room/presence", presence)
                    next_room = now + 1
                if now >= next_sound:
                    self.bridge.publish(
                        "ears/level",
                        {
                            "level_db": -49 + 13 * math.sin(t / 2),
                            "floor_db": -63.0,
                            "own_voice": self.speech_lock.locked(),
                        },
                    )
                    cycle = int(t // 16)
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
            camera.cancel()
            with contextlib.suppress(asyncio.CancelledError):
                await camera
            self.desk.close()


def mirror_files(directory):
    root = directory.resolve()

    def respond(connection, request):
        if request.headers.get("Upgrade", "").lower() == "websocket":
            return None
        path = unquote(urlsplit(request.path).path).lstrip("/") or "index.html"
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


async def run(args):
    sim = Simulator(args.silent)

    def read_stdin(loop):
        for line in sys.stdin:
            if loop.is_closed():
                return
            loop.call_soon_threadsafe(sim.heard, line.rstrip("\r\n"))

    origin_hosts = ("localhost", "127.0.0.1", "[::1]")
    origins = [None, *(f"http://{host}:{args.port}" for host in origin_hosts)]
    async with serve(
        sim.bridge.connection,
        "localhost",
        args.port,
        subprotocols=[SUBPROTOCOL],
        origins=origins,
        process_request=mirror_files(args.mirror_dir),
        max_size=1024 * 1024,
    ):
        print(f"Mirror: http://localhost:{args.port}  |  Type a line to publish voice/heard.", flush=True)
        threading.Thread(target=read_stdin, args=(asyncio.get_running_loop(),), daemon=True).start()
        await sim.tick()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--mirror-dir", type=Path, default=mirror_directory())
    parser.add_argument("--silent", action="store_true", help="print spoken lines without computer speech")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535:
        parser.error("port must be between 1 and 65535")
    with contextlib.suppress(KeyboardInterrupt):
        asyncio.run(run(args))
