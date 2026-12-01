"""The virtual lamp's MuJoCo body and its room (sim only): the world `lamp-sim run DIR --mujoco SOCKET` drives.

    MUJOCO_GL=egl python mujoco_body.py --dir DIR [--lamp-xml PATH] [--video OUT.mp4 --seconds N]

- `DIR/world.sock`: lamp-sim's link (crates/sim/src/mujoco.rs). Each line in is the five servos' goals (counts), torque and
  whether the eyes want a picture. Each line out is where the joints are (counts) and their loads (0.1% of the drive).
  lamp-sim connects again after a restart. Simulated time follows the wall clock, because the real lamp-body runs on it.
- `DIR/sight.jpg`: the head camera's render while lamp-sim says the eyes want it (lamp-control's `--sight-file`).
- `DIR/people`: 1 while the person stand-in is in the room, else 0 (lamp-sim's eyes' stand-in reads it).
- `DIR/world-stream.sock`: the room for the twin page, one JSON line per frame at 25 Hz to every client, the newest
  at once on connect (frame shape: the twin page's `/world.ws`, agreed with h2). Lamp-base frame, metres: x to the
  lamp's right, y up, z toward the lamp's front. It carries no camera picture.
- With `--video`, a 3/4 view with the head camera inset goes to an mp4, and the run ends after `--seconds`.

The lamp is `../lamp` (`lamp_model.LampModel`; `lamp/build/lamp.xml` from `build_assets.py`), attached into the room
at `lamp_place`.
NOT physics-true: masses and inertias are estimates, the servo is a position actuator, friction is invented, the
head camera's mount is chosen, and the yaw, shoulder, elbow and roll directions are not yet measured on a lamp.
"""
import argparse
import json
import math
import os
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

os.environ.setdefault("MUJOCO_GL", "egl")
import mujoco  # noqa: E402
import numpy as np  # noqa: E402

HERE = Path(__file__).resolve().parent
LAMP_DIR = HERE.parent / "lamp"
sys.path.insert(0, str(LAMP_DIR))
import lamp_model  # noqa: E402

DESK_TOP = 0.75
# Where the lamp stands (world frame) and which way it faces: -y (toward the room's front).
LAMP_AT = (0.0, 0.45, DESK_TOP)
STREAM_HZ = 25.0
CARD = ("Simulated: masses, servo response, friction and camera mount are estimates; "
        "joint directions not yet measured on a lamp; look scripted, not seen.")

# The objects on the desk, as the world stream names them: id -> (kind, full size [w, h, d] in its own frame, world
# centre, yaw (rad), colour). w is across the room (x), h up, d along y.
OBJECTS = {
    "desk": ("box", (1.2, 0.04, 0.7), (0.0, 0.35, DESK_TOP - 0.02), 0.0, "#8c613d"),
    "mug": ("cylinder", (0.08, 0.10, 0.08), (0.3, 0.23, DESK_TOP + 0.05), 0.0, "#3373b3"),
    "book": ("box", (0.22, 0.04, 0.30), (-0.32, 0.30, DESK_TOP + 0.02), 0.26, "#b33333"),
}


def world_xml():
    return f"""<mujoco model="lamp-world">
  <compiler angle="radian"/>
  <option timestep="0.002" integrator="implicitfast"/>
  <statistic extent="4" center="0 0 1"/>
  <visual><global offwidth="1280" offheight="720"/><map znear="0.005" zfar="60"/><quality shadowsize="2048"/>
    <headlight ambient="0.25 0.25 0.25"/></visual>
  <asset>
    <texture name="floor" type="2d" builtin="checker" rgb1="0.55 0.5 0.45" rgb2="0.5 0.45 0.4" width="256" height="256"/>
    <material name="floor" texture="floor" texrepeat="6 6"/>
    <material name="wood" rgba="0.55 0.38 0.24 1"/>
    <material name="wall" rgba="0.86 0.85 0.8 1"/>
  </asset>
  <worldbody>
    <light pos="0.5 -1.5 2.6" dir="-0.2 0.6 -1" diffuse="0.8 0.8 0.75" castshadow="true"/>
    <geom name="floor" type="plane" size="3.5 3.5 0.1" material="floor"/>
    <geom name="wall_back" type="box" size="3 0.02 1.4" pos="0 1.2 1.4" material="wall"/>
    <geom name="wall_left" type="box" size="0.02 3 1.4" pos="-2.6 0 1.4" material="wall"/>
    <geom name="wall_right" type="box" size="0.02 3 1.4" pos="2.6 0 1.4" material="wall"/>
    <geom name="wall_front" type="box" size="3 0.02 1.4" pos="0 -3 1.4" material="wall"/>
    <geom name="ceiling" type="box" size="3 3 0.02" pos="0 0 2.8" material="wall"/>
    <body name="desk" pos="0 0.35 0">
      <geom type="box" size="0.6 0.35 0.02" pos="0 0 {DESK_TOP - 0.02}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="-0.55 -0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="0.55 -0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="-0.55 0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="0.55 0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom name="mug" type="cylinder" size="0.04 0.05" pos="0.3 -0.12 {DESK_TOP + 0.05}" rgba="0.2 0.45 0.7 1"/>
      <geom name="book" type="box" size="0.11 0.15 0.02" pos="-0.32 -0.05 {DESK_TOP + 0.02}" euler="0 0 0.26" rgba="0.7 0.2 0.2 1"/>
    </body>
    <body name="lamp_place" pos="{LAMP_AT[0]} {LAMP_AT[1]} {LAMP_AT[2]}"/>
    <body name="person" mocap="true" pos="2.4 -2.5 0">
      <geom type="capsule" fromto="0 0 0.15 0 0 1.22" size="0.16" rgba="0.35 0.5 0.4 1" contype="0" conaffinity="0"/>
      <geom type="sphere" size="0.11" pos="0 0 1.45" rgba="0.85 0.7 0.6 1" contype="0" conaffinity="0"/>
    </body>
    <body name="view_target" pos="-0.15 -0.1 0.96"/>
    <camera name="view" mode="targetbody" target="view_target" pos="0.74 1.1 1.25" fovy="54"/>
  </worldbody>
</mujoco>"""


def walk_in(start, stop_at):
    """The person stand-in comes in from the right at `start` s and stops in front of the desk at `stop_at` s.
    Before `start` it is outside the room. Returns (x, y) in the world frame."""
    def at(t):
        if t < start:
            return (2.4, -2.5)
        f = min(1.0, (t - start) / max(1e-6, stop_at - start))
        f = f * f * (3 - 2 * f)
        return (2.4 + (-0.55 - 2.4) * f, -2.5 + (-1.15 + 2.5) * f)
    return at


def to_lamp_frame(x, y, z=0.0):
    """World (x, y, z) -> the stream's lamp-base frame: x to the lamp's right, y up, z toward its front.
    The lamp faces -y, so its right is -x and its front is -y."""
    return (-(x - LAMP_AT[0]), z - LAMP_AT[2], -(y - LAMP_AT[1]))


class World:
    def __init__(self, lamp_xml, person_path):
        spec = mujoco.MjSpec.from_string(world_xml())
        lamp_spec = mujoco.MjSpec.from_file(str(lamp_xml))
        spec.body("lamp_place").add_frame().attach_body(lamp_spec.body("lamp_base"), "", "")
        self.model = spec.compile()
        self.data = mujoco.MjData(self.model)
        self.lamp = lamp_model.LampModel(self.model, self.data)
        # Found folded, as lamp-sim's servos are: deg 0 is home (pose.rs).
        for a in self.lamp.qadr:
            self.data.qpos[a] = 0.0
        self.lamp.goal_deg, self.lamp.cmd_deg = [0.0] * 5, [0.0] * 5
        self.person = self.model.body("person").mocapid[0]
        self.person_path = person_path
        self.t = 0.0
        mujoco.mj_forward(self.model, self.data)

    def ask(self, goals):
        self.lamp.set_counts(list(goals))

    def step(self, dt):
        h = self.model.opt.timestep
        for _ in range(max(1, int(round(dt / h)))):
            self.t += h
            x, y = self.person_path(self.t)
            self.data.mocap_pos[self.person] = [x, y, 0.0]
            self.lamp.step(h)

    def answer(self):
        state = self.lamp.state()
        return {"positions": [state[j]["counts"] for j in lamp_model.SERVO_JOINT],
                "loads": [min(1000, abs(state[j]["load_est"])) for j in lamp_model.SERVO_JOINT]}

    def person_in_room(self):
        x, _ = self.person_path(self.t)
        return x < 2.2

    def frame(self):
        """One world-stream frame (the twin page's /world.ws shape, v 1)."""
        person = None
        if self.person_in_room():
            x, y = self.person_path(self.t)
            px, _, pz = to_lamp_frame(x, y)
            # The way it faces, from +z toward +x (0 = the way the lamp faces): it always faces the lamp.
            yaw = math.degrees(math.atan2(-px, -pz)) % 360.0
            person = {"x": round(px, 3), "z": round(pz, 3), "yaw": round(yaw, 1), "height": 1.56}
        objects = []
        for name, (kind, size, (x, y, z), yaw, colour) in OBJECTS.items():
            ox, oy, oz = to_lamp_frame(x, y, z)
            objects.append({"id": name, "kind": kind, "size": list(size), "x": round(ox, 3), "y": round(oy, 3),
                            "z": round(oz, 3), "yaw": round(math.degrees(yaw), 1), "color": colour})
        return {"v": 1, "t": int(self.t * 1000), "person": person, "objects": objects, "screen": {"on": False}}


class Stream:
    """DIR/world-stream.sock: every client gets the newest frame at once, then each new one. Never blocks the physics."""

    def __init__(self, path):
        self.path = str(path)
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(self.path)
        self.srv.listen(8)
        self.clients, self.newest, self.lock = [], None, threading.Lock()
        threading.Thread(target=self._accept, daemon=True, name="world-stream").start()

    def _accept(self):
        while True:
            conn, _ = self.srv.accept()
            conn.setblocking(False)
            with self.lock:
                if self.newest:
                    self._send(conn, self.newest)
                self.clients.append(conn)

    @staticmethod
    def _send(conn, line):
        try:
            conn.send(line)
            return True
        except (BlockingIOError, InterruptedError):
            return True  # a slow reader loses this frame, not the link
        except OSError:
            return False

    def publish(self, frame):
        line = (json.dumps(frame, separators=(",", ":")) + "\n").encode()
        with self.lock:
            self.newest = line
            self.clients = [c for c in self.clients if self._send(c, line)]


class Eyes:
    """Every render, on a thread of its own with its own copy of the state, so the servo link never waits on one: the
    head camera's sight while the eyes want it, and a demo video (a 3/4 view with the head camera inset) when asked.
    Its GL context is made on its own thread, as EGL wants."""

    def __init__(self, world, dir_, video=None, fps=25, card=CARD, record_from=0.0):
        self.world, self.sight = world, Path(dir_) / "sight.jpg"
        self.video, self.fps, self.card, self.next_t = video, fps, card, record_from
        self.lock, self.snap, self.camera = threading.Lock(), None, False
        self.ready, self.stop = threading.Event(), threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True, name="eyes")
        self.thread.start()
        self.ready.wait(60)

    def offer(self, camera):
        """The newest state, taken from the physics after a step (a copy: the physics goes on at once)."""
        data = self.world.data
        with self.lock:
            self.snap = (self.world.t, data.qpos.copy(), data.mocap_pos.copy())
            self.camera = camera

    def _run(self):
        from PIL import Image, ImageDraw, ImageFont
        model = self.world.model
        data = mujoco.MjData(model)
        sight = mujoco.Renderer(model, 480, 640)
        view = head = ff = None
        if self.video:
            font = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
            big_font, card_font = ImageFont.truetype(font, 22), ImageFont.truetype(font, 16)
            view, head = mujoco.Renderer(model, 720, 1280), mujoco.Renderer(model, 240, 320)
            ff = subprocess.Popen(
                ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "1280x720",
                 "-r", str(self.fps), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", str(self.video)],
                stdin=subprocess.PIPE)
        # Warm every renderer now: a first render compiles its GL state (hundreds of ms).
        data.qpos[:] = self.world.data.qpos
        mujoco.mj_forward(model, data)
        for renderer, camera in ((sight, "head_cam"), (view, "view"), (head, "head_cam")):
            if renderer:
                renderer.update_scene(data, camera)
                renderer.render()
        self.ready.set()
        next_sight, seen = 0.0, None
        while not self.stop.is_set():
            with self.lock:
                snap, camera = self.snap, self.camera
            if snap is None or snap is seen:
                time.sleep(0.005)
                continue
            seen = snap
            t, qpos, mocap = snap
            data.qpos[:] = qpos
            data.mocap_pos[:] = mocap
            mujoco.mj_forward(model, data)
            if camera and t >= next_sight:
                next_sight = t + 0.1
                sight.update_scene(data, "head_cam")
                tmp = self.sight.with_suffix(".tmp.jpg")
                Image.fromarray(sight.render()).save(tmp, quality=80)
                os.replace(tmp, self.sight)
            if ff:
                # Video time is simulated time: one render, written as often as frames were due.
                due = 0
                while self.next_t <= t:
                    self.next_t += 1.0 / self.fps
                    due += 1
                if due:
                    view.update_scene(data, "view")
                    big = Image.fromarray(view.render())
                    head.update_scene(data, "head_cam")
                    big.paste(Image.fromarray(head.render()), (1280 - 340, 20))
                    d = ImageDraw.Draw(big)
                    d.rectangle([1280 - 341, 19, 1280 - 19, 261], outline=(255, 255, 255), width=2)
                    d.text((1280 - 340, 266), "head camera", fill=(255, 255, 255), font=big_font)
                    if self.card:
                        d.rectangle([0, 720 - 44, 1280, 720], fill=(0, 0, 0))
                        d.text((14, 720 - 33), self.card, fill=(235, 235, 235), font=card_font)
                    ff.stdin.write(big.tobytes() * due)
        if ff:
            ff.stdin.close()
            ff.wait()

    def close(self):
        self.stop.set()
        self.thread.join(30)


def serve(world, link_path, dir_, stream, eyes, seconds=0.0):
    """Serves lamp-sim on `link_path` until `seconds` of simulated time (0: forever, taking lamp-sim again after a
    restart). Each line is answered before anything is rendered. Returns how many lines were answered."""
    try:
        os.unlink(link_path)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(str(link_path))
    srv.listen(1)
    print(f"mujoco-body: listening on {link_path}", flush=True)
    people = Path(dir_) / "people"
    lines, next_frame = 0, 0.0
    while True:
        conn, _ = srv.accept()
        reader = conn.makefile("r")
        print("mujoco-body: lamp-sim connected", flush=True)
        last = time.monotonic()
        while seconds <= 0 or world.t < seconds:
            try:
                line = reader.readline()
            except OSError:
                line = ""
            if not line:
                print("mujoco-body: lamp-sim closed the link", flush=True)
                break
            asked = json.loads(line)
            world.ask(asked["goals"])
            now = time.monotonic()
            world.step(min(now - last, 0.12))
            last = now
            try:
                conn.sendall((json.dumps(world.answer()) + "\n").encode())
            except OSError:
                print("mujoco-body: lamp-sim dropped the link", flush=True)
                break
            lines += 1
            eyes.offer(bool(asked.get("camera")))
            if world.t >= next_frame:
                next_frame = world.t + 1.0 / STREAM_HZ
                stream.publish(world.frame())
                people.write_text("1\n" if world.person_in_room() else "0\n")
        conn.close()
        if seconds > 0 and world.t >= seconds:
            return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", required=True, help="lamp-sim's lamp folder: world.sock, sight.jpg, people, world-stream.sock")
    ap.add_argument("--lamp-xml", default=str(LAMP_DIR / "build" / "lamp.xml"))
    ap.add_argument("--walk", default="15,21", help="the person stand-in walks in from..stops at (simulated s)")
    ap.add_argument("--video")
    ap.add_argument("--seconds", type=float, default=0.0, help="end after this much simulated time (0: serve forever)")
    ap.add_argument("--record-from", type=float, default=13.0, help="simulated s at which a video starts (after the stand)")
    a = ap.parse_args()
    start, stop = (float(v) for v in a.walk.split(","))
    world = World(a.lamp_xml, walk_in(start, stop))
    stream = Stream(Path(a.dir) / "world-stream.sock")
    eyes = Eyes(world, a.dir, video=a.video, record_from=a.record_from)
    try:
        lines = serve(world, Path(a.dir) / "world.sock", a.dir, stream, eyes, a.seconds)
        print(f"mujoco-body: done at t {world.t:.1f} s, {lines} lines", flush=True)
    finally:
        eyes.close()


if __name__ == "__main__":
    sys.exit(main())
