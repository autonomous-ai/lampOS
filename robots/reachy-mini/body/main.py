#!/usr/bin/env python3
"""Run alongside the local Reachy daemon. Only the motion loop writes poses."""

import asyncio
import json
import logging
import os
import re
import signal
import socket
import time
from contextlib import contextmanager, suppress
from pathlib import Path


from motion import MAX_DPS, MOVES, Attention, nod_poses, peak_head_dps

LOG = logging.getLogger(__name__)
TOPICS = {
    "voice/state": 2.5,
    "name/heard": 0.45,
    "humans/faces/tracked": 1.2,
    "mood/state": 2.5,
}
GESTURE_PATTERN = r"^[a-z][a-z0-9_-]{0,63}$"
SOCKET = Path("/run/pai-body/mood.sock")


async def tap(topic, attention):
    """Use the product bus directly, including its expiry and subscription handling."""
    proc = await asyncio.create_subprocess_exec(
        "pai-bus",
        "tap",
        topic,
        "--name",
        "reachy",
        stdout=asyncio.subprocess.PIPE,
        limit=256 * 1024,
    )
    try:
        async for line in proc.stdout:
            try:
                text = line.decode()
                header, end = json.JSONDecoder().raw_decode(text)
                age = time.time() - header["at_unix_ms"] / 1000
                if 0 <= age < TOPICS[topic]:
                    attention.read(
                        topic, json.loads(text[end:]), time.monotonic() - age
                    )
            except (ValueError, KeyError, TypeError, OverflowError, RecursionError):
                continue
        raise RuntimeError(f"lost pai-bus tap for {topic}")
    finally:
        if proc.returncode is None:
            with suppress(ProcessLookupError):
                proc.terminate()
        await proc.wait()


@contextmanager
def commands(path):
    with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sock:
        sock.setblocking(False)
        if path.is_socket():
            # Recover only a dead endpoint, never take over a running body.
            with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as probe:
                try:
                    probe.connect(str(path))
                except ConnectionRefusedError:
                    path.unlink()
        sock.bind(str(path))
        try:
            path.chmod(0o660)
            yield sock
        finally:
            path.unlink(missing_ok=True)


def request(raw):
    try:
        msg = json.loads(raw)
    except (ValueError, RecursionError):
        return None
    if not isinstance(msg, dict):
        return None
    name = msg.get("gesture")
    if not isinstance(name, str) or not re.fullmatch(GESTURE_PATTERN, name):
        return None
    result = {"name": name}
    if isinstance(msg.get("source"), str):
        result["source"] = msg["source"]
    return result


async def report(ask, state):
    payload = json.dumps(dict(ask, state=state))
    process = await asyncio.create_subprocess_exec(
        "pai-bus",
        "pub",
        "body/gesture",
        "event",
        payload,
        "--type",
        "pai_msgs/BodyGesture",
        stdout=asyncio.subprocess.DEVNULL,
    )
    if await process.wait():
        LOG.warning("could not publish gesture outcome")


def recording(library, name):
    if library is None:
        return None
    try:
        move = library.get(MOVES.get(name, name))
        if move is not None and peak_head_dps(move) <= MAX_DPS:
            return move
    except (TypeError, ValueError, KeyError, IndexError, OverflowError):
        pass
    return None


async def motor_call(function, *args, **kwargs):
    """Let an issued goto finish before the caller disconnects the client."""
    task = asyncio.create_task(asyncio.to_thread(function, *args, **kwargs))
    try:
        await asyncio.shield(task)
    except asyncio.CancelledError:
        await task
        raise


async def play(mini, library, ask, attention):
    move = await asyncio.to_thread(recording, library, ask["name"])
    # Only a missing library gets the built-in nod. Never substitute for a
    # recording rejected by the speed or trajectory checks.
    offline_nod = library is None and ask["name"] == "nod"
    if (move is None and not offline_nod) or attention.asleep(time.monotonic()):
        await report(ask, "dropped")
        return
    try:
        if offline_nod:
            down, start = nod_poses(await asyncio.to_thread(mini.get_current_head_pose))
            head, antennas, yaw = down, None, None
        else:
            head, antennas, yaw = move.evaluate(0.0)
        await report(ask, "began")
        # The mood tap can deliver sleep while the bus publishes "began".
        if attention.asleep(time.monotonic()):
            await report(ask, "dropped")
            return
        await motor_call(
            mini.goto_target, head=head, antennas=antennas, body_yaw=yaw,
            duration=0.35 if offline_nod else 0.8,
        )
        if attention.asleep(time.monotonic()):
            await report(ask, "dropped")
            return
        if offline_nod:
            await motor_call(
                mini.goto_target, head=start, antennas=None, body_yaw=None, duration=0.35
            )
        else:
            await mini.async_play_move(move, sound=False)
    except (Exception, asyncio.CancelledError):
        await report(ask, "dropped")
        raise
    await report(ask, "dropped" if attention.asleep(time.monotonic()) else "over")


async def follow(mini, create_head_pose, library, attention, sock):
    last = None
    active = None
    try:
        while True:
            now = time.monotonic()
            if active is not None and active.done():
                await active
                active = None
                last = None
            if active is not None and attention.asleep(now):
                mini.cancel_move()
            # Drain only a bounded batch per turn. Never queue a sequence of
            # stale gestures behind a long recording.
            for _ in range(8):
                try:
                    raw = sock.recv(4097)
                except BlockingIOError:
                    break
                ask = request(raw) if len(raw) <= 4096 else None
                if ask:
                    if active is None and not attention.asleep(now):
                        active = asyncio.create_task(
                            play(mini, library, ask, attention)
                        )
                    else:
                        await report(ask, "dropped")
            if active is None:
                pose = attention.target(now)
                if last is not None:
                    pose = last.toward(pose)
                if pose != last:
                    await motor_call(pose.send, mini, create_head_pose)
                    last = pose
                    continue
            await asyncio.sleep(0.02)
    finally:
        if active is not None:
            active.cancel()
            await asyncio.gather(active, return_exceptions=True)


async def run(mini, create_head_pose, library, path=SOCKET):
    attention = Attention()
    with commands(path) as sock:
        async with asyncio.TaskGroup() as group:
            for topic in TOPICS:
                group.create_task(tap(topic, attention))
            group.create_task(follow(mini, create_head_pose, library, attention, sock))


async def main():
    # Never download a dataset or open the camera/microphone on the motion path.
    os.environ["HF_HUB_OFFLINE"] = "1"
    from huggingface_hub.errors import OfflineModeIsEnabled
    from reachy_mini import ReachyMini
    from reachy_mini.motion.recorded_move import RecordedMoves
    from reachy_mini.utils import create_head_pose

    try:
        library = RecordedMoves(
            "pollen-robotics/reachy-mini-emotions-library", token=False
        )
    except (OSError, ValueError, KeyError, OfflineModeIsEnabled) as error:
        LOG.warning("recordings unavailable, continuing with poses: %s", error)
        library = None
    mini = ReachyMini(
        connection_mode="localhost_only",
        media_backend="no_media",
        automatic_body_yaw=False,
    )
    try:
        asyncio.get_running_loop().add_signal_handler(
            signal.SIGTERM, asyncio.current_task().cancel
        )
        await run(mini, create_head_pose, library)
    finally:
        # Pollen 1.16's context exit can reclaim media while eyes and voice
        # still need it. Only the provisioning service may hand it back.
        mini.media_manager.close()
        mini.client.disconnect()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except (KeyboardInterrupt, asyncio.CancelledError):
        pass
