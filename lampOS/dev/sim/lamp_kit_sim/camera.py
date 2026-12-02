"""Render one physics snapshot at a time. OpenGL lives on this process's main thread."""

import asyncio
import contextlib
import json
import sys
import time

from .world import Desk


def render_stdin():
    desk = Desk()
    try:
        for line in sys.stdin.buffer:
            snapshot = json.loads(line)
            desk.data.qpos[:] = snapshot["qpos"]
            desk.data.mocap_pos[:] = snapshot["mocap_pos"]
            desk.set_light(snapshot["light"])
            desk.update_geometry()
            frame = desk.camera(snapshot["time_ns"])
            print(json.dumps(frame, separators=(",", ":")), flush=True)
    finally:
        desk.close()


async def stream(desk, bridge):
    worker = None
    loop = asyncio.get_running_loop()
    try:
        while True:
            start = loop.time()
            if bridge.listening("camera/jpeg"):
                if worker is None:
                    worker = await asyncio.create_subprocess_exec(
                        sys.executable,
                        "-m",
                        "lamp_kit_sim.camera",
                        stdin=asyncio.subprocess.PIPE,
                        stdout=asyncio.subprocess.PIPE,
                        limit=512 * 1024,
                    )
                # Copy the current state on the physics owner. Nothing is queued during rendering.
                snapshot = {
                    "qpos": desk.data.qpos.tolist(),
                    "mocap_pos": desk.data.mocap_pos.tolist(),
                    "light": desk.light,
                    "time_ns": time.time_ns(),
                }
                worker.stdin.write(json.dumps(snapshot).encode() + b"\n")
                await worker.stdin.drain()
                line = await asyncio.wait_for(worker.stdout.readline(), 15)
                if not line:
                    raise OSError("renderer exited")
                bridge.publish("camera/jpeg", json.loads(line))
            await asyncio.sleep(max(0, start + 0.2 - loop.time()))
    except (OSError, ValueError, asyncio.TimeoutError) as exc:  # noqa: UP041 (Python 3.10)
        print(
            f"Camera stopped ({exc!r}). The simulator is still running.",
            file=sys.stderr,
            flush=True,
        )
    finally:
        if worker is not None:
            worker.stdin.close()
            try:
                await asyncio.wait_for(worker.wait(), 1)
            except asyncio.TimeoutError:  # noqa: UP041 (Python 3.10)
                with contextlib.suppress(ProcessLookupError):
                    worker.kill()
                await worker.wait()


if __name__ == "__main__":
    with contextlib.suppress(KeyboardInterrupt):
        render_stdin()
