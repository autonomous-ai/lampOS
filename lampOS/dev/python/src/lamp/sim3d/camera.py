"""Render one physics snapshot at a time. OpenGL lives on this process's main thread."""

import asyncio
import base64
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
            made = {}
            if snapshot.get("head", True):
                made["head"] = desk.camera(snapshot["time_ns"])
            if snapshot.get("view"):
                made["view"] = base64.b64encode(desk.view(*snapshot["view"])).decode("ascii")
            print(json.dumps(made, separators=(",", ":")), flush=True)
    finally:
        desk.close()


class View:
    """The 3D page's picture: the newest JPEG, made only while a page asks for it."""

    def __init__(self):
        self.jpeg = None
        self.orbit = [60.0, -12.0, 0.8]  # azimuth and elevation in degrees, distance in metres
        self.asked = float("-inf")
        self.fresh = asyncio.Event()

    def wanted(self, now):
        return now - self.asked < 2.0


async def stream(desk, bridge, view=None):
    worker = None
    loop = asyncio.get_running_loop()
    head_at = float("-inf")
    try:
        while True:
            start = loop.time()
            # The head's picture 5 a second, as before; the outside view 10 a second while watched.
            head = bridge.listening("camera/jpeg") and start - head_at >= 0.19
            outside = view is not None and view.wanted(start)
            if head or outside:
                if worker is None:
                    worker = await asyncio.create_subprocess_exec(
                        sys.executable,
                        "-m",
                        "lamp.sim3d.camera",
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
                    "head": bool(head),
                    "view": list(view.orbit) if outside else None,
                }
                worker.stdin.write(json.dumps(snapshot).encode() + b"\n")
                await worker.stdin.drain()
                line = await asyncio.wait_for(worker.stdout.readline(), 15)
                if not line:
                    raise OSError("renderer exited")
                made = json.loads(line)
                if "head" in made:
                    head_at = start
                    bridge.publish("camera/jpeg", made["head"])
                if "view" in made:
                    view.jpeg = base64.b64decode(made["view"])
                    view.fresh.set()
            await asyncio.sleep(max(0, start + 0.1 - loop.time()))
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
