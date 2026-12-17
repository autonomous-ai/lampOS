"""No robot or network. The integration case uses the repository's pai-bus."""

import asyncio
import json
import os
import shutil
import socket
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, call, patch

import numpy as np
from scipy.spatial.transform import Rotation

import main
from motion import MOVES, Attention, Pose, peak_head_dps


def pose(*, roll=0, pitch=0, yaw=0, degrees=True):
    head = np.eye(4)
    head[:3, :3] = Rotation.from_euler(
        "xyz", [roll, pitch, yaw], degrees=degrees
    ).as_matrix()
    return head


class FakeMini:
    def __init__(self):
        self.head = pose()
        self.sent = []
        self.played = []
        self.stop = asyncio.Event()
        self.playing = False

    def get_current_head_pose(self):
        return self.head

    def goto_target(self, *, head, antennas, body_yaw, duration):
        if self.playing:
            raise AssertionError("simultaneous motion writers")
        self.head = head
        self.sent.append((time.monotonic(), antennas, body_yaw, duration))
        time.sleep(min(0.1, duration))

    async def async_play_move(self, move, *, sound):
        self.playing = True
        self.played.append((move, sound))
        await self.stop.wait()
        self.playing = False

    def cancel_move(self):
        self.stop.set()


def clip(angle):
    return SimpleNamespace(
        timestamps=[0, 0, 0.02],
        trajectory=[{"head": pose()}, {"head": pose()}, {"head": pose(yaw=angle)}],
        evaluate=lambda _: (pose(), [0, 0], 0),
    )


def face(name, x):
    return {
        "id": name,
        "xmin": x,
        "xmax": x + 0.2,
        "ymin": 0.1,
        "ymax": 0.3,
        "confidence": 0.9,
    }


class Motion(unittest.TestCase):
    def test_states_energy_perk_and_expiry(self):
        a = Attention()
        a.read("voice/state", {"state": "listening"}, 1)
        quiet = a.target(1)
        self.assertGreater(quiet.pitch, 0)
        a.read("mood/state", {"energy": 0.7}, 1)
        self.assertGreater(a.target(1).perk, quiet.perk)
        a.read("voice/state", {"state": "thinking"}, 1)
        self.assertGreater(a.target(1).roll, 0)
        a.read("voice/state", {"state": "speaking"}, 1)
        self.assertNotEqual(a.target(1), a.target(1.1))
        a.read("name/heard", {"score": 0.9, "ago_ms": 20}, 1)
        self.assertLess(a.target(1).pitch, -5)
        self.assertLess(a.target(1.5).perk, a.target(1).perk)
        a.read("mood/state", {"asleep": True, "energy": 0.2}, 1.5)
        self.assertEqual(a.target(1.6), Pose())
        self.assertEqual(a.target(5), Pose())

    def test_face_lock_deadband_limits_and_loss(self):
        a = Attention()
        a.track([face("a", 0.1)], 0)
        first = a.target(0)
        self.assertGreater(first.yaw, 0)
        self.assertLess(first.pitch, 0)
        a.track([face("b", 0.8), face("a", 0.4)], 0.1)
        self.assertEqual(a.target(0.1).yaw, first.yaw)
        for _ in range(50):
            a.track([face("a", 0.1)], 0.2)
        self.assertEqual(a.target(0.2).yaw, 28)
        self.assertEqual(a.target(1.5), Pose())
        self.assertEqual(Pose(yaw=28).toward(Pose()).yaw, 22)

    def test_bad_input_never_drives_a_pose(self):
        a = Attention()
        a.track([None, {}, face("bad", float("nan")), face("outside", 1.0)], 0)
        a.read("mood/state", {"energy": True}, 0)
        a.read("voice/state", {"state": []}, 0)
        a.read("name/heard", {"score": float("inf")}, 0)
        self.assertEqual(a.target(0), Pose())
        for raw in (
            b"!",
            b"[]",
            b'{"gesture":"../yes"}',
            b'{"move":[]}',
            b'{"gesture":1}',
        ):
            self.assertIsNone(main.request(raw))

    def test_sdk_names_and_rotation_limit(self):
        path = Path(__file__).resolve().parents[3] / "os/docs/control.schema.json"
        gesture = json.loads(path.read_text())["$defs"]["gesture"]
        self.assertEqual(gesture["pattern"], main.GESTURE_PATTERN)
        self.assertFalse(set(gesture["examples"]) - MOVES.keys())
        self.assertEqual(MOVES["nod"], "yes1")
        self.assertAlmostEqual(peak_head_dps(clip(10)), 500)
        reversed_time = clip(1)
        reversed_time.timestamps.reverse()
        for move in (clip(17), clip(float("nan")), reversed_time):
            self.assertIsNone(main.recording({"yes1": move}, "nod"))
        self.assertIsNone(main.recording(None, "nod"))
        self.assertIsNone(main.recording({}, "unknown"))

    def test_units_antenna_order_and_large_first_transition(self):
        mini = FakeMini()
        mini.head = pose(yaw=-160)
        Pose(roll=3, yaw=20, perk=10).send(mini, pose)
        _, antennas, yaw, duration = mini.sent[0]
        np.testing.assert_allclose(np.degrees(antennas), [13, -7])
        self.assertAlmostEqual(np.degrees(yaw), 6.4)
        self.assertGreaterEqual(duration, 0.44)

    def test_live_socket_is_never_replaced(self):
        with tempfile.TemporaryDirectory(dir="/tmp") as root:
            path = Path(root) / "body.sock"
            with main.commands(path):
                with self.assertRaises(OSError), main.commands(path):
                    pass
                self.assertTrue(path.is_socket())
            self.assertFalse(path.exists())


async def until(predicate):
    async with asyncio.timeout(3):
        while not predicate():
            await asyncio.sleep(0.005)


class Playback(unittest.IsolatedAsyncioTestCase):
    async def test_gesture_uses_installed_bus_and_message_type(self):
        self.assertEqual(main.SOCKET, Path("/run/pai-body/mood.sock"))
        with patch.object(asyncio, "create_subprocess_exec") as launch:
            launch.return_value.wait.return_value = 0
            await main.report({"gesture": "nod"}, "began")
        launch.assert_awaited_once_with(
            "pai-bus", "pub", "body/gesture", "event",
            json.dumps({"gesture": "nod", "state": "began"}),
            "--type", "pai_msgs/BodyGesture", stdout=asyncio.subprocess.DEVNULL,
        )

    async def test_hello_without_recordings(self):
        mini = FakeMini()
        start = pose(roll=5, yaw=10)
        start[:3, 3] = [0.01, 0.0, 0.02]
        mini.head = start.copy()
        ask = {"name": "nod", "source": "skill:test"}
        with patch.object(main, "report", new_callable=AsyncMock) as report, patch.object(
            mini, "goto_target", wraps=mini.goto_target
        ) as goto:
            await main.play(mini, None, ask, Attention())
            self.assertEqual(report.await_args_list, [call(ask, "began"), call(ask, "over")])
            self.assertEqual(goto.call_count, 2)
            down = goto.call_args_list[0].kwargs["head"]
            np.testing.assert_array_equal(down[:3, 3], start[:3, 3])
            np.testing.assert_allclose(
                start[:3, :3].T @ down[:3, :3], pose(pitch=4)[:3, :3], atol=1e-12
            )
            np.testing.assert_array_equal(mini.head, start)
            self.assertEqual([s[1:] for s in mini.sent], [(None, None, 0.35)] * 2)
            await main.play(mini, None, {"name": "wave"}, Attention())
            report.assert_awaited_with({"name": "wave"}, "dropped")
            self.assertEqual(goto.call_count, 2)

    async def test_sleep_interrupts_offline_nod(self):
        mini = FakeMini()
        attention = Attention()
        ask = {"name": "nod"}
        with patch.object(main, "report", new_callable=AsyncMock) as report:
            task = asyncio.create_task(main.play(mini, None, ask, attention))
            await until(lambda: mini.sent)
            attention.read("mood/state", {"asleep": True, "energy": 0.3}, time.monotonic())
            await task
            self.assertEqual(len(mini.sent), 1)
            self.assertEqual(report.await_args_list, [call(ask, "began"), call(ask, "dropped")])

    async def test_completion_and_refusal(self):
        mini = FakeMini()
        mini.stop.set()
        a = Attention()
        ask = main.request(
            b'{"gesture":"nod","priority":"skill","source":"skill:test"}'
        )
        self.assertEqual(ask, {"name": "nod", "source": "skill:test"})
        with patch.object(main, "report", new_callable=AsyncMock) as report:
            await main.play(mini, {"yes1": clip(17)}, ask, a)
            self.assertFalse(mini.sent)
            await main.play(mini, {"yes1": clip(3)}, ask, a)
            self.assertEqual(
                report.await_args_list,
                [call(ask, "dropped"), call(ask, "began"), call(ask, "over")],
            )

    async def test_sleep_during_began_prevents_approach(self):
        mini = FakeMini()
        mini.stop.set()
        attention = Attention()
        ask = {"name": "nod"}
        events = []

        async def report(_, state):
            events.append(state)
            if state == "began":
                attention.read(
                    "mood/state", {"asleep": True, "energy": 0.3}, time.monotonic()
                )

        with patch.object(main, "report", report):
            await main.play(mini, {"yes1": clip(3)}, ask, attention)
        self.assertEqual(events, ["began", "dropped"])
        self.assertEqual(mini.sent, [])
        self.assertEqual(mini.played, [])

    async def test_shutdown_waits_for_issued_pose(self):
        mini = FakeMini()
        start = time.monotonic()
        task = asyncio.create_task(main.motor_call(Pose().send, mini, pose))
        await until(lambda: mini.sent)
        task.cancel()
        with self.assertRaises(asyncio.CancelledError):
            await task
        self.assertGreaterEqual(time.monotonic() - start, 0.09)


@unittest.skipUnless(
    shutil.which("pai-bus"), "put pai-bus on PATH for the integration test"
)
class LocalBus(unittest.IsolatedAsyncioTestCase):
    async def publish(self, topic, kind, value):
        proc = await asyncio.create_subprocess_exec(
            "pai-bus",
            "pub",
            topic,
            kind,
            json.dumps(value),
            stdout=asyncio.subprocess.DEVNULL,
        )
        self.assertEqual(await proc.wait(), 0)

    async def test_offline_nod_socket_to_bus(self):
        mini = FakeMini()
        with (
            tempfile.TemporaryDirectory(dir="/tmp") as tmp,
            patch.dict(os.environ, PAI_BUS_ROOT=tmp),
            main.commands(Path(tmp) / "mood.sock") as sock,
        ):
            tap = await asyncio.create_subprocess_exec(
                "pai-bus", "tap", "body/gesture", "--count", "2", "--seconds", "5",
                stdout=asyncio.subprocess.PIPE,
            )
            body = asyncio.create_task(main.follow(mini, pose, None, Attention(), sock))
            try:
                subs = Path(tmp) / "body/gesture/subs"
                await until(lambda: any(subs.glob("*.sock")))
                with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as client:
                    client.sendto(b'{"gesture":"nod","source":"skill:test"}', sock.getsockname())
                output, _ = await asyncio.wait_for(tap.communicate(), timeout=7)
                self.assertEqual(tap.returncode, 0)
                events = []
                for line in output.decode().splitlines():
                    _, end = json.JSONDecoder().raw_decode(line)
                    events.append(json.loads(line[end:]))
                self.assertEqual(events, [
                    {"name": "nod", "source": "skill:test", "state": state}
                    for state in ("began", "over")
                ])
                self.assertEqual(sum(s[-1] == 0.35 for s in mini.sent), 2)
            finally:
                if tap.returncode is None:
                    tap.terminate()
                    await tap.wait()
                body.cancel()
                with self.assertRaises(asyncio.CancelledError):
                    await body

    async def test_real_taps_and_skill_socket(self):
        mini = FakeMini()
        move = clip(5)
        with (
            tempfile.TemporaryDirectory(dir="/tmp") as tmp,
            patch.dict(os.environ, PAI_BUS_ROOT=tmp),
        ):
            path = Path(tmp) / "mood.sock"
            body = asyncio.create_task(main.run(mini, pose, {"yes1": move}, path))
            try:

                def ready():
                    return all(
                        list((Path(tmp) / topic / "subs").glob("*.sock"))
                        for topic in main.TOPICS
                    )

                await until(ready)
                await self.publish("voice/state", "latest", {"state": "listening"})
                await until(lambda: any(s[1][0] > 0 for s in mini.sent))
                await self.publish(
                    "humans/faces/tracked", "latest", {"faces": [face("a", 0.1)]}
                )
                await until(lambda: mini.sent[-1][2] > 0)
                await self.publish("name/heard", "event", {"score": 0.9, "ago_ms": 50})
                await until(lambda: np.degrees(mini.sent[-1][1][0]) > 15)
                with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as client:
                    client.sendto(
                        b'{"gesture":"nod","source":"skill:test","priority":"skill"}',
                        str(path),
                    )
                    await until(lambda: mini.playing)
                    self.assertEqual(mini.played, [(move, False)])
                    self.assertEqual(mini.sent[-1][-1], 0.8)
                    await self.publish(
                        "mood/state", "latest", {"energy": 0.4, "asleep": True}
                    )
                    await until(lambda: mini.stop.is_set() and not mini.playing)
            finally:
                body.cancel()
                with self.assertRaises(asyncio.CancelledError):
                    await body
            self.assertFalse(path.exists())
