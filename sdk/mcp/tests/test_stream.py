"""Exercise subscriptions, job correlation and uploads across real kit sockets."""

import asyncio
import base64
import json

import pai
import pytest
from lamp_mcp.server import build
from mcp.shared.memory import create_connected_server_and_client_session as session
from pai.testing import FakeBridge
from pydantic import AnyUrl

pytestmark = pytest.mark.anyio


@pytest.fixture
def anyio_backend():
    return "asyncio"


@pytest.fixture
def bridge():
    b = FakeBridge(fast=True)
    try:
        yield b
    finally:
        b.close()


async def call(client, tool, **args):
    result = await client.call_tool("robot_" + tool, args)
    assert not result.isError, result.content
    return result.content[0]


async def subscribed(bridge, topic):
    await asyncio.to_thread(bridge.wait_for, lambda: topic in bridge.subscribed())


async def test_cursor_wait_and_resources(bridge):
    bridge.add_topic("controls/touch", kind="event")
    bridge.add_topic("voice/said", kind="event")
    bridge.add_topic("air/state", kept={"co2_ppm": 500}, kind="latest")
    changed = asyncio.Event()

    async def handle(message):
        if getattr(getattr(message, "root", None), "method", None) == "notifications/resources/updated":
            changed.set()

    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp), message_handler=handle) as client:
            resources = {str(r.uri) for r in (await client.list_resources()).resources}
            assert {
                "robot://events",
                "robot://events/recent",
                "robot://lease",
                "robot://state/air",
            } <= resources
            air = await client.read_resource(AnyUrl("robot://state/air"))
            assert json.loads(air.contents[0].text)["co2_ppm"] == 500
            uri = AnyUrl("robot://events")
            await client.subscribe_resource(uri)
            await subscribed(bridge, "controls/touch")
            assert "voice/said" not in bridge.subscribed()
            bridge.emit("controls/touch", {"gesture": "tap"})
            await asyncio.wait_for(changed.wait(), 3)
            events = json.loads((await call(client, "events")).text)
            assert events["events"] == [
                {
                    "seq": 1,
                    "ev": "touch",
                    "topic": "controls/touch",
                    "data": {"gesture": "tap"},
                }
            ]
            assert json.loads((await call(client, "events", since=1)).text)["events"] == []
            assert json.loads((await call(client, "wait_for", events=["touch"], timeout_s=0)).text)[
                "timed_out"
            ]
            await client.unsubscribe_resource(uri)


async def test_old_names_for_one_release(bridge):
    # Until 0.1.113 the tools were lamp_<x> and the resources lamp://: both still answer, unlisted,
    # and a subscriber is told under the spelling it subscribed with.
    bridge.add_topic("controls/touch", kind="event")
    bridge.add_topic("air/state", kept={"co2_ppm": 500}, kind="latest")
    updated = []
    changed = asyncio.Event()

    async def handle(message):
        root = getattr(message, "root", None)
        if getattr(root, "method", None) == "notifications/resources/updated":
            updated.append(str(root.params.uri))
            changed.set()

    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp), message_handler=handle) as client:
            listed = {str(r.uri) for r in (await client.list_resources()).resources}
            assert not any(uri.startswith("lamp://") for uri in listed)
            assert not any(t.name.startswith("lamp_") for t in (await client.list_tools()).tools)
            air = await client.read_resource(AnyUrl("lamp://state/air"))
            assert json.loads(air.contents[0].text)["co2_ppm"] == 500
            old = await client.call_tool("lamp_state", {"which": ["air"]})
            assert not old.isError and json.loads(old.content[0].text) == {"air": {"co2_ppm": 500}}
            assert (await client.call_tool("lamp_state", {"extra": 1})).isError
            await client.subscribe_resource(AnyUrl("lamp://events"))
            await subscribed(bridge, "controls/touch")
            bridge.emit("controls/touch", {"gesture": "tap"})
            await asyncio.wait_for(changed.wait(), 3)
            assert set(updated) == {"lamp://events"}
            await client.unsubscribe_resource(AnyUrl("lamp://events"))


async def test_wait_hears_next_event(bridge):
    bridge.add_topic("name/heard", kind="event")
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp)) as client:
            result = asyncio.create_task(call(client, "wait_for", events=["name.heard"], timeout_s=3))
            await subscribed(bridge, "name/heard")
            bridge.emit("name/heard", {"score": 0.8})
            assert json.loads((await result).text)["ev"] == "name.heard"


async def test_private_camera_frame(bridge):
    bridge.add_topic("camera/jpeg", kind="event")
    jpeg = base64.b64encode(bytes.fromhex("ffd8ffe0ffd9")).decode()
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp, private=True)) as client:
            task = asyncio.create_task(call(client, "camera_snapshot"))
            await subscribed(bridge, "camera/jpeg")
            bridge.emit("camera/jpeg", {"format": "jpeg", "data": jpeg})
            image = await task
            assert image.mimeType == "image/jpeg" and image.data == jpeg


async def test_job_progress_before_admission_and_other_store_ignored(bridge):
    topic = "think/slow/events"
    bridge.add_topic(topic, kind="event")
    key = {"store": "a" * 32, "task_id": "4"}

    def submit(request):
        assert request == {"task": "test", "say": False}
        bridge.emit(
            topic,
            {**key, "store": "b" * 32, "state": "finished", "text": "another job"},
        )
        bridge.emit(topic, {**key, "state": "working"})
        return key

    bridge.add_service("think/slow", submit)
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        with pytest.raises(ValueError):
            build(lamp, actions=True, jobs=True)
        async with session(build(lamp, actions=True, private=True, jobs=True)) as client:
            answer = json.loads((await call(client, "agent_task", text="test")).text)
            assert answer == {"task": "4", "store": key["store"], "admitted": True}
            first = json.loads((await call(client, "events", wait_s=2)).text)
            assert [row["ev"] for row in first["events"]] == ["task.progress"]
            bridge.emit(topic, {**key, "state": "finished", "text": "complete"})
            last = json.loads((await call(client, "events", since=first["latest"], wait_s=2)).text)
            assert [row["ev"] for row in last["events"]] == ["task.done"]
            assert last["events"][0]["data"]["text"] == "complete"


async def test_skill_root_and_kit_namespace(bridge, tmp_path):
    folder = tmp_path / "hello-skill"
    folder.mkdir()
    (folder / "skill.toml").write_text('kind = "installable"')
    (folder / "SKILL.md").write_text("hello")
    (tmp_path / "linked").symlink_to(folder)
    skill = {"name": folder.name, "on": True}
    bridge.add_service("skills/list", lambda _: {"ok": True, "skills": [skill]})
    bridge.add_service("skills/push", lambda _: {"ok": True, "skill": skill})
    bridge.add_service("skills/remove", lambda _: {"ok": True, "said": "removed"})
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp, actions=True, skill_root=tmp_path)) as client:
            for path in ("..", "../outside", "linked", "/etc"):
                assert (await client.call_tool("robot_skill_push", {"folder": path})).isError
            assert not bridge.calls
            assert json.loads((await call(client, "skill_push", folder=folder.name)).text) == skill
            assert "hello-skill" in (await call(client, "skills")).text
            assert (await call(client, "skill_remove", name=folder.name)).text == "removed"
            assert list(bridge.calls[0][1]["files"]) == ["SKILL.md", "skill.toml"]


async def test_move_uses_only_a_verified_push(bridge, tmp_path):
    from pai.testing import FakeBody

    FakeBody(bridge)
    folder = tmp_path / "hello"
    (folder / "moves").mkdir(parents=True)
    (folder / "skill.toml").write_text('kind = "installable"')
    (folder / "SKILL.md").write_text("hello")
    path = folder / "moves/wave.json"
    frames = [[0] * 5, [-5, 0, 5, 0, 0], [0] * 5]
    path.write_text(json.dumps({"name": "wave", "step_ms": 800, "frames": frames}))
    skill = {"name": "hello", "sha256": "b" * 64, "on": True}
    bridge.add_service("skills/push", lambda _: {"ok": True, "skill": skill})
    bridge.add_service("skills/list", lambda _: {"ok": True, "skills": [skill]})
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp, actions=True, skill_root=tmp_path)) as client:
            await call(client, "skill_push", folder="hello")
            path.write_text("changed on the computer")
            await call(client, "play", name="wave", skill="hello")
            assert bridge.calls[-1][1]["move"]["frames"] == frames
            skill["sha256"] = "c" * 64
            assert (await client.call_tool("robot_play", {"name": "wave"})).isError
            assert bridge.calls[-1][0] == "skills/list"


async def test_unknown_job_state_can_still_finish(bridge):
    topic = "think/slow/events"
    bridge.add_topic(topic, kind="event")
    key = {"store": "a" * 32, "task_id": "42"}
    bridge.add_service("think/slow", lambda _: key)
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp, actions=True, private=True, jobs=True)) as client:
            await call(client, "agent_task", text="test")
            bridge.emit(topic, {**key, "state": "unknown"})
            first = json.loads((await call(client, "events", wait_s=2)).text)
            assert first["events"][0]["ev"] == "task.progress"
            bridge.emit(topic, {**key, "state": "finished"})
            last = json.loads((await call(client, "events", since=first["latest"], wait_s=2)).text)
            assert last["events"][0]["ev"] == "task.done"


async def test_presence_edges_and_wait_timeout(bridge):
    bridge.add_topic("room/presence", kept={"someone": False}, kind="latest")
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp)) as client:
            await call(client, "events")
            await subscribed(bridge, "room/presence")
            bridge.emit("room/presence", {"someone": True}, keep=True)
            result = json.loads((await call(client, "events", wait_s=2)).text)
            assert [e["ev"] for e in result["events"]] == ["person.arrived"]
            result = await call(client, "wait_for", events=["person.left"], timeout_s=0.01)
            assert json.loads(result.text) == {"timed_out": True}


async def test_a_turn_away_is_no_leaving_and_a_leaving_waits_twenty_seconds(bridge):
    # room/presence's someone ends 3.5 or 5 s after the last evidence once the
    # eyes see the room empty; agents are told a leaving only at nobody_s 20, as before.
    bridge.add_topic("room/presence", kept={"someone": True, "nobody_s": 0}, kind="latest")
    with pai.connect("127.0.0.1", bridge.port) as lamp:
        async with session(build(lamp)) as client:
            await call(client, "events")
            await subscribed(bridge, "room/presence")
            for value in ({"someone": False, "nobody_s": 6}, {"someone": True, "nobody_s": 0}):
                bridge.emit("room/presence", value, keep=True)
            result = await call(client, "wait_for", events=["person.left", "person.arrived"], timeout_s=0.3)
            assert json.loads(result.text) == {"timed_out": True}
            for nobody_s in (5, 19, 20):
                bridge.emit("room/presence", {"someone": False, "nobody_s": nobody_s}, keep=True)
            result = json.loads((await call(client, "events", wait_s=2)).text)
            assert [e["ev"] for e in result["events"]] == ["person.left"]
