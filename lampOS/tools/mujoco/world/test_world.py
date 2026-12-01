"""Tests of the virtual lamp's MuJoCo world (sim only). Run from this folder with ../requirements-build.txt installed (the tests build the lamp):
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

    def test_at_stand_the_lamp_faces_the_rooms_front_and_its_camera_looks_level(self):
        # The world stream's lamp frame, the person's place and the screen all assume the lamp faces -y.
        world = self.world()
        world.ask(STAND)
        world.step(2.0)
        cam = world.model.camera("head_cam").id
        rot = world.data.cam_xmat[cam].reshape(3, 3)
        look, up = -rot[:, 2], rot[:, 1]
        self.assertLess(look[1], -0.95, look)  # toward the room's front
        self.assertLess(abs(look[2]), 0.1, look)  # level (lamp-sim's convention at STAND)
        self.assertGreater(up[2], 0.95, up)  # upright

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

    def test_with_the_screen_on_the_stream_says_so_and_never_carries_its_picture(self):
        world = mb.World(self.xml, mb.walk_in(100.0, 101.0), screen=True)
        frame = world.frame()
        self.assertEqual(frame["screen"], {"on": True})
        screen = next(o for o in frame["objects"] if o["id"] == "screen")
        self.assertGreater(screen["z"], 0.5)  # in front of the lamp
        self.assertEqual(set(frame), {"v", "t", "person", "objects", "screen"})
        self.assertNotIn("screen", {o["id"] for o in self.world().frame()["objects"]})  # off by default

    def test_the_people_file_is_never_seen_empty_and_changes_only_when_the_room_does(self):
        # lamp-sim takes an unreadable or empty people file as one person: a reader racing the writer must only ever see 0 or 1.
        with tempfile.TemporaryDirectory(dir="/tmp") as d:
            people, path = mb.People(d), pathlib.Path(d) / "people"
            people.say(False)
            seen, stop = set(), threading.Event()

            def read():
                while not stop.is_set():
                    seen.add(path.read_text())

            reader = threading.Thread(target=read)
            reader.start()
            for k in range(3000):
                people.say(k % 2 == 0)
            stop.set()
            reader.join()
            self.assertEqual(seen - {"0\n", "1\n"}, set())
            before = path.stat().st_mtime_ns
            time.sleep(0.01)
            people.say(False)  # the last said was False (k 2999): no write
            self.assertEqual(path.stat().st_mtime_ns, before)

    def test_the_page_gets_the_room_at_once_before_lamp_sim_links(self):
        world = self.world()
        with tempfile.TemporaryDirectory(dir="/tmp") as d:
            stream = mb.Stream(pathlib.Path(d) / "world-stream.sock")
            eyes = mb.Eyes(world, d)
            link = pathlib.Path(d) / "world.sock"
            threading.Thread(target=mb.serve, args=(world, link, d, stream, eyes, 0.0), daemon=True).start()
            for _ in range(200):
                if link.exists():
                    break
                time.sleep(0.01)
            page = socket.socket(socket.AF_UNIX)
            page.settimeout(2.0)
            page.connect(str(pathlib.Path(d) / "world-stream.sock"))
            frame = line(page.makefile("r"))  # lamp-sim never connected
            self.assertEqual(frame["v"], 1)
            self.assertEqual({o["id"] for o in frame["objects"]}, {"desk", "mug", "book"})
            eyes.close()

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


    def test_the_wall_feed_keeps_only_the_newest_picture_and_goes_plain_again(self):
        import io
        from PIL import Image
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "screen-feed.sock"
            feed = mb.Feed(path)
            feed.STALE = 0.6
            try:
                self.assertEqual(feed.frame(), mb.Feed.PLAIN, "plain wall until a picture comes")
                self.assertEqual(os.stat(path).st_mode & 0o777, 0o600)

                def jpeg(colour):
                    out = io.BytesIO()
                    Image.new("RGB", (64, 36), colour).save(out, format="JPEG", quality=95)
                    return out.getvalue()

                sender = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                sender.connect(str(path))
                for colour in ((250, 0, 0), (0, 250, 0)):
                    data = jpeg(colour)
                    sender.sendall(len(data).to_bytes(4, "big") + data)
                for _ in range(100):
                    got = feed.frame()
                    if got != mb.Feed.PLAIN and got[0] < 60:
                        break
                    time.sleep(0.02)
                self.assertGreater(got[1], 200, "the newest picture (green) is the one shown")
                self.assertLess(got[0], 60)
                self.assertEqual(len(got), mb.SCREEN_W * mb.SCREEN_H * 3)
                time.sleep(0.8)
                self.assertEqual(feed.frame(), mb.Feed.PLAIN, "plain again after 1.5 s (here 0.6) without a picture")
                data = jpeg((0, 0, 250))
                sender.sendall(len(data).to_bytes(4, "big") + data)
                for _ in range(100):
                    if feed.frame() != mb.Feed.PLAIN:
                        break
                    time.sleep(0.02)
                self.assertGreater(feed.frame()[2], 200)
                sender.close()
                for _ in range(100):
                    if feed.frame() == mb.Feed.PLAIN:
                        break
                    time.sleep(0.02)
                self.assertEqual(feed.frame(), mb.Feed.PLAIN, "plain when the sender closes")
                again = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                again.connect(str(path))
                data = jpeg((0, 0, 250))
                again.sendall(len(data).to_bytes(4, "big") + data)
                for _ in range(100):
                    if feed.frame() != mb.Feed.PLAIN:
                        break
                    time.sleep(0.02)
                again.sendall((0).to_bytes(4, "big"))         # length 0: the screen is off, dropped at once
                for _ in range(100):
                    if feed.frame() == mb.Feed.PLAIN:
                        break
                    time.sleep(0.02)
                self.assertEqual(feed.frame(), mb.Feed.PLAIN)
                again.close()
                bad = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                bad.connect(str(path))
                bad.sendall((10_000_000).to_bytes(4, "big"))     # over the cap: the sender is dropped, nothing shown
                time.sleep(0.2)
                self.assertEqual(feed.frame(), mb.Feed.PLAIN)
                bad.close()
            finally:
                feed.close()

    def test_the_camera_picture_goes_to_the_page_from_memory_over_a_socket_and_never_to_a_file(self):
        class Fake:
            def __init__(self): self.rgb = None
            def frame(self): return self.rgb
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "screen-out.sock"
            fake = Fake()
            out = mb.FrameOut(path, fake)
            try:
                self.assertEqual(os.stat(path).st_mode & 0o777, 0o600)

                def ask():
                    c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                    c.connect(str(path))
                    data = b""
                    while chunk := c.recv(65536):
                        data += chunk
                    c.close()
                    return data

                self.assertEqual(ask(), (0).to_bytes(4, "big"), "no picture yet: length 0")
                fake.rgb = bytes([250, 0, 0]) * (mb.SCREEN_W * mb.SCREEN_H)
                got = ask()
                n = int.from_bytes(got[:4], "big")
                self.assertEqual(len(got), 4 + n)
                self.assertEqual(got[4:6], b"\xff\xd8", "a JPEG")
                self.assertEqual(sorted(os.listdir(tmp)), ["screen-out.sock"], "nothing else is written to the folder")
            finally:
                out.close()

if __name__ == "__main__":
    unittest.main()
