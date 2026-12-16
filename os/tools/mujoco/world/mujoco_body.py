"""The virtual lamp's MuJoCo body and its room (sim only): the world `lamp-sim run DIR --mujoco SOCKET` drives.

    MUJOCO_GL=egl python mujoco_body.py --dir DIR [--lamp-xml PATH] [--video OUT.mp4 --seconds N]

- `DIR/world.sock`: lamp-sim's link (crates/sim/src/mujoco.rs). Each line in is the five servos' goals (counts), torque and
  whether the eyes want a picture. Each line out is where the joints are (counts) and their loads (0.1% of the drive).
  lamp-sim connects again after a restart. Simulated time follows the wall clock, because the real lamp-body runs on it.
- `DIR/sight.jpg`: the head camera's render while lamp-sim says the eyes want it (lamp-sim's own picture file: its stand-in
  eyes say each one on `camera/image`, where lamp-control and the developer kit take it).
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


def pick_gl():
    """MUJOCO_GL, unless you set it: the first backend of this system that mujoco loads with, else none (physics without pictures).
    A Linux with neither EGL nor OSMesa fails at `import mujoco` itself, so each is tried in a process of its own."""
    if os.environ.get("MUJOCO_GL"):
        return
    for gl in ("cgl",) if sys.platform == "darwin" else ("egl", "osmesa"):
        tried = subprocess.run([sys.executable, "-c", "import mujoco"], env={**os.environ, "MUJOCO_GL": gl}, capture_output=True)
        if tried.returncode == 0:
            os.environ["MUJOCO_GL"] = gl
            return
    os.environ["MUJOCO_GL"] = "disable"


pick_gl()
import mujoco  # noqa: E402
import numpy as np  # noqa: E402

HERE = Path(__file__).resolve().parent
LAMP_DIR = HERE.parent / "lamp"
sys.path.insert(0, str(LAMP_DIR))
import lamp_model  # noqa: E402

DESK_TOP = 0.75
HEAD_JOINTS = (3, 4)   # head roll and pitch, in servo order
HELD_SOLIMP = (0.9999, 0.9999, 0.001, 0.5, 2)   # a stiff friction: the solver's default let the head creep 35 counts in 10 s
# Where the lamp stands (world frame) and which way it faces: -y (toward the room's front; `lamp_place` turns the
# lamp's own +x front by -90 degrees about z).
LAMP_AT = (0.0, 0.45, DESK_TOP)
STREAM_HZ = 25.0
# The stand-in's head (world_xml's sphere) and the head camera's picture (lamp_model's head_cam, 4:3).
PERSON_HEAD_Z, PERSON_HEAD_R, HEAD_CAM_ASPECT = 1.45, 0.11, 4 / 3
# Faces to lamp-body's gaze socket (DIR/gaze.sock, `lamp-sim run`) this often, as lamp-eyes looks.
GAZE_HZ = 5.0
# The longest line lamp-sim's link may send (its own lines are about 100 bytes); longer is not lamp-sim's.
MOST_LINE = 4096
CARD = ("Simulated: masses, servo response, friction and camera mount are estimates; "
        "joint directions not yet measured on a lamp; look scripted, not seen.")

# The objects on the desk, as the world stream names them: id -> (kind, full size [w, h, d] in its own frame, world
# centre, yaw (rad), colour). w is across the room (x), h up, d along y.
OBJECTS = {
    "desk": ("box", (1.2, 0.04, 0.7), (0.0, 0.35, DESK_TOP - 0.02), 0.0, "#8c613d"),
    "mug": ("cylinder", (0.08, 0.10, 0.08), (0.3, 0.23, DESK_TOP + 0.05), 0.0, "#3373b3"),
    "book": ("box", (0.22, 0.04, 0.30), (-0.32, 0.30, DESK_TOP + 0.02), 0.26, "#b33333"),
}


SCREEN_W, SCREEN_H = 960, 496   # the wall's own aspect (5.96 x 3.08 m), so the picture is not stretched on it
# The screen in front of the desk (`--screen-camera`, `--screen-feed`), facing the lamp: its centre (world), and its half width and height.
# The WHOLE front wall the lamp faces is the picture, floor to ceiling and side to side: a picture is cover-fitted (its aspect kept,
# scaled to cover the wall, the overflow cropped at the edges), so there are no dark bands.
# The room is h2's page's: the front wall 3.0 m in front of the lamp's base (world y = 0.45 - 3.0), the back wall 3.75 m behind it, the sides +-3 m, the ceiling 2.35 m above the desk top.
SCREEN_AT, SCREEN_HALF = (0.0, -2.525, 1.54), (2.98, 1.54)


def world_xml(screen=False, feed=False):
    tex_rgb = "0.86 0.85 0.8" if feed and not screen else "0.05 0.05 0.05"
    front_wall = "wall_dark" if screen else "wall"
    both = screen or feed   # `feed`: the wall takes pictures a page sends (--screen-feed); plain wall until one comes
    screen_asset = (f'<texture name="screen_tex" type="2d" builtin="flat" rgb1="{tex_rgb}" width="{SCREEN_W}" height="{SCREEN_H}"/>'
                    '<material name="screen_mat" texture="screen_tex" emission="1" specular="0" texuniform="false"/>') if both else ""
    sx, sy, sz = SCREEN_AT
    screen_body = f"""
    <body name="screen" pos="{sx} {sy} {sz}">
      <geom name="screen_face" type="plane" size="{SCREEN_HALF[0]} {SCREEN_HALF[1]} 0.01" euler="-1.5708 0 0" material="screen_mat" contype="0" conaffinity="0"/>
      <geom name="screen_back" type="box" size="{SCREEN_HALF[0] + 0.015} 0.012 {SCREEN_HALF[1] + 0.015}" pos="0 -0.014 0" rgba="0.08 0.08 0.09 1" contype="0" conaffinity="0"/>
    </body>""" if both else ""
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
    <material name="wall_dark" rgba="0.04 0.04 0.045 1"/>
    {screen_asset}
  </asset>
  <worldbody>
    <light pos="0.5 -1.5 2.6" dir="-0.2 0.6 -1" diffuse="0.8 0.8 0.75" castshadow="true"/>
    <geom name="floor" type="plane" size="3.05 3.4 0.1" pos="0 0.825 0" material="floor"/>
    <geom name="wall_back" type="box" size="3.05 0.02 1.55" pos="0 4.2 1.55" material="wall"/>
    <geom name="wall_left" type="box" size="0.02 3.4 1.55" pos="-3 0.825 1.55" material="wall"/>
    <geom name="wall_right" type="box" size="0.02 3.4 1.55" pos="3 0.825 1.55" material="wall"/>
    <geom name="wall_front" type="box" size="3.05 0.02 1.55" pos="0 -2.55 1.55" material="{front_wall}"/>
    <geom name="ceiling" type="box" size="3.05 3.4 0.02" pos="0 0.825 3.1" material="wall"/>
    <body name="desk" pos="0 0.35 0">
      <geom type="box" size="0.6 0.35 0.02" pos="0 0 {DESK_TOP - 0.02}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="-0.55 -0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="0.55 -0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="-0.55 0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom type="box" size="0.03 0.03 {(DESK_TOP - 0.04) / 2}" pos="0.55 0.3 {(DESK_TOP - 0.04) / 2}" material="wood"/>
      <geom name="mug" type="cylinder" size="0.04 0.05" pos="0.3 -0.12 {DESK_TOP + 0.05}" rgba="0.2 0.45 0.7 1"/>
      <geom name="book" type="box" size="0.11 0.15 0.02" pos="-0.32 -0.05 {DESK_TOP + 0.02}" euler="0 0 0.26" rgba="0.7 0.2 0.2 1"/>
    </body>
    <body name="lamp_place" pos="{LAMP_AT[0]} {LAMP_AT[1]} {LAMP_AT[2]}" euler="0 0 -1.5708"/>{screen_body}
    <body name="person" mocap="true" pos="{OUTSIDE[0]} {OUTSIDE[1]} 0">
      <geom type="capsule" fromto="0 0 0.15 0 0 1.22" size="0.16" rgba="0.35 0.5 0.4 1" contype="0" conaffinity="0"/>
      <geom type="sphere" size="0.11" pos="0 0 1.45" rgba="0.85 0.7 0.6 1" contype="0" conaffinity="0"/>
    </body>
    <body name="view_target" pos="-0.15 -0.1 0.96"/>
    <camera name="view" mode="targetbody" target="view_target" pos="0.74 1.1 1.25" fovy="54"/>
  </worldbody>
</mujoco>"""


OUTSIDE = (8.0, -2.5)   # where the stand-in is while it is off (far outside the room's side wall)


def no_stand_in(_t):
    """The default: nobody walks in (`--stand-in` asks for the stand-in). Presence then comes from the voice."""
    return OUTSIDE


def cover_fit(image, width, height):
    """A PIL image scaled to cover width x height with its aspect kept, the overflow cropped evenly at the edges."""
    from PIL import Image, ImageOps
    return ImageOps.fit(image.convert("RGB"), (width, height), Image.LANCZOS, centering=(0.5, 0.5))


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
    def __init__(self, lamp_xml, person_path, screen=False, feed=False):
        self.screen, self.feed = screen, feed
        spec = mujoco.MjSpec.from_string(world_xml(screen, feed))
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
        self.t, self.owed = 0.0, 0.0
        # Torque per servo, as lamp-sim asks it: a position actuator has no off, so off is its gain and bias at 0 (the
        # joint limp, under gravity and its own damping), and on puts them back.
        aid = self.lamp.aid
        self.torque = [True] * 5
        self._friction = self.model.dof_frictionloss[self.lamp.dadr].copy()
        self._solimp = self.model.dof_solimp[self.lamp.dadr].copy()
        self._gain = self.model.actuator_gainprm[aid, 0].copy()
        self._bias = self.model.actuator_biasprm[aid, 1:3].copy()
        mujoco.mj_forward(self.model, self.data)

    def found(self, goals):
        """The joints put where lamp-sim's servos are found (its first goals), at rest. Started at deg 0 whatever the arm,
        another arm's fold was found out of place and its shoulder left low. The shoulder's and elbow's stops go there
        too: a folded arm rests on them. Without them the servos held its weight, and lamp-body eased the shoulder's goal
        down every 1.7 s, 60 counts in the first 12 s."""
        self.lamp.set_counts(list(goals))
        for i in (1, 2):  # shoulder, elbow: fewer counts is down, the way past the fold
            self.model.jnt_range[self.lamp.jid[i], 0] = math.radians(self.lamp.goal_deg[i])
        self.lamp.cmd_deg = list(self.lamp.goal_deg)
        for i, deg in enumerate(self.lamp.goal_deg):
            self.data.qpos[self.lamp.qadr[i]] = math.radians(deg)
            self.data.qvel[self.lamp.dadr[i]] = 0.0
            self.data.ctrl[self.lamp.aid[i]] = math.radians(deg)
        mujoco.mj_forward(self.model, self.data)

    def ask(self, goals, torque=None):
        """lamp-sim's goals and, when given, its torque per servo (the reviewer's P2 on #9270: torque off was ignored)."""
        self.lamp.set_counts(list(goals))
        for i, on in enumerate(torque or []):
            if bool(on) != self.torque[i]:
                self.set_torque(i, bool(on))

    def set_torque(self, i, on):
        a = self.lamp.aid[i]
        self.torque[i] = on
        # A limp head stays where it is, held by its gears: without this it fell under its own weight before lamp-body had
        # switched its torque on (about 650 counts in 1 s), and the body found its head tipped and would not stand. The
        # shoulder and the elbow still fall back to their fold, as a lamp's arm does.
        if i in HEAD_JOINTS:
            self.model.dof_frictionloss[self.lamp.dadr[i]] = self._friction[i] if on else lamp_model.FORCE_LIMIT
            self.model.dof_solimp[self.lamp.dadr[i]] = self._solimp[i] if on else HELD_SOLIMP
        if on:
            # Torque back on holds where the joint is now, as a servo does: never a snap to a command from before it went limp.
            here = math.degrees(self.data.qpos[self.lamp.qadr[i]])
            self.lamp.cmd_deg[i] = here
            self.data.ctrl[a] = math.radians(here)
            self.model.actuator_gainprm[a, 0] = self._gain[i]
            self.model.actuator_biasprm[a, 1:3] = self._bias[i]
        else:
            self.model.actuator_gainprm[a, 0] = 0.0
            self.model.actuator_biasprm[a, 1:3] = 0.0

    def step(self, dt):
        """Advance `dt` simulated seconds in whole physics steps; the part of a step left over is carried to the next call,
        so many short calls add up to the wall clock (the reviewers' P3 on #9270: each call rounded on its own)."""
        h = self.model.opt.timestep
        self.owed += dt
        n = int(self.owed / h + 1e-9)
        self.owed -= n * h
        for _ in range(n):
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

    def face(self):
        """Where the person stand-in's head is in the head camera's picture, as lamp-eyes says a face on a lamp
        (docs/eyes.md): {"x", "y"} from -1 (left, top) to 1 (right, bottom), "size" its height as a share of the
        picture's, "turned" 0 (it always faces the lamp); None while it is out of the room or out of the picture.
        From the world's own geometry, not a picture: nothing is detected."""
        if not self.person_in_room():
            return None
        cam = self.model.camera("head_cam").id
        x, y = self.person_path(self.t)
        head = np.array([x, y, PERSON_HEAD_Z]) - self.data.cam_xpos[cam]
        rot = self.data.cam_xmat[cam].reshape(3, 3)
        right, up, back = rot.T @ head  # the camera's own frame: x right, y up, looking down -z
        if back >= -0.05:
            return None
        depth = -back
        half_h = math.tan(math.radians(self.model.cam_fovy[cam]) / 2)
        half_w = half_h * HEAD_CAM_ASPECT
        fx, fy = right / depth / half_w, -up / depth / half_h
        if abs(fx) > 1 or abs(fy) > 1:
            return None
        size = 2 * PERSON_HEAD_R / depth / (2 * half_h)
        return {"x": round(float(fx), 3), "y": round(float(fy), 3), "size": round(float(size), 3), "turned": 0.0}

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
        if self.screen:
            x, y, z = to_lamp_frame(*SCREEN_AT)
            objects.append({"id": "screen", "kind": "box", "size": [SCREEN_HALF[0] * 2, SCREEN_HALF[1] * 2, 0.02],
                            "x": round(x, 3), "y": round(y, 3), "z": round(z, 3), "yaw": 0.0, "color": "#141416"})
        # The picture itself never goes on the stream: only whether the screen is on.
        return {"v": 1, "t": int(self.t * 1000), "person": person, "objects": objects, "screen": {"on": self.screen}}


class People:
    """`DIR/people` for lamp-sim's eyes' stand-in: 1 while the person stand-in is in the room, else 0. Written whole by a
    rename, and only when it changes: lamp-sim reads it several times a second and takes a file it cannot read (absent, or
    caught empty between a truncate and a write) as one person, which made a person "arrive" in an empty room (h1's P2)."""

    def __init__(self, dir_):
        self.path, self.said = Path(dir_) / "people", None

    def say(self, here):
        value = "1\n" if here else "0\n"
        if value == self.said:
            return
        part = self.path.with_name("people.tmp")
        part.write_text(value)
        os.replace(part, self.path)
        self.said = value


class Camera:
    """The host's camera for the screen (`--screen-camera DEVICE`): ffmpeg reads it, and only the newest frame is kept,
    in memory. PRIVATE: it shows the room and people. Nothing here saves, logs or streams a frame; a video recorded with
    the screen on holds it, so such a video stays private (never committed or posted)."""

    def __init__(self, device):
        self.newest, self.lock = None, threading.Lock()
        size = SCREEN_W * SCREEN_H * 3
        # `lavfi:SOURCE` is an ffmpeg test source (a synthetic picture for a check, no camera); anything else is a camera device.
        source = ["-f", "lavfi", "-i", device[6:]] if device.startswith("lavfi:") else ["-f", "v4l2", "-video_size", "1280x720", "-framerate", "15", "-i", device]
        self.ff = subprocess.Popen(
            ["ffmpeg", "-loglevel", "error", *source,
             "-vf", f"scale={SCREEN_W}:{SCREEN_H}:force_original_aspect_ratio=increase,crop={SCREEN_W}:{SCREEN_H}", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"],
            stdout=subprocess.PIPE)
        threading.Thread(target=self._read, args=(size,), daemon=True, name="screen-camera").start()

    def _read(self, size):
        while True:
            frame = self.ff.stdout.read(size)
            if len(frame) < size:
                return
            with self.lock:
                self.newest = frame

    def frame(self):
        with self.lock:
            return self.newest

    def close(self):
        self.ff.kill()
        self.ff.wait()


class FrameOut:
    """The camera's newest picture, for the twin page's wall, from memory over DIR/screen-out.sock (0600): a client that connects gets
    [4-byte big-endian length][JPEG] of the newest picture (length 0: none yet) and the body closes the connection. Nothing is written to disk.
    Each client has its own thread and WRITE_FOR seconds in all to take the picture: one that stops reading is dropped, and never holds up
    the next. At most MAX_CLIENTS at once (more are closed at once); `close()` closes every connection that is still open."""
    WRITE_FOR = 2.0     # s for a client to take its picture, whole
    MAX_CLIENTS = 4

    def __init__(self, path, camera):
        self.path, self.camera = str(path), camera
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(self.path)
        os.chmod(self.path, 0o600)
        self.srv.listen(4)
        self.live, self.lock, self.closed = set(), threading.Lock(), False
        threading.Thread(target=self._serve, daemon=True, name="screen-out").start()

    def _serve(self):
        while True:
            try:
                conn, _ = self.srv.accept()
            except OSError:
                return
            with self.lock:
                if self.closed or len(self.live) >= self.MAX_CLIENTS:
                    conn.close()
                    continue
                self.live.add(conn)
            threading.Thread(target=self._answer, args=(conn,), daemon=True, name="screen-out-client").start()

    def _answer(self, conn):
        import io
        from PIL import Image
        try:
            conn.settimeout(self.WRITE_FOR)     # one deadline for the whole sendall: a reader that stalls is dropped
            frame = self.camera.frame()
            if frame is None:
                conn.sendall((0).to_bytes(4, "big"))
            else:
                out = io.BytesIO()
                Image.fromarray(np.frombuffer(frame, dtype=np.uint8).reshape(SCREEN_H, SCREEN_W, 3)).save(out, format="JPEG", quality=80)
                conn.sendall(len(out.getvalue()).to_bytes(4, "big") + out.getvalue())
        except OSError:     # includes the timeout, and a connection `close()` shut
            pass
        finally:
            with self.lock:
                self.live.discard(conn)
            conn.close()

    def close(self):
        with self.lock:
            self.closed = True
            live = list(self.live)
        self.srv.close()
        for conn in live:
            try:
                conn.shutdown(socket.SHUT_RDWR)     # wakes a sendall that is blocked on a reader that does not read
            except OSError:
                pass
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass


class Feed:
    """The wall's pictures from a page (`--screen-feed`): the twin server connects to DIR/screen-feed.sock and sends [4-byte big-endian length][JPEG];
    only the NEWEST picture is kept, in memory (no file, no log). The wall is plain again when the sender closes or 1.5 s pass without a picture.
    PRIVATE like the camera: a video recorded with a picture on the wall stays private."""
    CAP = 400_000      # bytes in one picture
    STALE = 1.5        # s without a picture: plain wall
    PLAIN = bytes([219, 217, 204]) * (SCREEN_W * SCREEN_H)   # the wall's own colour

    def __init__(self, path):
        self.path = str(path)
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(self.path)
        os.chmod(self.path, 0o600)
        self.srv.listen(2)
        self.newest, self.at, self.lock = None, 0.0, threading.Lock()
        threading.Thread(target=self._accept, daemon=True, name="screen-feed").start()

    def _accept(self):
        from PIL import Image
        import io
        while True:
            try:
                conn, _ = self.srv.accept()
            except OSError:
                return          # the socket was closed with the world
            try:
                while True:
                    head = self._read(conn, 4)
                    if head is None:
                        break
                    n = int.from_bytes(head, "big")
                    if n == 0:      # the page switched the wall off: plain wall at once
                        with self.lock:
                            self.newest = None
                        continue
                    if n > self.CAP:
                        break           # not a picture of ours: drop the sender
                    jpeg = self._read(conn, n)
                    if jpeg is None:
                        break
                    try:
                        rgb = cover_fit(Image.open(io.BytesIO(jpeg)), SCREEN_W, SCREEN_H).tobytes()
                    except Exception as error:
                        continue
                    with self.lock:
                        self.newest, self.at = rgb, time.monotonic()
            finally:
                conn.close()
                with self.lock:
                    self.newest = None

    @staticmethod
    def _read(conn, n):
        data = b""
        while len(data) < n:
            chunk = conn.recv(n - len(data))
            if not chunk:
                return None
            data += chunk
        return data

    def frame(self):
        with self.lock:
            if self.newest is not None and time.monotonic() - self.at <= self.STALE:
                return self.newest
        return self.PLAIN

    def close(self):
        self.srv.close()
        try:
            os.unlink(self.path)
        except FileNotFoundError:
            pass


class Gaze:
    """lamp-body's gaze socket (a datagram socket lamp-body binds when `lamp-sim run` starts it): one
    {"face": {...}} or {"face": null} a look, as lamp-eyes sends on a lamp. Nothing when no body listens."""

    def __init__(self, path):
        self.path = str(path)
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.sock.setblocking(False)

    def send(self, face):
        try:
            self.sock.sendto(json.dumps({"face": face}, separators=(",", ":")).encode(), self.path)
        except OSError:
            pass  # no body there yet, or it is busy: the next look goes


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
        os.chmod(self.path, 0o600)  # only this user's page server, whatever the folder's mode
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
        """True while the client stays. A frame is sent whole or not at all: a reader too slow to take any of it loses that
        frame; one that took only part of it is dropped (the reviewers' P3 on #9270: the next frame would splice onto the
        part), and reconnects to the newest."""
        try:
            sent = conn.send(line)
        except (BlockingIOError, InterruptedError):
            return True
        except OSError:
            sent = -1
        if sent == len(line):
            return True
        try:
            conn.close()
        except OSError:
            pass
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

    def __init__(self, world, dir_, video=None, fps=25, card=CARD, record_from=0.0, camera=None):
        self.world, self.sight, self.screen_camera = world, Path(dir_) / "sight.jpg", camera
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
        """The render thread. With no way to draw here (no EGL or OSMesa, a Mac with no accelerated OpenGL) the physics goes on without it."""
        try:
            self._render()
        except Exception as error:  # noqa: BLE001 - whatever the GL library raises
            if self.ready.is_set():
                raise
            why = str(error).strip().splitlines()[-1] if str(error).strip() else type(error).__name__
            more = "" if sys.platform == "darwin" else " On Linux install libegl1 or libosmesa6."
            print(f"mujoco-body: no head camera here: nothing can be drawn ({why}); the physics runs without pictures.{more}", flush=True)
            self.sight.with_name("world.nodraw").touch()      # lamp-sim reads it: the browser's camera is the lamp's view then
        finally:
            self.ready.set()

    def _render(self):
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
        textures = []
        if self.screen_camera:
            from live_texture import LiveTexture
            textures = [(r, LiveTexture(model, r, "screen_tex")) for r in (sight, view, head) if r]
        self.ready.set()
        next_sight, seen, shown = 0.0, None, None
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
            if textures:
                picture = self.screen_camera.frame()
                if picture is not None and picture is not shown:
                    shown = picture
                    # Seen from the lamp's side the plane's +x runs to the viewer's left: flipped here, so the
                    # screen shows the picture as a monitor does (its left on the left).
                    rgb = np.frombuffer(picture, dtype=np.uint8).reshape(SCREEN_H, SCREEN_W, 3)[:, ::-1]
                    # mjr_uploadTexture writes into the GL context that is current: each renderer's own first.
                    for renderer, texture in textures:
                        renderer._gl_context.make_current()
                        texture.update(rgb)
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
    os.chmod(str(link_path), 0o600)  # only this user's lamp-sim, whatever the folder's mode
    srv.listen(1)
    print(f"mujoco-body: listening on {link_path}", flush=True)
    people = People(dir_)
    # The room is there before lamp-sim links: the page gets a frame at once on connect, whatever lamp-sim does.
    stream.publish(world.frame())
    people.say(world.person_in_room())
    lines, next_frame, next_gaze = 0, 0.0, 0.0
    gaze = Gaze(Path(dir_) / "gaze.sock")
    placed = False
    while True:
        conn, _ = srv.accept()
        reader = conn.makefile("r")
        print("mujoco-body: lamp-sim connected", flush=True)
        last = time.monotonic()
        while seconds <= 0 or world.t < seconds:
            try:
                line = reader.readline(MOST_LINE)
            except OSError:
                line = ""
            if not line:
                print("mujoco-body: lamp-sim closed the link", flush=True)
                break
            if not line.endswith("\n"):
                print(f"mujoco-body: a line over {MOST_LINE} bytes: not lamp-sim's; the link is dropped", flush=True)
                break
            asked = json.loads(line)
            # Once for this world. All zeros is lamp-sim's link before its servos said anything.
            if not placed and any(asked["goals"]):
                world.found(asked["goals"])
                placed = True
            world.ask(asked["goals"], asked.get("torque"))
            now = time.monotonic()
            # Overload: never more than 0.12 s at once. A longer gap (lamp-sim stalled, or between links) is not caught up,
            # so then the room (the person's walk, a video) runs behind the wall clock by that much; said in the README.
            world.step(min(now - last, 0.12))
            last = now
            try:
                conn.sendall((json.dumps(world.answer()) + "\n").encode())
            except OSError:
                print("mujoco-body: lamp-sim dropped the link", flush=True)
                break
            lines += 1
            eyes.offer(bool(asked.get("camera")))
            if world.t >= next_gaze:
                next_gaze = world.t + 1.0 / GAZE_HZ
                gaze.send(world.face())
            if world.t >= next_frame:
                next_frame = world.t + 1.0 / STREAM_HZ
                stream.publish(world.frame())
                people.say(world.person_in_room())
        # The reader holds the socket open too: both closed, so lamp-sim (or a sender of a bad line) sees the link end.
        reader.close()
        conn.close()
        if seconds > 0 and world.t >= seconds:
            return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", required=True, help="lamp-sim's lamp folder: world.sock, sight.jpg, people, world-stream.sock")
    ap.add_argument("--lamp-xml", default=str(LAMP_DIR / "build" / "lamp.xml"))
    ap.add_argument("--stand-in", action="store_true",
                    help="the person stand-in walks in (off by default: nobody comes, DIR/people stays 0)")
    ap.add_argument("--walk", default="15,21", help="with --stand-in: it walks in from..stops at (simulated s)")
    ap.add_argument("--video")
    ap.add_argument("--seconds", type=float, default=0.0, help="end after this much simulated time (0: serve forever)")
    ap.add_argument("--record-from", type=float, default=13.0, help="simulated s at which a video starts (after the stand)")
    ap.add_argument("--screen-feed", action="store_true",
                    help="the front wall takes pictures a page sends on DIR/screen-feed.sock (a Mac's browser camera); plain wall until one comes")
    ap.add_argument("--screen-camera", metavar="DEVICE",
                    help="a screen in front of the desk shows this camera live (e.g. /dev/video0). PRIVATE: a video with it stays private")
    a = ap.parse_args()
    start, stop = (float(v) for v in a.walk.split(","))
    world = World(a.lamp_xml, (walk_in(start, stop) if a.stand_in else no_stand_in), screen=bool(a.screen_camera), feed=a.screen_feed)
    camera = Camera(a.screen_camera) if a.screen_camera else Feed(Path(a.dir) / "screen-feed.sock") if a.screen_feed else None
    out = FrameOut(Path(a.dir) / "screen-out.sock", camera) if a.screen_camera else None
    stream = Stream(Path(a.dir) / "world-stream.sock")
    eyes = Eyes(world, a.dir, video=a.video, record_from=a.record_from, camera=camera)
    try:
        lines = serve(world, Path(a.dir) / "world.sock", a.dir, stream, eyes, a.seconds)
        print(f"mujoco-body: done at t {world.t:.1f} s, {lines} lines", flush=True)
    finally:
        eyes.close()
        if camera:
            camera.close()
        if out:
            out.close()


if __name__ == "__main__":
    sys.exit(main())
