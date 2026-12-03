"""Tests of the MuJoCo lamp model (sim-only). Run from this folder with mujoco, numpy, trimesh, fast-simplification and networkx installed:
    MUJOCO_GL=egl python -m unittest -v test_lamp
The model is built once into a temp folder (build_assets.py, a few seconds)."""
import json, math, os, pathlib, subprocess, sys, tempfile, unittest

try:
    import mujoco, numpy as np
except ImportError:  # CI machines without the simulator's python deps skip the file
    raise unittest.SkipTest("mujoco / numpy not installed")

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import lamp_model as lm  # noqa: E402
import build_assets as ba  # noqa: E402

MODEL = json.load(open(ba.LAMPOS / "docs/lamp.model.json"))


class LampModelTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        subprocess.run([sys.executable, str(HERE / "build_assets.py"), "--out", cls.tmp.name, "--faces", "60000"], check=True, capture_output=True)
        cls.xml = pathlib.Path(cls.tmp.name) / "lamp.xml"

    @classmethod
    def tearDownClass(cls): cls.tmp.cleanup()

    def lamp(self, gravity=True):
        lamp = lm.LampModel.load(self.xml)
        if not gravity: lamp.model.opt.gravity[:] = 0
        return lamp

    def settle(self, lamp, seconds=4.0):
        for _ in range(int(seconds / 0.02)): lamp.step(0.02)

    def test_counts_and_degrees_are_pose_rs(self):
        for i in range(5):
            self.assertEqual(lm.counts_to_deg(i, lm.HOME[i]), 0.0)
            for c in (100, 1500, 2500, 4000):
                self.assertAlmostEqual(lm.deg_to_counts(i, lm.counts_to_deg(i, c)), c, places=6)
        self.assertEqual(lm.SIGN, [1.0, 1.0, 1.0, 1.0, -1.0])      # the head's pitch is up-positive: fewer counts
        self.assertAlmostEqual(lm.counts_to_deg(0, lm.HOME[0] + 1024), 90.0)

    def test_the_names_the_bridge_and_the_page_use(self):
        m = self.lamp().model
        for n in lm.SERVO_JOINT: self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_ACTUATOR, "act_" + n), 0, n)
        self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_BODY, "lamp_base"), 0)
        self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_CAMERA, "head_cam"), 0)
        for i in range(32):
            self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_GEOM, "ring_%d" % i), 0)
            self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_MATERIAL, "ring_%d" % i), 0)
        for k in ("home", "stand"): self.assertGreaterEqual(mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_KEY, k), 0)

    def test_head_matches_the_twins_kinematics(self):
        """The head's origin equals the twin's forward kinematics (lamp.model.json: sign * (deg - zero) about each bone's axis), the yaw
        flipped as lamp-body turns it (clockwise from above with more counts)."""
        joints = {j["name"]: j for j in MODEL["joints"]}
        names = ["yaw", "shoulder", "elbow", "roll", "pitch"]  # servo order
        rng = np.random.default_rng(3)
        lamp = self.lamp(gravity=False)
        for _ in range(6):
            deg = [float(rng.uniform(-20, 20)) for _ in range(5)]
            lamp.reset("home"); lamp.set_degrees(deg); self.settle(lamp)
            d = dict(zip(names, deg)); d["yaw"] = joints["yaw"]["zero_deg"] - (d["yaw"] - joints["yaw"]["zero_deg"])   # the one flip
            M = np.eye(4)
            for n in ("yaw", "shoulder", "elbow", "pitch", "roll"):
                j = joints[n]; step = np.eye(4); step[:3, 3] = j["origin_m"]; r = np.eye(4); r[:3, :3] = ba.q2m(j["rest_quat"])
                t = np.eye(4); t[:3, :3] = ba.rot(j["axis"], math.radians(j["sign"] * (d[n] - j["zero_deg"])))
                M = M @ step @ r @ t
            p = M[:3, 3]; want = np.array([p[0], -p[2], p[1]])      # glTF y-up -> MuJoCo z-up
            self.assertLess(np.linalg.norm(want - lamp.head_position()), 0.001)

    def azimuth_of_shade(self, lamp):
        b = mujoco.mj_name2id(lamp.model, mujoco.mjtObj.mjOBJ_BODY, "head"); a = lamp.data.xmat[b].reshape(3, 3)[:, 1]
        return math.degrees(math.atan2(a[1], a[0]))

    def test_more_counts_turn_the_base_clockwise_from_above(self):
        lamp = self.lamp(gravity=False); lamp.reset("stand"); self.settle(lamp, 1.0); before = self.azimuth_of_shade(lamp)
        lamp.set_counts({"base_yaw": lm.HOME[0] + 114}); self.settle(lamp)     # about +10 degrees
        turn = self.azimuth_of_shade(lamp) - before
        self.assertAlmostEqual(turn, -10.0, delta=0.6)                          # clockwise from above is negative about +z

    def test_fewer_pitch_counts_look_up(self):
        lamp = self.lamp(gravity=False); lamp.reset("stand"); self.settle(lamp, 1.0)
        cid = mujoco.mj_name2id(lamp.model, mujoco.mjtObj.mjOBJ_CAMERA, "head_cam")
        el = lambda: math.degrees(math.asin(-lamp.data.cam_xmat[cid].reshape(3, 3)[2, 2]))
        level = el(); lamp.set_counts({"wrist_pitch": lm.HOME[4] - 114}); self.settle(lamp)
        self.assertGreater(el() - level, 9.0); self.assertLess(el() - level, 11.0)

    def test_head_camera_is_level_at_stand_by_lamp_sims_convention(self):
        lamp = self.lamp(gravity=False); lamp.reset("stand"); self.settle(lamp, 1.0)
        cid = mujoco.mj_name2id(lamp.model, mujoco.mjtObj.mjOBJ_CAMERA, "head_cam"); f = -lamp.data.cam_xmat[cid].reshape(3, 3)[:, 2]
        self.assertLess(abs(math.degrees(math.asin(f[2]))), 0.5)
        self.assertGreater(lamp.data.cam_xmat[cid].reshape(3, 3)[2, 1], 0.99)   # upright image

    def test_a_target_far_away_is_reached_no_faster_than_the_servo_speed(self):
        lamp = self.lamp(gravity=False); lamp.reset("home"); lamp.set_degrees({"base_yaw": 80.0})
        for _ in range(5): lamp.step(0.02)                                     # 0.1 s
        self.assertLessEqual(lamp.state()["base_yaw"]["deg"], lm.SERVO_MAX_DPS * 0.1 + 2.0)
        self.settle(lamp, 2.0); self.assertAlmostEqual(lamp.state()["base_yaw"]["deg"], 80.0, delta=1.0)

    def test_a_joint_takes_the_servos_whole_turn(self):
        # the reach map lets a held base go to +100 degrees; the model followed only to 90 (oc34, 3 Dec)
        lamp = self.lamp(gravity=False); lamp.reset("home"); lamp.set_degrees({"base_yaw": 100.0})
        self.settle(lamp, 2.0); self.assertAlmostEqual(lamp.state()["base_yaw"]["deg"], 100.0, delta=1.0)
        for name, i in zip(lm.SERVO_JOINT, lamp.jid): self.assertAlmostEqual(math.degrees(lamp.model.jnt_range[i][1]), lm.JOINT_LIMIT_DEG[name], places=3)
        lamp.set_degrees({"wrist_roll": -250.0, "elbow_pitch": 120.0})
        self.assertEqual(lamp.goal_deg[3], -180.0); self.assertEqual(lamp.goal_deg[2], 90.0)  # the elbow keeps the arm's stop

    def test_state_has_the_body_state_shape(self):
        s = self.lamp().state()
        self.assertEqual(set(s), set(lm.SERVO_JOINT))
        for v in s.values(): self.assertEqual(set(v), {"counts", "deg", "load_est"}); self.assertIsInstance(v["counts"], int)

    def test_the_ring_takes_colours(self):
        lamp = self.lamp(); lamp.set_ring([1.0, 0.0, 0.0])
        for i in range(32): self.assertEqual(list(lamp.model.mat_rgba[lamp._ring[i]][:3]), [1.0, 0.0, 0.0])
        lamp.set_ring([(i / 31, 0.0, 1.0) for i in range(32)]); self.assertAlmostEqual(float(lamp.model.mat_rgba[lamp._ring[31]][0]), 1.0)

    def test_gravity_does_not_sag_the_stood_head(self):
        a = self.lamp(gravity=False); a.reset("stand"); self.settle(a); b = self.lamp(); b.reset("stand"); self.settle(b)
        self.assertLess(np.linalg.norm(a.head_position() - b.head_position()), 0.003)


if __name__ == "__main__":
    unittest.main()
