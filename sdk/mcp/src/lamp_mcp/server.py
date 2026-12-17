"""One stdio session, one kit connection. No control tokens or generic socket access."""

import argparse
import asyncio
import base64
import re
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Literal

import pai
from mcp.server.fastmcp import FastMCP, Image
from mcp.server.fastmcp.exceptions import ToolError
from pai import skills
from pydantic import StrictInt

from . import events, feelings, gaps, motion
from .lights import Lights, pixels_request
from .recordings import Recordings


class Server(FastMCP):
    # FastMCP 1.x silently drops extra arguments unless we check them here.
    async def list_tools(self):
        tools = await super().list_tools()
        for tool in tools:
            tool.inputSchema["additionalProperties"] = False
        return tools

    async def read_resource(self, uri):
        return await super().read_resource(events.resource_name(str(uri)))

    async def call_tool(self, name, arguments):
        if name.startswith("lamp_"):
            name = "robot_" + name[5:]
        tool = next((tool for tool in await self.list_tools() if tool.name == name), None)
        if tool and set(arguments or {}) - tool.inputSchema["properties"].keys():
            raise ToolError(f"unexpected arguments for {name}")
        try:
            return await super().call_tool(name, arguments)
        except ToolError as error:
            plain = _plain(str(error))
            if plain != str(error):
                raise ToolError(plain) from None
            raise


def _plain(message):
    """A pydantic validation message without its link and its dump of the input: what was wrong, by
    argument, in a line each."""
    if "errors.pydantic.dev" not in message:
        return message
    kept = []
    for line in message.splitlines():
        if "errors.pydantic.dev" in line:
            continue
        kept.append(re.sub(r"\s*\[type=.*\]\s*$", "", line).rstrip())
    return "\n".join(each for each in kept if each)


def build(lamp, *, actions=False, private=False, jobs=False, skill_root=None):
    if jobs and not (actions and private):
        raise ValueError("real agent jobs need --allow-actions and --allow-private")
    root = Path(skill_root).resolve(strict=True) if skill_root else None
    if root and not root.is_dir():
        raise ValueError("--skill-root must be a directory")
    lights = Lights(lamp)
    stream = events.Stream(lamp, private, jobs)

    @asynccontextmanager
    async def lifespan(_server):
        try:
            yield {}
        finally:
            for listener in stream.listeners.values():
                listener.close()
            if not lamp.closed:
                await asyncio.to_thread(lights.release)

    server = Server(
        "lamp-mcp",
        lifespan=lifespan,
        instructions=(
            "Use robot_state for readings. A missing reading is unknown. "
            "A request is not proof of playback. Never retry an uncertain action automatically. "
            "Tools marked unavailable report which kit feature is missing."
        ),
    )
    server._mcp_server.version = "0.3.0"
    recordings = Recordings()
    packages = asyncio.Lock()
    events.register(server, stream)
    gaps.register(server)

    def action():
        if not actions:
            raise ToolError("requires --allow-actions")

    @server.tool()
    async def robot_gesture(name: str) -> dict:
        """Play a named body gesture such as nod and wait for its end."""
        action()
        return await asyncio.to_thread(lamp.gesture, name)

    @server.tool()
    async def robot_move(step_ms: StrictInt, frames: list[list[StrictInt]]) -> dict:
        """Play five encoder offsets per frame (pitch, roll, yaw, shoulder, elbow). Start and end at zero."""
        action()
        return await asyncio.to_thread(lamp.move, motion.degrees(frames), step_ms, name="lamp-mcp")

    @server.tool()
    async def robot_move_poses(poses: list[dict[str, float]], hold_ms: StrictInt = 400) -> dict:
        """Ease through poses in degrees from standing and back. Name pitch, roll, yaw, shoulder or elbow."""
        action()
        return await asyncio.to_thread(
            lamp.move, motion.eased(poses, hold_ms), motion.STEP_MS, name="lamp-mcp"
        )

    @server.tool()
    async def robot_express(feeling: Literal["glad", "lively", "low"], strength: float = 0.5) -> dict:
        """Ask for a feeling with its own move and light. Reports dispatch, not completion."""
        action()
        return await asyncio.to_thread(feelings.express, lamp, lights, feeling, strength)

    @server.tool()
    async def robot_play(name: str, skill: str | None = None) -> dict:
        """Play a named move from a skill pushed in this session. Checks the installed digest first."""
        action()
        async with packages:
            return await asyncio.to_thread(recordings.play, lamp, name, skill)

    @server.tool()
    async def robot_light(
        colour: str,
        level: StrictInt = 3,
        for_ms: StrictInt = 10000,
        pattern: Literal["breathe", "candle", "pulse"] | None = None,
        keep_for_s: float | None = None,
    ) -> dict:
        """Ask for a named colour, level 1 to 5, for up to 30 seconds or keep_for_s up to 600."""
        action()
        return await asyncio.to_thread(lights.show, colour, level, for_ms, pattern, keep_for_s)

    @server.tool()
    async def robot_ring(
        pixels: list[str] | None = None,
        rgb: str | None = None,
        brightness: StrictInt = 100,
        for_ms: StrictInt = 10000,
        fade_ms: StrictInt | None = None,
    ) -> dict:
        """Ask for one #rrggbb colour or 32 pixels, brightness 0 to 100. A named colour uses level 3."""
        action()
        if (pixels is None) == (rgb is None):
            raise ToolError("give pixels or rgb, one of them")
        if rgb is not None and not rgb.startswith("#"):
            if brightness != 100 or fade_ms is not None:
                raise ToolError("use #rrggbb for brightness or fade")
            return await robot_light(rgb, 3, for_ms)
        request = pixels_request(pixels if pixels is not None else [rgb] * 32, brightness, fade_ms)
        result = await asyncio.to_thread(lights.show, "white", 3, for_ms, request=request)
        return {**result, "ring_pixels": 32}

    @server.tool()
    async def robot_stop() -> str:
        """Release this session's light. The kit cannot stop this caller's motion or speech yet, so those go on."""
        action()
        await asyncio.to_thread(lights.release)
        return "light released; motion and speech cannot be stopped from the kit yet"

    async def say(request):
        answer = await asyncio.to_thread(lamp.call, "voice/say", request, timeout=330)
        if answer.get("outcome") != "spoken":
            raise ToolError(f"voice/say {answer.get('outcome', 'unknown outcome')} {answer.get('why', '')}")
        return "said"

    @server.tool()
    async def robot_say(text: str, rephrase: bool = False, wait: bool = False) -> str:
        """Speak a line, optionally rephrased. The bridge returns a terminal outcome for both wait values."""
        action()
        if (
            not text.strip()
            or len(text.encode()) > 900
            or any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in text)
        ):
            raise ToolError("use nonblank text of at most 900 UTF-8 bytes without control characters")
        return await say({"text": text, "exact": not rephrase})

    @server.tool()
    async def robot_sound(name: str) -> str:
        """Play the built-in hum. Other clips need a per-computer sound store."""
        if name != "hum":
            gaps.unavailable("playback of stored clips")
        action()
        return await say({"cue": "hum"})

    @server.tool()
    async def robot_volume(
        to: StrictInt | None = None,
        step: Literal["up", "down"] | None = None,
        mute: bool | None = None,
    ) -> dict:
        """Change the owner's speaker volume. Give one of to (0 to 100), step or mute."""
        action()
        if sum(x is not None for x in (to, step, mute)) != 1 or (to is not None and not 0 <= to <= 100):
            raise ToolError("give one of to (0 to 100), step or mute")
        if to is not None:
            name, args = "volume_to", {"volume": to}
        elif step is not None:
            name, args = "volume_step", {"step": step}
        else:
            name, args = "volume_muted", {"muted": mute}
        answer = await asyncio.to_thread(lamp.call, "actions/call", {"name": name, "args": args})
        if not answer.get("ok") or "level" not in answer:
            raise ToolError(answer.get("error", "no volume result"))
        return answer

    @server.tool()
    async def robot_camera_snapshot() -> Image:
        """Return one JPEG from camera/jpeg while the camera is open and marked."""
        if not private:
            raise ToolError("requires --allow-private")

        def frame():
            with lamp.listen("camera/jpeg", seconds=5, timeout=5, queue_size=1) as frames:
                value = next(frames, None)
            if not isinstance(value, dict) or value.get("format") != "jpeg":
                raise ToolError("no camera JPEG available")
            data = base64.b64decode(value["data"], validate=True)
            if not data.startswith(b"\xff\xd8") or not data.endswith(b"\xff\xd9"):
                raise ToolError("invalid camera JPEG")
            return Image(data=data, format="jpeg")

        return await asyncio.to_thread(frame)

    @server.tool()
    async def robot_skills() -> list[dict]:
        """List skills installed from the developer kit."""
        return await asyncio.to_thread(skills.list_skills, lamp=lamp)

    @server.tool()
    async def robot_skill_push(folder: str) -> dict:
        """Install a skill from one direct child of the configured --skill-root."""
        action()
        if root is None:
            raise ToolError("requires --skill-root")
        path = root / folder
        if path.parent != root or path.name in ("", ".", "..") or path.is_symlink():
            raise ToolError("choose a direct child folder of --skill-root")
        async with packages:
            return await asyncio.to_thread(recordings.push, lamp, path)

    @server.tool()
    async def robot_skill_remove(name: str) -> str:
        """Remove a skill installed by the developer kit."""
        action()
        async with packages:
            answer = await asyncio.to_thread(skills.remove_skill, name, lamp=lamp)
            recordings.sent.pop(name, None)
            return answer

    @server.tool()
    async def robot_agent_task(text: str) -> dict:
        """Submit a REAL task. Follow task.progress and task.done with robot_events. Requires --allow-jobs."""
        if not jobs:
            raise ToolError("requires --allow-jobs for real work, the kit has no simulated-only task")
        if not text.strip() or len(text) > 2000:
            raise ToolError("use 1 to 2000 characters of nonblank task text")
        if stream.submitting:
            raise ToolError("another submission is in progress")
        stream.start()
        stream.submitting = True
        try:
            answer = await asyncio.to_thread(lamp.call, "think/slow", {"task": text, "say": False})
            key = (answer["store"], answer["task_id"])
            stream.tasks.add(key)
            for row in list(stream.pending):
                if (row.get("store"), row.get("task_id")) == key:
                    stream.receive("think/slow/events", row)
            return {"task": key[1], "store": key[0], "admitted": True}
        finally:
            stream.submitting = False
            stream.pending.clear()

    return server


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--robot", help="bridge host[:port], defaults to ROBOT")
    parser.add_argument(
        "--allow-actions",
        action="store_true",
        help="allow movement, speech, light and skill changes",
    )
    parser.add_argument("--allow-private", action="store_true", help="allow camera and private events")
    parser.add_argument(
        "--allow-jobs",
        action="store_true",
        help="allow real agent jobs with actions and private data",
    )
    parser.add_argument(
        "--skill-root",
        type=Path,
        help="parent of the skill folders this agent may upload",
    )
    args = parser.parse_args()
    if args.allow_jobs and not (args.allow_actions and args.allow_private):
        parser.error("--allow-jobs requires --allow-actions and --allow-private")
    with pai.connect(args.robot) as lamp:
        build(
            lamp,
            actions=args.allow_actions,
            private=args.allow_private,
            jobs=args.allow_jobs,
            skill_root=args.skill_root,
        ).run(transport="stdio")
