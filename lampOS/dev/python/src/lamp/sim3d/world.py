"""Five simulated servos, one head camera and a scripted desk."""

import base64
import copy
import io
import json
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

from ..testing import GESTURE_MOTION, GESTURE_SECONDS

# Servo order on body/joint_states. The MuJoCo pitch is up-positive while
# the bus reports every joint increasing with encoder counts from 2048.
# Build 17414, standing V2: body/limits and FT-10's held pitch command (#9444).
# The head's reported home and its active standing command are different frames.
BODY_LIMITS = {
    "joints": [
        {"name": "base_yaw", "min": 1564, "max": 2524, "home": 2044},
        {"name": "shoulder", "min": 1628, "max": 3061, "folded": 2048, "stand": 2641},
        {"name": "elbow", "min": 1628, "max": 2999, "folded": 2048, "stand": 2579},
        {"name": "head_roll", "min": 2046, "max": 2048, "home": 2047},
        {"name": "head_pitch", "min": 1864, "max": 2029, "home": 2014},
    ],
    "speed": 300.0,
    "acceleration": 1800.0,
    "force": 600,
    "heat_stop": 69,
    "stands": True,
}
NAMES = [joint["name"] for joint in BODY_LIMITS["joints"]]
MIN_COUNTS = np.array([joint["min"] for joint in BODY_LIMITS["joints"]])
MAX_COUNTS = np.array([joint["max"] for joint in BODY_LIMITS["joints"]])
STAND = np.array([joint.get("stand", joint.get("home")) for joint in BODY_LIMITS["joints"]])
STAND[4] = 1696  # Active pitch command at full height in the recorded trace.
JOINTS = ["base_yaw", "base_pitch", "elbow_pitch", "wrist_roll", "wrist_pitch"]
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
# The recorded product rejects yaw past 250 even with app/map switches on (#9460 c7354254340).
FASTEST = np.array([900, 1300, 1000, 800, 800], dtype=np.float32)
BODY_NAMES = frozenset(
    """
    nod headshake greeting laugh shy stretching idle acknowledge curious happy caring
    surprised confused sleepy excited scanning dance_chill dance_groove dance_hype
    dance_waltz dance_jazz called tilt_left tilt_right look_up dip settle
""".split()  # noqa: SIM905
)
PRIORITIES = ("idle", "skill", "conversation", "safety", "person")
GESTURES = {
    # The most each gesture takes a joint from the pose, in bus order: coarse sketches, not the
    # native recorded trajectories. Each lasts its clip's time (gesture_poses).
    # Keep the three original sketches for the standing fixture and pose regressions.
    # Names and ordering are clips::ALL at native 984ca4e500 (21 public clips).
    "nod": [0, 0, 0, 0, 80],
    "headshake": [80, 0, 0, 0, 0],
    "greeting": [0, 60, 65, 0, 40],
    "laugh": [0, 30, 0, 0, 65],
    "shy": [-40, -20, -30, 0, 45],
    "stretching": [0, 42, 75, 0, -48],
    "idle": [15, -15, -15, 0, 10],
    "acknowledge": [15, 20, 25, 0, 55],
    "curious": [40, 0, 0, 52, -28],
    "happy": [50, 30, 45, 0, 20],
    "caring": [0, 40, 50, 0, 35],
    "surprised": [0, 70, 70, 0, 20],
    "confused": [-45, -20, 20, 0, 30],
    "sleepy": [0, -35, -45, 0, 60],
    "excited": [20, 55, 65, 0, 35],
    "scanning": [100, 0, 0, 0, 20],
    "dance_chill": [35, -15, 25, 0, 15],
    "dance_groove": [45, 25, -25, 0, 30],
    "dance_hype": [65, 45, 55, 0, 45],
    "dance_waltz": [55, 10, 30, 0, 10],
    "dance_jazz": [-45, 30, -30, 0, 35],
}
BODY_LIMITS["gestures"] = list(GESTURES)
for _joint, _reach in zip(BODY_LIMITS["joints"], (REACH[i] for i in MOVE_TO_BUS)):
    _joint["reach"] = {"low": _reach, "high": _reach}
GESTURE_STEP = 0.1


def gesture_poses(name):
    """A gesture's offsets over its clip's time, as lm sim plays it (lamp.testing's
    GESTURE_SECONDS; 3 s for the others): swung out and back, ending where it began."""
    seconds = GESTURE_SECONDS.get(name, 3.0)
    swings = GESTURE_MOTION[name][1] if name in GESTURE_MOTION else 0.5
    steps = round(seconds / GESTURE_STEP)
    wave = np.sin(2 * np.pi * swings * np.arange(steps + 1) / steps)
    wave[-1] = 0.0
    return wave[:, None] * np.array(GESTURES[name], dtype=float), seconds / steps


def asker(request):
    """The request's source, as the body's events name who asked (1 to 64 bytes, no controls)."""
    source = request.get("source")
    if isinstance(source, str) and 1 <= len(source.encode()) <= 64 and source.isprintable():
        return source
    return None


MOST_MOVES = 64
MOST_REPLACED_BYTES = 4 * 1024 * 1024
UNKNOWN_GESTURE = "not a gesture this body has"


def move_refusal(move):
    if not isinstance(move, dict) or move.keys() != {"name", "step_ms", "frames"}:
        return "expected name, step_ms and frames"
    name, step, frames = move["name"], move["step_ms"], move["frames"]
    if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9_-]{1,32}", name):
        return f'{json.dumps(name)} is not a name: 1 to 32 of a-z, 0-9, - and _'
    if name in BODY_NAMES:
        return f'{json.dumps(name)} is one of the body\'s own gestures'
    if type(step) is not int or not 40 <= step <= 1000:
        return f"step_ms {step} is not from 40 to 1000"
    if not isinstance(frames, list) or not 1500 <= (len(frames) - 1) * step <= 10000:
        duration = max(0, len(frames) - 1) * step if isinstance(frames, list) else 0
        return f"it lasts {duration} ms, not 1500 to 10000"
    if any(
        not isinstance(f, list)
        or len(f) != 5
        or any(type(v) is not int or not -32768 <= v <= 32767 for v in f)
        for f in frames
    ):
        return "expected five integer counts per frame"
    if any(frames[0]) or any(frames[-1]):
        return "it does not begin and end at nothing"
    counts = np.array(frames)
    seconds = np.float32(step / 1000)
    speeds = np.abs(np.diff(counts, axis=0)).astype(np.float32) / seconds
    # Native checks reach then speed, joint by joint and frame by frame.
    for at, frame in enumerate(counts[1:], 1):
        for joint, offset in enumerate(frame):
            if abs(offset) > REACH[joint]:
                bound = "yaw reach (--reach)" if joint == 2 else "reach"
                return (f"frame {at} takes joint {joint} {offset} counts, farther than "
                        f"{REACH[joint]}, this lamp's {bound}")
            speed = speeds[at - 1, joint]
            if speed > FASTEST[joint] + np.float32(2) / seconds:
                return (f"frame {at} asks joint {joint} for {speed:.0f} counts a second, "
                        f"faster than {FASTEST[joint]:.0f}")
    return None


def checked_light(value):
    if (not isinstance(value, dict) or type(value.get("on")) is not bool
            or type(value.get("level")) is not int or not 1 <= value["level"] <= 5
            or not isinstance(value.get("colour"), str) or value["colour"] not in COLOURS):
        raise ValueError("invalid light")
    return {key: value[key] for key in ("on", "colour", "level")}


class Desk:
    def __init__(self, moves=()):
        self.body_limits = copy.deepcopy(BODY_LIMITS)
        self.file_moves = {}
        self.sent_moves = {}
        self.replaced_bytes = 0
        for move in moves:
            self.register_move(move)
        self.model = mujoco.MjModel.from_xml_path(str(Path(__file__).with_name("desk.xml")))
        self.data = mujoco.MjData(self.model)
        self.qadr = [int(self.model.joint(j).qposadr[0]) for j in JOINTS]
        self.dadr = [int(self.model.joint(j).dofadr[0]) for j in JOINTS]
        self.act = [self.model.actuator("act_" + j).id for j in JOINTS]
        mujoco.mj_resetDataKeyframe(self.model, self.data, self.model.key("stand").id)
        self.stand_angles = self.data.ctrl[self.act].copy()
        # FT-10 starts from a held pose. Let gravity settle before publishing the first encoder reading.
        mujoco.mj_step(self.model, self.data, nstep=1000)
        self.data.time = 0.0
        self.update_geometry()
        self.pose = STAND.copy().astype(float)
        self.goal = self.pose.copy()
        self.motion = None
        self.motion_priority = "conversation"
        self.events = []
        self.light = {"on": True, "colour": "warm", "level": 4}
        self.set_light(self.light)
        self.renderer = self.viewer = None
        self.present = False
        self.fraction = 0.0

    def register_move(self, move):
        """Register a validated file-equivalent move, advertised and playable by name.

        The caller loads files before starting the server; this method performs no I/O.
        Sent moves use a separate 64-name pool and never change the advertised list.
        """
        why = move_refusal(move)
        if why:
            raise ValueError(why)
        name = move["name"]
        if name in self.file_moves or name in self.sent_moves:
            raise ValueError(f'{json.dumps(name)} is already another move\'s name')
        if len(self.file_moves) >= MOST_MOVES:
            raise ValueError("more than 64 moves")
        self.file_moves[name] = copy.deepcopy(move)
        self.body_limits["gestures"].append(name)

    def keep_move(self, move):
        """Native Sent::keep admission, before priority arbitration (even busy names count)."""
        why = move_refusal(move)
        if why:
            return why
        name = move["name"]
        if name in self.file_moves:
            return "a --moves file's move has the name"
        old = self.sent_moves.get(name)
        if old == move:
            return None
        if old is None and len(self.sent_moves) >= MOST_MOVES:
            return "64 moves of other names were sent already, none of a new name until the body restarts"
        left = len(old["frames"]) * 10 + len(name) if old else 0
        if self.replaced_bytes + left > MOST_REPLACED_BYTES:
            return "sent moves changed already hold 4096 KB, none changed again until the body restarts"
        self.replaced_bytes += left
        self.sent_moves[name] = copy.deepcopy(move)
        return None

    def say(self, name, state, source=None, **more):
        """One body/gesture event: who asked (source) only when the request said."""
        self.events.append({"name": name, "state": state, **({"source": source} if source else {}), **more})

    def drop(self, name, fate, source=None, by=None):
        # This simulator uses priority arbitration. Native retains its journal words
        # in why, while reason is always plain text (#9484), including intake refusals.
        # Native gesture_refused also retains why with arbitration off (#8999);
        # ordinary fates and unknown names only include why with arbitration on.
        reason = fate.removeprefix("dropped: ")
        if fate.startswith("ended: "):
            reason = fate.replace("ended: by ", "ended by ", 1)
        self.say(name, "dropped", source, why=fate, **({"by": by} if by else {}), reason=reason)

    def set_light(self, value):
        new = self.light = checked_light(value)
        light = self.model.light("ring_light")
        light.active[0] = int(new["on"])
        light.diffuse[:] = np.array(COLOURS[new["colour"]]) * (new["level"] / 5 if new["on"] else 0)
        glow = self.model.material("glow")
        # Brighter than the room's light makes it, with its level: the ring's face sits in shade.
        glow.rgba[:3] = (np.array(COLOURS[new["colour"]]) * (2 + 0.7 * new["level"]) if new["on"]
                         else (0.15, 0.15, 0.15))

    def mood(self, request):
        priority = request.get("priority")
        if priority is None:  # Native Asker uses conversation for an absent/null priority.
            priority = "conversation"
        if priority not in PRIORITIES:
            raise ValueError("invalid move priority")
        source = asker(request)
        if "move" in request:
            move = request["move"]
            why = self.keep_move(move)
            if why:
                name = move.get("name") if isinstance(move, dict) else None
                name = name if isinstance(name, str) else ""
                self.drop(name, f'dropped: a move this body cannot play: move {json.dumps(name)}: {why}', source)
                return
            name, step = move["name"], move["step_ms"]
            offsets = np.array(move["frames"])[:, MOVE_TO_BUS]
        else:
            name = request.get("gesture")
            if not isinstance(name, str) or not name:
                raise ValueError("expected gesture or move")
            if name in self.file_moves:
                move = self.file_moves[name]
                offsets = np.array(move["frames"])[:, MOVE_TO_BUS]
                step = move["step_ms"]
            elif name in GESTURES:
                offsets, seconds = gesture_poses(name)
                step = seconds * 1000
            else:
                self.drop(name, f"dropped: {UNKNOWN_GESTURE}", source)
                return
        # Native body.rs over_of: with this profile's one-count roll and no app reach,
        # gestures add no roll over the standing pose.
        offsets[:, 3] = 0
        anchor = self.pose.copy()
        if self.motion:
            if PRIORITIES.index(priority) <= PRIORITIES.index(self.motion_priority):
                self.drop(name, f"dropped: busy, {self.motion_priority}", source, by=self.motion[4])
                return
            self.drop(self.motion[0], f"ended: by {priority}", self.motion[4], by=source)
        self.motion_priority = priority
        self.motion = (name, self.data.time, step / 1000, anchor + offsets, source)
        self.say(name, "began", source)

    def gaze(self, request):
        face = request.get("face")
        if "face" not in request:
            raise ValueError("expected face")
        if face is None:
            return
        if (set(request) != {"face"} or not isinstance(face, dict)
                or set(face) != {"x", "y", "size", "turned"}
                or any(type(face[k]) not in (float, int) or not math.isfinite(face[k])
                       for k in ("x", "y", "size", "turned"))):
            raise ValueError("expected numeric face x, y, size and turned")
        if not self.motion:
            wanted = self.pose.copy()
            wanted[[0, 4]] += [face["x"] * 160, face["y"] * 100]
            self.pose = self.bounded_goal(wanted)
            self.goal = self.pose.copy()

    def bounded_goal(self, wanted, reference=None):
        held = (STAND + (self.data.ctrl[self.act] - self.stand_angles) * SIGN / RAD
                if reference is None else reference)
        # Permit holding an existing out-of-window command and travel back toward the window.
        # A direct clip to MIN_COUNTS would jump the held FT-10 head by 168 counts at rest.
        return np.clip(wanted, np.minimum(MIN_COUNTS, held), np.maximum(MAX_COUNTS, held))

    def advance(self, seconds):
        # Use the model's 2 ms integrator, retaining the fractional step between ticks.
        self.fraction += min(seconds, 0.12)
        h = self.model.opt.timestep
        while self.fraction >= h:
            self.fraction -= h
            if self.motion:
                name, start, step, poses, source = self.motion
                t = (self.data.time - start) / step
                i = min(int(t), len(poses) - 1)
                if i == len(poses) - 1:
                    self.goal = poses[-1].astype(float)
                    self.say(name, "over", source)
                    self.motion = None
                else:
                    self.goal = poses[i] + (t - i) * (poses[i + 1] - poses[i])
                    self.goal[0] = np.clip(
                        self.goal[0],
                        min(STAND[0] - REACH[2], poses[0, 0]),
                        max(STAND[0] + REACH[2], poses[0, 0]),
                    )
            else:
                self.goal = self.pose.copy()
            phase = self.data.time % 36
            self.present = 4 <= phase < 25
            self.data.mocap_pos[0] = (
                [0.28 * math.cos(phase / 4), -0.65, -0.17] if self.present else [5, -5, 0]
            )
            ctrl = self.data.ctrl[self.act]
            # The gesture overlays a persistent pose, never the previous gesture sample.
            self.goal = self.bounded_goal(self.goal, reference=self.pose)
            target = self.stand_angles + (self.goal - STAND) * SIGN * RAD
            self.data.ctrl[self.act] = ctrl + np.clip(
                target - ctrl, -math.radians(250) * h, math.radians(250) * h
            )
            mujoco.mj_step(self.model, self.data)

    def joints(self):
        def encoder_radians(angles):
            counts = np.rint(STAND + (angles - self.stand_angles) * SIGN / RAD)
            return ((counts - 2048) * RAD).tolist()

        return {
            "name": NAMES,
            "position": encoder_radians(self.data.qpos[self.qadr]),
            "velocity": (self.data.qvel[self.dadr] * SIGN).tolist(),
            # The share of its full strength each servo works at, 0 to 1 (forcerange 3 N m).
            "effort": np.round(np.clip(np.abs(self.data.actuator_force[self.act]) / 3.0, 0, 1), 3).tolist(),
            "commanded": encoder_radians(self.data.ctrl[self.act]),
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
            # The head sees the whole room; the 3D view leaves the ceiling (group 4) off,
            # so the room's light reaches the lamp it looks at.
            self.whole_room = mujoco.MjvOption()
            self.whole_room.geomgroup[4] = 1
        self.renderer.update_scene(self.data, camera="head_cam", scene_option=self.whole_room)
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

    def view(self, azimuth=60.0, elevation=-12.0, distance=0.8):
        """The lamp seen from outside, for the 3D view page: a JPEG from a camera that orbits it."""
        if self.viewer is None:
            self.viewer = mujoco.Renderer(self.model, height=480, width=640)
            self.orbit = mujoco.MjvCamera()
            self.orbit.type = mujoco.mjtCamera.mjCAMERA_FREE
        self.orbit.lookat[:] = self.data.body("lamp_place").xpos + [0, 0, 0.17]
        self.orbit.azimuth, self.orbit.elevation, self.orbit.distance = azimuth, elevation, distance
        self.viewer.update_scene(self.data, camera=self.orbit)
        buf = io.BytesIO()
        Image.fromarray(self.viewer.render()).save(buf, format="JPEG", quality=80)
        return buf.getvalue()

    def close(self):
        for renderer in (self.renderer, self.viewer):
            if renderer is not None:
                renderer.close()
        self.renderer = self.viewer = None
