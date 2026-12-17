"""``pai mcp``: what an agent is offered under each flag, what is refused, and the stdio side."""

from __future__ import annotations

import base64
import io
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import pytest

from pai import cli, mcp_server, testing
from pai._catalog import catalog
from pai.mcp_server import Server
from pai.testing import FakeBody

SRC = Path(__file__).parent.parent / "src"
LOOKING = {"robot_topics", "robot_describe", "robot_read", "actions_tools", "apps_list", "skills_check", "skills_list", "skills_tools"}


def server(bridge, **flags):
    return Server(f"127.0.0.1:{bridge.port}", **flags)


def names(of: Server) -> set[str]:
    return {each["name"] for each in of.tools()}


def said(of: Server, tool: str, /, **args):
    result = of.result(tool, args)
    text = result["content"][0]["text"]
    assert not result["isError"], text
    return json.loads(text)


def refused(of: Server, tool: str, /, **args) -> str:
    result = of.result(tool, args)
    assert result["isError"], result
    return result["content"][0]["text"]


# -- the tables -------------------------------------------------------------------------------


def test_every_service_of_the_catalog_is_classified():
    """A new service fails here until someone says whether it only looks; until then it counts
    as an action."""
    offered = {name for name, entry in catalog()["services"].items() if "refused" not in entry}
    assert offered == set(mcp_server.READ_SERVICES) | set(mcp_server.ACTION_SERVICES)
    assert not mcp_server.READ_SERVICES & set(mcp_server.ACTION_SERVICES)
    assert mcp_server.PRIVATE_SERVICES <= offered and mcp_server.DESTRUCTIVE_SERVICES <= set(mcp_server.ACTION_SERVICES)


def test_every_topic_of_the_catalog_is_public_or_private():
    topics = set(catalog()["topics"])
    assert topics == mcp_server.PUBLIC_TOPICS | mcp_server.PRIVATE_TOPICS
    assert not mcp_server.PUBLIC_TOPICS & mcp_server.PRIVATE_TOPICS


@pytest.mark.parametrize("topic", ["voice/heard", "voice/said", "camera/jpeg", "humans/faces/tracked", "chat/in",
                                   "mic1/audio", "brain/events", "tasks/engines", "apps/gym/log", "my/own_topic"])
def test_words_pictures_faces_and_unknown_topics_are_private(topic):
    assert mcp_server.is_private_topic(topic)


# -- what is offered --------------------------------------------------------------------------


def test_with_no_flag_only_looking_is_offered_and_each_says_so():
    tools = Server("lamp-1a2b.local").tools()
    assert {each["name"] for each in tools} == LOOKING
    assert all(each["annotations"]["readOnlyHint"] for each in tools)


def test_with_actions_each_one_says_what_it_does():
    tools = {each["name"]: each for each in Server("lamp-1a2b.local", actions=True).tools()}
    assert tools["voice_say"]["description"].startswith("Speaks aloud")
    assert tools["body_mood"]["description"].startswith("Moves the robot")
    assert tools["apps_deploy"]["description"].startswith("Deploys")
    assert tools["apps_deploy"]["annotations"] == {"readOnlyHint": False, "destructiveHint": True, "openWorldHint": False}
    assert not tools["voice_say"]["annotations"]["readOnlyHint"]
    # Both flags are needed for what acts and gives people's words or faces.
    assert not {"eyes_who", "schedule_call", "tasks_call", "robot_socket", "apps_logs"} & set(tools)
    both = names(Server("lamp-1a2b.local", actions=True, private=True))
    assert {"eyes_who", "schedule_call", "tasks_call", "robot_socket", "apps_logs", "voice_say"} <= both
    assert "memory_call" not in both  # refused by the bridge: not offered at all


def test_a_tools_arguments_come_from_the_catalog():
    tools = {each["name"]: each["inputSchema"] for each in Server("x", actions=True, private=True).tools()}
    say = tools["voice_say"]
    assert say["properties"]["text"]["type"] == "string" and not say["additionalProperties"]
    assert (say["properties"]["priority"]["minimum"], say["properties"]["priority"]["maximum"]) == (0, 9)
    assert tools["body_gaze"]["properties"]["face"]["type"] == ["object", "null"]
    assert tools["schedule_call"]["additionalProperties"]  # its fields depend on the op
    jsonschema = pytest.importorskip("jsonschema")
    for name, schema in tools.items():
        jsonschema.Draft202012Validator.check_schema(schema)
        service = next((s for s in catalog()["services"] if mcp_server.tool_name(s) == name), None)
        example = (catalog()["services"].get(service) or {}).get("example", {}).get("request")
        if example is not None:
            jsonschema.validate(example, schema)


# -- calls ------------------------------------------------------------------------------------


def test_an_action_without_its_flag_is_refused_and_nothing_reaches_the_lamp(bridge):
    calls = []
    bridge.add_service("apps/stop", lambda request: calls.append(request) or {})
    looking = server(bridge)
    assert "--allow-actions" in refused(looking, "voice_say", text="Hi")
    assert "--allow-actions" in refused(looking, "apps_stop", name="x")
    assert "--allow-actions" in refused(looking, "robot_publish", topic="light/command", message={"on": True})
    assert "--allow-private" in refused(server(bridge, actions=True), "schedule_call", op="pending")
    assert "--allow-private" in refused(server(bridge, actions=True), "actions_call", name="list_reminders")
    assert not calls


def test_a_call_reaches_the_service_and_returns_its_answer(bridge):
    heard = []
    bridge.add_service("apps/stop", lambda request: heard.append(request) or {"name": request["name"], "state": "stopped"})
    acting = server(bridge, actions=True)
    try:
        assert said(acting, "apps_stop", name="gym") == {"name": "gym", "state": "stopped"}
        assert heard == [{"name": "gym"}]
        assert "unknown argument nme" in refused(acting, "apps_stop", nme="gym")
        assert heard == [{"name": "gym"}]
    finally:
        acting.close()


@pytest.mark.parametrize("robot_names", ["robot/", "lamp/"])
def test_a_renamed_tool_or_argument_answers_alike_in_either_spelling(bridge, monkeypatch, robot_names):
    """For one release lamp_<x> tools and lamp/ arguments answer as their robot_ and robot/ names:
    the same refusals, one call each, on a robot renamed or not yet (the bridge's old view)."""
    if robot_names == "lamp/":
        shown = testing.Client.json

        def as_not_renamed(peer, message):
            if "X-PAI-Names" in peer.ws.request.headers:
                del peer.ws.request.headers["X-PAI-Names"]
            shown(peer, message)

        monkeypatch.setattr(testing.Client, "json", as_not_renamed)
    bridge.add_topic("robot/health", kept={"level": "ok"}, kind="latest")
    bridge.add_service("robot/socket", lambda request: {"lines": [request["line"]]})
    acting, both = server(bridge, actions=True), server(bridge, actions=True, private=True)
    try:
        for of, args in [(acting, {"path": "/x.sock", "line": "hi"}), (both, {"path": "/x.sock", "nope": 1})]:
            assert refused(of, "lamp_socket", **args) == refused(of, "robot_socket", **args)
        assert "--allow-private" in refused(acting, "lamp_socket", path="/x.sock", line="hi")
        assert bridge.calls == []
        for tool in ("lamp_socket", "robot_socket"):
            assert said(both, tool, path="/x.sock", line="hi") == {"lines": ["hi"]}
        assert len(bridge.calls) == 2
        for name in ("lamp/health", "robot/health"):
            for tool in ("lamp_describe", "robot_describe"):
                assert said(acting, tool, name=name)["is"] == "topic"
            for tool in ("lamp_read", "robot_read"):
                assert said(acting, tool, topic=name)["messages"] == [{"level": "ok"}]
        assert refused(acting, "lamp_describe", name="lamp/nothing") == refused(acting, "robot_describe", name="lamp/nothing")
    finally:
        acting.close()
        both.close()


def test_a_topics_kept_value_is_read_and_a_private_one_is_not(bridge):
    looking = server(bridge)
    try:
        began = time.monotonic()
        assert said(looking, "robot_read", topic="air/state")["messages"] == [{"co2_ppm": 612}]
        assert time.monotonic() - began < 2.5  # one kept value ends the listening, not its 3 s
        assert "--allow-private" in refused(looking, "robot_read", topic="voice/heard")
        assert said(looking, "robot_read", topic="light/state", seconds=0.2)["messages"] == []
        assert "count" in refused(looking, "robot_read", topic="air/state", count=21)
    finally:
        looking.close()
    allowed = server(bridge, private=True)
    try:
        assert said(allowed, "robot_read", topic="voice/heard", seconds=0.2)["messages"] == []
    finally:
        allowed.close()


def test_topics_are_listed_with_the_lamps_own_and_without_a_lamp(bridge):
    bridge.add_topic("gym/reps", "json", kind="latest")
    looking = server(bridge)
    try:
        listed = {each["topic"]: each for each in said(looking, "robot_topics")["topics"]}
        assert listed["gym/reps"]["needs"] == "--allow-private"  # a program's own: not known to be harmless
        assert "needs" not in listed["air/state"]
    finally:
        looking.close()
    nobody = Server("127.0.0.1:1")
    answer = said(nobody, "robot_topics", filter="light/")
    assert "wasn't reached" in answer["note"] and any(each["topic"] == "light/state" for each in answer["topics"])
    assert said(nobody, "robot_describe", name="voice/say")["is"] == "service"
    assert "Check the address and network with pai doctor" in refused(nobody, "robot_read", topic="air/state")


def test_a_lamp_that_went_away_is_reached_again_by_the_next_call(bridge):
    looking = server(bridge)
    try:
        said(looking, "robot_read", topic="air/state")
        first = looking.lamp()
        bridge.drop_clients()
        bridge.wait_for(lambda: first.closed)
        assert said(looking, "robot_read", topic="air/state")["messages"] == [{"co2_ppm": 612}]
        assert looking.lamp() is not first
    finally:
        looking.close()


def test_a_long_answer_is_cut(bridge):
    bridge.add_service("apps/list", lambda request: {"apps": ["x" * 1000] * 100})
    looking = server(bridge)
    try:
        text = looking.result("apps_list", {})["content"][0]["text"]
        assert len(text) < mcp_server.MOST_RESULT + 100 and "(cut:" in text
    finally:
        looking.close()


# -- stdio ------------------------------------------------------------------------------------


def lm_mcp(*flags: str, lines: list[object]) -> list[dict]:
    env = {**os.environ, "PYTHONPATH": str(SRC), "PYTHONDONTWRITEBYTECODE": "1"}
    sent = b"".join((line if isinstance(line, bytes) else json.dumps(line).encode()) + b"\n" for line in lines)
    done = subprocess.run([sys.executable, "-m", "pai", "mcp", *flags], input=sent, capture_output=True, timeout=30, env=env)
    assert done.returncode == 0, done.stderr.decode()
    return [json.loads(line) for line in done.stdout.splitlines()]


def request(ident: int, method: str, **params):
    return {"jsonrpc": "2.0", "id": ident, "method": method, "params": params}


def test_stdio_answers_each_request_once_and_nothing_else(bridge):
    replies = lm_mcp(
        "--robot", f"127.0.0.1:{bridge.port}",
        lines=[
            request(1, "initialize", protocolVersion="2025-06-18", capabilities={}),
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            request(2, "ping"),
            request(3, "tools/list"),
            request(4, "tools/call", name="robot_read", arguments={"topic": "air/state"}),
            request(5, "tools/call", name="nothing_here"),
            request(6, "resources/list"),
            b"not json",
        ],
    )
    by_id = {each["id"]: each for each in replies}
    assert len(replies) == 7 and set(by_id) == {1, 2, 3, 4, 5, 6, None}
    assert by_id[1]["result"]["protocolVersion"] == "2025-06-18" and "Read-only" in by_id[1]["result"]["instructions"]
    assert by_id[2]["result"] == {}
    assert {each["name"] for each in by_id[3]["result"]["tools"]} == LOOKING
    assert json.loads(by_id[4]["result"]["content"][0]["text"])["messages"] == [{"co2_ppm": 612}]
    assert by_id[5]["error"]["code"] == -32602 and by_id[6]["error"]["code"] == -32601
    assert by_id[None]["error"]["code"] == -32700


def test_the_official_client_speaks_with_it(bridge):
    """The stdio side is written out here, so it is held to the MCP package's own client."""
    pytest.importorskip("mcp")
    import asyncio

    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    async def talk():
        params = StdioServerParameters(
            command=sys.executable,
            args=["-m", "pai", "mcp", "--robot", f"127.0.0.1:{bridge.port}", "--allow-actions"],
            env={**os.environ, "PYTHONPATH": str(SRC), "PYTHONDONTWRITEBYTECODE": "1"},
        )
        async with stdio_client(params) as (reading, writing), ClientSession(reading, writing) as session:
            hello = await session.initialize()
            tools = (await session.list_tools()).tools
            read = await session.call_tool("robot_read", {"topic": "air/state"})
            moved = await session.call_tool("body_mood", {"gesture": "nod"})
            await session.send_ping()
            return hello, tools, read, moved

    hello, tools, read, moved = asyncio.run(asyncio.wait_for(talk(), 30))
    assert hello.serverInfo.name == "pai-mcp"
    assert "voice_say" in {tool.name for tool in tools}
    assert not read.isError and json.loads(read.content[0].text)["messages"] == [{"co2_ppm": 612}]
    assert not moved.isError and json.loads(moved.content[0].text) == {"sent": True}


# -- pictures, permissions (Reviewer-lead's HOLD on #9775) -------------------------------------

JPEG = base64.b64encode(b"\xff\xd8" + bytes(range(256)) * 20 + b"\xff\xd9").decode()
FRAME = {"timestamp": {"sec": 1, "nsec": 0}, "frame_id": "camera", "data": JPEG, "format": "jpeg"}


def test_a_picture_is_given_as_its_size_even_with_private_allowed(bridge):
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kept=FRAME, kind="latest")
    bridge.add_topic("gym/photo", "json", kept={"shots": [{"image": "data:image/jpeg;base64," + JPEG}]}, kind="latest")
    allowed = server(bridge, private=True)
    try:
        for topic in ("camera/jpeg", "gym/photo"):
            result = allowed.result("robot_read", {"topic": topic})
            text = result["content"][0]["text"]
            assert not result["isError"] and len(result["content"]) == 1, text
            assert JPEG[:64] not in text and "omitted" in text and len(text) < 600, text
        assert said(allowed, "robot_read", topic="camera/jpeg")["messages"][0]["format"] == "jpeg"
    finally:
        allowed.close()


def test_the_picture_itself_only_when_asked_for_and_allowed(bridge):
    bridge.add_topic("camera/jpeg", "foxglove.CompressedImage", kept=FRAME, kind="latest")
    allowed = server(bridge, private=True)
    try:
        result = allowed.result("robot_read", {"topic": "camera/jpeg", "picture": True})
        assert not result["isError"], result
        words, picture = result["content"]
        assert JPEG[:64] not in words["text"]
        assert picture == {"type": "image", "data": JPEG, "mimeType": "image/jpeg"}
        assert "camera/jpeg" in refused(allowed, "robot_read", topic="air/state", picture=True)
        assert "count" in refused(allowed, "robot_read", topic="camera/jpeg", picture=True, count=5)
    finally:
        allowed.close()
    looking = server(bridge)
    try:
        assert "--allow-private" in refused(looking, "robot_read", topic="camera/jpeg", picture=True)
    finally:
        looking.close()
    offered = {each["name"]: each["inputSchema"]["properties"] for each in Server("x", private=True).tools()}
    assert "picture" in offered["robot_read"]
    assert "picture" not in {each["name"]: each for each in Server("x").tools()}["robot_read"]["inputSchema"]["properties"]


@pytest.mark.parametrize("topic", ["privacy/switch", "privacy/state", "voice/permission", "voice/camera_permit"])
def test_publishing_a_privacy_permission_needs_both_flags(bridge, topic):
    acting = server(bridge, actions=True)
    try:
        assert "--allow-private" in refused(acting, "robot_publish", topic=topic, message={})
        assert not bridge.count("publish")
    finally:
        acting.close()


def test_without_private_only_the_light_volume_and_setting_functions(bridge):
    calls = []
    bridge.add_service("actions/call", lambda request: calls.append(request["name"]) or {"ok": True})
    acting = server(bridge, actions=True)
    try:
        for name in ("light_on", "volume_up", "set_timer", "set_reminder"):
            said(acting, "actions_call", name=name)
        for name in ("list_reminders", "read_back_something_new"):
            assert "--allow-private" in refused(acting, "actions_call", name=name)
        assert calls == ["light_on", "volume_up", "set_timer", "set_reminder"]
    finally:
        acting.close()


def test_a_bug_inside_a_tool_is_not_said_as_no_such_tool(monkeypatch):
    looking = Server("x")
    monkeypatch.setattr(looking, "_describe", lambda name: {}["missing"])
    asked = json.dumps(request(1, "tools/call", name="robot_describe", arguments={"name": "light/state"})) + "\n"
    wrote = io.BytesIO()
    mcp_server.serve(looking, io.BytesIO(asked.encode()), wrote)
    reply = json.loads(wrote.getvalue())
    assert reply["error"]["code"] == -32603 and "no tool" not in reply["error"]["message"]


def test_a_gesture_the_body_drops_is_the_tools_error_and_one_it_plays_is_not(bridge):
    body = FakeBody(bridge, drop=True)
    acting = server(bridge, actions=True)
    body.fields = {"reason": "not a gesture this body has"}
    why = refused(acting, "body_mood", gesture="happy")
    assert "the body dropped happy: not a gesture this body has" in why
    body.drop = False
    assert said(acting, "body_mood", gesture="nod") == {"name": "nod", "state": "over"}


def test_try_calls_one_tool_and_lays_its_answer_out(bridge, capsys):
    bridge.add_service("apps/stop", lambda request: {"name": request["name"], "state": "stopped"})
    at = ["mcp", "--robot", f"127.0.0.1:{bridge.port}"]
    assert cli.main([*at, "--try", "apps_stop", '{"name": "gym"}', "--allow-actions"]) == 0
    assert capsys.readouterr().out == '{\n  "name": "gym",\n  "state": "stopped"\n}\n'
    assert cli.main([*at, "--try", "apps_stop", '{"name": "gym"}']) == 1  # the flag still holds
    assert capsys.readouterr().err.startswith("pai: apps_stop: ")
    assert cli.main([*at, "--try"]) == 0
    assert set(capsys.readouterr().out.split()) == LOOKING
    assert cli.main([*at, "--try", "no_such_tool"]) == 2
    assert "pai mcp --try lists them" in capsys.readouterr().err
    assert cli.main([*at, "--try", "apps_stop", "gym"]) == 2
    assert "aren't JSON" in capsys.readouterr().err
