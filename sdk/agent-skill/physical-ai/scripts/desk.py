#!/usr/bin/env python3
"""A single visit to a virtual desk. Run with try_sim.py."""

import os

import pai


def main():
    # This demo changes the simulated user's light setting.
    host = os.environ.get("ROBOT", "")
    if not host.startswith("127.0.0.1:"):
        raise SystemExit("Run this example with try_sim.py")
    with pai.connect() as robot:
        # A local forwarded port can point at a physical robot.
        if robot.server_info.get("name") != "simulated lamp-bridge":
            raise SystemExit("This example needs pai sim")
        presence = pai.latest("room/presence")
        print("Presence", presence)
        if not presence or not presence.get("someone"):
            return

        # A gesture waits for body/gesture. Stop here if the body refuses.
        done = pai.gesture("nod", priority="skill", source="skill:desk")
        print("Gesture", done)
        if done.get("state") != "over":
            raise SystemExit("Gesture did not finish")

        speech = pai.call("voice/say", {"text": "Welcome back!"})
        print("Speech", speech)
        if speech.get("outcome") != "spoken":
            raise SystemExit("Greeting was not spoken")

        tools = pai.call("actions/tools", {})["tools"]
        if not any(tool["name"] == "light_colour" for tool in tools):
            raise SystemExit("This robot does not advertise light_colour")
        answer = pai.call("actions/call", {"name": "light_colour", "args": {"colour": "cyan"}})
        if not answer.get("ok"):
            raise SystemExit(answer.get("error", "Light action failed"))
        light = pai.latest("light/state")
        print("Light", light)
        if not light or light.get("colour") != "cyan":
            raise SystemExit("No cyan light state observed")


if __name__ == "__main__":
    try:
        main()
    except pai.ServiceError as error:
        raise SystemExit(f"Service refused: {error}") from error
