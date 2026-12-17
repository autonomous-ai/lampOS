"""A real MCP session on a loopback pai bridge. No robot, pairing or cloud account."""

import asyncio
import json
import sys

import pai
import pytest
from lamp_mcp.server import build
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from mcp.shared.memory import create_connected_server_and_client_session as session
from pai.testing import FakeBody, FakeRing, lamp_bridge

pytestmark = pytest.mark.anyio


@pytest.fixture
def anyio_backend():
    return "asyncio"


@pytest.fixture
def bridge():
    b = lamp_bridge(fast=True)
    try:
        yield b
    finally:
        b.close()


@pytest.fixture
def lamp(bridge):
    with pai.connect("127.0.0.1", bridge.port) as connection:
        yield connection


async def call(client, tool, **args):
    answer = await client.call_tool("robot_" + tool, args)
    assert not answer.isError, answer.content
    return answer.content[0].text


async def refusal(client, tool, **args):
    answer = await client.call_tool("robot_" + tool, args)
    assert answer.isError, answer.content
    return answer.content[0].text


GAPS = {
    "look": {"yaw": -25},
    "joints": {"pitch": 2},
    "sounds": {},
    "upload_sound": {"name": "a", "path": "/missing"},
    "remove_sound": {"name": "a"},
    "play_audio": {"wav_path": "/missing"},
    "notes_set": {"key": "k", "value": 0},
    "notes_get": {"key": "k"},
    "notes_delete": {"key": "k"},
    "notes_list": {},
    "app_push": {"package": "/missing"},
    "apps": {},
    "app_remove": {"name": "test"},
    "start_turn": {},
    "end_turn": {},
    "set_listening": {"on": True},
    "follow_hand": {},
    "follow_stop": {},
}
WORKING = [
    "express",
    "play",
    "state",
    "events",
    "wait_for",
    "gesture",
    "move",
    "move_poses",
    "light",
    "ring",
    "sound",
    "say",
    "volume",
    "stop",
    "camera_snapshot",
    "skills",
    "skill_push",
    "skill_remove",
    "agent_task",
]


async def test_complete_inventory_and_explicit_gaps(bridge, lamp):
    async with session(build(lamp, actions=True, private=True)) as client:
        tools = (await client.list_tools()).tools
        assert {t.name for t in tools} == {"robot_" + name for name in [*GAPS, *WORKING]}
        assert all(t.inputSchema["additionalProperties"] is False for t in tools)
        for name, args in [
            *GAPS.items(),
            ("play", {"name": "wave"}),
            ("sound", {"name": "clip"}),
            ("wait_for", {"events": ["phrase.heard"], "phrases": ["hello"]}),
            ("wait_for", {"events": ["time"]}),
        ]:
            message = await refusal(client, name, **args)
            assert "not available on the kit yet" in message and "missing" in message, (
                name,
                message,
            )
        assert bridge.calls == [] and bridge.published == []


async def test_read_only_by_default(bridge, lamp):
    async with session(build(lamp)) as client:
        assert json.loads(await call(client, "state", which=["air"])) == {"air": {"co2_ppm": 612}}
        assert (await client.call_tool("robot_gesture", {"name": "nod"})).isError
        assert (await client.call_tool("lamp_gesture", {"name": "nod"})).isError
        assert (await client.call_tool("robot_state", {"extra": "x"})).isError
        assert not (await client.call_tool("robot_state", {"which": ["air"]})).isError
        assert "--allow-private" in await refusal(client, "camera_snapshot")
        assert "--allow-actions" in await refusal(client, "say", text="hello")
        assert "--allow-jobs" in await refusal(client, "agent_task", text="do work")
        assert "unexpected" in await refusal(client, "state", extra="x")
        await refusal(client, "wait_for", events=["lamp.said"])
        await refusal(client, "state", which=["voice/heard"])
        assert "voice/heard" not in bridge.subscribed()
        assert bridge.calls == [] and bridge.published == []


async def test_an_old_tool_name_runs_once_with_the_same_checks(bridge):
    FakeBody(bridge)
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot)) as client:
            old = await client.call_tool("lamp_say", {"text": "hello"})
            assert old.isError and "--allow-actions" in old.content[0].text
        async with session(build(robot, actions=True)) as client:
            assert (await client.call_tool("lamp_gesture", {"name": "nod", "extra": 1})).isError
            assert (await client.call_tool("lamp_gesture", {"name": 7})).isError
            assert bridge.calls == []
            answer = await client.call_tool("lamp_gesture", {"name": "nod"})
            assert not answer.isError and json.loads(answer.content[0].text)["state"] == "over"
    assert len(bridge.calls) == 1


async def test_voice_and_volume(bridge):
    bridge.add_service("actions/call", lambda _: {"ok": True, "level": 20})
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot, actions=True)) as client:
            await call(client, "say", text="hello", rephrase=True, wait=True)
            await call(client, "sound", name="hum")
            await call(client, "volume", to=0)
            await call(client, "volume", step="down")
            await call(client, "volume", mute=False)
            await refusal(client, "volume", to=0, step="up")
            await refusal(client, "volume", to=101)
            await refusal(client, "say", text="é" * 451)
    assert bridge.calls == [
        ("voice/say", {"text": "hello", "exact": False}),
        ("voice/say", {"cue": "hum"}),
        ("actions/call", {"name": "volume_to", "args": {"volume": 0}}),
        ("actions/call", {"name": "volume_step", "args": {"step": "down"}}),
        ("actions/call", {"name": "volume_muted", "args": {"muted": False}}),
    ]


async def test_dropped_is_an_error(bridge):
    bridge.add_service("voice/say", lambda _: {"outcome": "dropped", "why": "interrupted"})
    FakeBody(bridge, drop=True, why="asleep")
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot, actions=True)) as client:
            assert "interrupted" in await refusal(client, "say", text="hello")
            assert "asleep" in await refusal(client, "gesture", name="nod")


async def test_counts_and_eased_poses_reach_body(bridge):
    FakeBody(bridge)
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot, actions=True)) as client:
            assert json.loads(await call(client, "gesture", name="nod"))["state"] == "over"
            frames = [[0] * 5, [-10, 8, 11, 3, -2], [0] * 5]
            await call(client, "move", step_ms=800, frames=frames)
            assert bridge.calls[-1][1]["move"]["frames"] == frames
            await call(client, "move_poses", poses=[{"pitch": 5}])
            move = bridge.calls[-1][1]["move"]
            assert move["step_ms"] == 50
            assert min(row[0] for row in move["frames"]) == -57
            assert move["frames"][0] == move["frames"][-1] == [0] * 5
            await refusal(client, "move", step_ms=500, frames=[[0]] * 4)
            await refusal(client, "move_poses", poses=[{"foo": 2}])
            assert len(bridge.calls) == 3


async def test_lights_and_release(bridge):
    FakeBody(bridge)
    FakeRing(bridge)
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot, actions=True)) as client:
            assert json.loads(await call(client, "light", colour="warm", keep_for_s=35))["shown"]
            await call(client, "light", colour="blue", pattern="pulse")
            await call(client, "ring", rgb="#ff0000", brightness=50, fade_ms=1000)
            await refusal(client, "ring", pixels=["#abc"])
            wrong = await refusal(client, "ring", pixels=[[1, 2, 3]])
            assert "errors.pydantic.dev" not in wrong and "input_value" not in wrong and "pixels" in wrong, wrong
            await refusal(client, "light", colour="blue", pattern="breathe", level=1)
            assert "light released" in await call(client, "stop")  # it worked: not an error, and it says what it cannot stop
            await asyncio.to_thread(bridge.wait_for, lambda: len(bridge.published) >= 6)
            rows = [value for topic, value in bridge.published if topic == "light/request"]
            assert rows[-4]["pattern"] == {"kind": "pulse", "period_ms": 4000, "low": 1}
            assert rows[-2]["pixels"] == [[128, 0, 0]] * 32
            assert rows[-2]["fade_ms"] == 1000
            assert rows[-1]["claim"]["until_us"] < rows[-2]["claim"]["until_us"]
            assert all(row["claim"]["priority"] == "skill" for row in rows)


async def test_stdio_entrypoint(bridge):
    params = StdioServerParameters(
        command=sys.executable,
        args=["-m", "lamp_mcp", "--robot", f"127.0.0.1:{bridge.port}"],
    )
    async with (
        stdio_client(params) as (read, write),
        ClientSession(read, write) as client,
    ):
        init = await client.initialize()
        assert init.serverInfo.name == "lamp-mcp"
        assert init.capabilities.resources.subscribe
        assert len((await client.list_tools()).tools) == 37
        assert "612" in await call(client, "state", which=["air"])


async def test_light_state_is_one_light(bridge):
    # robot_state's "light" is one light, as before #11001: what the ring draws, else its base setting.
    bridge.add_topic("light/state", kept={"on": True, "colour": "white", "level": 4}, kind="latest")
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot)) as client:
            assert json.loads(await call(client, "state", which=["light"])) == {
                "light": {"on": True, "colour": "white", "level": 4}
            }
    bridge.add_topic("light/drawn", kept={"on": True, "colour": "blue", "level": 2}, kind="latest")
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot)) as client:
            assert json.loads(await call(client, "state", which=["light"])) == {
                "light": {"on": True, "colour": "blue", "level": 2}
            }


async def test_shipped_feelings(bridge):
    from importlib.resources import files
    from pathlib import Path

    FakeBody(bridge)
    FakeRing(bridge)
    bridge.emit("light/state", {"on": True, "colour": "white", "level": 4}, keep=True)
    with pai.connect("127.0.0.1", bridge.port) as robot:
        async with session(build(robot, actions=True)) as client:
            result = json.loads(await call(client, "express", feeling="glad", strength=0.25))
            assert result["motion"]["sent"] and result["light"]["requested"]
            assert bridge.calls[-1][1]["move"]["name"] == "glad-lift-50"
            await asyncio.to_thread(bridge.wait_for, lambda: len(bridge.published) > 0)
            request = bridge.published[-1][1]
            assert request["light"] == {"on": True, "colour": "warm", "level": 4}
            assert request["pattern"] == {"kind": "breathe", "low": 3, "period_ms": 6000}
            await refusal(client, "express", feeling="low", strength=2)
    source = Path(__file__).resolve().parents[3] / "skills/feelings/moves"
    for name in ("glad-lift.json", "low-droop.json", "perk.json"):
        assert files("lamp_mcp").joinpath(name).read_bytes() == (source / name).read_bytes()
