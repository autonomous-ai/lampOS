"""What ``pai sim`` says by itself, as often as a lamp does, so a program that reads it has
something to read. Without a webcam, camera/jpeg is a still test picture twice a second,
ears/level a quiet room ten times a second, and light/state the kept light once a second."""

from __future__ import annotations

import threading
import time

from .testing import Client, FakeBridge
from .sim_scenes import Player

EVERY = 0.5
# A 320 by 240 JPEG: colour bars and the words "simulated lamp, no camera here: a test picture", with a JPEG comment
# "simulated camera" right after its header: Mirror reads it from the picture to say the camera is simulated (sdk/apps/mirror).
CARD = (
    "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"
)


# A quiet room: 2 dB over its floor, never the lamp's own voice.
QUIET = {"level_db": -58.0, "floor_db": -60.0, "own_voice": False}
HEARS_EVERY, LIGHT_EVERY = 0.1, 1.0


def ears_and_light(bridge: FakeBridge) -> None:
    """ears/level and light/state, at a lamp's rates. Once someone publishes ears/level, the quiet
    room stops: theirs stays the kept value, for a program started after (models.md)."""
    played = threading.Event()
    bridge.on_publish.append(lambda topic, payload: played.set() if topic == "ears/level" else None)

    def hear() -> None:
        while not bridge._closed.wait(HEARS_EVERY) and not played.is_set():
            with bridge.lock:
                bridge.emit("ears/level", bridge.kept.get("ears/level", QUIET), keep=True)

    def light() -> None:
        while not bridge._closed.wait(LIGHT_EVERY):
            with bridge.lock:
                kept = bridge.kept.get("light/state")
            if kept is not None:
                bridge.emit("light/state", kept)

    if "sim/stage" not in bridge.kept:
        threading.Thread(target=hear, name="simulated ears", daemon=True).start()
    threading.Thread(target=light, name="simulated light's word", daemon=True).start()


class Camera:
    """One webcam at a time. All switches and deliveries hold the bridge lock.

    The public label lets Mirror identify its own turn. Only the socket owns
    that turn. Programs (no browser Origin) can read it, other pages cannot.
    """

    def __init__(self, bridge: FakeBridge, card: bool):
        self.bridge = bridge
        self.owner: Client | None = None
        self.idle = {"source": "test-card" if card else "off", "id": ""}
        self.deadline = 0.0
        bridge.kept.pop("camera/jpeg", None)
        bridge.add_topic("sim/camera/source", kind="latest", kept=self.idle)

    def visible(self, client: Client) -> bool:
        return self.owner is None or self.owner is client or "Origin" not in client.ws.request.headers

    def release(self, client: Client) -> None:
        if client is self.owner:
            self.owner = None
            self.bridge.emit("sim/camera/source", self.idle, keep=True)

    def receive(self, client: Client, topic: str, payload: object) -> bool:
        if topic == "sim/camera/source":
            return True  # only this simulator announces the source
        if topic == "sim/camera":
            if isinstance(payload, dict) and "Origin" in client.ws.request.headers:
                label = payload.get("id")
                if payload.get("on") is False:
                    self.release(client)
                elif payload.get("on") is True and isinstance(label, str) and 0 < len(label) <= 64:
                    self.owner = client
                    self.deadline = time.monotonic() + 3
                    self.bridge.emit("sim/camera/source", {"source": "webcam", "id": label}, keep=True)
            return True
        if topic != "camera/jpeg":
            return False
        # With no test card in --fast, SDK tests supply their own events.
        # Deliver under the ownership lock, without retaining the frame.
        if self.owner is None and self.idle["source"] == "off" and "Origin" not in client.ws.request.headers:
            self.bridge.emit(topic, payload)
        elif client is self.owner and isinstance(payload, dict) and payload.get("data"):
            self.deadline = time.monotonic() + 3
            self.bridge.emit(topic, payload)
        return True  # never retain or record webcam frames, even on a latest channel

    def tick(self) -> None:
        with self.bridge.lock:
            if self.owner is not None:
                if time.monotonic() < self.deadline:
                    return
                self.release(self.owner)
            if self.idle["source"] == "test-card":
                now = time.time()
                stamp = {"sec": int(now), "nsec": int(now % 1 * 1e9)}
                self.bridge.emit("camera/jpeg", {"timestamp": stamp, "frame_id": "camera", "data": CARD, "format": "jpeg"})


def camera(bridge: FakeBridge, *, card: bool = True) -> None:
    with bridge.lock:
        source = bridge.camera = Camera(bridge, card)

    def send() -> None:
        while not bridge._closed.wait(EVERY):
            source.tick()

    threading.Thread(target=send, name="simulated camera", daemon=True).start()


AIR = {"pm1_0": 3.6, "pm2_5": 5.2, "pm4_0": 5.8, "pm10": 6.4, "humidity": 46.0,
       "temperature": 24.5, "co2_ppm": 612, "feel": "fresh"}
STUFFY = dict(AIR, humidity=54.0, temperature=26.0, co2_ppm=1520, feel="stuffy")
ARRIVAL = {"id": "sim-arrival", "xmin": 0.62, "xmax": 0.78, "ymin": 0.3, "ymax": 0.55, "confidence": 0.9,
           "facing": True, "looking": True, "speaking": {"state": "no", "score": 0.0, "from": "corners"}}
CHANGES = {"people": ("0", "1"), "touch": ("pet","push"), "hear": ("clap","knock"), "air": ("fresh", "stuffy")}


def room(bridge: FakeBridge) -> Player | None:
    """Install after seed_catalog. Only pai sim offers these changes, never a robot bridge."""
    bridge.emit("air/state", AIR, keep=True)
    bridge.emit("ears/level", QUIET, keep=True)
    contact = 0

    player = None

    def change(request: dict) -> dict:
        nonlocal contact
        kind, value = request.get("sense"), request.get("value")
        if not (kind == "hear" and isinstance(value,str) and value.strip()) and value not in CHANGES.get(kind, ()):
            raise ValueError("unknown simulator sense or value")
        with bridge.lock:
            if kind == "people":
                if player:
                    player.set_people(value == "1")
                else:
                    bridge.emit("room/presence", {"someone": True, "nobody_s": 0, "by": "face"} if value == "1"
                                else {"someone": False, "nobody_s": 21}, keep=True)
                    # Someone who walks in stands a little to one side, so a program that follows faces turns to them.
                    bridge.emit("humans/faces/tracked", {"faces": [ARRIVAL] if value == "1" else []}, keep=True)
            elif kind == "air":
                if player:
                    player.manual.add("air/state")
                bridge.emit("air/state", STUFFY if value == "stuffy" else AIR, keep=True)
            elif kind == "hear" and value == "clap":
                previous = bridge.kept["ears/level"]
                bridge.emit("ears/level", dict(QUIET, level_db=-18.0))
                bridge.emit("ears/sudden", {"peak_db": -18.0, "floor_db": -60.0, "loud_ms": 80,
                                            "short": True, "ago_ms": 300})
                bridge.emit("ears/level", previous)
            elif kind == "touch" and value == "pet":
                contact += 1
                _pet(bridge, contact)
            elif player:
                player.manual_action("push" if kind=="touch" else "knock" if value=="knock" else "say", value)
            else:
                raise ValueError("Start a simulator without --fast for this action.")
        return {"sense": kind, "value": value}

    bridge.add_service("sim/sense", change)
    if not bridge.fast:
        player = Player(bridge, change)
        threading.Thread(target=player.run, name="simulated scenes", daemon=True).start()
    return player


def _pet(bridge: FakeBridge, contact: int) -> None:
    """A head contact and the end of the same pet, with three changes of pad."""
    now = time.monotonic_ns() // 1000
    began = now - 400_000
    common = {"session_id": "sim", "reader_session_id": "sim", "enabled": True,
              "contact_id": contact, "began_us": began}

    def stamp(at: int, sequence: int) -> dict:
        return {"clock_id": "sim", "sequence": sequence, "at_us": at}

    touched = began + 30_000
    bridge.emit("controls/touch", dict(common, stamp=stamp(touched, 2 * contact - 1), observed_us=touched,
                name="head", source="head", gesture="touch", when_speaking="stop", when_quiet="notice",
                active_mask=1, active_names=["head"], distance=0.0, speed=0.0))
    bridge.emit("controls/pet", dict(common, stamp=stamp(now, 2 * contact), observed_us=now,
                petted_us=now - 40_000, swaps=3, swaps_per_second=7.5, resting=True, ended=True))
