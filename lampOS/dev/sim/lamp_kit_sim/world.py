"""Five simulated servos, one head camera and a scripted desk."""

import base64
import io
import math
import os
import re
import sys
import time
from pathlib import Path

# MuJoCo chooses its GL backend at import time. A headless Linux host has no X display.
if sys.platform.startswith("linux") and not os.environ.get("DISPLAY"):
    os.environ.setdefault("MUJOCO_GL", "egl")

import mujoco
import numpy as np
from PIL import Image

# Servo order on body/joint_states. The MuJoCo pitch is up-positive while
# the bus reports every joint increasing with encoder counts from 2048.
NAMES = ["base_yaw", "shoulder", "elbow", "head_roll", "head_pitch"]
JOINTS = ["base_yaw", "base_pitch", "elbow_pitch", "wrist_roll", "wrist_pitch"]
HOME = np.array([2028, 2048, 1946, 2085, 1817])
STAND = np.array([2028, 2621, 2558, 2085, 1817])
SIGN = np.array([1, 1, 1, 1, -1])
RAD = 2 * math.pi / 4096
# body/mood move frames are offsets from STAND, in pitch, roll, yaw, shoulder, elbow order.
MOVE_TO_BUS = [2, 3, 4, 1, 0]
COLOURS = {
    "yellow": (1, 0.8, 0),
    "red": (1, 0, 0),
    "green": (0, 1, 0),
    "blue": (0, 0, 1),
    "cyan": (0, 1, 1),
    "purple": (0.5, 0, 1),
    "orange": (1, 0.4, 0),
    "pink": (1, 0.25, 0.5),
    "white": (1, 1, 1),
    "warm": (1, 0.83, 0.67),
}
# crates/body/src/moves.rs check_reach, with the product unit's 250-count yaw reach.
REACH = (200, 200, 250, 350, 350)
FASTEST = np.array([900, 1300, 1000, 800, 800], dtype=np.float32)
BODY_NAMES = frozenset(
    """
    nod headshake greeting laugh shy stretching idle acknowledge curious happy caring
    surprised confused sleepy excited scanning dance_chill dance_groove dance_hype
    dance_waltz dance_jazz called tilt_left tilt_right look_up dip settle
""".split()  # noqa: SIM905
)
GESTURES = {
    "stretching": [0, 42, 75, 0, -48],
    "nod": [0, 0, 0, 0, 80],
    "curious": [40, 0, 0, 52, -28],
    "wave": [60, 0, 0, -65, 0],
}


def move_refusal(move):
    if not isinstance(move, dict) or move.keys() != {"name", "step_ms", "frames"}:
        return "expected name, step_ms and frames"
    name, step, frames = move["name"], move["step_ms"], move["frames"]
    if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9_-]{1,32}", name):
        return "invalid move name"
    if name in BODY_NAMES:
        return "one of the body's own gestures"
    if type(step) is not int or not 40 <= step <= 1000:
        return "step_ms outside 40 to 1000"
    if not isinstance(frames, list) or not 1500 <= (len(frames) - 1) * step <= 10000:
        return "duration outside 1500 to 10000 ms"
    if any(
        not isinstance(f, list)
        or len(f) != 5
        or any(type(v) is not int or not -32768 <= v <= 32767 for v in f)
        for f in frames
    ):
        return "expected five integer counts per frame"
    if any(frames[0]) or any(frames[-1]):
        return "move must begin and end at zero"
    counts = np.array(frames)
    if np.any(np.abs(counts) > REACH):
        return "move exceeds joint reach"
    seconds = np.float32(step / 1000)
    speeds = np.abs(np.diff(counts, axis=0)).astype(np.float32) / seconds
    if np.any(speeds > FASTEST + np.float32(2) / seconds):
        return "move exceeds joint speed"
    return None


class Desk:
    def __init__(self):
        self.model = mujoco.MjModel.from_xml_path(str(Path(__file__).with_name("desk.xml")))
        self.data = mujoco.MjData(self.model)
        self.qadr = [int(self.model.joint(j).qposadr[0]) for j in JOINTS]
        self.dadr = [int(self.model.joint(j).dofadr[0]) for j in JOINTS]
        self.act = [self.model.actuator("act_" + j).id for j in JOINTS]
        mujoco.mj_resetDataKeyframe(self.model, self.data, self.model.key("stand").id)
        self.update_geometry()
        self.goal = STAND.copy().astype(float)
        self.motion = None
        self.events = []
        self.light = {"on": True, "colour": "warm", "level": 4}
        self.set_light(self.light)
        self.renderer = None
        self.present = False
        self.fraction = 0.0

    def set_light(self, value):
        new = {**self.light, **value}
        if (
            type(new["on"]) is not bool
            or type(new["level"]) is not int
            or not 1 <= new["level"] <= 5
            or not isinstance(new["colour"], str)
            or new["colour"] not in COLOURS
        ):
            raise ValueError("invalid light command")
        self.light = {field: new[field] for field in self.light}
        light = self.model.light("ring_light")
        light.active[0] = int(new["on"])
        light.diffuse[:] = np.array(COLOURS[new["colour"]]) * (new["level"] / 5 if new["on"] else 0)

    def mood(self, request):
        if "move" in request:
            move = request["move"]
            why = move_refusal(move)
            if why:
                name = move.get("name") if isinstance(move, dict) else None
                self.events.append(
                    {
                        "name": name if isinstance(name, str) else "",
                        "state": "dropped",
                        "why": why,
                    }
                )
                return
            name, step = move["name"], move["step_ms"]
            offsets = np.array(move["frames"])[:, MOVE_TO_BUS]
        else:
            name = request.get("gesture")
            if not isinstance(name, str) or not name:
                raise ValueError("expected gesture or move")
            offsets = np.array([[0] * 5, GESTURES.get(name, GESTURES["nod"]), [0] * 5])
            step = 450
        if self.motion:
            self.events.append({"name": self.motion[0], "state": "dropped", "why": "superseded"})
        self.motion = (name, self.data.time, step / 1000, STAND + offsets)
        self.events.append({"name": name, "state": "began"})

    def gaze(self, request):
        face = request.get("face")
        if "face" not in request:
            raise ValueError("expected face")
        if face is None:
            return
        if not isinstance(face, dict) or any(
            type(face.get(k)) not in (float, int) or not -1 <= face[k] <= 1 for k in ("x", "y")
        ):
            raise ValueError("expected normalized face x and y")
        if not self.motion:
            self.goal[[0, 4]] += [face["x"] * 160, face["y"] * 100]
            self.goal = np.clip(self.goal, STAND - 480, STAND + 480)

    def advance(self, seconds):
        # Use the model's 2 ms integrator, retaining the fractional step between ticks.
        self.fraction += min(seconds, 0.12)
        h = self.model.opt.timestep
        while self.fraction >= h:
            self.fraction -= h
            if self.motion:
                name, start, step, poses = self.motion
                t = (self.data.time - start) / step
                i = min(int(t), len(poses) - 1)
                if i == len(poses) - 1:
                    self.goal = poses[-1].astype(float)
                    self.events.append({"name": name, "state": "over"})
                    self.motion = None
                else:
                    self.goal = poses[i] + (t - i) * (poses[i + 1] - poses[i])
            phase = self.data.time % 36
            self.present = 4 <= phase < 25
            self.data.mocap_pos[0] = (
                [0.28 * math.cos(phase / 4), -0.65, -0.17] if self.present else [5, -5, 0]
            )
            target = np.clip((self.goal - HOME) * SIGN * RAD, -math.pi / 2, math.pi / 2)
            ctrl = self.data.ctrl[self.act]
            self.data.ctrl[self.act] = ctrl + np.clip(
                target - ctrl, -math.radians(250) * h, math.radians(250) * h
            )
            mujoco.mj_step(self.model, self.data)

    def joints(self):
        zero = (HOME - 2048) * RAD
        return {
            "name": NAMES,
            "position": (zero + self.data.qpos[self.qadr] * SIGN).tolist(),
            "velocity": (self.data.qvel[self.dadr] * SIGN).tolist(),
            "effort": [],
            "commanded": (zero + self.data.ctrl[self.act] * SIGN).tolist(),
        }

    def faces(self):
        # Project the scripted person's head into this camera, so following it closes the loop.
        cam = self.data.camera("head_cam")
        center = self.data.mocap_pos[0] + [0, 0, 1.45]
        x, y, z = cam.xmat.reshape(3, 3).T @ (center - cam.xpos)
        faces = []
        if self.present and z < -0.11:
            scale = -2 * z * math.tan(math.radians(30))
            cx, cy = 0.5 + 0.75 * x / scale, 0.5 - y / scale
            half = 0.11 / scale
            if half < cy < 1 - half and 0.75 * half < cx < 1 - 0.75 * half:
                faces.append(
                    {
                        "id": "sim-person",
                        "confidence": 1.0,
                        "xmin": cx - 0.75 * half,
                        "xmax": cx + 0.75 * half,
                        "ymin": cy - half,
                        "ymax": cy + half,
                    }
                )
        return {"faces": faces}

    def update_geometry(self):
        mujoco.mj_forward(self.model, self.data)

    def camera(self, captured_ns=None):
        if self.renderer is None:
            self.renderer = mujoco.Renderer(self.model, height=240, width=320)
        self.renderer.update_scene(self.data, camera="head_cam")
        image = Image.fromarray(self.renderer.render())
        buf = io.BytesIO()
        image.save(buf, format="JPEG", quality=82)
        sec, nsec = divmod(captured_ns if captured_ns is not None else time.time_ns(), 10**9)
        return {
            "timestamp": {"sec": sec, "nsec": nsec},
            "frame_id": "camera",
            "format": "jpeg",
            "data": base64.b64encode(buf.getvalue()).decode("ascii"),
        }

    def close(self):
        if self.renderer is not None:
            self.renderer.close()
