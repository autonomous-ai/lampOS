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

    def test_the_arm_starts_where_lamp_sims_servos_are_found_so_75c9s_fold_is_its_fold(self):
        fold = [2000, 2076, 2045, 2057, 1791]  # servo.rs L75C9 `found`: the real lamp's folded reads
        world = self.world()
        world.found(fold)
        world.ask(fold, [True] * 5)
        world.step(5.0)
        for got, want in zip(world.answer()["positions"], fold):
            self.assertLessEqual(abs(got - want), 3, world.answer())  # the arm lies on its stops: no sag
        # Let go, it stays folded; raised and let go, it falls back to the fold and no further.
        for goals, torque in ((fold, False), (STAND, True), (STAND, False)):
            world.ask(goals, [torque] * 5)
            world.step(5.0)
        for got, want in zip(world.answer()["positions"][1:3], fold[1:3]):
            self.assertLessEqual(abs(got - want), 3, world.answer())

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

    def test_many_short_steps_add_up_to_the_wall_clock(self):
        world = self.world()
        for _ in range(60):
            world.step(1 / 60)
        self.assertAlmostEqual(world.t, 1.0, delta=world.model.opt.timestep)

    def test_a_stream_client_that_takes_part_of_a_frame_is_dropped_not_spliced(self):
        class Short:
            def __init__(self, takes):
                self.takes, self.got, self.closed = takes, b"", False

            def send(self, data):
                if self.takes is None:
                    raise BlockingIOError
                self.got += data[: self.takes]
                return min(self.takes, len(data))

            def close(self):
                self.closed = True

        line = b'{"v":1}\n'
        part, busy, whole = Short(3), Short(None), Short(len(line))
        self.assertFalse(mb.Stream._send(part, line))
        self.assertTrue(part.closed)
        self.assertTrue(mb.Stream._send(busy, line))  # took none of it: keeps its place, loses this frame
        self.assertTrue(mb.Stream._send(whole, line))
        self.assertEqual(whole.got, line)

    def test_the_sockets_are_this_users_only_and_an_overlong_line_drops_the_link(self):
        world = self.world()
        with tempfile.TemporaryDirectory(dir="/tmp", ignore_cleanup_errors=True) as d:
            os.chmod(d, 0o755)  # a folder others may enter: the sockets still are not theirs
            stream = mb.Stream(pathlib.Path(d) / "world-stream.sock")
            link = pathlib.Path(d) / "world.sock"
            server = threading.Thread(target=mb.serve, args=(world, link, d, stream, None, 0.0), daemon=True)
            server.start()
            lamp_sim = socket.socket(socket.AF_UNIX)
            lamp_sim.settimeout(2.0)
            for _ in range(200):  # listening comes after the mode is set
                try:
                    lamp_sim.connect(str(link))
                    break
                except (FileNotFoundError, ConnectionRefusedError):
                    time.sleep(0.01)
            for sock in (link, pathlib.Path(d) / "world-stream.sock"):
                self.assertEqual(sock.stat().st_mode & 0o777, 0o600, sock)
            lamp_sim.sendall(b"x" * (mb.MOST_LINE + 10))
            self.assertEqual(lamp_sim.recv(100), b"")  # closed, unanswered

    def test_the_stand_ins_head_is_a_face_where_the_head_camera_sees_it_and_gaze_turns_it_to_the_middle(self):
        # The stand-in still, 1.6 m in front of the lamp and 0.3 m to its right (the lamp faces -y; its right is -x).
        world = mb.World(self.xml, lambda t: (-0.3, -1.15))
        world.ask(STAND)
        world.step(2.0)
        face = world.face()
        self.assertIsNotNone(face)
        self.assertGreater(face["x"], 0.05, face)  # on the right of the picture
        self.assertTrue(0.03 < face["size"] < 0.3, face)
        # lamp-sim's --gaze 428,341: that many counts of yaw bring a face from the right edge to the middle, so a
        # turn of 0.5 x 428 moves it about half a picture left; pitch likewise moves it up.
        turned = list(STAND)
        turned[0] += 214  # base yaw: more counts turn right
        world.ask(turned)
        world.step(2.0)
        after = world.face()
        self.assertAlmostEqual(face["x"] - after["x"], 0.5, delta=0.15)
        # The head is above the middle (it stands taller than the lamp): fewer pitch counts tip the head up, and half
        # of 341 brings the face half a picture down.
        self.assertLess(after["y"], 0, after)
        tipped = list(turned)
        tipped[4] -= 170
        world.ask(tipped)
        world.step(2.0)
        lower = world.face()
        self.assertAlmostEqual(lower["y"] - after["y"], 0.5, delta=0.2)
        # Out of the room: no face.
        gone = mb.World(self.xml, lambda t: (2.6, -2.5))
        self.assertIsNone(gone.face())

    def limp_arm(self):
        """The lamp stood, then its shoulder and elbow asked torque off for 1 s: (world, stood, limp answer)."""
        world = self.world()
        world.ask(STAND)
        world.step(2.0)
        stood = world.answer()["positions"]
        world.ask(STAND, [True, False, False, True, True])
        world.step(1.0)
        return world, stood, world.answer()

    def test_torque_off_lets_a_joint_go_limp(self):
        # The arm, still asked to stand, sinks under its own weight and pushes nothing.
        _, stood, limp = self.limp_arm()
        moved = [abs(a - b) for a, b in zip(limp["positions"], stood)]
        self.assertGreater(max(moved[1], moved[2]), 30, (stood, limp))
        self.assertEqual(limp["loads"][1:3], [0, 0], limp)

    def test_a_limp_head_stays_where_it_is_until_lamp_body_takes_it(self):
        world = self.world()
        fold = [2000, 2076, 2045, 2057, 1791]
        world.found(fold)
        world.ask(fold, [False] * 5)
        world.step(30.0)
        for i in (3, 4):  # head roll, head pitch
            self.assertAlmostEqual(world.answer()["positions"][i], fold[i], delta=10, msg=world.answer())

    def test_torque_on_again_holds_a_joint_where_it_is(self):
        # On again with the goal where it lies (lamp-sim asks to hold where it is): held there, pushing, no snap back.
        world, stood, limp = self.limp_arm()
        here = limp["positions"]
        world.ask(here, [True] * 5)
        worst = 0
        for _ in range(50):  # every 20 ms for 1 s, as lamp-sim's link sees it: no excursion toward the stand on the way
            world.step(0.02)
            held = world.answer()
            worst = max(worst, *(abs(held["positions"][k] - here[k]) for k in (1, 2)))
        self.assertLessEqual(worst, 12, (stood, here, held))
        self.assertGreater(max(held["loads"][1:3]), 0, held)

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


    def test_the_first_goals_on_the_link_place_the_arm_and_the_empty_line_before_them_does_not(self):
        fold = [2000, 2076, 2045, 2057, 1791]
        world = self.world(walk=(100.0, 101.0))
        with tempfile.TemporaryDirectory(dir="/tmp") as d:
            stream = mb.Stream(pathlib.Path(d) / "world-stream.sock")
            link = pathlib.Path(d) / "world.sock"
            eyes = mb.Eyes(world, d)
            server = threading.Thread(target=mb.serve, args=(world, link, d, stream, eyes, 0.5), daemon=True)
            server.start()
            for _ in range(200):
                if link.exists():
                    break
                time.sleep(0.01)
            lamp_sim = socket.socket(socket.AF_UNIX)
            lamp_sim.connect(str(link))
            from_world = lamp_sim.makefile("r")
            answers = []
            for goals, torque in (([0] * 5, [False] * 5), (fold, [True] * 5)):
                lamp_sim.sendall((json.dumps({"goals": goals, "torque": torque}) + "\n").encode())
                answers.append(line(from_world))
            lamp_sim.close()
            eyes.close()
        for got, want in zip(answers[1]["positions"], fold):
            self.assertLessEqual(abs(got - want), 4, answers)  # at once, not driven there

    def test_nobody_walks_in_unless_the_stand_in_is_asked_for(self):
        world = mb.World(self.xml, mb.no_stand_in)
        world.step(30.0)
        self.assertFalse(world.person_in_room())
        self.assertIsNone(world.face())
        self.assertGreater(abs(mb.no_stand_in(99.0)[0]), 3.5, "outside the room's side walls")

    def test_a_picture_covers_the_whole_wall_its_aspect_kept_and_the_overflow_cropped(self):
        from PIL import Image
        # 4:3 (a laptop camera) on a 1.935:1 wall: the width is used whole, the top and bottom are cropped, no band anywhere.
        picture = Image.new("RGB", (640, 480), (200, 0, 0))
        picture.paste((0, 0, 200), (0, 0, 640, 40))       # a blue strip at the top that the crop must drop
        out = mb.cover_fit(picture, mb.SCREEN_W, mb.SCREEN_H)
        self.assertEqual(out.size, (mb.SCREEN_W, mb.SCREEN_H))
        px = out.load()
        for x, y in ((0, 0), (mb.SCREEN_W - 1, 0), (0, mb.SCREEN_H - 1), (mb.SCREEN_W - 1, mb.SCREEN_H - 1), (mb.SCREEN_W // 2, 0)):
            self.assertGreater(px[x, y][0], 150, f"no dark band at {x},{y}: {px[x, y]}")
            self.assertLess(px[x, y][2], 60, f"the cropped strip is gone at {x},{y}")
        # the wall itself is the screen: floor to ceiling, side wall to side wall, and its texture has the wall's aspect
        self.assertAlmostEqual(mb.SCREEN_W / mb.SCREEN_H, mb.SCREEN_HALF[0] / mb.SCREEN_HALF[1], delta=0.02)
        self.assertAlmostEqual(mb.SCREEN_HALF[0], 2.98, delta=0.01)
        self.assertAlmostEqual(mb.SCREEN_AT[2] + mb.SCREEN_HALF[1], 3.08, delta=0.01)
        self.assertAlmostEqual(mb.SCREEN_AT[2] - mb.SCREEN_HALF[1], 0.0, delta=0.01)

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

    def _stalled_reader(self, tmp, fake, write_for=1.0):
        """A client that connects and never reads a noisy picture (the biggest a JPEG here gets)."""
        path = pathlib.Path(tmp) / "screen-out.sock"
        # a bigger picture than the wall's own, so that even a roomy socket buffer cannot take it whole from a reader that sits
        self.addCleanup(setattr, mb, "SCREEN_W", mb.SCREEN_W)
        self.addCleanup(setattr, mb, "SCREEN_H", mb.SCREEN_H)
        mb.SCREEN_W, mb.SCREEN_H = 2400, 1200
        fake.rgb = os.urandom(mb.SCREEN_W * mb.SCREEN_H * 3)
        out = mb.FrameOut(path, fake)
        out.WRITE_FOR = write_for
        stalled = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        stalled.connect(str(path))
        time.sleep(0.2)
        return path, out, stalled

    def _take(self, path, wait=3.0):
        c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        c.settimeout(wait)
        try:
            c.connect(str(path))
            data = b""
            while chunk := c.recv(65536):
                data += chunk
            return data
        finally:
            c.close()

    def test_a_reader_that_stops_reading_does_not_hold_up_the_next_one_and_is_dropped(self):
        class Fake:
            rgb = None
            def frame(self): return self.rgb
        with tempfile.TemporaryDirectory() as tmp:
            path, out, stalled = self._stalled_reader(tmp, Fake())
            try:
                got = self._take(path)      # the healthy reader gets the whole picture while the first one sits
                n = int.from_bytes(got[:4], "big")
                self.assertEqual(len(got), 4 + n)
                self.assertGreater(n, 1_000_000, "a noisy picture is far more than a socket buffer holds")
                time.sleep(1.5)             # past the deadline the stalled client is dropped: its end sees the close
                stalled.settimeout(3.0)
                drained = 0
                while chunk := stalled.recv(1 << 20):
                    drained += len(chunk)
                self.assertLess(drained, 4 + n, "it was cut off before the whole picture")
            finally:
                stalled.close()
                out.close()

    def test_closing_the_screen_output_closes_a_connection_that_is_still_open(self):
        class Fake:
            rgb = None
            def frame(self): return self.rgb
        with tempfile.TemporaryDirectory() as tmp:
            path, out, stalled = self._stalled_reader(tmp, Fake(), write_for=60.0)    # the deadline is far off: only close() can end it
            try:
                out.close()
                stalled.settimeout(3.0)
                drained = 0
                try:
                    while chunk := stalled.recv(1 << 20):
                        drained += len(chunk)
                except socket.timeout:
                    self.fail("the connection stayed open after close()")
                except OSError:
                    pass
                self.assertLess(drained, 1_000_000, "close() cut the picture off; it was not let finish")
                self.assertFalse(os.path.exists(path))
            finally:
                stalled.close()

if __name__ == "__main__":
    unittest.main()
