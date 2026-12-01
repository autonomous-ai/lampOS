"""Tests of the virtual lamp's MuJoCo world (sim only). Run from this folder with the requirements installed:
    MUJOCO_GL=egl python -m unittest -v test_world
The lamp is built once into a temp folder (../lamp/build_assets.py, a few seconds)."""
import json
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest

try:
    import mujoco  # noqa: F401
    import numpy  # noqa: F401
except ImportError:  # machines without the simulator's python deps skip the file
    raise unittest.SkipTest("mujoco / numpy not installed")

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import mujoco_body as mb  # noqa: E402

STAND = [2028, 2621, 2558, 2085, 1817]  # crates/sim/src/pose.rs


def line(sock_file):
    got = sock_file.readline()
    if not got:
        raise AssertionError("the socket closed")
    return json.loads(got)


class WorldTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        subprocess.run([sys.executable, str(mb.LAMP_DIR / "build_assets.py"), "--out", cls.tmp.name, "--faces", "60000"],
                       check=True, capture_output=True)
        cls.xml = pathlib.Path(cls.tmp.name) / "lamp.xml"

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def world(self, walk=(100.0, 101.0)):
        return mb.World(self.xml, mb.walk_in(*walk))

    def test_the_lamp_on_the_desk_follows_lamp_sims_counts_and_reports_them_back(self):
        world = self.world()
        # Found folded: deg 0 is home.
        self.assertEqual(world.answer()["positions"], [2028, 2048, 1946, 2085, 1817])
        world.ask(STAND)
        world.step(2.0)
        answer = world.answer()
        for got, want in zip(answer["positions"], STAND):
            self.assertLessEqual(abs(got - want), 12, answer)
        self.assertTrue(all(0 <= load <= 1000 for load in answer["loads"]), answer)

    def test_the_world_frame_is_the_pages_shape_in_the_lamps_own_frame(self):
        world = self.world(walk=(0.0, 0.5))
        frame = world.frame()  # t 0: the stand-in has not come in
        self.assertEqual(frame["v"], 1)
        self.assertIsNone(frame["person"])
        self.assertEqual(frame["screen"], {"on": False})
        desk = next(o for o in frame["objects"] if o["id"] == "desk")
        self.assertAlmostEqual(desk["y"], -0.02, places=3)  # its top is the lamp's base
        self.assertEqual({o["id"] for o in frame["objects"]}, {"desk", "mug", "book"})
        world.step(1.0)
        person = world.frame()["person"]
        # Stopped at world (-0.55, -1.15): 0.55 m to the lamp's right, 1.6 m in front of it, facing it.
        self.assertAlmostEqual(person["x"], 0.55, places=2)
        self.assertAlmostEqual(person["z"], 1.6, places=2)
        self.assertTrue(180 < person["yaw"] < 220, person)
        self.assertNotIn("image", json.dumps(world.frame()))

    def test_lamp_sim_is_answered_and_the_page_and_the_eyes_get_the_room(self):
        world = self.world(walk=(0.0, 0.2))
        with tempfile.TemporaryDirectory(dir="/tmp") as d:
            stream = mb.Stream(pathlib.Path(d) / "world-stream.sock")
            link = pathlib.Path(d) / "world.sock"
            eyes = mb.Eyes(world, d, video=pathlib.Path(d) / "check.mp4")  # recording: the costliest renders
            server = threading.Thread(target=mb.serve, args=(world, link, d, stream, eyes, 1.0), daemon=True)
            server.start()
            for _ in range(200):
                if link.exists():
                    break
                time.sleep(0.01)
            lamp_sim = socket.socket(socket.AF_UNIX)
            lamp_sim.connect(str(link))
            from_world = lamp_sim.makefile("r")
            page = socket.socket(socket.AF_UNIX)
            page.connect(str(pathlib.Path(d) / "world-stream.sock"))
            from_stream = page.makefile("r")
            asked = json.dumps({"goals": STAND, "torque": [True] * 5, "camera": True}) + "\n"
            answers, waits = 0, []
            while server.is_alive() and answers < 400:
                try:
                    sent = time.monotonic()
                    lamp_sim.sendall(asked.encode())
                    answer = line(from_world)
                    waits.append(time.monotonic() - sent)
                except (OSError, AssertionError):  # the world ends the link at --seconds
                    break
                self.assertEqual(len(answer["positions"]), 5)
                answers += 1
                time.sleep(0.01)
            server.join(5)
            time.sleep(0.3)  # the eyes write the last picture off the link's thread
            eyes.close()
            self.assertFalse(server.is_alive(), "serve did not end at --seconds")
            self.assertGreater(answers, 10)
            # The link never waits on a render: lamp-sim drops it after 500 ms (crates/sim/src/mujoco.rs WAIT).
            waits.sort()
            self.assertLess(waits[len(waits) // 2], 0.05, waits[-5:])
            self.assertLess(waits[-1], 0.25, waits[-5:])
            frame = line(from_stream)
            self.assertEqual(frame["v"], 1)
            self.assertTrue((pathlib.Path(d) / "sight.jpg").stat().st_size > 1000, "no head-camera picture")
            self.assertIn((pathlib.Path(d) / "people").read_text().strip(), {"0", "1"})


if __name__ == "__main__":
    unittest.main()
