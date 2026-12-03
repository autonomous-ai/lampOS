"""ROS hello: the kit's hello-nod and see-you, as one app that runs ON the lamp (sdk/examples/ros-hello).

Back at your desk after a minute or more away, the lamp gives a warm glow and a small nod. When you stand up
and leave after a long sitting, it turns your way, nods up a little and says one short goodbye. Both are a
skill's: they give way the moment someone talks to the lamp, and a lamp that twitches at every move reads as
a machine, so each waits its turn (a long absence, a long sitting, hours between goodbyes).

It is the kit's code with the changes an installed app needs:

  1. It connects with `lamp.connect_app()`, not `lamp.connect()`: no pairing, key or token; the lamp knows the
     app by its own process and gives it the manifest's grants (app.json: `bus` for this interface, then
     `look` for room/presence and room/stood_up, `body` for the nod and the look, `light`, `speak`).
  2. No think fast: that service has no grant an app can hold today, so the goodbye is one fixed line.
  3. Only Python's standard library and `lampos`: the lamp runs it isolated (`python3 -I`).
  4. It never waits on a person: a refusal (asleep, someone talking, private) is printed and the app carries on.
"""

import threading
import time

import lampos.ros as lamp

AWAY_MIN_S = 60  # hello-nod: nobody at the desk for this long, then back
SITTING_MIN_S = 30 * 60  # see-you: a sitting this long, then standing up to leave
GOODBYE_EVERY_S = 2 * 3600  # see-you: at most one goodbye in this time
GOODBYE = "See you later."
SIDES = {"left": -12, "right": 12}  # base yaw, degrees, toward the side they went


class HelloNod:
    """room/presence says about once a second who is there; remember how long the desk was empty."""

    def __init__(self) -> None:
        self.away_s = None  # how long the desk was empty, once seen empty

    def on_presence(self, presence: dict) -> None:
        if not presence.get("someone"):
            self.away_s = presence.get("nobody_s")
            return
        away_s, self.away_s = self.away_s, None
        if away_s and away_s >= AWAY_MIN_S and presence.get("by") == "face":  # back, after a minute or more
            try:  # a warm glow that gives the light back, and a small nod
                lamp.light("warm", 3, seconds=10, wait=False)
                lamp.gesture("nod", source="skill:ros-hello", priority="skill")
                print(f"welcome back, after {away_s} s away", flush=True)
            except lamp.LampError as refused:  # asleep, someone talking, private: said on purpose
                print(f"no nod: {refused}", flush=True)


class SeeYou:
    """room/stood_up says someone left the desk, how long they sat and which way they went."""

    def __init__(self, goodbye_every_s: float = GOODBYE_EVERY_S) -> None:
        self.goodbye_every_s = goodbye_every_s
        self.said_at = None  # time.monotonic() of the last goodbye

    def on_stood_up(self, left: dict) -> None:
        if left.get("sitting_s", 0) < SITTING_MIN_S:
            return
        now = time.monotonic()
        if self.said_at is not None and now - self.said_at < self.goodbye_every_s:
            return
        self.said_at = now
        looking = threading.Thread(target=self.look_their_way, args=(SIDES.get(left.get("side"), 0),))
        looking.start()  # it turns their way as it says goodbye, a quiet one, begun within 8 s or not at all
        try:
            said = lamp.call("voice/say", {"text": GOODBYE, "exact": True, "quiet": True, "expires_in_ms": 8000})
        except lamp.LampError as refused:  # the voice did not answer, or is not there
            said = {"outcome": "not said", "why": str(refused)}
        print(GOODBYE, said, flush=True)
        looking.join()

    @staticmethod
    def look_their_way(yaw: float) -> None:
        """A look toward the side they went and a small nod up, as a skill's."""
        frames = [[0, 0, 0, 0, 0], [0, 0, yaw, 0, 0], [6, 0, yaw, 0, 0], [0, 0, yaw, 0, 0], [0, 0, 0, 0, 0]]
        try:
            lamp.move(frames, step_ms=800, name="ros-hello", source="skill:ros-hello", priority="skill")
        except lamp.LampError as refused:
            print(f"no look: {refused}", flush=True)


def run(stop: threading.Event, *, goodbye_every_s: float = GOODBYE_EVERY_S) -> None:
    """Listen on the connection `lamp.connect()` or `lamp.connect_app()` made, until `stop` is set."""
    hello, see_you = HelloNod(), SeeYou(goodbye_every_s)
    with lamp.subscribe("room/presence", hello.on_presence), lamp.subscribe("room/stood_up", see_you.on_stood_up):
        stop.wait()


def main() -> int:
    stop = threading.Event()
    lamp.connect_app()
    try:
        run(stop)
    except KeyboardInterrupt:  # Ctrl-C: a quiet end
        pass
    return 0


if __name__ == "__main__":
    lamp.run(main)
