"""Negative controls for the conformance verdict, without a robot or payload logs."""
import copy
import importlib.util
import json
import re
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import pytest

SPEC = importlib.util.spec_from_file_location("kit_conformance", Path(__file__).with_name("conformance.py"))
conformance = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(conformance)


class Listener:
    def __init__(self, client):
        self.client = client
        self.closed = False

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.closed = True

    def __iter__(self):
        if self.client.wrong_nonce:
            return iter([{"nonce": "stale", "stage": "readback"}])
        return iter([self.client.published[-1][1]])


class Client:
    def __init__(self):
        self.names = ["room/presence", "voice/heard"]
        self.advertised = list(conformance.REQUIRED_SERVICES)
        self.published = []
        self.called = []
        self.subscriptions = []
        self.wrong_nonce = False
        self.override = {}
        self.closed = False

    def topics(self):
        return [{"topic": name, "type": "json"} for name in self.names]

    def subscribe(self, name, callback, **kwargs):
        if name == "room/presence":
            callback({"private": "ROOM_SECRET"})
            callback({"private": "ROOM_SECRET"})
        sub = SimpleNamespace(closed=False)
        sub.close = lambda: setattr(sub, "closed", True)
        self.subscriptions.append(sub)
        return sub

    def publish(self, topic, payload):
        assert len(topic.encode()) <= 96
        assert all(re.fullmatch(r"[a-z][a-z0-9_]{0,31}", part) for part in topic.split("/"))
        if topic not in self.names:
            self.names.append(topic)
        self.published.append((topic, payload))

    def listen(self, *args, **kwargs):
        return Listener(self)

    def services(self):
        return self.advertised

    def call(self, name, request, **kwargs):
        self.called.append((name, request))
        if name in self.override:
            value = self.override[name]
            if isinstance(value, Exception):
                raise value
            return value
        return copy.deepcopy({
            "voice/say": {"outcome": "spoken"},
            "body/mood": {"sent": True}, "body/gaze": {"sent": True},
            "actions/tools": {"tools": []}, "skills/tools": {"tools": []},
            "actions/call": {"ok": True, "level": {"volume": 25, "raw": 20, "max_volume": 80}}, "skills/call": {"ok": True},
            "schedule/call": {"store_id": "fake", "items": 0},
            "memory/call": {"ok": True, "people": []}, "eyes/who": {"people": []},
            "tasks/call": {"store_id": "fake", "summary": {}},
            "robot/socket": {"lines": [{"store_id": "fake", "summary": {}}]},
        }[name])

    def think_fast(self, *args, **kwargs):
        self.called.append(("think/fast", {}))
        return self.override.get("think/fast", "MODEL_SECRET")

    def think_slow(self, *args, on_step, **kwargs):
        self.called.append(("think/slow", {}))
        on_step({"private": "AGENT_SECRET"})
        return self.override.get("think/slow", "MODEL_SECRET")

    def close(self):
        self.closed = True


def run(client, **kwargs):
    lines = []
    result = conformance.run(client, observe_seconds=0.001, timeout=0.05, slow_timeout=0.05,
                             emit=lines.append, **kwargs)
    return result, "\n".join(lines)


def test_complete_set_nonce_roundtrip_and_no_private_payloads():
    client = Client()
    result, output = run(client, live_topics=["room/presence"])
    assert result["passed"]
    assert set(name for name, _ in client.called) == set(conformance.REQUIRED_SERVICES)
    assert all(s.closed for s in client.subscriptions)
    assert client.published[0][1] != client.published[1][1]
    assert client.published[0][0].startswith("dev/tests/conformance/")
    assert "QUIET" in output
    for secret in ["ROOM_SECRET", "MODEL_SECRET", "AGENT_SECRET"]:
        assert secret not in output + json.dumps(result)


def test_missing_think_fast_cannot_shrink_passing_contract():
    client = Client()
    client.advertised.remove("think/fast")
    result, output = run(client)
    assert not result["passed"]
    assert 'FAIL "service/think/fast" required_service_not_advertised' in output
    assert "think/slow" in [name for name, _ in client.called]


@pytest.mark.parametrize("service,reply", [
    ("voice/say", {"outcome": "dropped"}),
    ("body/mood", {"sent": False}),
    ("actions/call", {"ok": False, "error": "PRIVATE_ERROR"}),
    ("actions/tools", {"tools": "not a list"}),
    ("skills/call", {"error": "PRIVATE_ERROR"}),
    ("schedule/call", {"store_id": "fake", "items": True}),
    ("memory/call", None),
    ("eyes/who", {"people": None}),
    ("tasks/call", {"store_id": "fake"}),
    ("robot/socket", {"lines": [{"error": "PRIVATE_ERROR"}]}),
    ("robot/socket", {"lines": [{"store_id": "fake", "summary": {}}], "timed_out": True}),
    ("think/fast", ""), ("think/slow", None),
    ("voice/say", TimeoutError("PRIVATE_ERROR")),
])
def test_error_or_wrong_shape_is_failure_without_dumping_reply(service, reply):
    client = Client()
    client.override[service] = reply
    result, output = run(client)
    assert not result["passed"]
    assert f'FAIL "service/{service}"' in output
    assert "PRIVATE_ERROR" not in output + json.dumps(result)


@pytest.mark.parametrize("people", [None, "not-an-array", {}, True, 0])
def test_memory_status_requires_people_array(people):
    client = Client()
    client.override["memory/call"] = {"ok": True, "people": people}
    result, output = run(client)
    assert not result["passed"]
    assert 'FAIL "service/memory/call" unexpected_or_error_reply' in output


@pytest.mark.parametrize("service", ["memory/call", "actions/call"])
def test_success_flag_without_required_fields_fails(service):
    client = Client()
    client.override[service] = {"ok": True}
    result, output = run(client)
    assert not result["passed"]
    assert f'FAIL "service/{service}" unexpected_or_error_reply' in output


@pytest.mark.parametrize("level", [None, "not-a-level", 20, [], {}])
def test_volume_level_requires_structure(level):
    client = Client()
    client.override["actions/call"] = {"ok": True, "level": level}
    result, output = run(client)
    assert not result["passed"]
    assert 'FAIL "service/actions/call" unexpected_or_error_reply' in output


@pytest.mark.parametrize("field", ["volume", "raw", "max_volume"])
@pytest.mark.parametrize("value", [None, True, "20", 20.0, -1, 256])
def test_volume_level_requires_unsigned_byte_fields(field, value):
    client = Client()
    level = {"volume": 25, "raw": 20, "max_volume": 80}
    if value is None:
        del level[field]
    else:
        level[field] = value
    client.override["actions/call"] = {"ok": True, "level": level}
    result, output = run(client)
    assert not result["passed"]
    assert 'FAIL "service/actions/call" unexpected_or_error_reply' in output


@pytest.mark.parametrize("raw", [0, 20, 100])
def test_native_volume_level_and_memory_status_shapes_pass(raw):
    client = Client()
    # A read may exceed the current ceiling; observing volume must not change it.
    client.override["actions/call"] = {
        "ok": True, "level": {"volume": min(100, (raw * 100 + 40) // 80),
                               "raw": raw, "max_volume": 80}}
    result, _ = run(client)
    assert result["passed"]


def test_wrong_nonce_is_not_readback():
    client = Client()
    client.wrong_nonce = True
    result, output = run(client)
    assert not result["passed"]
    assert 'FAIL "publish/readback"' in output


def test_required_live_topic_missing_or_quiet_fails():
    for topic in ["missing/topic", "voice/heard"]:
        result, output = run(Client(), live_topics=[topic])
        assert not result["passed"]
        assert f'FAIL "topic/{topic}"' in output


def test_extra_service_is_not_silently_skipped():
    client = Client()
    client.advertised.append("new/mutation")
    result, output = run(client)
    assert not result["passed"]
    assert "no_reviewed_safe_request_for_extra_service" in output
    assert "new/mutation" not in [name for name, _ in client.called]


def test_empty_duplicate_and_excessive_topic_inventory_fail():
    for names in [[], ["same", "same"], [str(i) for i in range(257)]]:
        client = Client()
        client.names = names
        result, _ = run(client)
        assert not result["passed"]
        assert all(s.closed for s in client.subscriptions)


def test_duplicate_service_inventory_fails():
    client = Client()
    client.advertised.append("voice/say")
    result, _ = run(client)
    assert not result["passed"]


def test_cli_failure_exit_and_new_report(tmp_path, capsys):
    client = Client()
    client.advertised.remove("think/fast")
    output = tmp_path / "report.json"
    with mock.patch.object(conformance.importlib, "import_module", return_value=SimpleNamespace(connect=lambda *a, **kw: client)):
        assert conformance.main(["127.0.0.1", "--observe-seconds", "0.001", "--report", str(output)]) == 1
    assert client.closed
    assert json.loads(output.read_text())["passed"] is False
    assert "FAIL conformance" in capsys.readouterr().out


def test_existing_report_refuses_before_any_connection(tmp_path):
    output = tmp_path / "report.json"
    output.write_text("original")
    with mock.patch.object(conformance.importlib, "import_module") as imported:
        with pytest.raises(FileExistsError):
            conformance.main(["127.0.0.1", "--report", str(output)])
    imported.assert_not_called()
    assert output.read_text() == "original"


@pytest.mark.parametrize("value", ["0", "-1", "nan", "inf", "601"])
def test_timeout_bounds(value):
    with pytest.raises(Exception):
        conformance.bounded_seconds(value)


def test_digit_leading_randomness_still_makes_a_valid_bus_topic():
    client = Client()
    with mock.patch.object(conformance.secrets, "token_hex", side_effect=["0" * 24, "1" * 32]):
        result, _ = run(client)
    assert result["passed"]
    assert client.published[0][0].endswith("/run_" + "0" * 24)


def test_cli_suppresses_sdk_status_payloads_and_restores_logging(capsys):
    client = Client()
    logger = conformance.logging.getLogger("pai")
    before = logger.disabled

    def connect(*args, **kwargs):
        logger.error("PRIVATE_STATUS_PAYLOAD")
        return client

    with mock.patch.object(conformance.importlib, "import_module", return_value=SimpleNamespace(connect=connect)):
        assert conformance.main(["127.0.0.1", "--observe-seconds", "0.001"]) == 0
    captured = capsys.readouterr()
    assert "PRIVATE_STATUS_PAYLOAD" not in captured.out + captured.err
    assert logger.disabled == before


def test_cli_close_failure_is_reported_without_losing_json(tmp_path, capsys):
    client = Client()
    client.close = mock.Mock(side_effect=RuntimeError("PRIVATE_CLOSE"))
    output = tmp_path / "close.json"
    with mock.patch.object(conformance.importlib, "import_module", return_value=SimpleNamespace(connect=lambda *a, **kw: client)):
        assert conformance.main(["127.0.0.1", "--observe-seconds", "0.001", "--report", str(output)]) == 1
    result = json.loads(output.read_text())
    assert result["passed"] is False
    assert result["rows"][-1]["check"] == "close"
    assert "PRIVATE_CLOSE" not in output.read_text() + capsys.readouterr().out


def test_limited_live_cli_permits_only_one_word_and_nod_mutations(tmp_path):
    client = Client()
    output = tmp_path / "limited.json"
    with mock.patch.object(conformance.importlib, "import_module", return_value=SimpleNamespace(connect=lambda *a, **kw: client)):
        assert conformance.main(["127.0.0.1", "--limited-live", "--observe-seconds", "0.001", "--report", str(output)]) == 1
    assert client.closed and not client.published
    calls = dict(client.called)
    assert len(client.called) == len(calls) == 11
    assert calls["voice/say"] == {"text": "Hello", "expires_in_ms": 5000}
    assert calls["body/mood"] == {"gesture": "nod"}
    assert not set(calls) & {"body/gaze", "skills/call", "think/slow"}
    result = json.loads(output.read_text())
    assert result["passed"] is False
    omitted = {r["check"] for r in result["rows"] if r["detail"] == "not_run_read_only_scope"}
    assert omitted == {"publish/readback", "service/body/gaze", "service/skills/call", "service/think/slow"}
