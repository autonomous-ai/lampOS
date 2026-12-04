"""lamp-mcp against the SDK's fake lamp, through an MCP client session in
memory: what each tool sends, the grants, the leases, the waits and the
refusals. No lamp needed, and nothing here stands in for a lamp check."""

from __future__ import annotations

import asyncio
import base64
import contextlib
import json
from contextlib import asynccontextmanager
from pathlib import Path

import pytest
from lampos import Keyring, Lamp, LampError, schema
from lampos.testing import FAKE_JPEG, FakeLamp
from mcp.shared.memory import create_connected_server_and_client_session
from pydantic import AnyUrl

from lamp_mcp.server import Limits, build, gestures

ALL = {
    "lamp_state", "lamp_wait_for", "lamp_express", "lamp_gesture", "lamp_look", "lamp_move", "lamp_move_poses", "lamp_play", "lamp_joints",
    "lamp_light", "lamp_ring", "lamp_say", "lamp_volume", "lamp_sound", "lamp_upload_sound", "lamp_sounds", "lamp_remove_sound",
    "lamp_end_turn",
    "lamp_events", "lamp_stop",
}
# The schema's ops a tool doesn't send itself: pairing and hello are the
# SDK's, before any tool; leases go with each body tool; the camera's stream
# is for a program, not a tool (`lamp_camera_snapshot` gives one picture), and
# so is the microphone's. A linked service's read and write are a skill
# run's alone, on lamp-control's run socket with its one-run token (#6432):
# a paired computer is refused them, so no tool sends them.
# The speaker's is sent by `lamp_play_audio`, through the SDK.
NOT_A_TOOL = {
    "pair", "hello", "lease.take", "lease.renew", "lease.release", "camera.stream", "microphone.stream",
    "service.read", "service.write",
    # A pose is of a JPEG of the computer's own: an agent's turn has none to send.
    "pose",
}
# Offered only with both body and look.
FOLLOW = {"lamp_follow_hand", "lamp_follow_stop"}
# Offered only with hear (starting a turn with speak too).
TURN = {"lamp_start_turn", "lamp_set_listening"}
NOTES = {"lamp_notes_set", "lamp_notes_get", "lamp_notes_delete", "lamp_notes_list"}
# Offered only with agent, which the owner gives in the app and never by default.
AGENT = {"lamp_agent_task"}


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


@asynccontextmanager
async def connected(
    folder: Path, grants=("body", "light", "speak"), auto_done=True, clock=None, message_handler=None, **fake_options
):
    """A fake lamp, this computer paired with it, and an MCP session on the
    server built for it."""
    async with FakeLamp(grants=tuple(grants), auto_done=auto_done, **fake_options) as fake:
        ring = Keyring(folder)
        await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
        async with await Lamp.connect(keyring=ring) as lamp:
            server = build(lamp, client="test laptop", **({"clock": clock} if clock else {}))
            async with create_connected_server_and_client_session(server._mcp_server, message_handler=message_handler) as session:
                yield fake, lamp, session


def text(result) -> str:
    return "".join(getattr(part, "text", "") for part in result.content)


async def until(check, *, within=5.0):
    """Until `check()` holds, polling the fake lamp's record."""
    deadline = asyncio.get_running_loop().time() + within
    while not check():
        assert asyncio.get_running_loop().time() < deadline, "the fake lamp never got it"
        await asyncio.sleep(0.01)


def test_tools_are_listed_by_the_lamps_grants(tmp_path):
    async def go():
        async with connected(tmp_path) as (_, _, session):
            assert {tool.name for tool in (await session.list_tools()).tools} == ALL
        async with connected(tmp_path / "light", grants=("light",)) as (_, _, session):
            assert {tool.name for tool in (await session.list_tools()).tools} == {
                "lamp_state",
                "lamp_wait_for",
                "lamp_light",
                "lamp_ring",
                "lamp_events",
                "lamp_stop",
            }

    run(go())


def test_the_gestures_offered_are_the_lamps_less_idle_and_scanning(tmp_path):
    assert set(gestures()) == set(schema.gestures()) - {"idle", "scanning"}

    async def go():
        async with connected(tmp_path) as (_, _, session):
            tool = next(t for t in (await session.list_tools()).tools if t.name == "lamp_gesture")
            offered = json.dumps(tool.inputSchema)
            assert all(f'"{name}"' in offered for name in gestures())
            assert '"idle"' not in offered and '"scanning"' not in offered

    run(go())


def test_each_tool_sends_its_one_op(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "light", "speak", "look")) as (fake, _, session):
            assert not (await session.call_tool("lamp_gesture", {"name": "nod"})).isError
            assert not (await session.call_tool("lamp_light", {"colour": "warm", "level": 2, "for_ms": 90_000})).isError
            assert not (await session.call_tool("lamp_say", {"text": "Build passed."})).isError
            assert not (await session.call_tool("lamp_express", {"feeling": "glad"})).isError
            assert fake.asked("gesture") == [{"name": "nod"}]
            # 30 s at most, whatever was asked.
            assert fake.asked("light") == [{"colour": "warm", "level": 2, "for_ms": 30_000}]
            assert fake.asked("say") == [{"text": "Build passed."}]
            assert not (await session.call_tool("lamp_say", {"text": "Hi.", "rephrase": True})).isError
            assert fake.asked("say")[-1] == {"text": "Hi.", "rephrase": True}
            assert fake.asked("express") == [{"feeling": "glad", "strength": 0.5}]
            state = await session.call_tool("lamp_state", {"which": ["presence"]})
            assert json.loads(text(state)) == {"presence": {"count": 0, "near": 0.0, "facing": False}}

    run(go())


def test_every_op_of_the_schema_is_sent_by_a_tool(tmp_path):
    """A new op in the schema fails here until a tool sends it (or it's
    named in NOT_A_TOOL), so an agent can do all a computer can."""
    import inspect

    import lamp_mcp.server as module

    source = inspect.getsource(module)
    # Sent through the SDK's own calls rather than by name.
    through = {
        "get": "lamp.get(",
        "subscribe": "lamp.on(",
        "unsubscribe": "lamp.off(",
        "sound.upload": "lamp.upload_sound(",
        "sound.list": "lamp.sounds(",
        "sound.remove": "lamp.remove_sound(",
        "notes.set": "lamp.notes_set(",
        "notes.delete": "lamp.notes_delete(",
        "notes.list": "lamp.notes_list(",
        "speaker.stream": "lamp.speaker_stream(",
    }
    sent = set()
    for op in schema.ops():
        if op in NOT_A_TOOL:
            continue
        if f'"{op}"' in source or (op in through and through[op] in source):
            sent.add(op)
    assert sent == set(schema.ops()) - NOT_A_TOOL, set(schema.ops()) - NOT_A_TOOL - sent


def test_play_joints_and_sound_each_send_their_op(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "speak", "skills", "light")) as (fake, _, session):
            # A move recorded in a pushed skill (`moves/wave.json`), played by name.
            skill = tmp_path / "desk-wave"
            (skill / "moves").mkdir(parents=True)
            (skill / "SKILL.md").write_text("---\nname: desk-wave\ndescription: A test skill.\n---\n")
            (skill / "skill.toml").write_text('version = "0.1.0"\n[permissions]\nlight = true\n')
            frames = [[0, 0, count, 0, 0] for count in (0, 50, 100, 50, 0, 50, 100, 50, 0)]
            (skill / "moves" / "wave.json").write_text(json.dumps({"name": "wave", "step_ms": 1000, "frames": frames}))
            pushed = await session.call_tool("lamp_skill_push", {"folder": str(skill)})
            assert not pushed.isError, text(pushed)
            assert not (await session.call_tool("lamp_play", {"name": "wave"})).isError
            assert fake.asked("play") == [{"name": "wave"}]
            assert not (await session.call_tool("lamp_play", {"name": "wave", "skill": "desk-wave"})).isError
            assert fake.asked("play")[-1] == {"name": "wave", "skill": "desk-wave"}
            # The door takes yaw and pitch today; roll, shoulder and elbow wait
            # for the body's goal stream (parts.rs), in its words.
            elbow = await session.call_tool("lamp_joints", {"within_ms": 800, "pitch": 10, "elbow": -5})
            assert elbow.isError and "waits for the body's goal stream for roll, shoulder and elbow" in text(elbow), text(elbow)
            joints = await session.call_tool("lamp_joints", {"within_ms": 800, "pitch": 10, "yaw": -5})
            assert not joints.isError, text(joints)
            [asked] = fake.asked("joints")
            # Under a body lease of its own, named in the request.
            assert asked["targets"] == {"pitch": 10, "yaw": -5} and asked["within_ms"] == 800
            assert asked["lease"].startswith("l_")
            none = await session.call_tool("lamp_joints", {"within_ms": 800})
            assert none.isError and "needs at least one of" in text(none)
            assert not (await session.call_tool("lamp_sound", {"name": "hum"})).isError
            assert fake.asked("sound") == [{"name": "hum"}]

    run(go())


def test_body_tools_in_a_row_reuse_the_held_lease_rather_than_be_refused_busy(tmp_path):
    """A move handed to the body leaves its lease to lapse; the next body tool
    renews and uses it, since the lamp refuses a second take even from its
    own holder. On a lamp from before #4209 (no `motion_done`)."""

    async def go():
        async with connected(tmp_path, auto_done=False, motion_done=False) as (fake, _, session):
            plain = fake._ok

            async def handed(ws, id_, **fields):
                if any(r["id"] == id_ and r["op"] in ("move", "play") for r in fake.requests):
                    fields["to"] = "body"
                await plain(ws, id_, **fields)

            fake._ok = handed
            frames = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]  # 1.5 s
            for _ in range(2):
                moved = await session.call_tool("lamp_move", {"step_ms": 500, "frames": frames})
                assert not moved.isError, text(moved)
            played = await session.call_tool("lamp_look", {"at": "ahead"})
            assert not played.isError, text(played)
            assert len(fake.asked("lease.take")) == 1 and len(fake.asked("lease.renew")) == 2

    run(go())


def test_lamp_say_returns_when_taken_and_with_wait_once_said(tmp_path):
    """`lamp_say` never says "said" before the lamp has said it: without
    `wait` it returns at once as taken; with `wait`, at the say's `done`:
    "said" when it finished, else how and why."""

    async def go():
        async with connected(tmp_path, auto_done=False) as (fake, _, session):
            taken = await session.call_tool("lamp_say", {"text": "Build passed."})
            assert text(taken).startswith("taken"), text(taken)
            call = asyncio.create_task(session.call_tool("lamp_say", {"text": "Done.", "wait": True}))
            while len(fake.asked("say")) < 2:
                await asyncio.sleep(0.01)
            await asyncio.sleep(0.2)
            assert not call.done(), "a wait that ended before the say's done"
            await fake.done([r["id"] for r in fake.requests if r["op"] == "say"][-1])
            assert text(await call) == "said"
            call = asyncio.create_task(session.call_tool("lamp_say", {"text": "Later.", "wait": True}))
            while len(fake.asked("say")) < 3:
                await asyncio.sleep(0.01)
            await fake.done([r["id"] for r in fake.requests if r["op"] == "say"][-1], "dropped", "dropped: the lamp is private")
            assert text(await call) == "dropped: dropped: the lamp is private"

    run(go())


def test_a_motion_tool_returns_at_the_motions_done_where_the_lamp_says_motion_done(tmp_path):
    """#4209: a lamp that tells a motion's end (`motion_done`) has
    `lamp_gesture` and `lamp_move` return once it ended, saying how, so an
    agent's next motion doesn't cut it short and a drop reaches it."""

    async def go():
        async with connected(tmp_path, auto_done=False) as (fake, _, session):
            frames = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]
            call = asyncio.create_task(session.call_tool("lamp_gesture", {"name": "nod"}))
            while not fake.asked("gesture"):
                await asyncio.sleep(0.01)
            await asyncio.sleep(0.2)
            assert not call.done(), "the gesture's tool ended before its done"
            await fake.done(next(r["id"] for r in fake.requests if r["op"] == "gesture"))
            assert text(await call) == "nod finished"
            call = asyncio.create_task(session.call_tool("lamp_move", {"step_ms": 500, "frames": frames}))
            while not fake.asked("move"):
                await asyncio.sleep(0.01)
            asked = next(r["id"] for r in fake.requests if r["op"] == "move")
            await fake.done(asked, "dropped", "dropped: the person is using the lamp")
            result = await call
            assert not result.isError
            assert text(result) == "move dropped: dropped: the person is using the lamp"

    run(go())


def test_a_done_that_comes_before_its_answer_is_read_still_ends_the_tool(tmp_path):
    async def go():
        # The fake says `done` right after its answer.
        async with connected(tmp_path, grants=("body",)) as (fake, _, session):
            started = asyncio.get_running_loop().time()
            played = await session.call_tool("lamp_look", {"at": "ahead"})
            assert not played.isError and "finished" in text(played), text(played)
            assert asyncio.get_running_loop().time() - started < 5
            assert fake.asked("lease.release") and not fake.leases

    run(go())


def test_a_lamp_that_doesnt_route_them_says_so_as_the_tools_error(tmp_path):
    from lampos.testing import LAMP_CONTROL_REFUSES

    async def go():
        async with connected(
            tmp_path, grants=("body", "speak"), refuses=LAMP_CONTROL_REFUSES
        ) as (fake, _, session):
            for tool, arguments in (("lamp_play", {"name": "wave"}), ("lamp_joints", {"pitch": 0, "roll": 1})):
                result = await session.call_tool(tool, arguments)
                assert result.isError and "refused: not routed yet" in text(result), (tool, text(result))
            # Yaw and pitch alone go, as on a stable lamp.
            assert not (await session.call_tool("lamp_joints", {"yaw": 0, "pitch": 1})).isError
            # The hum is routed, as lamp-control's `sound` is (#4228).
            assert not (await session.call_tool("lamp_sound", {"name": "hum"})).isError
            assert fake.asked("sound") == [{"name": "hum"}]

    run(go())


def test_lamp_events_gives_what_the_lamp_said_since_a_seq_and_waits_for_one(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            first = json.loads(text(await session.call_tool("lamp_events", {})))
            assert first == {"events": [], "latest": 0}
            await until(lambda: "person.arrived" in {e for s in fake.subscribed.values() for e in s})
            await fake.emit("person.arrived", count=1, near=0.3)
            await fake.emit("touch", kind="tap")
            await until(lambda: True)
            said = json.loads(text(await session.call_tool("lamp_events", {"since": 0, "wait_s": 5})))
            while said["latest"] < 2:
                said = json.loads(text(await session.call_tool("lamp_events", {"since": 0, "wait_s": 5})))
            assert [(e["seq"], e["ev"]) for e in said["events"]] == [(1, "person.arrived"), (2, "touch")]
            # Only what came after `since`, and a wait that ends at the next one.
            waiting = asyncio.create_task(session.call_tool("lamp_events", {"since": 2, "wait_s": 10}))
            await asyncio.sleep(0.2)
            assert not waiting.done()
            await fake.emit("person.left", count=0)
            later = json.loads(text(await waiting))
            assert [(e["seq"], e["ev"], e["count"]) for e in later["events"]] == [(3, "person.left", 0)]
            # Nothing new: an empty list at once without wait_s.
            assert json.loads(text(await session.call_tool("lamp_events", {"since": 3})))["events"] == []

    run(go())


async def restart(fake: FakeLamp) -> None:
    """The lamp restarts, as on every update: each connection closes."""
    for ws in list(fake._connections):
        await ws.close(1012, "the lamp restarts")


def test_lamp_mcp_connects_again_after_the_lamp_restarts(tmp_path):
    """Every update restarts the lamp and closes the connection: lamp-mcp
    connects again by itself, makes its subscriptions again, and its tools
    work as before."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("look", "light")) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.05, 0.1))
            try:
                server = build(lamp, client="test laptop")
                async with create_connected_server_and_client_session(server._mcp_server) as session:
                    await session.call_tool("lamp_events", {})
                    await until(lambda: len(fake.asked("subscribe")) >= 1)
                    await fake.emit("person.arrived", count=1, near=0.3)
                    said = json.loads(text(await session.call_tool("lamp_events", {"since": 0, "wait_s": 5})))
                    assert [e["ev"] for e in said["events"]] == ["person.arrived"]

                    subscribed = len(fake.asked("subscribe"))
                    await restart(fake)
                    await until(lambda: lamp.connections == 2 and len(fake.asked("subscribe")) > subscribed)
                    await fake.emit("person.arrived", count=2, near=0.3)
                    said = json.loads(text(await session.call_tool("lamp_events", {"since": 1, "wait_s": 5})))
                    assert [(e["ev"], e["count"]) for e in said["events"]] == [("person.arrived", 2)]
                    result = await session.call_tool("lamp_light", {"colour": "blue", "level": 2})
                    assert not result.isError, text(result)
                    assert fake.asked("light")[-1]["colour"] == "blue"
            finally:
                await lamp.close()

    run(go())


def test_the_first_lamp_events_while_the_lamp_is_away_still_streams_after_it_is_back(tmp_path):
    """Second's first P2 on #5830: `lamp_events` asked first while the lamp is
    restarting keeps its subscriptions, so they are made again once it's back."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("look", "light")) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.5,))
            try:
                server = build(lamp, client="test laptop")
                async with create_connected_server_and_client_session(server._mcp_server) as session:
                    await restart(fake)
                    away = json.loads(text(await session.call_tool("lamp_events", {})))
                    assert away["events"] == []
                    await until(lambda: lamp.connections == 2 and fake.asked("subscribe"))
                    await fake.emit("person.arrived", count=1, near=0.3)
                    said = json.loads(text(await session.call_tool("lamp_events", {"since": 0, "wait_s": 5})))
                    assert [e["ev"] for e in said["events"]] == ["person.arrived"]
            finally:
                await lamp.close()

    run(go())


def test_a_wait_that_ends_during_the_replay_is_not_made_again():
    """Second's second P2 on #5830: while one subscription is being made again,
    a wait that ends takes its own off, and the replay doesn't bring it back."""
    from lamp_mcp.relink import Relink

    class Old:
        def __init__(self):
            self.closed = asyncio.Event()

        def on(self, event, handler, *, phrases=None):
            return asyncio.sleep(0)

        def off(self, event, handler):
            pass

        async def wait_closed(self):
            await self.closed.wait()

        async def close(self):
            pass

    class New(Old):
        def __init__(self):
            super().__init__()
            self.gate = asyncio.Event()
            self.handlers = []

        async def _on(self, event, handler, phrases):
            self.handlers.append((event, handler))
            if event == "touch":
                await self.gate.wait()

        def on(self, event, handler, *, phrases=None):
            return self._on(event, handler, phrases)

        def off(self, event, handler):
            # As the SDK's: quiet for a handler it doesn't have.
            if (event, handler) in self.handlers:
                self.handlers.remove((event, handler))

    async def go():
        old, new = Old(), New()

        async def again():
            return new

        lamp = Relink(again, old, pauses=(0.01,))
        touch = lambda event: None  # noqa: E731
        phrase = lambda event: None  # noqa: E731
        await lamp.on("touch", touch)
        await lamp.on("phrase.heard", phrase, phrases=["good night lamp"])
        old.closed.set()
        await until(lambda: new.handlers)
        # The phrase wait ends while touch is still being made again.
        lamp.off("phrase.heard", phrase)
        new.gate.set()
        await until(lambda: lamp.connections == 2)
        await asyncio.sleep(0.05)
        assert new.handlers == [("touch", touch)]
        await lamp.close()

    run(go())


def test_a_wait_begun_before_a_restart_never_takes_a_done_from_the_new_connection(tmp_path):
    """Second's P2 on #5830: request numbers start over on a new connection,
    so a `done` handler is never made again there. A turn wait begun before
    the restart ends `closed` with its connection; the new connection's
    request 1 finishing doesn't end it as "turn finished"."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("speak", "hear"), auto_done=False) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.05,))
            try:
                server = build(lamp, client="test laptop")
                async with create_connected_server_and_client_session(server._mcp_server) as session:
                    turn = asyncio.create_task(session.call_tool("lamp_start_turn", {"prompt": "First line.", "wait": True}))
                    await until(lambda: fake.asked("turn.start"))
                    await restart(fake)
                    ended = await asyncio.wait_for(turn, 5)
                    assert ended.isError and "closed" in text(ended), text(ended)
                    await until(lambda: lamp.connections == 2)
                    said = await session.call_tool("lamp_say", {"text": "Second line."})
                    assert not said.isError, text(said)
                    first = [r for r in fake.received if r.get("op") == "say"][-1]["id"]
                    await fake.done(first)
                    await asyncio.sleep(0.1)
                    assert not lamp._held or all(event not in ("done", "lease") for event, _, _ in lamp._held)
            finally:
                await lamp.close()

    run(go())


def test_a_move_wait_begun_before_a_restart_ends_closed_and_never_takes_a_new_done(tmp_path):
    """Second's HOLD on #5835: a `lamp_move` waiting for its motion's `done`
    (lease request 1, move request 2) ends `closed` when its connection
    ends; the new connection's request 2 (a say) finishing never makes it
    say "move finished"."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("body", "speak"), auto_done=False) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.05,))
            try:
                server = build(lamp, client="test laptop")
                async with create_connected_server_and_client_session(server._mcp_server) as session:
                    frames = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]
                    move = asyncio.create_task(session.call_tool("lamp_move", {"step_ms": 500, "frames": frames}))
                    await until(lambda: fake.asked("move"))
                    old = [r for r in fake.received if r.get("op") == "move"][-1]["id"]
                    await restart(fake)
                    ended = await asyncio.wait_for(move, 5)
                    assert ended.isError and "closed" in text(ended), text(ended)
                    await until(lambda: lamp.connections == 2)
                    for line in ("One.", "Two."):
                        said = await session.call_tool("lamp_say", {"text": line})
                        assert text(said).startswith("taken"), text(said)
                    new = [r for r in fake.received if r.get("op") == "say"][-1]["id"]
                    # The collision Second forced: the new say has the old move's number.
                    assert new == old, (new, old)
                    await fake.done(new)
                    await asyncio.sleep(0.1)
                    assert not lamp._held or all(event not in ("done", "lease") for event, _, _ in lamp._held)
            finally:
                await lamp.close()

    run(go())


def test_a_say_wait_begun_before_a_restart_ends_closed_and_never_takes_a_new_done(tmp_path):
    """Second's train #5852 case for #5849: `lamp_say(wait=True)` asked on one
    connection ends `closed` when that connection ends; the new connection's
    request 1 (another line) finishing never makes it say "said"."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("speak", "hear"), auto_done=False) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.05,))
            try:
                server = build(lamp, client="test laptop")
                async with create_connected_server_and_client_session(server._mcp_server) as session:
                    first = asyncio.create_task(session.call_tool("lamp_say", {"text": "First line.", "wait": True}))
                    await until(lambda: fake.asked("say"))
                    await restart(fake)
                    ended = await asyncio.wait_for(first, 5)
                    assert ended.isError and "closed" in text(ended), text(ended)
                    await until(lambda: lamp.connections == 2)
                    second = await session.call_tool("lamp_say", {"text": "Second line."})
                    assert text(second).startswith("taken"), text(second)
                    asked = [r for r in fake.received if r.get("op") == "say"][-1]["id"]
                    await fake.done(asked)
                    await asyncio.sleep(0.1)
            finally:
                await lamp.close()

    run(go())


def test_lamp_mcp_stops_connecting_again_once_its_computer_is_unpaired(tmp_path):
    """A hello the lamp refuses can't mend by connecting again: lamp-mcp says
    so once and stops trying, and its tools answer `closed`."""
    from lamp_mcp.relink import Relink

    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            lamp = await Relink.connect(keyring=ring, pauses=(0.05,))
            try:
                fake.clients.clear()  # the owner removed this computer
                await restart(fake)
                await until(lambda: lamp.gave_up is not None)
                assert lamp.gave_up.code == "unpaired"
                with pytest.raises(LampError) as closed:
                    await lamp.light("blue", 2, 1000)
                assert closed.value.code == "closed"
            finally:
                await lamp.close()

    run(go())


def test_lamp_events_never_hears_what_the_grants_dont_allow(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body",)) as (fake, _, session):
            await session.call_tool("lamp_events", {})
            await until(lambda: any(fake.subscribed.values()))
            heard = {e for s in fake.subscribed.values() for e in s}
            assert "touch" in heard and "button" in heard
            assert not heard & {"person.arrived", "hand", "name.heard", "sound.heard", "phrase.heard"}

    run(go())


def test_the_three_events_lamp_control_gives_a_grant_are_asked_for_only_with_it(tmp_path):
    """`EVENT_NEEDS` lacked `body.state` (body), `volume.changed` (speak) and `lamp.said` (speech) while lamp-control's
    `EventKind::needs` has them, so the server asked for all three whatever the pairing held, and `lamp_wait_for` let them
    through to the lamp (the GUIDE audit, 13 Nov)."""
    three = {"body.state", "volume.changed", "lamp.said"}

    async def go():
        async with connected(tmp_path, grants=("light",)) as (fake, _, session):
            await session.call_tool("lamp_events", {})
            await until(lambda: any(fake.subscribed.values()))
            heard = {e for s in fake.subscribed.values() for e in s}
            assert "touch" in heard and not heard & three, heard & three
            for event in sorted(three):
                refused = await session.call_tool("lamp_wait_for", {"events": [event], "timeout_s": 1})
                assert refused.isError and "no_grant" in text(refused), (event, text(refused))
            assert not any(r["op"] == "subscribe" and set(r["events"]) & three for r in fake.requests)
        async with connected(tmp_path / "all", grants=("body", "speak", "speech")) as (fake, _, session):
            await session.call_tool("lamp_events", {})
            await until(lambda: three <= {e for s in fake.subscribed.values() for e in s})
        # One grant of the three gives that event and no other.
        async with connected(tmp_path / "speak", grants=("speak",)) as (fake, _, session):
            await session.call_tool("lamp_events", {})
            await until(lambda: any(fake.subscribed.values()))
            heard = {e for s in fake.subscribed.values() for e in s}
            assert "volume.changed" in heard and not heard & {"body.state", "lamp.said"}, heard

    run(go())


def test_a_client_subscribed_to_the_events_is_told_of_each(tmp_path):
    from mcp import types

    told: list[str] = []

    async def notified(message) -> None:
        if isinstance(message, types.ServerNotification) and isinstance(message.root, types.ResourceUpdatedNotification):
            told.append(str(message.root.params.uri))

    async def go():
        async with connected(tmp_path, grants=("body", "look"), message_handler=notified) as (fake, _, session):
            assert session.get_server_capabilities().resources.subscribe is True
            await session.subscribe_resource(AnyUrl("lamp://events"))
            await session.subscribe_resource(AnyUrl("lamp://state/presence"))
            await until(lambda: "person.arrived" in {e for s in fake.subscribed.values() for e in s})
            await fake.emit("person.arrived", count=1, near=0.3)
            await until(lambda: "lamp://state/presence" in told and "lamp://events" in told)
            await fake.emit("touch", kind="tap")
            await until(lambda: told.count("lamp://events") == 2)
            # A touch changes no state.
            assert told.count("lamp://state/presence") == 1
            stream = json.loads((await session.read_resource(AnyUrl("lamp://events"))).contents[0].text)
            assert [e["ev"] for e in stream["events"]] == ["person.arrived", "touch"] and stream["latest"] == 2
            await session.unsubscribe_resource(AnyUrl("lamp://events"))
            await fake.emit("touch", kind="pet")
            await until(lambda: True)
            await asyncio.sleep(0.2)
            assert told.count("lamp://events") == 2

    run(go())


def test_a_look_takes_its_own_lease_and_lets_go_at_done(tmp_path):
    async def go():
        # The test sends the look's `done` itself.
        async with connected(tmp_path, auto_done=False) as (fake, _, session):
            call = asyncio.create_task(session.call_tool("lamp_look", {"yaw": -10, "pitch": 5}))
            await until(lambda: fake.asked("look"))
            (taken,) = fake.asked("lease.take")
            assert taken["parts"] == ["body"] and taken["for_ms"] == 10_000
            assert taken["why"] == "MCP: test laptop"
            lease = next(iter(fake.leases))
            look = next(r for r in fake.requests if r["op"] == "look")
            await fake.done(look["id"], "finished")
            result = await call
            assert not result.isError and text(result) == "look finished"
            await until(lambda: fake.asked("lease.release"))
            assert fake.asked("lease.release") == [{"lease": lease}] and not fake.leases
            assert look["at"] == {"yaw": -10.0, "pitch": 5.0}

    run(go())


def test_a_lease_the_lamp_takes_back_is_the_tools_error(tmp_path):
    async def go():
        async with connected(tmp_path, auto_done=False) as (fake, _, session):
            # A look waits for its done; a move is handed to the body and ends at once (#3903's fake, as lamp-control).
            call = asyncio.create_task(session.call_tool("lamp_look", {"yaw": 10, "pitch": 0}))
            await until(lambda: fake.asked("look"))
            await fake.lease_event(next(iter(fake.leases)), "lost", why="hand")
            result = await call
            assert result.isError and "lease_lost: hand" in text(result)
            # Lost is gone already: nothing to let go of, and no retry.
            assert not fake.asked("lease.release") and len(fake.asked("look")) == 1

    run(go())


def test_a_lease_whose_action_is_refused_or_never_ends_is_not_listed_held(tmp_path):
    """The Reviewer-lead's P3 on #3802: `lamp://lease` lists only leases
    still held."""
    now = [1000.0]

    async def leases(session) -> list:
        return json.loads((await session.read_resource("lamp://lease")).contents[0].text)

    async def go():
        async with connected(tmp_path, auto_done=False, clock=lambda: now[0]) as (fake, _, session):
            fake.refuse_next("look", "quiet_hours", "it's night")
            result = await session.call_tool("lamp_look", {"at": "ahead"})
            assert result.isError and "quiet_hours" in text(result)
            # Refused: its lease is let go of at once.
            assert len(fake.asked("lease.release")) == 1 and await leases(session) == []
            now[0] += 20  # past the tool's own 10 s wait without a done
            frames = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]  # 1.5 s
            call = asyncio.create_task(session.call_tool("lamp_move", {"step_ms": 500, "frames": frames}))
            await until(lambda: fake.asked("move"))
            assert len(await leases(session)) == 1
            now[0] += 11  # it lapses by itself on the lamp
            assert await leases(session) == []
            call.cancel()

    run(go())


def test_an_action_handed_to_a_part_ends_at_once(tmp_path):
    """blue's P3 on #3813: lamp-control answers `move` with `{"to": "body"}`
    and sends no `done` on a lamp from before #4209 (no `motion_done`), so
    the tool doesn't wait out its lease."""

    async def go():
        async with connected(tmp_path, auto_done=False, motion_done=False) as (fake, _, session):
            plain = fake._ok

            async def handed(ws, id_, **fields):
                if any(r["id"] == id_ and r["op"] == "move" for r in fake.requests):
                    fields["to"] = "body"
                await plain(ws, id_, **fields)

            fake._ok = handed
            frames = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]  # 1.5 s
            started = asyncio.get_running_loop().time()
            result = await session.call_tool("lamp_move", {"step_ms": 500, "frames": frames})
            assert not result.isError and text(result).startswith("move taken by the body")
            assert asyncio.get_running_loop().time() - started < 5

    run(go())


def test_a_light_kept_for_seconds_is_asked_again_until_its_time_or_a_stop(tmp_path):
    """The desk-app friction log, 10 Nov: a light could not be held past 30 s without calling again."""

    async def go():
        async with connected(tmp_path) as (fake, lamp, session):
            lamp.limits["hold_max_ms"] = 2000  # a lamp that holds a light 2 s, so the test needn't wait 15 s
            result = await session.call_tool("lamp_light", {"colour": "warm", "level": 2, "keep_for_s": 4.5})
            assert not result.isError and "kept for 4.5 s" in text(result)
            assert len(fake.asked("light")) == 1 and fake.asked("light")[0]["for_ms"] == 2000
            await asyncio.sleep(5.5)
            asks = fake.asked("light")
            assert len(asks) >= 3, asks  # at 0 s, 1 s, 2 s, 3 s, 4 s: the last for what was left
            assert all(a["for_ms"] <= 2000 for a in asks) and asks[-1]["for_ms"] < 2000
            count = len(asks)
            await asyncio.sleep(1.5)
            assert len(fake.asked("light")) == count  # over, nothing asks again
            # A stop ends a kept light at once.
            await session.call_tool("lamp_light", {"colour": "blue", "level": 2, "keep_for_s": 60})
            before = len(fake.asked("light"))
            await session.call_tool("lamp_stop", {})
            await asyncio.sleep(2.5)
            assert len(fake.asked("light")) == before

    run(go())


def test_a_kept_light_ends_on_an_express(tmp_path):
    """eighth's P3 on #6170: an express lights too, so a kept colour must not come back over it."""

    async def go():
        async with connected(tmp_path, grants=("body", "light", "speak", "look")) as (fake, lamp, session):
            lamp.limits["hold_max_ms"] = 2000
            await session.call_tool("lamp_light", {"colour": "warm", "level": 2, "keep_for_s": 60})
            await session.call_tool("lamp_express", {"feeling": "glad"})
            before = len(fake.asked("light"))
            await asyncio.sleep(2.5)
            assert len(fake.asked("light")) == before  # nothing asks the colour again over the express

    run(go())


def test_every_time_argument_says_its_unit_in_the_tool_description(tmp_path):
    """The desk-app friction log, 10 Nov: the tools mix `for_ms`, `seconds`, `wait_s` and `timeout_s`, and an agent
    guessed `seconds` for a light. Each such tool says its unit, so a guess is one read away."""

    async def go():
        async with connected(tmp_path) as (_, _, session):
            tools = {t.name: t for t in (await session.list_tools()).tools}
            for name, argument, unit in (
                ("lamp_light", "for_ms", "milliseconds"),
                ("lamp_light", "keep_for_s", "seconds"),
                ("lamp_ring", "for_ms", "milliseconds"),
                ("lamp_events", "wait_s", "seconds"),
                ("lamp_wait_for", "timeout_s", "seconds"),
                ("lamp_follow_hand", "seconds", "seconds"),
            ):
                if name in tools:  # a tool that is offered only with its grant
                    assert argument in tools[name].description and unit in tools[name].description, name

    run(go())


def test_a_lamp_without_look_is_not_promised_who_is_there(tmp_path):
    """blue's P3 on #3802."""

    async def go():
        async with connected(tmp_path) as (_, _, session):
            tool = next(t for t in (await session.list_tools()).tools if t.name == "lamp_state")
            assert "who is there" not in tool.description and "presence" not in tool.description
        async with connected(tmp_path / "look", grants=("body", "look")) as (_, _, session):
            tool = next(t for t in (await session.list_tools()).tools if t.name == "lamp_state")
            assert "who is there" in tool.description

    run(go())


def test_a_wait_for_a_phrase_ends_only_on_its_own_phrases(tmp_path):
    """The Reviewer-lead's P2 on #3813: an earlier wait's phrase, still heard,
    never ends a later wait, and no phrase is kept for later subscribes."""

    async def go():
        async with connected(tmp_path, grants=("hear",)) as (fake, lamp, session):
            first = await session.call_tool(
                "lamp_wait_for", {"events": ["phrase.heard"], "phrases": ["please stop now"], "timeout_s": 0.2}
            )
            assert json.loads(text(first)) == {"timed_out": True}
            call = asyncio.create_task(
                session.call_tool("lamp_wait_for", {"events": ["phrase.heard"], "phrases": ["good night"], "timeout_s": 5})
            )
            await until(lambda: any("good night" in ask.get("phrases", []) for ask in fake.asked("subscribe")))
            await fake.emit("phrase.heard", phrase="please stop now")
            await asyncio.sleep(0.2)
            assert not call.done()
            await fake.emit("phrase.heard", phrase="good night")
            assert json.loads(text(await call))["phrase"] == "good night"
            # One subscribe a wait, carrying its phrases: none without them.
            assert all(ask.get("phrases") for ask in fake.asked("subscribe"))

    run(go())


def test_a_wait_cancelled_before_its_subscribe_reply_leaves_nothing(tmp_path):
    """Reviewer-two's P2 on #3813: cancelled while `on()` awaits the reply,
    a wait leaves no handler, no subscription and no recorded event."""

    async def go():
        async with FakeLamp(grants=("hear",)) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            async with await Lamp.connect(keyring=ring) as lamp:
                server = build(lamp, client="test laptop")
                plain = fake._ok

                async def slow(ws, id_, **fields):
                    if any(r["id"] == id_ and r["op"] == "subscribe" for r in fake.requests):
                        await asyncio.sleep(0.3)
                    await plain(ws, id_, **fields)

                fake._ok = slow
                for tries in range(1, 4):
                    call = asyncio.create_task(
                        server.call_tool(
                            "lamp_wait_for", {"events": ["phrase.heard"], "phrases": ["please stop now"], "timeout_s": 5}
                        )
                    )
                    await until(lambda: len(fake.asked("subscribe")) >= tries)
                    call.cancel()
                    with contextlib.suppress(asyncio.CancelledError):
                        await call
                    assert not lamp._handlers.get("phrase.heard"), f"after {tries} cancelled"
                await asyncio.sleep(0.5)
                assert len(fake.asked("unsubscribe")) == 3
                await fake.emit("phrase.heard", phrase="please stop now")
                await asyncio.sleep(0.1)
                recent = await server.read_resource("lamp://events/recent")
                assert json.loads(list(recent)[0].content) == []

    run(go())


def test_a_phrase_wait_without_phrases_is_refused(tmp_path):
    """The Reviewer-lead's P3 on #3813, as the lamp refuses it."""

    async def go():
        async with connected(tmp_path, grants=("hear",)) as (fake, _, session):
            result = await session.call_tool("lamp_wait_for", {"events": ["phrase.heard"], "timeout_s": 1})
            assert result.isError and "bad_request: phrase.heard needs the phrases" in text(result)
            assert not fake.asked("subscribe")

    run(go())


def test_a_second_phrase_wait_while_one_runs_is_busy(tmp_path):
    """The Reviewer-lead's P3 on #3813: the lamp keeps one list of phrases a
    session, so a second wait would silence the first."""

    async def go():
        async with connected(tmp_path, grants=("hear",)) as (fake, _, session):
            call = asyncio.create_task(
                session.call_tool("lamp_wait_for", {"events": ["phrase.heard"], "phrases": ["please stop now"], "timeout_s": 5})
            )
            await until(lambda: fake.asked("subscribe"))
            second = await session.call_tool(
                "lamp_wait_for", {"events": ["phrase.heard"], "phrases": ["go to sleep now"], "timeout_s": 1}
            )
            assert second.isError and "busy: " in text(second)
            await fake.emit("phrase.heard", phrase="please stop now")
            assert json.loads(text(await call))["phrase"] == "please stop now"

    run(go())


def test_a_body_another_holds_is_busy_and_never_retried(tmp_path):
    async def go():
        async with connected(tmp_path) as (fake, _, session):
            fake.refuse_next("lease.take", "busy", "another client holds it")
            result = await session.call_tool("lamp_look", {"at": "ahead"})
            assert result.isError and "busy: another client holds it" in text(result)
            assert len(fake.asked("lease.take")) == 0 and not fake.asked("look")
            fake.refuse_next("gesture", "busy", "another client holds it")
            result = await session.call_tool("lamp_gesture", {"name": "nod"})
            assert result.isError and "busy" in text(result)

    run(go())


def test_a_refusal_keeps_the_lamps_code_words_and_retry(tmp_path):
    async def go():
        async with connected(tmp_path) as (fake, _, session):
            fake.refuse_next("say", "rate", "six a minute", retry_ms=900)
            result = await session.call_tool("lamp_say", {"text": "Hello."})
            assert result.isError and "rate: six a minute (try again in 900 ms)" in text(result)
            fake.refuse_next("gesture", "quiet_hours", "it's night")
            result = await session.call_tool("lamp_gesture", {"name": "nod"})
            assert result.isError and "quiet_hours: it's night" in text(result)
            # The voice's 900 bytes, as the door holds them, counted in bytes.
            for said in ("a" * 900, "ế" * 300):
                assert not (await session.call_tool("lamp_say", {"text": said})).isError
            for over in ("a" * 901, "ế" * 301):
                result = await session.call_tool("lamp_say", {"text": over})
                assert result.isError and "text: at most 900 bytes as the voice takes it" in text(result)
            result = await session.call_tool("lamp_say", {"text": "two\nlines"})
            assert result.isError and "text: words, no control characters" in text(result)
            assert fake.asked("say") == [{"text": "a" * 900}, {"text": "ế" * 300}]

    run(go())


def test_wait_for_gives_the_first_event_then_unsubscribes(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "light", "speak", "look")) as (fake, _, session):
            call = asyncio.create_task(
                session.call_tool("lamp_wait_for", {"events": ["person.arrived", "touch"], "timeout_s": 5})
            )
            await until(lambda: fake.asked("subscribe"))
            await fake.emit("person.arrived", count=1, near=0.4)
            result = await call
            event = json.loads(text(result))
            assert event["ev"] == "person.arrived" and event["count"] == 1
            await until(lambda: len(fake.asked("unsubscribe")) == 2)
            assert sorted(u["events"][0] for u in fake.asked("unsubscribe")) == ["person.arrived", "touch"]
            recent = await session.read_resource("lamp://events/recent")
            assert json.loads(recent.contents[0].text)[-1]["ev"] == "person.arrived"
            # Nothing comes: timed out, and unsubscribed again.
            result = await session.call_tool("lamp_wait_for", {"events": ["touch"], "timeout_s": 0.2})
            assert json.loads(text(result)) == {"timed_out": True}
            await until(lambda: len(fake.asked("unsubscribe")) == 3)
            result = await session.call_tool("lamp_wait_for", {"events": ["a.transcript"]})
            assert result.isError

    run(go())


def test_air_and_device_are_offered_only_with_their_grants(tmp_path):
    from lampos.testing import AIR, DEVICE

    async def go():
        async with connected(tmp_path, grants=("light",)) as (_, _, session):
            tool = next(t for t in (await session.list_tools()).tools if t.name == "lamp_state")
            assert "air" not in tool.description and "computer" not in tool.description
            assert (await session.call_tool("lamp_state", {"which": ["air"]})).isError
            assert (await session.call_tool("lamp_wait_for", {"events": ["air.changed"], "timeout_s": 0.2})).isError
        async with connected(tmp_path / "air", grants=("air", "device")) as (fake, _, session):
            tool = next(t for t in (await session.list_tools()).tools if t.name == "lamp_state")
            assert "the air at its sensor" in tool.description and "its own computer" in tool.description
            state = await session.call_tool("lamp_state", {"which": ["air", "device"]})
            assert json.loads(text(state)) == {"air": AIR, "device": DEVICE}
            call = asyncio.create_task(session.call_tool("lamp_wait_for", {"events": ["air.changed"], "timeout_s": 5}))
            await until(lambda: fake.asked("subscribe"))
            await fake.set_air(pm2_5=41.0, co2_ppm=1350, feel="stuffy")
            event = json.loads(text(await call))
            assert (event["ev"], event["co2_ppm"], event["feel"]) == ("air.changed", 1350, "stuffy")

    run(go())


def test_stop_lets_go_of_a_lease_left_to_lapse(tmp_path):
    async def go():
        # No `done` comes, so the look's lease is left held.
        async with connected(tmp_path, auto_done=False) as (fake, _, session):
            call = asyncio.create_task(session.call_tool("lamp_look", {"at": "ahead"}))
            await until(lambda: fake.asked("look"))
            lease = next(iter(fake.leases))
            stop = await session.call_tool("lamp_stop", {})
            assert not stop.isError and fake.asked("stop") == [{}]
            assert fake.asked("lease.release") == [{"lease": lease}]
            call.cancel()

    run(go())


def test_the_state_resources_read_the_lamp(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "light", "speak", "look")) as (fake, _, session):
            fake.state["presence"] = {"count": 2, "near": 0.3}
            read = await session.read_resource("lamp://state/presence")
            assert json.loads(read.contents[0].text) == {"presence": {"count": 2, "near": 0.3}}
            uris = {str(r.uri) for r in (await session.list_resources()).resources}
            assert {"lamp://state/presence", "lamp://state/lamp", "lamp://lease", "lamp://events/recent"} <= uris

    run(go())


def test_without_look_presence_is_neither_offered_nor_asked(tmp_path):
    """blue's P2 on #3802: `get presence` and `person.*` need `look`."""

    async def go():
        async with connected(tmp_path) as (fake, _, session):
            state = await session.call_tool("lamp_state", {})
            assert not state.isError, text(state)
            assert "presence" not in json.loads(text(state))
            assert all("presence" not in get["state"] for get in fake.asked("get"))
            uris = {str(r.uri) for r in (await session.list_resources()).resources}
            assert "lamp://state/presence" not in uris and "lamp://state/lamp" in uris
            asked = await session.call_tool("lamp_state", {"which": ["presence"]})
            assert asked.isError and "no_grant: " in text(asked)
            waited = await session.call_tool("lamp_wait_for", {"events": ["person.arrived"], "timeout_s": 1})
            assert waited.isError and "no_grant: " in text(waited)
            assert not fake.asked("subscribe")

    run(go())


def test_a_lamp_with_its_rates_off_slows_nothing_here():
    """Hello's `limits` with the rates off (the fake's, as lamp-control's):
    only its two guards, neither of which an op counts against here."""
    from lampos.testing import LIMITS

    limits = Limits(LIMITS, clock=lambda: 0.0)
    for _ in range(50):
        for op in ("gesture", "move", "look", "light", "say", "express"):
            limits.take(op)


def test_the_lamps_limits_are_kept_here_too():
    now = [0.0]
    limits = Limits({"say": [{"most": 2, "within_ms": 60_000}], "joints": 20}, clock=lambda: now[0])
    limits.take("say")
    limits.take("say")
    with pytest.raises(Exception, match=r"rate: at most 2 say in 60 s \(try again in"):
        limits.take("say")
    now[0] = 61.0
    limits.take("say")
    # Ops with no window, and shapes it doesn't know, are left to the lamp.
    for _ in range(50):
        limits.take("gesture")


def test_an_unpaired_computer_is_told_in_one_line_and_exits_with_its_own_code(tmp_path, monkeypatch, capsys):
    """An MCP client strips the environment, so LAMPOS_HOME is lost and the pairing isn't found; the client sees only
    'Connection closed'. The one stderr line says which folder was looked in and how to point at the right one."""
    from lamp_mcp.server import main

    monkeypatch.delenv("LAMPOS_HOME", raising=False)
    monkeypatch.setenv("HOME", str(tmp_path))
    with pytest.raises(SystemExit) as stopped:
        main([])
    assert stopped.value.code == 2
    said = capsys.readouterr().err.strip()
    assert said.startswith("lamp-mcp: not_paired: ") and "lamp pair" in said, said
    assert "\n" not in said
    assert str(tmp_path / ".config" / "lampos") in said and "--home" in said and "LAMPOS_HOME" in said


def test_python_dash_m_runs_lamp_mcp_with_no_path_needed():
    """An MCP client config can name the venv's python and `-m lamp_mcp`, which needs no PATH; both forms run main()."""
    import os
    import subprocess
    import sys

    src = str(Path(__file__).resolve().parents[1] / "src")
    sdk = str(Path(__file__).resolve().parents[2] / "python" / "src")
    env = {"PYTHONPATH": os.pathsep.join([src, sdk]), "HOME": "/nonexistent"}
    for args in (["-m", "lamp_mcp"], ["-m", "lamp_mcp.server"]):
        ran = subprocess.run([sys.executable, *args, "--help"], env=env, capture_output=True, text=True, timeout=30)
        assert ran.returncode == 0 and "usage: lamp-mcp" in ran.stdout and "--home" in ran.stdout, (args, ran.stderr)


def test_home_points_at_the_pairing_folder_when_the_client_strips_the_environment(tmp_path, monkeypatch, capsys):
    import lamp_mcp.server as server_module

    seen = {}

    async def serve(lamp_id, client):
        import os

        seen["home"] = os.environ.get("LAMPOS_HOME")

    monkeypatch.delenv("LAMPOS_HOME", raising=False)
    monkeypatch.setattr(server_module, "serve", serve)
    server_module.main(["--home", str(tmp_path / "pairs")])
    assert seen["home"] == str(tmp_path / "pairs")
    # Not given: the environment's own, or the default, is left alone.
    monkeypatch.setenv("LAMPOS_HOME", "/from/env")
    server_module.main([])
    assert seen["home"] == "/from/env"
    # An unpaired --home is the one the line names.
    monkeypatch.undo()
    monkeypatch.setenv("HOME", str(tmp_path))
    with pytest.raises(SystemExit) as stopped:
        server_module.main(["--home", str(tmp_path / "nowhere")])
    assert stopped.value.code == 2 and str(tmp_path / "nowhere") in capsys.readouterr().err


def test_verbose_turns_the_sdks_debug_log_on_and_stdout_stays_the_mcp_stream(monkeypatch, capsys):
    import lamp_mcp.server as server_module

    seen = {}

    async def serve(lamp_id, client):
        import os

        seen["log"] = os.environ.get("LAMPOS_LOG")

    monkeypatch.delenv("LAMPOS_LOG", raising=False)
    monkeypatch.setattr(server_module, "serve", serve)
    server_module.main([])
    assert seen["log"] is None  # off by default
    server_module.main(["--verbose"])
    assert seen["log"] == "debug"
    assert capsys.readouterr().out == ""
EVERY_GRANT = ("body", "light", "speak", "look", "hear", "sound", "notes", "agent")


def test_an_argument_a_tool_does_not_take_is_refused(tmp_path):
    """`for_s` for `for_ms` was lit for the default 10 s, silently (a P3
    from a check on lamp-a0ae): now it is the tool's error, naming what the
    tool takes, and nothing reaches the lamp. Each schema says so too."""

    async def go():
        async with connected(tmp_path, grants=EVERY_GRANT) as (fake, _, session):
            for tool in (await session.list_tools()).tools:
                assert tool.inputSchema.get("additionalProperties") is False, tool.name
            wrong = await session.call_tool("lamp_light", {"colour": "warm", "for_s": 5})
            assert wrong.isError
            assert text(wrong) == "bad_request: lamp_light takes no for_s; it takes colour, for_ms, keep_for_s, level, pattern"
            assert fake.asked("light") == []
            stop = await session.call_tool("lamp_stop", {"now": True})
            assert stop.isError
            assert text(stop) == "bad_request: lamp_stop takes no now; it takes no arguments"
            assert fake.asked("stop") == []
            # What it takes is still taken.
            assert not (await session.call_tool("lamp_light", {"colour": "warm", "for_ms": 5_000})).isError
            assert fake.asked("light") == [{"colour": "warm", "level": 3, "for_ms": 5_000}]

    run(go())


def test_follow_hand_is_offered_only_with_body_and_look(tmp_path):
    async def go():
        async with connected(tmp_path) as (_, _, session):
            assert "lamp_follow_hand" not in {tool.name for tool in (await session.list_tools()).tools}
        async with connected(tmp_path / "look", grants=("body", "look")) as (_, _, session):
            assert "lamp_follow_hand" in {tool.name for tool in (await session.list_tools()).tools}

    run(go())


def readme_rows() -> dict[str, list[list[str]]]:
    """The README's tools table: each tool's rows, cells stripped."""
    tools: dict[str, list[list[str]]] = {}
    current = None
    lines = (Path(__file__).parents[1] / "README.md").read_text().splitlines()
    start = lines.index("| tool | parameter | type | allowed | default | grant | lease |")
    for line in lines[start + 2 :]:
        if not line.startswith("|"):
            break
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if cells[0]:
            current = cells[0].strip("`")
            tools[current] = []
        tools[current].append(cells)
    return tools


def test_the_readme_gives_every_tool_its_parameters_defaults_and_every_resource(tmp_path):
    """The README's table is the server's own: every tool, each of its
    parameters, a number default as the server has it, and every resource."""

    async def go():
        rows = readme_rows()
        readme = (Path(__file__).parents[1] / "README.md").read_text()
        async with connected(tmp_path, grants=EVERY_GRANT) as (_, _, session):
            listed = (await session.list_tools()).tools
            assert {tool.name for tool in listed} == ALL | FOLLOW | TURN | NOTES | AGENT == set(rows)
            for tool in listed:
                by_parameter = {row[1].strip("`"): row for row in rows[tool.name]}
                properties = tool.inputSchema.get("properties", {})
                if not properties:
                    assert list(by_parameter) == ["none"], tool.name
                assert set(properties) <= set(by_parameter), (tool.name, sorted(properties))
                for name, schema_of in properties.items():
                    default = schema_of.get("default")
                    if isinstance(default, (int, float)) and not isinstance(default, bool):
                        written = by_parameter[name][4].replace(",", "")
                        assert f"{default:g}" in written, (tool.name, name, default, written)
            for resource in (await session.list_resources()).resources:
                assert f"| `{resource.uri}` |" in readme, resource.uri

    run(go())


def test_follow_hand_follows_until_the_hand_is_gone_and_says_only_where_it_was(tmp_path):
    from lampos.testing import hand_events, hand_track

    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            call = asyncio.create_task(session.call_tool("lamp_follow_hand", {"seconds": 10}))
            await until(lambda: fake.following)
            track = hand_track("across", seconds=0.5)
            await fake.emit_hand_track(track)
            result = await call
            assert not result.isError
            said = json.loads(text(result))
            told = [event for _, event in hand_events(track) if event["seen"]]
            assert (said["how"], said["why"]) == ("finished", "the hand is gone")
            assert said["hands_seen"] == len(told)
            assert said["last"] == {k: told[-1][k] for k in ("x", "y", "size", "open")}
            assert fake.asked("look") == [{"at": "hand"}]
            await until(lambda: not fake.leases)
            assert fake.subscribed and all("hand" not in events for events in fake.subscribed.values())

    run(go())


def test_a_call_missing_what_a_tool_needs_is_said_in_the_lamps_form(tmp_path):
    """Not the validator's "1 validation error for lamp_lightArguments …":
    the tool's error names what it needs, and nothing reaches the lamp."""

    async def go():
        async with connected(tmp_path, grants=EVERY_GRANT) as (fake, _, session):
            missing = await session.call_tool("lamp_light", {"level": 2})
            assert missing.isError
            assert text(missing) == "bad_request: lamp_light needs colour"
            moved = await session.call_tool("lamp_move", {})
            assert text(moved) == "bad_request: lamp_move needs step_ms, frames"
            assert fake.asked("light") == [] and fake.asked("move") == []

    run(go())


def test_follow_hand_ends_when_its_time_is_up_or_at_stop(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            said = json.loads(text(await session.call_tool("lamp_follow_hand", {"seconds": 0.2})))
            assert (said["how"], said["why"], said["hands_seen"], said["last"]) == ("finished", "time up", 0, None)
            assert not fake.leases
            call = asyncio.create_task(session.call_tool("lamp_follow_hand", {"seconds": 10}))
            await until(lambda: fake.following)
            assert not (await session.call_tool("lamp_stop", {})).isError
            said = json.loads(text(await call))
            assert (said["how"], said["why"]) == ("finished", "stopped")
            assert not fake.leases and not fake.following

    run(go())


def test_server_info_says_lamp_mcps_own_version(tmp_path):
    """`serverInfo.version` is lamp-mcp's, not the MCP library's."""
    from importlib.metadata import version

    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = Keyring(tmp_path)
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
            async with await Lamp.connect(keyring=ring) as lamp:
                server = build(lamp, client="test laptop")
                options = server._mcp_server.create_initialization_options()
                assert options.server_name == "lamp"
                assert options.server_version == version("lamp-mcp") != version("mcp")

    run(go())


def test_wait_for_hears_a_hand_with_look(tmp_path):
    from lampos.testing import hand_track

    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            call = asyncio.create_task(session.call_tool("lamp_wait_for", {"events": ["hand"], "timeout_s": 5}))
            await until(lambda: any("hand" in events for events in fake.subscribed.values()))
            await fake.emit_hand_track(hand_track("still", seconds=0.1))
            event = json.loads(text(await call))
            assert event["ev"] == "hand" and event["seen"] and set(event) >= {"x", "y", "size", "open", "confidence"}
        async with connected(tmp_path / "nolook") as (_, _, session):
            assert (await session.call_tool("lamp_wait_for", {"events": ["hand"]})).isError

    run(go())


def test_a_required_argument_given_as_null_is_missing(tmp_path):
    """harness-reviewer's P3 on #4215: `colour: null` is refused in the
    lamp's form too, never in the validator's words."""

    async def go():
        async with connected(tmp_path, grants=EVERY_GRANT) as (fake, _, session):
            refused = await session.call_tool("lamp_light", {"colour": None, "level": 2})
            assert refused.isError
            assert text(refused) == "bad_request: lamp_light needs colour"
            assert fake.asked("light") == []

    run(go())


def test_a_follow_stop_while_a_follow_starts_ends_it_once_started(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            plain = fake._ok

            async def slow(ws, re, **fields):
                await asyncio.sleep(0.3)
                await plain(ws, re, **fields)

            fake._ok = slow
            started = asyncio.get_running_loop().time()
            call = asyncio.create_task(session.call_tool("lamp_follow_hand", {"seconds": 30}))
            await until(lambda: fake.asked("lease.take"))
            assert text(await session.call_tool("lamp_follow_stop", {})) == "stopped following"
            said = json.loads(text(await call))
            assert (said["how"], said["why"]) == ("finished", "stopped")
            assert asyncio.get_running_loop().time() - started < 5
            assert not fake.leases and not fake.following

    run(go())


def test_a_second_follow_is_busy_and_follow_stop_ends_the_first(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "look")) as (fake, _, session):
            assert text(await session.call_tool("lamp_follow_stop", {})) == "not following"
            call = asyncio.create_task(session.call_tool("lamp_follow_hand", {"seconds": 30}))
            await until(lambda: fake.following)
            lease = next(iter(fake.leases))
            listed = await session.read_resource("lamp://lease")
            assert lease in listed.contents[0].text
            second = await session.call_tool("lamp_follow_hand", {"seconds": 5})
            assert second.isError and "busy: already following a hand" in text(second)
            assert len(fake.asked("look")) == 1 and len(fake.asked("lease.take")) == 1
            assert text(await session.call_tool("lamp_follow_stop", {})) == "stopped following"
            said = json.loads(text(await call))
            assert (said["how"], said["why"]) == ("finished", "stopped")
            assert not fake.leases and not fake.following
            assert lease not in (await session.read_resource("lamp://lease")).contents[0].text
            # Free again once it ended.
            again = asyncio.create_task(session.call_tool("lamp_follow_hand", {"seconds": 0.2}))
            assert not (await again).isError

    run(go())


GRANT_WORDS = {"body", "light", "speak", "look", "hear", "sound", "notes", "agent"}


def readme_grants(cell: str) -> set[str]:
    """The grants a README grant cell says the tool is offered with: its
    words before any parenthesis; "none" and "the event's" need none."""
    if cell.startswith(("none", "the event's")):
        # Offered with none: `lamp_wait_for` asks each event's own grant.
        return set()
    head = cell.split("(")[0]
    return {word.strip(" ,`") for word in head.split()} & GRANT_WORDS


def test_the_readme_grant_column_is_the_servers_own(tmp_path):
    """harness-reviewer's P3 on #4215: each tool is offered with exactly the
    grants its README row names, and not with any one of them missing."""
    rows = readme_rows()

    async def offered(folder, grants) -> set[str]:
        async with connected(folder, grants=tuple(grants)) as (_, _, session):
            return {tool.name for tool in (await session.list_tools()).tools}

    async def go():
        for n, (tool, tool_rows) in enumerate(sorted(rows.items())):
            needs = readme_grants(tool_rows[0][5])
            assert tool in await offered(tmp_path / f"{n}-all", needs), (tool, needs)
            for m, grant in enumerate(sorted(needs)):
                without = await offered(tmp_path / f"{n}-{m}", needs - {grant})
                assert tool not in without, (tool, grant)

    run(go())


def test_the_readme_lease_column_is_the_servers_own(tmp_path):
    """A tool the README says takes a lease takes a body lease when called;
    one it says doesn't, doesn't."""
    rows = readme_rows()
    calls = {
        "lamp_look": {"at": "ahead"},
        "lamp_move": {"step_ms": 100, "frames": [[0, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]]},
        "lamp_move_poses": {"poses": [{"pitch": 5}]},
        "lamp_gesture": {"name": "nod"},
        "lamp_light": {"colour": "warm"},
        "lamp_ring": {"rgb": "#ff8000"},
        "lamp_express": {"feeling": "glad"},
        "lamp_say": {"text": "Hello."},
        "lamp_volume": {"step": "up"},
        "lamp_state": {},
    }

    async def go():
        for n, (tool, arguments) in enumerate(calls.items()):
            takes = rows[tool][0][6].startswith("yes")
            async with connected(tmp_path / str(n), grants=EVERY_GRANT) as (fake, _, session):
                await session.call_tool(tool, arguments)
                assert bool(fake.asked("lease.take")) == takes, (tool, takes)

    run(go())


def test_a_follow_refused_or_not_followed_lets_go_of_its_lease(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body", "look"), follows_hand=False) as (fake, _, session):
            result = await session.call_tool("lamp_follow_hand", {"seconds": 5})
            assert result.isError and "refused: this lamp doesn't follow a hand yet" in text(result)
            assert not fake.leases and fake.asked("lease.release")
        async with connected(tmp_path / "2", grants=("body", "look")) as (fake, _, session):
            fake.refuse_next("look", "busy", "another client holds it")
            result = await session.call_tool("lamp_follow_hand", {"seconds": 5})
            assert result.isError and "busy: another client holds it" in text(result)
            assert not fake.leases and fake.asked("lease.release")
            # A refused follow leaves nothing running: the next one starts.
            assert text(await session.call_tool("lamp_follow_stop", {})) == "not following"

    run(go())


def test_the_camera_tool_is_offered_only_with_the_camera_grant_and_gives_a_picture(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("light", "camera")) as (_, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert "lamp_camera_snapshot" in names
            result = await session.call_tool("lamp_camera_snapshot", {})
            assert not result.isError
            image = result.content[0]
            assert image.type == "image" and image.mimeType == "image/jpeg"
            assert base64.b64decode(image.data) == FAKE_JPEG
        async with connected(tmp_path / "plain") as (_, _, session):
            assert "lamp_camera_snapshot" not in {tool.name for tool in (await session.list_tools()).tools}

    run(go())


def test_a_clip_is_uploaded_from_a_file_played_listed_and_removed(tmp_path):
    import io
    import wave

    out = io.BytesIO()
    with wave.open(out, "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(24_000)
        file.writeframes((1_000).to_bytes(2, "little", signed=True) * 24_000)
    clip = tmp_path / "chime.wav"
    clip.write_bytes(out.getvalue())

    async def go():
        async with connected(tmp_path / "lamp", grants=("speak",)) as (fake, _, session):
            kept = await session.call_tool("lamp_upload_sound", {"name": "chime", "path": str(clip)})
            assert not kept.isError, text(kept)
            assert json.loads(text(kept)) == {"name": "chime", "bytes": len(out.getvalue()), "ms": 1_000}
            listed = await session.call_tool("lamp_sounds", {})
            assert "chime" in text(listed)
            assert not (await session.call_tool("lamp_sound", {"name": "chime"})).isError
            assert fake.asked("sound") == [{"name": "chime"}]
            assert not (await session.call_tool("lamp_remove_sound", {"name": "chime"})).isError
            gone = await session.call_tool("lamp_sound", {"name": "chime"})
            assert gone.isError and "no clip named chime" in text(gone)
            missing = await session.call_tool("lamp_upload_sound", {"name": "a", "path": str(tmp_path / "none.wav")})
            assert missing.isError and "can't be read" in text(missing)

    run(go())


def test_the_agent_task_tool_needs_agent_answers_the_task_and_its_steps_reach_lamp_events(tmp_path):
    async def go():
        async with connected(tmp_path / "none") as (_, _, session):
            assert "lamp_agent_task" not in {tool.name for tool in (await session.list_tools()).tools}
        async with connected(tmp_path / "agent", grants=("agent",)) as (fake, _, session):
            assert "lamp_agent_task" in {tool.name for tool in (await session.list_tools()).tools}
            # The events stream starts with its first read.
            await session.call_tool("lamp_events", {"since": 0})
            result = await session.call_tool("lamp_agent_task", {"text": "Tidy my downloads folder"})
            assert not result.isError
            assert json.loads(text(result)) == {"task": 1, "engine": "openclaw"}
            assert fake.asked("agent.task") == [{"text": "Tidy my downloads folder"}]
            seen: list = []
            for _ in range(50):
                events = json.loads(text(await session.call_tool("lamp_events", {"since": 0})))
                seen = [event["ev"] for event in events.get("events", [])]
                if "task.done" in seen:
                    break
                await asyncio.sleep(0.05)
            assert "task.progress" in seen and "task.done" in seen, seen
            fake.refuse_next("agent.task", "off", "Starting tasks from a computer is off on this lamp.")
            refused = await session.call_tool("lamp_agent_task", {"text": "Anything"})
            assert refused.isError and "off" in text(refused)

    run(go())


def test_the_notes_tools_keep_read_list_and_drop_this_computers_own_notes(tmp_path):
    names = {"lamp_notes_set", "lamp_notes_get", "lamp_notes_delete", "lamp_notes_list"}

    async def go():
        # Offered with the notes grant only.
        async with connected(tmp_path / "none", grants=("speak",)) as (_, _, session):
            assert not names & {tool.name for tool in (await session.list_tools()).tools}
        async with connected(tmp_path / "lamp", grants=("notes",)) as (fake, _, session):
            assert names <= {tool.name for tool in (await session.list_tools()).tools}
            kept = await session.call_tool("lamp_notes_set", {"key": "mood", "value": {"calm": [1, 2, 3]}})
            assert not kept.isError, text(kept)
            assert json.loads(text(kept)) == {"key": "mood", "bytes": 16}
            got = await session.call_tool("lamp_notes_get", {"key": "mood"})
            assert json.loads(text(got)) == {"found": True, "value": {"calm": [1, 2, 3]}}
            missing = await session.call_tool("lamp_notes_get", {"key": "nope"})
            assert json.loads(text(missing)) == {"found": False}
            await session.call_tool("lamp_notes_set", {"key": "mode", "value": 7})
            listed = json.loads(text(await session.call_tool("lamp_notes_list", {"prefix": "mo"})))
            assert listed["keys"] == [{"key": "mode", "bytes": 1}, {"key": "mood", "bytes": 16}]
            assert (listed["count"], listed["total"]) == (2, 2)
            assert json.loads(text(await session.call_tool("lamp_notes_delete", {"key": "mood"}))) == {"deleted": True}
            assert json.loads(text(await session.call_tool("lamp_notes_delete", {"key": "mood"}))) == {"deleted": False}
            bad = await session.call_tool("lamp_notes_set", {"key": "a b", "value": 1})
            assert bad.isError and "bad_request" in text(bad)
            big = await session.call_tool("lamp_notes_set", {"key": "big", "value": "x" * 16_400})
            assert big.isError and "bad_request" in text(big) and "16384" in text(big)

    run(go())


def test_the_skill_tools_push_list_and_remove_with_the_skills_grant_only(tmp_path):
    def skill(name: str, rules: str) -> Path:
        path = tmp_path / "skills" / name
        path.mkdir(parents=True)
        (path / "SKILL.md").write_text(f"---\nname: {name}\ndescription: A test skill.\n---\n")
        (path / "skill.toml").write_text(rules)
        return path

    async def go():
        async with connected(tmp_path / "keys", grants=("light", "skills")) as (fake, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert {"lamp_skill_push", "lamp_skills", "lamp_skill_remove"} <= names
            pushed = await session.call_tool(
                "lamp_skill_push", {"folder": str(skill("desk-wave", 'version = "0.1.0"\n[permissions]\nlight = true\n'))}
            )
            assert not pushed.isError and '"desk-wave"' in text(pushed)
            listed = await session.call_tool("lamp_skills", {})
            assert not listed.isError and "desk-wave" in text(listed)
            removed = await session.call_tool("lamp_skill_remove", {"name": "desk-wave"})
            assert text(removed) == "desk-wave removed"
            assert fake.asked("skill.remove") == [{"name": "desk-wave"}]
            # A folder the check refuses is the tool's error, and nothing is sent.
            sent = len(fake.asked("skill.push"))
            broken = await session.call_tool(
                "lamp_skill_push", {"folder": str(skill("broken", 'version = "0.1.0"\nverison = 1\n'))}
            )
            assert broken.isError and "bad_request: broken: skill.toml" in text(broken)
            assert len(fake.asked("skill.push")) == sent
        async with connected(tmp_path / "plain", grants=("light",)) as (_, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert not {"lamp_skill_push", "lamp_skills", "lamp_skill_remove"} & names

    run(go())


def test_the_app_tools_push_list_and_remove_with_the_skills_grant_only(tmp_path):
    import hashlib
    import io
    import tarfile

    def package(signed: bool = False) -> Path:
        # A small unsigned format 2 package (docs/apps.md): lamp-skill.json beside the app's folder.
        source = b"print('hello')\n"
        manifest = {
            "format": 2, "kind": "app", "name": "desk-hello", "title": "Desk hello", "version": "0.1.0", "min_build": 1,
            "runtime": {"name": "python3", "entry": "desk_hello"}, "grants": ["speak"], "net": False, "logs": False,
            "phrases": [], "triggers": [], "settings": [], "skills": [], "assets": [],
            "files": [{"path": "src/desk_hello.py", "size": len(source), "sha256": hashlib.sha256(source).hexdigest()}],
        }
        entries = {"lamp-skill.json": json.dumps(manifest).encode(), "desk-hello/src/desk_hello.py": source}
        if signed:
            entries["lamp-skill.sig"] = b"{}"
        path = tmp_path / ("signed.tar" if signed else "app.tar")
        with tarfile.open(path, "w", format=tarfile.USTAR_FORMAT) as tar:
            for name, data in entries.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        return path

    async def go():
        async with connected(tmp_path / "keys", grants=("speak", "skills")) as (fake, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert {"lamp_app_push", "lamp_apps", "lamp_app_remove"} <= names
            pushed = await session.call_tool("lamp_app_push", {"package": str(package())})
            assert not pushed.isError and json.loads(text(pushed))["started"] is True
            listed = await session.call_tool("lamp_apps", {})
            assert not listed.isError and "desk-hello" in text(listed)
            removed = await session.call_tool("lamp_app_remove", {"name": "desk-hello"})
            assert text(removed) == "desk-hello removed"
            sent = len(fake.asked("app.push"))
            signed = await session.call_tool("lamp_app_push", {"package": str(package(signed=True))})
            assert signed.isError and "refused: it carries lamp-skill.sig" in text(signed)
            assert len(fake.asked("app.push")) == sent
        async with connected(tmp_path / "plain", grants=("speak",)) as (_, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert not {"lamp_app_push", "lamp_apps", "lamp_app_remove"} & names

    run(go())


def test_turns_and_the_mute_send_their_ops_and_say_only_how_they_ended(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("speak", "hear"), auto_done=False) as (fake, _, session):
            ended = await session.call_tool("lamp_end_turn", {})
            assert ended.isError and "busy: not this computer's turn" in text(ended)
            started = await session.call_tool("lamp_start_turn", {"prompt": "Shall we start?"})
            assert not started.isError and "turn started" in text(started)
            [begun] = [r["id"] for r in fake.requests if r["op"] == "turn.start"]
            assert text(await session.call_tool("lamp_end_turn", {})) == f"turn ended (the one request {begun} started)"
            # Waiting, the tool says how the turn ended, never what was said.
            waiting = asyncio.ensure_future(session.call_tool("lamp_start_turn", {"wait": True}))
            await until(lambda: len(fake.asked("turn.start")) == 2)
            await fake.done(fake.requests[-1]["id"], "dropped", "dropped: nobody spoke")
            assert text(await waiting) == "turn dropped: dropped: nobody spoke"
            assert fake.asked("turn.start") == [{"prompt": "Shall we start?"}, {}]
            # A prompt is held as a say's text: 900 UTF-8 bytes, no control characters.
            long = await session.call_tool("lamp_start_turn", {"prompt": "ế" * 301})
            assert long.isError and "prompt: at most 900 bytes as the voice takes it" in text(long)
            two = await session.call_tool("lamp_start_turn", {"prompt": "two\nlines"})
            assert two.isError and "prompt: words, no control characters" in text(two)
            assert len(fake.asked("turn.start")) == 2
            assert "muted" in text(await session.call_tool("lamp_set_listening", {"on": False}))
            assert text(await session.call_tool("lamp_set_listening", {"on": True})) == "listening again"
            assert "no mute" in text(await session.call_tool("lamp_set_listening", {"on": True}))
            assert fake.asked("listen.set") == [{"on": False}, {"on": True}, {"on": True}]
        async with connected(tmp_path / "speak", grants=("speak",)) as (_, _, session):
            tools = {tool.name for tool in (await session.list_tools()).tools}
            assert "lamp_end_turn" in tools and not tools & TURN

    run(go())


def test_lamp_ring_lights_the_ring_in_a_computers_own_colours(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("light",)) as (fake, _, session):
            pixels = ["#000000"] * 32
            pixels[0] = "#ff0000"
            said = await session.call_tool("lamp_ring", {"pixels": pixels, "brightness": 50, "for_ms": 90_000})
            assert json.loads(text(said)) == {"lit_ms": 30000, "ring_pixels": 32}
            assert not (await session.call_tool("lamp_ring", {"rgb": "#0000ff"})).isError
            asked = fake.asked("light")
            assert asked[0]["pixels"][0] == "#ff0000" and asked[0]["brightness"] == 50 and asked[0]["for_ms"] == 30000
            assert asked[1]["rgb"] == "#0000ff" and "fade_ms" not in asked[1]
            # How slowly the ring comes into the light, for either form (the SDK's `fade_ms`).
            assert not (await session.call_tool("lamp_ring", {"rgb": "#00ff00", "fade_ms": 5_000})).isError
            assert not (await session.call_tool("lamp_ring", {"pixels": pixels, "fade_ms": 2_000})).isError
            asked = fake.asked("light")
            assert asked[2]["rgb"] == "#00ff00" and asked[2]["fade_ms"] == 5_000
            assert asked[3]["pixels"][0] == "#ff0000" and asked[3]["fade_ms"] == 2_000
            # A named colour, a newcomer's first guess, is that light at level 3.
            assert not (await session.call_tool("lamp_ring", {"rgb": "red", "for_ms": 2_000})).isError
            named = fake.asked("light")[4]
            assert (named["colour"], named["level"], named["for_ms"]) == ("red", 3, 2_000)
            for wrong in ({}, {"rgb": "#0000ff", "pixels": pixels}, {"pixels": pixels[:31]}):
                assert (await session.call_tool("lamp_ring", wrong)).isError, wrong

    run(go())


def test_lamp_volume_sets_steps_and_mutes_and_its_state_is_read(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("speak",)) as (fake, _, session):
            said = await session.call_tool("lamp_volume", {"to": 35})
            assert json.loads(text(said)) == {"level": 35, "muted": False}
            assert json.loads(text(await session.call_tool("lamp_volume", {"step": "up"}))) == {"level": 55, "muted": False}
            assert json.loads(text(await session.call_tool("lamp_volume", {"mute": True}))) == {"level": 0, "muted": True}
            assert [*fake.asked("volume")] == [{"to": 35}, {"step": "up"}, {"mute": True}]
            both = await session.call_tool("lamp_volume", {"to": 10, "mute": False})
            assert both.isError and "bad_request" in text(both)
            read = await session.read_resource("lamp://state/volume")
            assert json.loads(read.contents[0].text) == {"volume": {"level": 0, "muted": True}}

    run(go())


def test_without_speak_volume_is_neither_offered_nor_listed(tmp_path):
    async def go():
        async with connected(tmp_path, grants=("body",)) as (_, _, session):
            names = {tool.name for tool in (await session.list_tools()).tools}
            assert "lamp_volume" not in names
            uris = {str(r.uri) for r in (await session.list_resources()).resources}
            assert "lamp://state/volume" not in uris

    run(go())


def test_lamp_joints_waits_for_the_bodys_done_as_lamp_look_does(tmp_path):
    """lamp-control sends `joints`' yaw and pitch as the holder's look, and its
    `done` follows (body_lease.rs): the tool says finished, or dropped with the
    body's why, and lets go of its lease at once."""
    async def go():
        async with connected(tmp_path, grants=("body",)) as (fake, _, session):
            joints = await session.call_tool("lamp_joints", {"within_ms": 500, "pitch": 3, "yaw": -4})
            assert not joints.isError and text(joints) == "joints finished", text(joints)
            assert fake.asked("lease.release")
            # A body that refuses it (its lease suspended by a conversation)
            # says so in the tool's answer instead of "taken".
            fake.auto_done = False
            call = asyncio.create_task(session.call_tool("lamp_joints", {"pitch": 1}))
            while len(fake.asked("joints")) < 2:
                await asyncio.sleep(0.01)
            await fake.done(fake.requests[-1]["id"], "dropped", "the body is not held")
            result = await call
            assert text(result) == "joints dropped: the body is not held", text(result)

    run(go())


def test_a_move_through_poses_is_the_sdks_frames_and_a_pose_it_cant_make_is_refused_before_sending(tmp_path):
    from lampos import poses_to_frames

    async def go():
        async with connected(tmp_path, grants=("body",)) as (fake, _, session):
            refused = await session.call_tool("lamp_move_poses", {"poses": [{"pitch": 130}]})
            assert refused.isError
            assert text(refused).endswith("bad_request: pose 1: pitch 130° is farther than a move may take it, 114.3° either way")
            assert "bad_request: bad_request" not in text(refused)
            assert not fake.asked("move") and not fake.asked("lease.take")
            moved = await session.call_tool("lamp_move_poses", {"poses": [{"pitch": 10}, {"yaw": -8}], "hold_ms": 200})
            assert not moved.isError, text(moved)
            sent = fake.asked("move")
            assert len(sent) == 1 and sent[0]["step_ms"] == 50
            assert sent[0]["frames"] == poses_to_frames([{"pitch": 10}, {"yaw": -8}], hold_ms=200)

    run(go())
