"""The lamp in MuJoCo (sim-2, pilot): load lamp.xml, counts <-> degrees as lamp-sim's pose.rs, speed-capped targets, body.state-shaped state.

  from lamp_model import LampModel
  lamp = LampModel.load()                    # lamp.xml from build_assets.py (next to this file in build/, or a path)
  lamp.set_counts({"base_yaw": 2100, ...})   # the unit between sim-1's bridge and this model: servo counts, 0..4095
  lamp.step(0.02)                            # advance 20 ms (10 physics steps), the targets rate-limited to SERVO_MAX_DPS
  lamp.state()                               # {joint: {"counts": int, "deg": float, "load_est": per mille}}
Units: the MuJoCo joint's qpos is the body's `deg` (degrees from home, in radians): deg = SIGN * (counts - HOME) * 360 / 4096, exactly pose.rs
(SIGN [1,1,1,1,-1]: the head's pitch is up-positive, fewer counts). Joint order of lamp-sim's servo ids 1..5: yaw, shoulder, elbow, roll, pitch.
"""
import math, pathlib
import numpy as np
import mujoco

HERE = pathlib.Path(__file__).resolve().parent
SERVO_JOINT = ["base_yaw", "base_pitch", "elbow_pitch", "wrist_roll", "wrist_pitch"]   # servo ids 1..5
HOME = [2028.0, 2048.0, 1946.0, 2085.0, 1817.0]      # crates/sim/src/pose.rs
SIGN = [1.0, 1.0, 1.0, 1.0, -1.0]
STAND = [2028.0, 2621.0, 2558.0, 2085.0, 1817.0]
COUNTS_A_TURN = 4096.0
SERVO_MAX_DPS = 250.0                                # hal SERVO_MAX_DPS (the STS3215)
# Each joint's stop, degrees either side of home. The base's turn, the head's roll and its pitch take a servo's whole turn
# (counts 0..4095): lamp-body bounds those goals (its reach, the reach map, each servo's own range), and the map lets a held
# lamp take them past 90 (yaw to +100, roll to -100, pitch to -97.5; a +-90 stop held the base at 90, oc34). The shoulder
# and the elbow keep +-90, their stand-in for the arm's own stop: the body's reach for them is inside it (-28 to +87), and a
# limp arm falls against it as on the lamp. build_assets.py writes the same ranges into lamp.xml.
JOINT_LIMIT_DEG = {"base_yaw": 180.0, "base_pitch": 90.0, "elbow_pitch": 90.0, "wrist_roll": 180.0, "wrist_pitch": 180.0}
FORCE_LIMIT = 3.0                                    # N.m, the URDF's placeholder effort (STS3215 stall is about 3 N.m at 12 V; ASSUMED)


def counts_to_deg(i, counts): return SIGN[i] * (counts - HOME[i]) * 360.0 / COUNTS_A_TURN
def deg_to_counts(i, deg): return HOME[i] + SIGN[i] * deg * COUNTS_A_TURN / 360.0


class LampModel:
    def __init__(self, model, data):
        self.model, self.data = model, data
        self.jid = [mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_JOINT, n) for n in SERVO_JOINT]
        self.aid = [mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_ACTUATOR, "act_" + n) for n in SERVO_JOINT]
        self.qadr = [model.jnt_qposadr[j] for j in self.jid]; self.dadr = [model.jnt_dofadr[j] for j in self.jid]
        self.goal_deg = [0.0] * 5
        self.cmd_deg = [0.0] * 5            # the rate-limited target actually handed to the actuators
        self.head_camera = ("head_cam", 60.0, (640, 480))
        self._ring = [mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_MATERIAL, "ring_%d" % i) for i in range(32)]

    @classmethod
    def load(cls, path=None):
        path = pathlib.Path(path) if path else HERE / "build" / "lamp.xml"
        m = mujoco.MjModel.from_xml_path(str(path)); d = mujoco.MjData(m)
        lamp = cls(m, d); lamp.mjcf_path = str(path); lamp.reset("home"); return lamp

    def reset(self, key="home"):
        mujoco.mj_resetDataKeyframe(self.model, self.data, mujoco.mj_name2id(self.model, mujoco.mjtObj.mjOBJ_KEY, key))
        deg = [math.degrees(self.data.qpos[a]) for a in self.qadr]
        self.goal_deg, self.cmd_deg = list(deg), list(deg)
        for k, a in enumerate(self.aid): self.data.ctrl[a] = math.radians(deg[k])
        mujoco.mj_forward(self.model, self.data)

    def set_counts(self, counts):
        """counts: {joint name: counts} or a list of 5 in servo order; any joint left out keeps its goal."""
        items = counts.items() if isinstance(counts, dict) else zip(SERVO_JOINT, counts)
        for name, c in items:
            i = SERVO_JOINT.index(name); lim = JOINT_LIMIT_DEG[name]; self.goal_deg[i] = max(-lim, min(lim, counts_to_deg(i, float(c))))

    def set_degrees(self, deg):
        items = deg.items() if isinstance(deg, dict) else zip(SERVO_JOINT, deg)
        for name, v in items: lim = JOINT_LIMIT_DEG[name]; self.goal_deg[SERVO_JOINT.index(name)] = max(-lim, min(lim, float(v)))

    def step(self, dt):
        """Advance dt seconds; the commanded angle moves toward the goal at most SERVO_MAX_DPS (MuJoCo's position actuator has no speed cap)."""
        n = max(1, int(round(dt / self.model.opt.timestep))); h = dt / n
        for _ in range(n):
            for i in range(5):
                step = SERVO_MAX_DPS * h; err = self.goal_deg[i] - self.cmd_deg[i]
                self.cmd_deg[i] += max(-step, min(step, err)); self.data.ctrl[self.aid[i]] = math.radians(self.cmd_deg[i])
            mujoco.mj_step(self.model, self.data)

    def state(self):
        out = {}
        for i, name in enumerate(SERVO_JOINT):
            deg = math.degrees(self.data.qpos[self.qadr[i]]); frc = float(self.data.actuator_force[self.aid[i]])
            out[name] = {"counts": int(round(max(0, min(4095, deg_to_counts(i, deg))))), "deg": deg, "load_est": int(round(max(-1000, min(1000, 1000 * frc / FORCE_LIMIT))))}
        return out

    def set_ring(self, colours):
        """32 (r, g, b) in 0..1 (or one for all): sets the ring's emissive materials."""
        if len(colours) == 3 and not hasattr(colours[0], "__len__"): colours = [colours] * 32
        for i, c in enumerate(colours): self.model.mat_rgba[self._ring[i]] = [float(c[0]), float(c[1]), float(c[2]), 1.0]

    def head_position(self):
        return np.array(self.data.xpos[mujoco.mj_name2id(self.model, mujoco.mjtObj.mjOBJ_BODY, "head")])
