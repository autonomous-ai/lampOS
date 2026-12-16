"""A relay for testing a program on the real robot when its trigger can't happen (nobody at the desk at
night): the program connects here, and gets the REAL lamp for everything (its services, its light, its
clock, body/gesture, voice/state, every publish forwarded), except the senses a scenario scripts:
room/presence, room/activity and room/stood_up. Nothing scripted ever reaches the real robot's bus.

usage: ROBOT=<your robot> python tests/relay_lamp.py SCENARIO [--robot <your robot>]  (prints PORT n: the port to use as ROBOT)
scenarios: claps (two clap pairs on ears/sudden, at 3 s and 8 s; ears/sudden scripted), present (a face at the desk all along), arrive (empty desk 10 min, a face at 6 s), round (a face at the desk from the start; it
leaves at FOCUS+20 s for 8 s and comes back), leave (a 50-minute sitting ends at 6 s, to the left)."""

from __future__ import annotations

import argparse
import os
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import pai  # noqa: E402
from fake_lamp import FakeBridge  # noqa: E402  (the kit's own fake bridge)

SCRIPTED = {"room/presence": "lamp_msgs/RoomPresence", "room/activity": "lamp_msgs/RoomActivity",
            "room/stood_up": "lamp_msgs/StoodUp"}
FORWARDED = ("expression/state", "light/state", "light/drawn", "voice/state", "voice/mute", "body/gesture",
             "air/state", "ears/level", "ears/classes", "ears/sudden", "think/slow/events", "lamp/pause")
SERVICES = ("body/mood", "body/gaze", "voice/say", "think/fast", "think/slow")


class Relay(FakeBridge):
    def __init__(self, real: str, scripted_sounds: bool = False, fast: str | None = None) -> None:
        super().__init__()
        self.real = pai.connect(real)
        if scripted_sounds:  # the sudden sounds come from the scenario, not the robot's ears
            self.add_topic("ears/sudden", "lamp_msgs/SuddenSound", kind="event")
        for topic, schema in SCRIPTED.items():
            self.add_topic(topic, schema, kind="event" if topic == "room/stood_up" else "latest")
        for topic in (t for t in FORWARDED if not (scripted_sounds and t == "ears/sudden")):
            self.add_topic(topic, "json", kind="event" if topic in ("body/gesture", "ears/sudden", "think/slow/events") else "latest")
            try:
                self.real.subscribe(topic, lambda m, topic=topic: self.emit(topic, m, keep=True))
            except pai.UnknownTopic:
                pass
        for service in SERVICES:
            if service == "think/fast" and fast is not None:  # the robot has no think.sock yet: a fixed line
                self.add_service(service, lambda request: {"text": fast})
                continue
            self.add_service(service, lambda request, service=service: self.real.call(service, request, timeout=120))

    def forward_published(self) -> None:
        """Every message the program publishes goes on to the real robot (light/request, its own topics)."""
        done = 0
        while True:
            time.sleep(0.05)
            with self.lock:
                new = self.published[done:]
                done = len(self.published)
            for topic, payload in new:
                if topic in SCRIPTED or topic == "ears/sudden":
                    continue  # never onto the real bus
                self.real.publish(topic, payload)
                print(f"relay: forwarded a publish on {topic}", flush=True)


def presence(relay: Relay, someone: bool, nobody_s: int) -> None:
    message = {"someone": someone, "nobody_s": 0 if someone else nobody_s, **({"by": "face"} if someone else {})}
    relay.emit("room/presence", message, keep=True)


def activity(relay: Relay, state: str, sitting_s: int) -> None:
    relay.emit("room/activity", {"state": state, "for_s": sitting_s, "sitting_s": sitting_s, "baseline": sitting_s > 120}, keep=True)


def scenario_arrive(relay: Relay) -> None:
    start = time.monotonic()
    while True:
        t = time.monotonic() - start
        here = t >= 6
        presence(relay, here, int(600 + t))
        activity(relay, "at_desk" if here else "away", int(t - 6) if here else 0)
        time.sleep(1)


def scenario_present(relay: Relay) -> None:
    start = time.monotonic()
    while True:
        presence(relay, True, 0)
        activity(relay, "at_desk", int(time.monotonic() - start) + 600)
        time.sleep(1)


def scenario_round(relay: Relay, leave_at: float, back_at: float) -> None:
    start = time.monotonic()
    while True:
        t = time.monotonic() - start
        here = not (leave_at <= t < back_at)
        presence(relay, here, int(t - leave_at) if not here else 0)
        activity(relay, "at_desk" if here else "away", int(t) if here else 0)
        time.sleep(1)


def scenario_claps(relay: Relay) -> None:
    for at in (3, 8):
        time.sleep(at - (3 if at == 8 else 0))
        for gap in (0.0, 0.45):
            time.sleep(gap)
            relay.emit("ears/sudden", {"short": True, "loud_ms": 60, "ago_ms": 300, "peak_db": -18.0, "floor_db": -53.0})
        print(f"relay: a scripted clap pair at {at} s", flush=True)


def scenario_leave(relay: Relay) -> None:
    activity(relay, "at_desk", 3000)
    presence(relay, True, 0)
    time.sleep(6)
    presence(relay, False, 1)
    relay.emit("room/stood_up", {"sitting_s": 3000, "side": "left"})


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("scenario", choices=("claps", "present", "arrive", "round", "leave"))
    parser.add_argument("--robot", default=os.environ.get("ROBOT"), help="the real robot (default: $ROBOT)")
    parser.add_argument("--fast", help="answer think/fast here with this line (the robot has none yet)")
    parser.add_argument("--leave-at", type=float, default=40)
    parser.add_argument("--back-at", type=float, default=48)
    args = parser.parse_args()
    if not args.lamp:
        parser.error("which robot? set ROBOT or give --robot")
    relay = Relay(args.lamp, scripted_sounds=args.scenario == "claps", fast=args.fast)
    print(f"relay: on port {relay.port}, the real robot at {args.lamp}, scenario {args.scenario}", flush=True)
    print(f"PORT {relay.port}", flush=True)
    threading.Thread(target=relay.forward_published, daemon=True).start()
    if args.scenario == "claps":
        scenario_claps(relay)
        time.sleep(3600)
    elif args.scenario == "present":
        scenario_present(relay)
    elif args.scenario == "arrive":
        scenario_arrive(relay)
    elif args.scenario == "round":
        scenario_round(relay, args.leave_at, args.back_at)
    else:
        scenario_leave(relay)
        time.sleep(3600)


main()
