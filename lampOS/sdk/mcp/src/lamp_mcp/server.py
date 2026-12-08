"""`lamp-mcp`: one paired lamp as MCP tools and resources, for an agent on
the developer's computer (docs/control.md, "The doors"; Nine's design on
#3504). It runs there, never on a lamp, and speaks to the lamp only through
the `lampos` SDK and the pairing `lamp pair` made.

    claude mcp add lamp -- lamp-mcp

Each tool is one op of the v1 protocol, offered only when the lamp's
`hello` granted what it needs. An agent can't hold a live push, so events
come through `lamp_wait_for`, and the state through resources.
"""

# No `from __future__ import annotations`: FastMCP reads each tool's
# annotations at registration, and the gesture, colour and pattern names are
# built from the schema here, not importable by name.

import argparse
import asyncio
import base64
import collections
import importlib.metadata
import math
import os
import sys
import socket
import time
import unicodedata
import wave
from pathlib import Path
from typing import Any, Literal

from lampos import Lamp, LampError, keys, schema
from lampos.errors import NotPaired
from lampos.client import SAY_MAX_BYTES
from lampos.moves import POSES_STEP_MS, poses_to_frames
from mcp.server.fastmcp import FastMCP, Image
from mcp.server.fastmcp.exceptions import ToolError
from pydantic import AnyUrl
from .relink import Relink

# The body's clips an agent is offered: the schema's `examples`, which leave
# out `idle`, the lamp's own life, and `scanning`, a room sweep (CLAUDE.md
# rule 8). The door itself takes both from a developer's own program since
# 30 Oct; an agent choosing for itself is offered the clips a person expects.
# A body lease for one look or move, never renewed: released at `done`, or
# left to lapse if `done` doesn't come (Nine, #3504 13:27).
ACTION_LEASE_MS = 10_000
# The body actions lamp-control ends with a `done` after its `{"to": "body"}`;
# `move` too where hello's limits say `motion_done` (#4209).
DONE_FOLLOWS = {"look", "joints"}
# Waited for a motion's `done` at most: lamp-control tells one never begun
# after 10 s and one with no end heard after 60 s, so this is past both.
MOTION_WAIT_S = 75
# The longest `lamp_follow_hand` follows, in one call.
MOST_FOLLOW_S = 60
# Said in place of a starting `lamp_follow_hand` when a stop comes meanwhile.
STOP_ASKED = "stop asked"
# The longest `lamp_wait_for` waits, so one call can't hold an agent's turn.
MOST_WAIT_S = 120
# What `lamp://events/recent` keeps.
RECENT_EVENTS = 50
# What the events stream (`lamp://events`, `lamp_events`) keeps.
STREAM_EVENTS = 200
# The state an event changes, so a client subscribed to it is told.
STATE_OF_EVENT = {
    "person.arrived": "presence",
    "person.left": "presence",
    "person.stood_up": "presence",
    "person.facing": "presence",
    "lamp.changed": "lamp",
    "air.changed": "air",
}
STATES = ("presence", "light", "mood", "lamp", "air", "device", "volume", "body")
# The grant reading a state or hearing an event needs, as `crates/control`
# has it (protocol.rs, `StateKind::needs` and `EventKind::needs`): what isn't
# here needs none.
STATE_NEEDS = {"presence": "look", "air": "air", "device": "device", "volume": "speak", "body": "body"}
EVENT_NEEDS = {
    "person.arrived": "look",
    "person.left": "look",
    "person.stood_up": "look",
    "person.facing": "look",
    "hand": "look",
    "phrase.heard": "hear",
    "name.heard": "hear",
    "sound.heard": "sound",
    "air.changed": "air",
    "volume.changed": "speak",
    "body.state": "body",
    "lamp.said": "speech",
    "task.progress": "agent",
    "task.done": "agent",
}
# The longest clip `lamp_play_audio` plays, in seconds: MCP cannot stream, so
# the tool plays in real time and returns when done.
PLAY_AUDIO_MAX_S = 60
# Which `limits` kind each op counts against (docs/control.md, "Limits").
LIMIT_KIND = {
    "gesture": "motion",
    "move": "motion",
    "look": "motion",
    "light": "light",
    "say": "say",
    "sound": "say",
    "turn.start": "say",
    "express": "express",
    "play": "motion",
    "joints": "joints",
}


def gestures() -> list[str]:
    return list(schema.gestures())


def refused(error: LampError) -> ToolError:
    """The lamp's refusal as the tool's error, its code and words kept."""
    text = f"{error.code}: {error.why}"
    if error.retry_ms is not None:
        text += f" (try again in {error.retry_ms} ms)"
    return ToolError(text)


def words(field: str, text: str) -> None:
    """A say's text or a turn's prompt held as the lamp holds it: no control
    character (a newline or tab too) and at most the 900 UTF-8 bytes the voice
    takes, never stricter than the lamp."""
    if any(unicodedata.category(c) == "Cc" for c in text):
        raise ToolError(f"bad_request: {field}: words, no control characters")
    if len(text.encode("utf-8")) > SAY_MAX_BYTES:
        raise ToolError(f"bad_request: {field}: at most {SAY_MAX_BYTES} bytes as the voice takes it")


class Limits:
    """The lamp's `limits` from hello, kept by this server too, so an agent
    in a loop is slowed here before the lamp has to refuse it. A kind is
    `[{"most": N, "within_ms": T}, ...]`; any other shape is left to the lamp.
    """

    def __init__(self, limits: dict, clock=time.monotonic):
        self._clock = clock
        self._windows: dict[str, list[tuple[int, float]]] = {}
        for kind, windows in limits.items():
            if isinstance(windows, list):
                kept = [
                    (window["most"], window["within_ms"] / 1000)
                    for window in windows
                    if isinstance(window, dict)
                    and isinstance(window.get("most"), int)
                    and isinstance(window.get("within_ms"), (int, float))
                ]
                if kept:
                    self._windows[kind] = kept
        self._sent: dict[str, collections.deque] = collections.defaultdict(collections.deque)

    def take(self, op: str) -> None:
        """Count `op`, or refuse it as the lamp would, with when to retry."""
        kind = LIMIT_KIND.get(op)
        windows = self._windows.get(kind or "")
        if not windows:
            return
        now = self._clock()
        sent = self._sent[kind]
        longest = max(within for _, within in windows)
        while sent and now - sent[0] > longest:
            sent.popleft()
        for most, within in windows:
            inside = [at for at in sent if now - at <= within]
            if len(inside) >= most:
                retry_ms = int((within - (now - inside[0])) * 1000) + 1
                raise ToolError(f"rate: at most {most} {kind} in {within:g} s (try again in {retry_ms} ms)")
        sent.append(now)


def own_version() -> str:
    """lamp-mcp's own version, as installed."""
    try:
        return importlib.metadata.version("lamp-mcp")
    except importlib.metadata.PackageNotFoundError:
        return "0.2.0"


class StrictMCP(FastMCP):
    """FastMCP, with lamp-mcp's own version in `serverInfo` (FastMCP gives
    the MCP library's), and refusing a call whose arguments the tool doesn't
    take. FastMCP's own argument models read past an unknown one, so
    `lamp_light(for_s=5)` lit the default 10 s, silently (a P3 from a check
    on lamp-a0ae). Each tool's schema says `additionalProperties: false`; a
    call naming another argument, or missing one the tool needs, is the
    tool's error in the lamp's own form, never the validator's."""

    def __init__(self, *args: Any, **kwargs: Any):
        super().__init__(*args, **kwargs)
        # `_mcp_server` is FastMCP's private low-level server: FastMCP 1.x
        # passes it no version, so it says the MCP library's. Check this
        # still holds on any upgrade of `mcp` (pinned below 2, pyproject.toml).
        self._mcp_server.version = own_version()

    async def list_tools(self):
        tools = await super().list_tools()
        for tool in tools:
            tool.inputSchema = {**tool.inputSchema, "additionalProperties": False}
        return tools

    async def call_tool(self, name: str, arguments: dict[str, Any]):
        tool = next((tool for tool in await super().list_tools() if tool.name == name), None)
        if tool is not None:
            takes = sorted(tool.inputSchema.get("properties", {}))
            unknown = sorted(set(arguments or {}) - set(takes))
            if unknown:
                raise ToolError(
                    f"bad_request: {name} takes no {', '.join(unknown)}; "
                    + (f"it takes {', '.join(takes)}" if takes else "it takes no arguments")
                )
            # A required argument given as null is missing too: none of these
            # tools takes null for one (harness-reviewer's P3 on #4215).
            missing = [
                needed
                for needed in tool.inputSchema.get("required", [])
                if (arguments or {}).get(needed) is None
            ]
            if missing:
                raise ToolError(f"bad_request: {name} needs {', '.join(missing)}")
        return await super().call_tool(name, arguments)


def build(lamp: Lamp, *, client: str | None = None, clock=time.monotonic) -> FastMCP:
    """The MCP server for one connected `lamp`. Tools the lamp's grants
    don't allow are not listed at all."""
    grants = set(lamp.grants)
    limits = Limits(lamp.limits, clock)
    why = f"MCP: {client or socket.gethostname()}"[:64]
    recent: collections.deque = collections.deque(maxlen=RECENT_EVENTS)
    phrase_waits: set[asyncio.Future] = set()
    # Each lease this server took, and when it lapses by itself: one whose
    # action never ended is listed only until then (the Reviewer-lead's P3
    # on #3802).
    leases: dict[str, float] = {}
    # The body lease the action tools hold now, if any (`with_body_lease`).
    body_now: list[str] = []
    # The one `lamp_follow_hand` running, if any (a `Following`, True while it
    # starts, or STOP_ASKED when a stop came while it started): a second is
    # `busy`, and `lamp_follow_stop` or `lamp_stop` ends it (folded from
    # Nine's nine/mcp-follow).
    follow_now: list = []

    async def ended_on(ended: asyncio.Future, gone: asyncio.Future | None, timeout: float):
        """`ended`'s result, or `asyncio.TimeoutError` after `timeout`. With
        `gone` (the connection the request was sent on, `Relink.gone`), a
        connection that ends first ends the wait `closed`: its `done` can't
        come on another connection (Second's P2 on #5830)."""
        if gone is None:
            return await asyncio.wait_for(asyncio.shield(ended), timeout)
        waiting = asyncio.ensure_future(asyncio.shield(ended))
        done, _ = await asyncio.wait({waiting, gone}, timeout=timeout, return_when=asyncio.FIRST_COMPLETED)
        if waiting in done:
            return waiting.result()
        waiting.cancel()
        if gone in done:
            raise ToolError("closed: the connection to the lamp closed before this ended; lamp-mcp connects again by itself")
        raise asyncio.TimeoutError

    def held() -> list[str]:
        now = clock()
        for lease in [lease for lease, lapses in leases.items() if lapses <= now]:
            del leases[lease]
        return sorted(leases)
    server = StrictMCP(
        "lamp",
        instructions=(
            f"A lampOS lamp, {lamp.info.get('name') or lamp.info.get('id', 'paired')}, on the person's desk. "
            "It moves, lights and speaks for you within its own safety limits, and takes itself back the "
            "moment someone talks to it or touches it: then an action is refused or cut short, never forced. "
            + (
                "With the camera grant it can show what its camera sees, never while it is private; "
                "it never gives audio, transcripts or who someone is."
                if "camera" in grants
                else "It never gives camera pictures, audio, transcripts or who someone is."
            )
        ),
    )

    def allowed(*needs: str) -> bool:
        return all(need in grants for need in needs)

    # Only what the grants let this computer read or hear is offered, and
    # asked for (blue's P2 on #3802).
    states = [state for state in STATES if allowed(*filter(None, [STATE_NEEDS.get(state)]))]
    events_heard = [
        event for event in schema.events() if allowed(*filter(None, [EVENT_NEEDS.get(event)]))
    ]

    async def act(op: str, **fields: Any) -> dict:
        limits.take(op)
        try:
            return await lamp.request(op, **{k: v for k, v in fields.items() if v is not None})
        except LampError as error:
            raise refused(error) from error

    async def with_body_lease(op: str, named: bool = False, **fields: Any) -> str:
        """`op` under a body lease of its own, released at `done` or left to
        lapse; a lease another holds, or one the lamp suspends, is the
        tool's error, never retried. `named`: the op names its lease
        (`joints`)."""
        limits.take(op)
        # A body lease this server still holds, from an action the body took
        # (`{"to": "body"}`, left to lapse), is renewed and used again: the
        # lamp refuses a second take even from its own holder (`busy`), so a
        # tool called right after another would fail.
        lease = None
        if body_now and leases.get(body_now[0], 0) > clock():
            try:
                await lamp.request("lease.renew", lease=body_now[0], for_ms=ACTION_LEASE_MS)
                lease = body_now[0]
            except LampError:
                leases.pop(body_now[0], None)
        if lease is None:
            try:
                taken = await lamp.request("lease.take", parts=["body"], for_ms=ACTION_LEASE_MS, why=why)
            except LampError as error:
                raise refused(error) from error
            lease = taken["lease"]
        body_now[:] = [lease]
        leases[lease] = clock() + ACTION_LEASE_MS / 1000
        ended: asyncio.Future = asyncio.get_running_loop().create_future()

        def follow(event: dict) -> None:
            if event.get("ev") == "lease" and event.get("lease") == lease and event.get("state") in ("lost", "suspended"):
                if not ended.done():
                    ended.set_result(("lease", event.get("state"), event.get("why")))
            elif event.get("ev") == "done" and event.get("re") == asked and not ended.done():
                ended.set_result(("done", event.get("how"), event.get("why")))

        if named:
            fields["lease"] = lease
        sent: dict = {}
        # The request's id, told before it's sent (`request`'s `on_id`): a
        # `done` can come before its answer is read here, as the fake's `play`
        # does.
        asked: int | None = None

        def note(id_: int) -> None:
            nonlocal asked
            asked = id_

        gone = getattr(lamp, "gone", None)
        lamp.on("lease", follow)
        lamp.on("done", follow)
        try:
            try:
                sent.update(await lamp.request(op, on_id=note, **fields))
            except LampError as error:
                # The action was refused: its lease is let go of at once.
                if not ended.done():
                    ended.set_result(("done", "refused", None))
                raise refused(error) from error
            motion_done = op in ("move", "play") and bool(lamp.limits.get("motion_done"))
            if sent.get("to") and op not in DONE_FOLLOWS and not motion_done:
                # Handed to a part (`{"to": "body"}`): no `done` follows, so
                # the tool ends now and the lease lapses by itself (blue's
                # P3 on #3813, lamp-control part 4, #3805). A `look`'s does
                # follow, once the head is there (docs/control.md, "Looking").
                return f"{op} taken by the {sent['to']}; its lease lapses within {ACTION_LEASE_MS // 1000} s"
            try:
                wait_s = MOTION_WAIT_S if motion_done else ACTION_LEASE_MS / 1000
                what, how, why_ended = await ended_on(ended, gone, wait_s)
            except asyncio.TimeoutError:
                # No `done` yet (the server sends it once actions reach the
                # parts): the lease lapses by itself; it is never held open.
                return f"{op} taken; its lease lapses within {ACTION_LEASE_MS // 1000} s"
            if what == "lease":
                raise ToolError(f"lease_{how}: {why_ended or 'the lamp took the body back'}")
            return f"{op} {how}" + (f": {why_ended}" if why_ended else "")
        finally:
            lamp.off("lease", follow)
            lamp.off("done", follow)
            # Let go at `done`, and of a suspended lease, so it never comes
            # back by itself; a lost one is gone already; with neither, it
            # lapses (and `lamp_stop` lets go of it sooner).
            if ended.done():
                what, how, _ = ended.result()
                if what == "done" or how == "suspended":
                    leases.pop(lease, None)
                    body_now[:] = [held for held in body_now if held != lease]
                    try:
                        await lamp.request("lease.release", lease=lease)
                    except LampError:
                        pass
                elif how == "lost":
                    leases.pop(lease, None)
                    body_now[:] = [held for held in body_now if held != lease]

    # Only what this computer may read is promised (blue's P3 on #3802).
    state_words = {
        "presence": "who is there (a count and how near, never who)",
        "light": "its light",
        "mood": "its mood",
        "lamp": "whether it is talking, paused, private, asleep or muted after a fault",
        "air": "the air at its sensor (particles, carbon dioxide, humidity, temperature, and how it feels)",
        "device": "its own computer (processor load, memory, disk free, temperatures)",
        "volume": "its speaker's volume (0 to 100, and whether muted)",
        "body": "what its body may do, joint by joint (degrees from home, bounds, poses, speed, load and heat limits), and where each joint is",
    }

    @server.tool(
        description="The lamp's state now: "
        + ", ".join(state_words[state] for state in states)
        + f". `which` is some of {', '.join(states)}; by default all of them."
    )
    async def lamp_state(
        which: list[Literal["presence", "light", "mood", "lamp", "air", "device", "volume", "body"]] | None = None,
    ) -> dict:
        ungranted = [state for state in which or [] if state not in states]
        if ungranted:
            raise ToolError(f"no_grant: this computer may read {', '.join(states)}")
        try:
            reply = await lamp.get(*(which or states))
        except LampError as error:
            raise refused(error) from error
        return {k: v for k, v in reply.items() if k not in ("re", "ok")}

    @server.tool()
    async def lamp_wait_for(
        events: list[str], phrases: list[str] | None = None, timeout_s: float = 60
    ) -> dict:
        """Wait for the first of `events` (person.arrived, person.left, touch, button, phrase.heard, …),
        at most `timeout_s` seconds (120 at most). For phrase.heard give the `phrases` to listen for:
        the lamp says only which one was heard, never what else was said."""
        unknown = [event for event in events if event not in schema.events()]
        if unknown or not events:
            raise ToolError(f"bad_request: events are some of {', '.join(events_heard)}")
        ungranted = [event for event in events if event not in events_heard]
        if ungranted:
            raise ToolError(f"no_grant: this computer may wait for {', '.join(events_heard)}")
        if "phrase.heard" in events and not phrases:
            # As the lamp refuses it: with none, the client would fill in an
            # earlier wait's phrases, and this wait could only time out (the
            # Reviewer-lead's P3 on #3813).
            raise ToolError("bad_request: phrase.heard needs the phrases to listen for")
        first: asyncio.Future = asyncio.get_running_loop().create_future()

        def heard(event: dict) -> None:
            # Only this wait's own phrases end it: another's, still heard
            # by the lamp, never does (the Reviewer-lead's P2 on #3813).
            if event.get("ev") == "phrase.heard" and event.get("phrase") not in (phrases or []):
                return
            recent.append(event)
            if not first.done():
                first.set_result(event)

        # One phrase wait at a time: the lamp keeps one list of phrases a
        # session, so a second would replace the first's (the Reviewer-lead's
        # P3 on #3813).
        listening = "phrase.heard" in events
        if listening and phrase_waits:
            raise ToolError("busy: another wait for a phrase is running")
        # Subscribed by `on()` alone, awaited, so its one subscribe carries
        # this wait's phrases and a refusal (`no_grant`) is the tool's
        # error, never one left unread (the SDK takes a refused handler back
        # off). `off()` unsubscribes.
        added: list[str] = []
        if listening:
            phrase_waits.add(first)
        try:
            for event in events:
                # Tracked before the subscribe is awaited: `on()` adds the
                # handler at once, so a wait cancelled before the reply still
                # takes it back off (Reviewer-two's P2 on #3813).
                added.append(event)
                await lamp.on(event, heard, phrases=phrases if event == "phrase.heard" else None)
            return await asyncio.wait_for(first, min(max(timeout_s, 0), MOST_WAIT_S))
        except LampError as error:
            raise refused(error) from error
        except asyncio.TimeoutError:
            return {"timed_out": True}
        finally:
            phrase_waits.discard(first)
            for event in added:
                lamp.off(event, heard)

    if allowed("body", "light"):

        @server.tool()
        async def lamp_express(feeling: str, strength: float = 0.5) -> str:
            """Show a feeling in the body and the light, as the lamp shows its own: glad, lively or low. `strength` 0 to 1: from 0.5 up the lamp's whole move, a smaller step of it below."""
            await end_light_keep()  # it lights too: a light kept by lamp_light must not come back over it
            await act("express", feeling=feeling, strength=strength)
            return f"expressing {feeling}"

    if allowed("body"):
        Gesture = Literal[tuple(gestures())]  # type: ignore[valid-type]

        @server.tool()
        async def lamp_gesture(name: Gesture) -> str:  # type: ignore[valid-type]
            """One of the lamp's own gestures: nod, headshake, greeting, laugh, shy, a dance, …
            Where the lamp tells a motion's end (`motion_done`), it returns once the gesture has
            ended: `finished`, or `dropped`/`cut_short` with the body's why."""
            if not lamp.limits.get("motion_done"):
                await act("gesture", name=name)
                return f"{name} taken"
            limits.take("gesture")
            try:
                done = await asyncio.wait_for(lamp.gesture(name, wait=True), MOTION_WAIT_S)
            except LampError as error:
                raise refused(error) from error
            except asyncio.TimeoutError:
                return f"{name} taken; no end heard within {MOTION_WAIT_S} s"
            why = done.get("why")
            return f"{name} {done.get('how')}" + (f": {why}" if why else "")

        @server.tool()
        async def lamp_look(
            at: Literal["face", "name", "ahead"] | None = None, yaw: float | None = None, pitch: float | None = None
        ) -> str:
            """Turn the head: at the face in view, toward who said its name, ahead, or to `yaw`/`pitch`
            in degrees (right and up positive), within its reach. On a lamp today only `ahead` and
            `yaw`/`pitch` are carried out, with lamp-control's `--lease-socket`; `name` is
            refused, "not in this release" (the lamp has no sound direction), and
            `face` turns once toward the face in view on the next build (customer
            build 11091 and older refuse it) or ends `dropped`, "no face in view"."""
            if at is None:
                target: Any = {"yaw": yaw or 0.0, "pitch": pitch or 0.0}
            else:
                if at == "face" and "look" not in grants:
                    raise ToolError("no_grant: looking at a face needs the look grant")
                target = at
            return await with_body_lease("look", at=target)

        @server.tool()
        async def lamp_move(step_ms: int, frames: list[list[int]]) -> str:
            """A move of your own: `frames` of 5 joint offsets in counts (pitch, roll, yaw, shoulder,
            elbow), the first and last all 0, one every `step_ms` (40 to 1000), lasting 1.5 to 10 s. The body checks it."""
            return await with_body_lease("move", step_ms=step_ms, frames=frames)

        @server.tool()
        async def lamp_move_poses(poses: list[dict[str, float]], hold_ms: int = 400) -> str:
            """A move through a few poses, in degrees from the standing pose, eased there and
            back: each pose names the joints it turns, `pitch` (up positive), `roll`, `yaw`
            (right positive), `shoulder` and `elbow` (up positive), e.g. [{"pitch": 10},
            {"yaw": -8}]; a joint left out stays put. Each pose is held `hold_ms` (0 to 10000).
            At most pitch and roll 114.3°, yaw 114.3°, shoulder and elbow 87.9° at most before sending (what any lamp may take; the lamp's own reach is the body's and the door refuses past it with the reach in its words: pitch and roll 17.6°, yaw 22.0° (13.2° on 11091), shoulder and elbow 30.8° on a lamp as shipped, 90% of the hardware's range on a dev lamp, and the anti-tip rule still holds), and 10 s in all;
            the body still holds each joint to its own bounds."""
            try:
                frames = poses_to_frames(poses, step_ms=POSES_STEP_MS, hold_ms=hold_ms)
            except LampError as error:
                raise ToolError(f"bad_request: {error.why}") from error
            return await with_body_lease("move", step_ms=POSES_STEP_MS, frames=frames)

        @server.tool()
        async def lamp_play(name: str, skill: str | None = None) -> str:
            """Play a move recorded in one of your pushed skills (its `moves/NAME.json`) by its name
            (lowercase letters, digits, - and _), sent as a `move` of the same frames is: the body checks
            it as any move. `skill` says which skill when two have the name (the lamp refuses an ambiguous
            name, naming them). A lamp that doesn't route `play` yet says so, as the tool's error."""
            return await with_body_lease("play", name=name, **({"skill": skill} if skill else {}))

        @server.tool()
        async def lamp_joints(
            within_ms: int = 1_000,
            pitch: float | None = None,
            roll: float | None = None,
            yaw: float | None = None,
            shoulder: float | None = None,
            elbow: float | None = None,
        ) -> str:
            """Aim the joints you name, in degrees (−180 to 180), reached within `within_ms`
            (0 or more; the body's caps pace each step): head `pitch` and `roll`, base `yaw`, `shoulder`
            and `elbow`. At least one. `roll`, `shoulder` and `elbow` are taken only while the lamp
            stands; otherwise the tool says the body dropped them, and why.
            The body bounds each step as it does every move. A lamp that doesn't route `joints` yet
            says so, as the tool's error."""
            targets = {
                name: value
                for name, value in (("pitch", pitch), ("roll", roll), ("yaw", yaw), ("shoulder", shoulder), ("elbow", elbow))
                if value is not None
            }
            if not targets:
                raise ToolError("bad_request: lamp_joints needs at least one of pitch, roll, yaw, shoulder, elbow")
            return await with_body_lease("joints", named=True, targets=targets, within_ms=within_ms)

    # The light `lamp_light(keep_for_s=...)` keeps on past one ask's 30 s: one task at most, asking the
    # lamp again at half its hold limit until the time is up, another light, or `lamp_stop`.
    light_keep: list[asyncio.Task] = []

    async def end_light_keep() -> None:
        for task in light_keep:
            task.cancel()
        light_keep.clear()

    async def keep_light(colour: str, level: int, pattern: str | None, keep_s: float, hold_ms: int) -> None:
        clock_now = asyncio.get_running_loop().time
        deadline = clock_now() + keep_s
        every = max(1.0, hold_ms / 2000)
        while True:
            await asyncio.sleep(min(every, max(0.0, deadline - clock_now())))
            remaining = deadline - clock_now()
            if remaining <= 0:
                return
            try:
                await lamp.light(colour, level, max(1, min(int(remaining * 1000), hold_ms)), pattern)
            except Exception:  # a refusal, or a closed connection: the hold is over, the next lamp_light says why
                return

    if allowed("light"):

        @server.tool()
        async def lamp_light(
            colour: Literal[tuple(schema.colours())],  # type: ignore[valid-type]
            level: int = 3,
            for_ms: int = 10_000,
            pattern: Literal[tuple(schema.patterns())] | None = None,  # type: ignore[valid-type]
            keep_for_s: float | None = None,
        ) -> str:
            """Light the ring for `for_ms` milliseconds (30,000 at most, 10,000 by default): one of its
            colours, `level` 1 to 5, steady or a pattern. The person's own light comes back after, or
            at once with lamp_stop; at night the lamp dims it. To keep the light on longer than 30
            seconds, give `keep_for_s` seconds (600 at most) instead of `for_ms`: this server asks the
            lamp again until then, and another light or lamp_stop ends it sooner."""
            await end_light_keep()
            hold_ms = int(lamp.limits.get("hold_max_ms", 30_000))
            if keep_for_s is None:
                await act("light", colour=colour, level=level, for_ms=min(for_ms, 30_000), pattern=pattern)
                return f"{colour} light for {min(for_ms, 30_000)} ms"
            if not math.isfinite(keep_for_s):
                raise ToolError("bad_request: keep_for_s is a number of seconds, 1 to 600")
            keep_s = min(max(keep_for_s, 1.0), 600.0)
            await act("light", colour=colour, level=level, for_ms=min(int(keep_s * 1000), hold_ms), pattern=pattern)
            if keep_s * 1000 > hold_ms:
                light_keep.append(asyncio.create_task(keep_light(colour, level, pattern, keep_s, hold_ms)))
            return f"{colour} light kept for {keep_s:g} s"

        @server.tool()
        async def lamp_ring(
            pixels: list[str] | None = None,
            rgb: str | None = None,
            brightness: int = 100,
            for_ms: int = 10_000,
            fade_ms: int | None = None,
        ) -> dict:
            """Light the ring in your own colours for `for_ms` milliseconds (30,000 at most, 10,000 by
            default): `pixels`, one "#rrggbb" per pixel from
            pixel 0 around the ring (the lamp's count, `ring_pixels` in the answer), or `rgb`, one "#rrggbb"
            for the whole ring (or one of `lamp_light`'s names, such as "red", shown as that light at level 3);
            `brightness` 0 to 100; `fade_ms` how slowly the ring comes into the light
            (the lamp takes 1000 to 60000). A turn's face, the privacy marks and the person's own
            light stay over it; at night the lamp dims it."""
            if (pixels is None) == (rgb is None):
                raise ToolError("bad_request: give pixels or rgb, one of them")
            await end_light_keep()
            try:
                if pixels is not None:
                    await lamp.ring(pixels, for_ms=min(for_ms, 30_000), brightness=brightness, fade_ms=fade_ms)
                elif not rgb.startswith("#"):
                    await lamp.light(rgb, 3, min(for_ms, 30_000))  # a named colour, as a first guess
                else:
                    await lamp.light_rgb(rgb, for_ms=min(for_ms, 30_000), brightness=brightness, fade_ms=fade_ms)
            except LampError as error:
                raise refused(error) from error
            return {"lit_ms": min(for_ms, 30_000), "ring_pixels": lamp.ring_pixels}

    if allowed("speak"):

        @server.tool()
        async def lamp_say(text: str, rephrase: bool = False, wait: bool = False) -> str:
            """Say a line in the lamp's own voice, at most 900 bytes of UTF-8 (the voice's own cap;
            about 900 Latin letters, fewer in other scripts), exactly as written, once the person isn't
            talking; `rephrase` lets the lamp say it in its own words instead, which also waits until the
            lamp isn't talking with someone, as before. It isn't said while the lamp is private, or in
            quiet hours where this lamp has them set. Returns once the lamp has taken it; with `wait`,
            once it has been said ("said") or not ("dropped: why"), 120 s at most."""
            words("text", text)
            limits.take("say")
            ended: asyncio.Future = asyncio.get_running_loop().create_future()
            asked: int | None = None

            def note(id_: int) -> None:
                nonlocal asked
                asked = id_

            def heard(event: dict) -> None:
                if event.get("re") == asked and not ended.done():
                    ended.set_result(event)

            # The connection it's sent on: a wait ends `closed` when that one
            # ends, never on another connection's done (#5830's relink).
            gone = getattr(lamp, "gone", None)
            lamp.on("done", heard)
            try:
                fields = {"text": text, **({"rephrase": True} if rephrase else {})}
                try:
                    await lamp.request("say", on_id=note, **fields)
                except LampError as error:
                    raise refused(error) from error
                # Taken is not said: the voice says it once the person isn't
                # talking, or drops it (private, quiet hours, a stop).
                if not wait:
                    return "taken: the lamp says it once the person isn't talking"
                try:
                    done = await ended_on(ended, gone, MOST_WAIT_S)
                except asyncio.TimeoutError:
                    return f"taken; not said within {MOST_WAIT_S} s"
                if done.get("how") == "finished":
                    return "said"
                return f"{done.get('how')}" + (f": {done['why']}" if done.get("why") else "")
            finally:
                lamp.off("done", heard)

        @server.tool()
        async def lamp_sound(name: str) -> str:
            """Play a sound by its name (lowercase letters, digits, - and _): `hum`, the lamp's own
            short hum, or one of this computer's clips (lamp_upload_sound). Like `lamp_say`, once the
            person isn't talking, and not while the lamp is in quiet hours or private. A lamp that
            doesn't route sound yet says so, as the tool's error."""
            await act("sound", name=name)
            return f"{name} played"

        @server.tool()
        async def lamp_upload_sound(name: str, path: str) -> dict:
            """Keep a clip on the lamp as `name` (a lowercase letter, then lowercase letters, digits,
            _ or -; never `hum`), to play with lamp_sound: the WAV file at `path` on this computer,
            16-bit mono PCM at 24 kHz, up to 30 s, no sample past -12 dBFS and no 10 ms past -30 dBFS
            RMS. It replaces a clip of the same name. The lamp checks it and says why it refuses one.
            Each computer keeps up to 64 clips and 20 MB. Answers the clip: name, bytes, ms."""
            try:
                wav = Path(path).expanduser().read_bytes()
            except OSError as error:
                raise ToolError(f"bad_request: {path} can't be read: {error.strerror}") from error
            try:
                return await lamp.upload_sound(name, wav)
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_sounds() -> list:
            """This computer's clips on the lamp: each its name, bytes and ms."""
            try:
                return await lamp.sounds()
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_remove_sound(name: str) -> str:
            """Delete one of this computer's clips from the lamp."""
            try:
                await lamp.remove_sound(name)
            except LampError as error:
                raise refused(error) from error
            return f"{name} removed"

        @server.tool()
        async def lamp_end_turn() -> str:
            """End the conversation turn this computer started with `lamp_start_turn`, and the
            conversation grown from it; never one the person or another computer started."""
            ended = await act("turn.end")
            return f"turn ended (the one request {ended.get('started')} started)"

        @server.tool()
        async def lamp_volume(
            to: int | None = None, step: Literal["up", "down"] | None = None, mute: bool | None = None
        ) -> dict:
            """Set the lamp's speaker volume, the person's own (the same they set by voice or in the app):
            exactly one of `to` (0 to 100 of what the lamp allows), `step` ("up" or "down", the lamp's own
            step), or `mute` (true, or false to bring it back). Returns the level it left."""
            try:
                return await lamp.volume(to=to, step=step, mute=mute)
            except LampError as error:
                raise refused(error) from error

    if allowed("notes"):
        # This computer's own notes on the lamp (docs/control.md, "Notes"):
        # small, kept across restarts, only this computer's, gone with a revoke.

        @server.tool()
        async def lamp_notes_set(key: str, value: Any) -> dict:
            """Keep a note of this computer's own on the lamp under `key` (1 to 64 of letters, digits
            and . _ : -): `value` is any JSON, at most 16384 bytes serialized. It replaces a note of the
            same key and outlives this session and the lamp's restart; only this computer sees it, and
            the owner letting this computer go deletes it. Each computer keeps up to 256 keys and 256 KiB.
            Answers the key and the bytes the value took."""
            try:
                return await lamp.notes_set(key, value)
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_notes_get(key: str) -> dict:
            """One of this computer's own notes: `found` and, when it is, its `value`."""
            try:
                reply = await lamp.request("notes.get", key=key)
            except LampError as error:
                raise refused(error) from error
            return {"found": True, "value": reply["value"]} if reply.get("found") else {"found": False}

        @server.tool()
        async def lamp_notes_delete(key: str) -> dict:
            """Drop one of this computer's own notes: `deleted` says whether it was kept."""
            try:
                return {"deleted": await lamp.notes_delete(key)}
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_notes_list(prefix: str = "") -> dict:
            """This computer's own note keys that start with `prefix` (all when it is empty), sorted:
            `keys` (each key and the bytes of its value), `count` listed, `total` kept, `bytes` they
            take, and the most it may keep (`keys_max`, `bytes_max`)."""
            try:
                return await lamp.notes_list(prefix)
            except LampError as error:
                raise refused(error) from error

    if allowed("camera"):

        @server.tool()
        async def lamp_camera_snapshot() -> Image:
            """What the lamp's camera sees now: its newest picture, a JPEG about 320 across. Refused while
            the lamp is private or its camera is closed."""
            reply = await act("camera.snapshot")
            return Image(data=base64.b64decode(reply["jpeg"]), format="jpeg")

    if allowed("speaker"):
        # Needs the `speaker` grant (protocol.rs `Op::SpeakerStream` needs
        # Grant::Speaker), never pre-ticked: the owner ticks it at pairing.

        @server.tool()
        async def lamp_play_audio(wav_path: str) -> str:
            """Play the WAV file at `wav_path` on this computer through the lamp's speaker, in real time,
            and return when it has played: 16-bit mono PCM at 16 kHz or 24 kHz, at most 60 s. It is
            any sound, so it can sound like a person: the lamp shows its ring's mark while it plays,
            never plays while the lamp is private or muted, and stops the moment the lamp or the
            person speaks or a hand touches it (the tool's error says why). Only one stream plays on
            the lamp: this one replaces another computer's."""
            try:
                with wave.open(str(Path(wav_path).expanduser()), "rb") as clip:
                    rate, frames = clip.getframerate(), clip.getnframes()
                    kind = (clip.getnchannels(), clip.getsampwidth(), clip.getcomptype())
            except (OSError, EOFError, wave.Error) as error:
                raise ToolError(f"bad_request: {wav_path} is not a WAV that can be read: {error}") from error
            if kind != (1, 2, "NONE"):
                raise ToolError("bad_request: a WAV of 16-bit mono PCM is needed")
            if rate not in (16_000, 24_000):
                raise ToolError(f"bad_request: {rate} Hz; the speaker takes 16000 or 24000")
            if frames / rate > PLAY_AUDIO_MAX_S:
                raise ToolError(f"bad_request: {frames / rate:.0f} s; at most {PLAY_AUDIO_MAX_S} s a call")
            try:
                async with lamp.speaker_stream(rate) as out:
                    await out.play_wav(Path(wav_path).expanduser())
                    ended = out.ended
            except LampError as error:
                raise refused(error) from error
            if ended is not None:
                raise ToolError(f"refused: the lamp ended the sound: {ended}")
            return f"played {frames / rate:.1f} s"

    if allowed("skills"):

        @server.tool()
        async def lamp_skill_push(folder: str) -> dict:
            """Put a skill folder from this computer on the lamp, where it runs on its own after you go,
            never beyond this computer's other grants. The folder is checked first, as `lamp skill check`
            does, and nothing is sent if it fails. Says what the skill asks and whether it is on or waits
            for the owner's yes."""
            limits.take("skill.push")
            try:
                return await lamp.push_skill(folder)
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_skills() -> list[dict]:
            """The skills this computer has put on the lamp, and whether each is on."""
            return (await act("skill.list")).get("skills", [])

        @server.tool()
        async def lamp_skill_remove(name: str) -> str:
            """Take one of this computer's own skills off the lamp, by its name."""
            await act("skill.remove", name=name)
            return f"{name} removed"

        @server.tool()
        async def lamp_app_push(package: str) -> dict:
            """Put an app of this computer's own (its folder, with app.json, or its packed format 2 `.tar`,
            unsigned) on the lamp, where it runs as an app, replacing this computer's app of that name. The
            pairing is the owner's yes. It is checked first, as `lamp app check` does (4 MiB at most, no
            signature, no grant this computer lacks), and nothing is sent if it fails. Says the app installed and whether it started."""
            limits.take("app.push")
            try:
                return await lamp.push_app(package)
            except LampError as error:
                raise refused(error) from error

        @server.tool()
        async def lamp_apps() -> list[dict]:
            """The apps this computer has put on the lamp, and whether each is stopped."""
            return (await act("app.list")).get("apps", [])

        @server.tool()
        async def lamp_app_remove(name: str) -> str:
            """Take one of this computer's own apps off the lamp, by its name."""
            await act("app.remove", name=name)
            return f"{name} removed"

    # Turns and listening (docs/control.md): the person wins over each, and
    # nothing the lamp hears comes back here, only how a turn ended.
    if allowed("speak", "hear"):

        @server.tool()
        async def lamp_start_turn(prompt: str | None = None, wait: bool = False) -> str:
            """Open a conversation turn as a tap on the lamp's head does: it says `prompt` first (900
            bytes of UTF-8 at most, as `lamp_say`), then answers the person's next line as spoken to it.
            What the person says never comes back here, only how the turn ended. With `wait`, return when
            it ends (120 s at most). Not while private or the lamp talks with someone, or in quiet hours
            where this lamp has them set."""
            if prompt is not None:
                words("prompt", prompt)
            limits.take("turn.start")
            ended: asyncio.Future = asyncio.get_running_loop().create_future()
            asked: int | None = None

            def note(id_: int) -> None:
                nonlocal asked
                asked = id_

            def heard(event: dict) -> None:
                if event.get("re") == asked and not ended.done():
                    ended.set_result(event)

            gone = getattr(lamp, "gone", None)
            lamp.on("done", heard)
            try:
                try:
                    await lamp.request("turn.start", on_id=note, **({} if prompt is None else {"prompt": prompt}))
                except LampError as error:
                    raise refused(error) from error
                if not wait:
                    return "turn started: the lamp answers the person's next line"
                try:
                    done = await ended_on(ended, gone, MOST_WAIT_S)
                except asyncio.TimeoutError:
                    return "turn started; not ended yet"
                return f"turn {done.get('how')}" + (f": {done['why']}" if done.get("why") else "")
            finally:
                lamp.off("done", heard)

    # A task for the lamp's own agent (docs/control.md, "A task for the lamp's
    # agent"): the `agent` grant is the owner's yes, given in the app, never by
    # default.
    if allowed("agent"):

        @server.tool()
        async def lamp_agent_task(text: str) -> dict:
            """Start a task on the lamp's own agent (OpenClaw or Hermes, its default), in `text`'s words (1 to 2000
            characters). Returns `{"task": <number>, "engine": "openclaw" or "hermes"}` once it has started; its
            steps come as `task.progress` and its end as `task.done` (`lamp_wait_for`, `lamp_events`),
            for this computer alone; `task.done` carries `result`, the agent's last reply (untrusted),
            when one was seen. A real agent runs only on a lamp with LAMP_TASKS_COMPUTER_TASKS=on in
            lamp-tasks and OpenClaw or Hermes as its agent (on Hermes: `task.done` with its last words, no `task.progress` steps yet); the virtual lamp (`lamp-sim --tasks`) runs a stand-in
            brain that only shows the event shape ("stand-in brain on the virtual lamp: no real agent
            ran"). One task a minute and 20 a day."""
            answer = await act("agent.task", text=text)
            return {"task": answer.get("task"), "engine": answer.get("engine")}

    if allowed("hear"):

        @server.tool()
        async def lamp_set_listening(on: bool) -> str:
            """`false` mutes the lamp's listening for this computer until `true`, a hand on its head,
            or this server going; `lamp_stop` doesn't lift it. The person can always lift it."""
            mute = (await act("listen.set", on=on)).get("mute")
            return {
                "held": "muted: the lamp doesn't listen until lamp_set_listening(true) or a hand on its head",
                "lifted": "listening again",
                "nothing_held": "listening: no mute of this computer's was held",
            }.get(mute, f"mute {mute}")

    if allowed("body", "look"):

        @server.tool()
        async def lamp_follow_hand(seconds: float = 10) -> dict:
            """Turn the head after the hand the lamp sees, for up to `seconds` (a number of seconds, 60 at most), and say how it
            ended: the hand gone (none in view for 1 s), the time up, or the lamp taking its body back
            (someone touched or talked to it). Says how many times the lamp told where the hand was and where
            it last was, as shares of the picture: never a picture or whose hand. lamp_follow_stop, called
            meanwhile, ends it."""
            if follow_now:
                raise ToolError("busy: already following a hand; lamp_follow_stop ends it")
            # Held before the first await, so two calls at once can't both start one.
            follow_now.append(True)
            try:
                return await follow(seconds)
            finally:
                follow_now.clear()

        async def follow(seconds: float) -> dict:
            limits.take("look")
            seen: list[dict] = []
            gone: asyncio.Future = asyncio.get_running_loop().create_future()

            def hand(event: dict) -> None:
                if event.get("seen"):
                    seen.append(event)
                elif seen and not gone.done():
                    # Only a hand seen first, then gone, ends it: a follow
                    # started with no hand in view waits for one.
                    gone.set_result({"how": "finished", "why": "the hand is gone"})

            started = clock()
            following = lamp.follow_hand(why=why)
            try:
                await lamp.on("hand", hand)
                # A refused look, or a lamp that took it without following
                # (before #4183), lets go of its lease in the SDK.
                await following.start()
            except LampError as error:
                lamp.off("hand", hand)
                raise refused(error) from error
            # A stop that came while it started ends it now, not at its time.
            stopped = follow_now == [STOP_ASKED]
            follow_now[:] = [following]
            # Its lease is this server's while it follows (`lamp://lease`).
            leases[following.lease.id] = clock() + min(max(seconds, 0), MOST_FOLLOW_S)
            try:
                if stopped:
                    ended = {"how": "finished", "why": "stopped"}
                else:
                    ending = asyncio.ensure_future(following.wait())
                    done, _ = await asyncio.wait(
                        {ending, gone}, timeout=min(max(seconds, 0), MOST_FOLLOW_S), return_when=asyncio.FIRST_COMPLETED
                    )
                    ending.cancel()
                    ended = next(iter(done)).result() if done else {"how": "finished", "why": "time up"}
            finally:
                lamp.off("hand", hand)
                leases.pop(following.lease.id, None)
                await following.stop()
            last = seen[-1] if seen else None
            return {
                "how": ended.get("how"),
                "why": ended.get("why"),
                "seconds": round(clock() - started, 1),
                "hands_seen": len(seen),
                "last": {k: last[k] for k in ("x", "y", "size", "open")} if last else None,
            }

        @server.tool()
        async def lamp_follow_stop() -> str:
            """Stop following the hand (lamp_follow_hand then says it ended), and let go of the body."""
            return "stopped following" if await end_follow() else "not following"

    async def end_follow() -> bool:
        """End the follow running now, if any: its lease is let go of, and the lamp then stops following.
        One still starting ends as soon as it has started."""
        if follow_now in ([True], [STOP_ASKED]):
            follow_now[:] = [STOP_ASKED]
            return True
        running = list(follow_now)
        for following in running:
            await following.stop()
        return bool(running)

    @server.tool()
    async def lamp_stop() -> str:
        """Stop everything this computer asked of the lamp, now, and let go of the body."""
        await end_follow()
        await end_light_keep()
        await act("stop")
        for lease in held():
            leases.pop(lease, None)
            try:
                await lamp.request("lease.release", lease=lease)
            except LampError:
                pass
        return "stopped"

    for state in states:

        def reader(state: str = state):
            async def read() -> dict:
                try:
                    reply = await lamp.get(state)
                except LampError as error:
                    raise refused(error) from error
                return {k: v for k, v in reply.items() if k not in ("re", "ok")}

            return read

        server.resource(f"lamp://state/{state}", name=state, mime_type="application/json")(reader())

    @server.resource("lamp://events/recent", mime_type="application/json")
    def recent_events() -> list[dict]:
        """The last events `lamp_wait_for` heard, newest last: never transcripts."""
        return list(recent)

    @server.resource("lamp://lease", mime_type="application/json")
    def held_leases() -> list[str]:
        """The leases this server holds now."""
        return held()

    # The events stream: every event the grants let this computer hear but
    # `phrase.heard` (which needs its own phrases, `lamp_wait_for`), each with
    # a running `seq`. It starts at the first `lamp_events` or subscription
    # and runs while the server does. A client subscribed to `lamp://events`,
    # or to the state an event changes, gets `notifications/resources/updated`
    # for it. Any event the lamp adds to the schema (a camera's or a
    # microphone's, metrics) joins it with its grant in EVENT_NEEDS.
    streamed = [
        event for event in schema.events() if event != "phrase.heard" and allowed(*filter(None, [EVENT_NEEDS.get(event)]))
    ]
    stream: collections.deque = collections.deque(maxlen=STREAM_EVENTS)
    seq = [0]
    arrived = [asyncio.Event()]
    streaming: list[bool] = []
    subscribers: dict[str, set] = collections.defaultdict(set)

    def heard_any(event: dict) -> None:
        seq[0] += 1
        stream.append({"seq": seq[0], **event})
        arrived[0].set()
        arrived[0] = asyncio.Event()
        uris = ["lamp://events"]
        if event.get("ev") in STATE_OF_EVENT:
            uris.append(f"lamp://state/{STATE_OF_EVENT[event['ev']]}")
        for uri in uris:
            for session in list(subscribers.get(uri, ())):
                asyncio.ensure_future(session.send_resource_updated(AnyUrl(uri)))

    async def start_stream() -> None:
        if streaming:
            return
        streaming.append(True)
        for event in streamed:
            try:
                await lamp.on(event, heard_any)
            except LampError as error:
                # The lamp away (`closed`, a restart): kept, so it is made
                # again on the next connection (Second's P2 on #5830). An
                # event the lamp doesn't say yet is left out, not fatal.
                if error.code != "closed":
                    lamp.off(event, heard_any)

    @server.resource("lamp://events", mime_type="application/json")
    async def events_stream() -> dict:
        """The events heard since the stream started, newest last, each with its `seq`, and
        `latest`, the newest `seq`. Subscribe to it to be told of each new one."""
        await start_stream()
        return {"events": list(stream), "latest": seq[0]}

    @server.tool()
    async def lamp_events(since: int = 0, wait_s: float = 0) -> dict:
        """The events the lamp said after `since` (a `seq`; 0 for all kept), newest last, and `latest`.
        With `wait_s` (seconds, 120 at most), waits that long for one if none is there yet. Every event the
        grants let this computer hear, but phrases (`lamp_wait_for` takes those): presence, hands,
        touch, the button, the lamp's state, sounds."""
        await start_stream()
        if seq[0] <= since and wait_s > 0:
            waiting = arrived[0]
            try:
                await asyncio.wait_for(waiting.wait(), min(wait_s, MOST_WAIT_S))
            except asyncio.TimeoutError:
                pass
        return {"events": [event for event in stream if event["seq"] > since], "latest": seq[0]}

    low = server._mcp_server

    @low.subscribe_resource()
    async def subscribe(uri) -> None:
        subscribers[str(uri)].add(low.request_context.session)
        await start_stream()

    @low.unsubscribe_resource()
    async def unsubscribe(uri) -> None:
        subscribers[str(uri)].discard(low.request_context.session)

    # The mcp library says `subscribe: false` even with a handler; this
    # server takes subscriptions, so it says so.
    capabilities = low.get_capabilities

    def with_subscribe(*args: Any, **kwargs: Any):
        said = capabilities(*args, **kwargs)
        if said.resources is not None:
            said.resources.subscribe = True
        return said

    low.get_capabilities = with_subscribe  # type: ignore[method-assign]

    return server


async def serve(lamp_id: str | None, client: str | None) -> None:
    # Connected again by itself after the lamp restarts (every update), so an
    # agent's tools keep working for as long as lamp-mcp runs (`relink.py`).
    lamp = await Relink.connect(lamp_id)
    try:
        await build(lamp, client=client).run_stdio_async()  # type: ignore[arg-type]
    finally:
        await lamp.close()


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="lamp-mcp", description="One paired lampOS lamp as MCP tools.")
    parser.add_argument("--lamp", help="the lamp's id, when this computer is paired with more than one")
    parser.add_argument("--client", help="how this computer is named in the lamp's leases and journal")
    parser.add_argument(
        "--home",
        metavar="PATH",
        help="the folder `lamp pair` kept this computer's pairing in (LAMPOS_HOME). An MCP client often starts "
        "lamp-mcp without your environment, so give it here",
    )
    parser.add_argument(
        "--verbose",
        action="store_true",
        help="every frame to and from the lamp on stderr, secrets redacted (LAMPOS_LOG=debug)",
    )
    args = parser.parse_args(argv)
    if args.home:
        # Set before anything reads the keyring (the SDK reads it at each use).
        os.environ["LAMPOS_HOME"] = args.home
    if args.verbose:
        # The SDK reads it at each frame; stderr, since stdout is the MCP stream.
        os.environ["LAMPOS_LOG"] = "debug"
    try:
        asyncio.run(serve(args.lamp, args.client))
    except NotPaired as error:
        # An MCP client strips the environment, so LAMPOS_HOME is often lost and the pairing not found, and the
        # client shows only "Connection closed": one clear line on stderr (stdout is the MCP stream), exit code 2.
        print(
            f"lamp-mcp: {error.code}: {error}; looked in {keys.home()}: if the pairing is elsewhere, give "
            "--home PATH (or set LAMPOS_HOME) in the MCP client's config",
            file=sys.stderr,
            flush=True,
        )
        raise SystemExit(2) from None
    except LampError as error:
        # Said on stderr: stdout is the MCP stream.
        raise SystemExit(f"lamp-mcp: {error}") from None


if __name__ == "__main__":
    main()
