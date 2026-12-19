"""The recorder and the comparer, against pai.testing: no lamp. `pytest os/tools/guide-parity`."""

from __future__ import annotations

import json
import os
import re
import struct
import subprocess
import sys
import time
from contextlib import nullcontext
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pai  # noqa: E402
from pai.testing import FakeBody, FakeRing, lamp_bridge  # noqa: E402

from compare import compare, normal, shape  # noqa: E402
from programs import DEV, PROGRAMS  # noqa: E402
import run  # noqa: E402
from relay import Relay, _Link  # noqa: E402
from run import asked_to_sit, failure, fill_room, hide_words, kept, light, own_light, put_back, report, source, stand, still  # noqa: E402
from scenarios import SCENARIOS  # noqa: E402


@pytest.fixture
def bridge():
    made = lamp_bridge(fast=True)
    yield made
    made.close()


def test_it_keeps_what_the_program_asks_in_order_and_the_lamp_still_gets_it(bridge):
    relay = Relay(f"127.0.0.1:{bridge.port}")
    try:
        with pai.connect(f"127.0.0.1:{relay.port}") as here:
            assert here.call("body/mood", {"gesture": "nod"}) == {"sent": True}
            here.publish("guide/hello", {"stage": "ready"})
            bridge.wait_for(lambda: bridge.published)
    finally:
        relay.close()
    assert [(a["kind"], a["name"], a["payload"]) for a in relay.actions] == [
        ("call", "body/mood", {"gesture": "nod"}),
        ("publish", "guide/hello", {"stage": "ready"}),
    ]
    assert bridge.calls == [("body/mood", {"gesture": "nod"})]


def test_a_scripted_sense_replaces_the_lamps_and_never_reaches_its_bus(bridge):
    relay = Relay(f"127.0.0.1:{bridge.port}", SCENARIOS["arrive"])
    try:
        with pai.connect(f"127.0.0.1:{relay.port}") as here:
            with here.listen("room/presence", timeout=5, queue_size=8) as messages:
                first = next(messages)
    finally:
        relay.close()
    assert first["someone"] is False and first["nobody_s"] >= 600  # the lamp's own kept value says someone
    assert bridge.published == [] and "room/presence" not in bridge.subscribed()


def test_a_replayed_sense_is_kept_and_never_reaches_the_lamps_bus(bridge):
    relay = Relay(f"127.0.0.1:{bridge.port}", SCENARIOS["arrive"])
    try:
        with pai.connect(f"127.0.0.1:{relay.port}") as here:
            here.publish("room/presence", {"someone": True, "nobody_s": 0})
            here.publish("guide/after", {})
            bridge.wait_for(lambda: bridge.published)
    finally:
        relay.close()
    assert [a["name"] for a in relay.actions] == ["room/presence", "guide/after"]
    assert [topic for topic, _ in bridge.published] == ["guide/after"]


@pytest.mark.parametrize("before", [{"on": True, "colour": "blue", "level": 4},
                                    {"on": False, "colour": "orange", "level": 1}])
def test_the_lamps_whole_light_is_put_back(bridge, before):
    FakeRing(bridge)
    address = f"127.0.0.1:{bridge.port}"
    put_back(address, before)
    assert {k: own_light(address)[k] for k in before} == before


def test_a_light_that_cannot_be_set_is_said_and_does_not_end_the_run(bridge, monkeypatch):
    def fails(*_, **__):
        raise pai.ServiceError("actions/call failed: no such socket")
    monkeypatch.setattr(pai.Lamp, "services", lambda *_, **__: ["actions/call"])
    monkeypatch.setattr(pai.Lamp, "call", fails)
    assert "no such socket" in light(f"127.0.0.1:{bridge.port}", True, "warm")


@pytest.mark.parametrize("moving_for, read_at", [(0.0, 2.0), (5.0, 7.0), (100.0, 30.0)])
def test_the_end_pose_is_read_once_the_joints_are_still_for_two_seconds_or_at_the_cap(moving_for, read_at):
    now = [0.0]

    def poses():  # one every 0.5 s, the head moving until `moving_for`
        while True:
            yield {"head_pitch": min(now[0], moving_for) * 0.05, "elbow": 0.001 * (now[0] % 1)}
            now[0] += 0.5

    pose = still(poses(), clock=lambda: now[0])
    assert (now[0], pose["head_pitch"]) == (read_at, min(read_at, moving_for) * 0.05)


def test_every_row_starts_with_the_lamp_stood_up(bridge):
    assert stand(f"127.0.0.1:{bridge.port}") is None
    (service, request), = bridge.calls
    assert service == "body/mood" and request["move"]["name"] == "parity-stand"
    assert {count for frame in request["move"]["frames"] for count in frame} == {0}


def test_an_agents_answer_is_known_as_a_models_words(bridge):
    relay = Relay(f"127.0.0.1:{bridge.port}")
    try:
        link = object.__new__(_Link)
        link.relay, link.services = relay, {}
        event = json.dumps({"task_id": "7", "state": "finished", "answer": " Dim the lights, then read.\n"})
        link._note_words(struct.pack("<BIQ", 1, 1, 0) + event.encode())
    finally:
        relay.close()
    assert "Dim the lights, then read." in relay.model_texts


def test_a_models_words_cut_or_joined_onto_one_line_are_still_its_words():
    answer = {"Dim the lights\nand settle in with a warm drink.\nFinish with a slow stretch."}
    said = "Dim the lights and settle in with a warm drink."
    assert hide_words(said, answer, set()) == shape(said)
    assert hide_words("warm", answer, set()) == "warm"  # a program's own short word stays


def test_a_virtual_room_gets_a_person_or_says_why_not(monkeypatch):
    asked = []

    def ran(command, **_):
        asked.append(command[2:])
        return subprocess.CompletedProcess(command, len(asked) - 1, "", "no virtual lamp is running")

    monkeypatch.setattr(subprocess, "run", ran)
    assert fill_room() is None and fill_room() == "no virtual lamp is running"
    assert asked == [["sim", "people", "1"]] * 2


@pytest.mark.parametrize("virtual, real, same", [(301, 302, True), (300, 320, True), (300, 321, False),
                                                 (2000, 2040, True), (2000, 2050, False)])
def test_a_beat_may_differ_by_2_percent_or_20_ms(virtual, real, same):
    def danced(step_ms):
        return recording(actions=[{"t": 0.0, "kind": "call", "name": "body/mood", "payload": {"step_ms": step_ms}}])
    assert (compare(danced(virtual), danced(real)) == []) is same


def test_a_program_that_looks_once_a_second_may_be_a_look_apart():
    def run(second):
        return recording(actions=[{"t": 0.0, "kind": "publish", "name": "a", "payload": {}},
                                  {"t": second, "kind": "publish", "name": "b", "payload": {}}])
    assert compare(run(5.002), run(4.0))
    assert compare(run(5.002), run(4.0), tick=1.0) == []
    assert compare(run(6.1), run(4.0), tick=1.0)
    assert next(p for p in PROGRAMS if p.id == "p4-focus-buddy").tick == 1.0
    # p4-turn-to-face sends a gaze at most every 0.5 s: its last gap before the clearing one is the beat's phase.
    assert next(p for p in PROGRAMS if p.id == "p4-turn-to-face").tick == 0.5
    far = recording(actions=[{"t": 0.0, "kind": "call", "name": "body/gaze", "payload": {}},
                             {"t": 0.64, "kind": "call", "name": "body/gaze", "payload": {}}])
    near = recording(actions=[{"t": 0.0, "kind": "call", "name": "body/gaze", "payload": {}},
                              {"t": 0.1, "kind": "call", "name": "body/gaze", "payload": {}}])
    assert compare(far, near)
    assert compare(far, near, tick=0.5) == []


@pytest.mark.parametrize("difference, code, strict, fails", [
    ([], 0, False, False),
    (["joint elbow"], 0, False, False),   # said, and the run goes on: the number is not yet 28
    (["joint elbow"], 0, True, True),
    (["exit"], 1, False, True),           # the program itself broke on the virtual lamp
])
def test_a_difference_fails_a_run_only_when_strict_and_a_broken_program_always(difference, code, strict, fails):
    assert failure(difference, {"exit": code}, {"exit": 0}, None, strict) is fails


def test_a_known_row_never_fails_and_an_exit_the_real_lamp_had_too_is_not_broken():
    assert failure(["exit"], {"exit": 1}, {"exit": 0}, "no camera", True) is False
    assert failure([], {"exit": [0, 1]}, {"exit": [0, 1]}, None, False) is False


def test_the_count_heads_the_report_and_the_ci_jobs_summary(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(tmp_path / "summary.md"))
    report(["py01: match", "py08: DIFFERS: exit"], 1, 2, "pai sim")
    assert capsys.readouterr().out.startswith("py01: match\npy08: DIFFERS: exit\n1 of 2 match (pai sim against the recordings)\n")
    assert (tmp_path / "summary.md").read_text() == (
        "**1 of 2 match** (pai sim against the recordings)\n\n- py08: DIFFERS: exit\n")


@pytest.mark.parametrize("kept_value, refused", [({"share": 30}, True), ({"share": 100}, False), (None, False)])
def test_a_lamp_asked_to_sit_is_not_recorded_and_says_why(bridge, monkeypatch, kept_value, refused):
    def latest(_, topic, **__):
        assert topic == "body/stand_asked"
        if kept_value is None:
            raise pai.Timeout("nothing kept")
        return kept_value
    monkeypatch.setattr(pai.Lamp, "latest", latest)
    why = asked_to_sit(f"127.0.0.1:{bridge.port}")
    assert ("30%" in why and "back to normal" in why) if refused else why is None


def test_a_real_run_stops_before_a_row_while_the_lamp_is_asked_to_sit(monkeypatch, tmp_path, capsys):
    monkeypatch.setattr(run, "asked_to_sit", lambda _: "asked to stand at 30%")
    monkeypatch.setattr(run, "own_light", lambda _: None)
    monkeypatch.setattr(run, "record", lambda *_: pytest.fail("a row was recorded"))
    monkeypatch.setattr(sys, "argv", ["run.py", "py05", "--lamp", "lamp:8765", "--real", str(tmp_path)])
    assert run.main() == 1
    assert "py05: NOT RECORDED: asked to stand at 30%" in capsys.readouterr().out and not list(tmp_path.iterdir())


def recording(**change):
    base = {"exit": 0, "actions": [{"t": 0.0, "kind": "call", "name": "body/mood", "payload": {"pitch": 3}},
                                   {"t": 2.0, "kind": "call", "name": "voice/say", "payload": {"text": "Hello"}}],
            "end": {"joints": {"base_yaw": 0.0}, "light": {"colour": "warm"}}}
    return {**base, **change}


@pytest.mark.parametrize("yaws,away", [([0.19, -0.04], None), ([0.19, 0.19], 0.19), ([-0.034], None)])
def test_a_base_turned_to_someone_is_waited_for(yaws, away):
    assert run.turned_away({"base_yaw": yaw} for yaw in yaws) == away


def test_a_base_that_stays_turned_ends_the_wait_after_a_minute():
    ticks = iter([0.0, 30.0, 61.0])
    poses = iter([{"base_yaw": 0.19}] * 9)
    assert run.turned_away(poses, lambda: next(ticks)) == 0.19
    assert len(list(poses)) == 7


@pytest.mark.parametrize("argv,failed", [([], 0), (["--virtual", "127.0.0.1:1"], 1)])
def test_lm_sims_known_rows_are_not_excused_on_the_container(monkeypatch, tmp_path, capsys, argv, failed):
    kept = json.loads((run.HERE / "real" / "py07.json").read_text())
    monkeypatch.setattr(run, "record", lambda *_: {**kept, "exit": 1})
    monkeypatch.setattr(run, "fill_room", lambda: None)
    monkeypatch.setattr(run, "Simulated", lambda: nullcontext("pai sim"))
    monkeypatch.setattr(sys, "argv", ["run.py", *argv, "py07"])
    assert run.main() == failed
    assert ("(known:" in capsys.readouterr().out) == (not failed)


@pytest.mark.parametrize("on_github", [False, True])
def test_a_strict_run_ends_by_naming_each_failed_row_its_program_and_what_differed(
        monkeypatch, capsys, on_github):
    kept = json.loads((run.HERE / "real" / "py01.json").read_text())
    extra = {**kept, "actions": [*kept["actions"], {"t": 9.0, "kind": "publish", "name": "focus/state", "payload": {}}]}
    monkeypatch.setattr(run, "record", lambda *_: extra)
    monkeypatch.setattr(run, "fill_room", lambda: None)
    monkeypatch.setattr(run, "Simulated", lambda: nullcontext("pai sim"))
    monkeypatch.setattr(sys, "argv", ["run.py", "--strict", "py01"])
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    monkeypatch.setenv("GITHUB_ACTIONS", "true") if on_github else monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    assert run.main() == 1
    out = capsys.readouterr().out
    count = len(kept["actions"])
    why = (f"py01 (sdk/guide/tutorials/01-connect.md): actions: {count + 1} virtual, {count} real; "
           f"first differ at [{count}]: publish focus/state virtual, nothing real")
    assert out.rstrip().splitlines()[-1] == (f"::error title=guide parity py01::{why}" if on_github else f"  {why}")
    assert "1 row(s) failed this run:" in out


def test_one_more_of_a_repeated_action_is_the_same_and_nothing_else_is():
    two = recording()["actions"]
    edge = f"{two[1]['kind']} {two[1]['name']}"
    more = recording(actions=[*two, {**two[1], "t": two[1]["t"] + 0.5}])
    assert compare(more, recording(), edge=edge) == [] and compare(recording(), more, edge=edge) == []
    assert compare(more, recording())  # only for a row that names it
    after = {"t": two[1]["t"] + 1.5, "kind": "publish", "name": "done", "payload": {}}
    ended = recording(actions=[*two, after])
    assert compare(recording(actions=[*more["actions"], after]), ended, edge=edge) == []  # in the middle too
    assert compare(recording(actions=[*two, {**two[1], "payload": {"x": 9}}, after]), ended, edge=edge)  # not a repeat
    twice = recording(actions=[*more["actions"], {**two[1], "t": two[1]["t"] + 1.0}])
    assert compare(twice, recording(), edge=edge)
    assert compare(recording(actions=[*two, {**two[1], "name": "other"}]), recording(), edge=edge)


@pytest.mark.parametrize("shoulder_only", [True, False])
def test_a_strict_run_on_the_container_excuses_only_a_rows_known_differences(monkeypatch, capsys, shoulder_only):
    kept = json.loads((run.HERE / "real" / "p4-focus-buddy.json").read_text())
    joints = {**kept["end"]["joints"], "shoulder": kept["end"]["joints"]["shoulder"] - 0.07}
    if not shoulder_only:
        joints["elbow"] -= 0.07
    monkeypatch.setattr(run, "record", lambda *_: {**kept, "end": {**kept["end"], "joints": joints}})
    monkeypatch.setattr(run, "fill_room", lambda: None)
    monkeypatch.setattr(sys, "argv", ["run.py", "--strict", "--virtual", "ws://lamp", "p4-focus-buddy"])
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    assert run.main() == (0 if shoulder_only else 1)
    out = capsys.readouterr().out
    assert ("(known: the shoulder" in out) == shoulder_only
    if not shoulder_only:
        last = out.rstrip().splitlines()[-1]
        assert "joint elbow at the end" in last and "joint shoulder" not in last


def test_a_gap_that_differs_says_what_was_allowed():
    later = [recording()["actions"][0], {**recording()["actions"][1], "t": 5.0}]
    assert any("(allowed " in line for line in compare(recording(actions=later), recording()))


def test_the_same_run_matches():
    assert compare(recording(), recording()) == []


@pytest.mark.parametrize("change", [
    {"exit": 1},
    {"actions": recording()["actions"][::-1]},
    {"actions": [recording()["actions"][0], {**recording()["actions"][1], "t": 5.0}]},
    {"actions": [{**recording()["actions"][0], "payload": {"pitch": 7}}, recording()["actions"][1]]},
    {"end": {"joints": {"base_yaw": 0.1}, "light": {"colour": "warm"}}},
    {"end": {"joints": {"base_yaw": 0.0}, "light": {"colour": "red"}}},
])
def test_a_difference_is_said(change):
    assert compare(recording(**change), recording())


def test_models_words_are_their_shape_and_heard_words_are_not_kept():
    actions = [{"payload": {"text": "A made line."}}, {"payload": {"echo": ["what was said"]}}]
    assert hide_words(actions, {"A made line."}, {"what was said"}) == [
        {"payload": {"text": shape("A made line.")}}, {"payload": {"echo": ["<heard>"]}}]
    assert hide_words("You said what was said.", set(), {"what was said"}) == "<heard>"


def test_a_runs_own_ids_are_dropped():
    assert normal({"id": 7, "topic": "a/run_e72e1239", "claim": {"until_us": 5, "source": "x"}}) == {
        "topic": "a/run_#", "claim": {"source": "x"}}
    assert normal(["skill:hello-nod#0a1b2c-3", "It is 19:25."]) == ["skill:hello-nod##", "It is HH:MM."]


def test_a_lamps_boot_id_is_not_a_difference():
    def claim(boot):
        return recording(actions=[{"t": 0.0, "kind": "publish", "name": "light/request",
                                   "payload": {"claim": {"source": "x", "clock_id": boot}}}])
    assert compare(claim("one-boot"), claim("another-boot")) == []


def test_a_programs_own_words_stay_when_the_models_answer_is_in_them():
    asked = {"t": 0.0, "kind": "call", "name": "think/fast", "payload": {"prompt": "Reply with the word Hello."},
             "answered": frozenset()}  # sent before the model had said anything
    said = {"t": 1.0, "kind": "call", "name": "voice/say", "payload": {"text": "Hello"},
            "answered": frozenset({"Hello"})}
    assert kept([asked, said], set()) == [
        {"t": 0.0, "kind": "call", "name": "think/fast", "payload": {"prompt": "Reply with the word Hello."}},
        {"t": 1.0, "kind": "call", "name": "voice/say", "payload": {"text": shape("Hello")}}]


def test_a_cli_page_is_its_lm_lines_without_finding_a_lamp_or_opening_a_browser():
    lines = source(next(p for p in PROGRAMS if p.id == "cli01")).splitlines()
    assert lines == ["pai doctor", "pai ls"]
    assert source(next(p for p in PROGRAMS if p.id == "cli08")) == "pai mirror --no-open\n"


# These two lessons require a second terminal changing live sensors. Exercise
# their reflexes here and in sdk/guide/tutorials/tests/test_tutorials.py.
SENSES_CLI = "guide/tutorials/cli/09-senses.md"
SENSES_PYTHON = "guide/tutorials/10-senses.md"


def test_every_row_has_its_program_and_every_lesson_a_row_or_interactive_test():
    for program in PROGRAMS:
        assert source(program).strip(), program.id
    lessons = {f"guide/tutorials/{p.name}" for p in (DEV / "guide" / "tutorials").glob("[0-9][0-9]-*.md")}
    pages = {f"guide/tutorials/cli/{p.name}" for p in (DEV / "guide" / "tutorials" / "cli").glob("[0-9][0-9]-*.md")}
    assert lessons | pages <= {p.path for p in PROGRAMS} | {SENSES_CLI, SENSES_PYTHON}


def test_terminal_senses_only_a_pet_triggers_the_nod():
    page = (DEV / SENSES_CLI).read_text()
    readings, reflex, pet = re.findall(r"^```sh\n(.*?)^```", page, re.M | re.S)
    assert pet.strip() == "pai sim touch pet"
    assert pet in (DEV / SENSES_PYTHON).read_text()
    bridge = lamp_bridge(fast=True)
    try:
        FakeBody(bridge)
        bridge.add_topic("ears/level", kept={"level_db": -58}, kind="latest")
        bridge.add_topic("controls/touch", kind="event")
        bridge.add_topic("controls/pet", kind="event")
        env = dict(os.environ, ROBOT=f"127.0.0.1:{bridge.port}")
        result = subprocess.run(["bash", "-ec", readings], env=env, text=True,
                                capture_output=True, check=True, timeout=15)
        assert "co2_ppm" in result.stdout and "level_db" in result.stdout
        with subprocess.Popen(["bash", "-ec", reflex], env=env, text=True, stdout=subprocess.PIPE) as proc:
            try:
                deadline = time.monotonic() + 10
                while "controls/pet" not in bridge.subscribed():
                    assert proc.poll() is None and time.monotonic() < deadline
                    time.sleep(0.01)
                bridge.emit("controls/touch", {"source": "head"})
                assert not bridge.calls
                bridge.emit("controls/pet", {"contact_id": 4})
                out, _ = proc.communicate(timeout=15)
                assert proc.returncode == 0 and "played nod" in out
                assert bridge.calls == [("body/mood", {"gesture": "nod"})]
            finally:
                if proc.poll() is None:
                    proc.kill()
    finally:
        bridge.close()


def test_a_cli_page_counts_the_lm_commands_in_each_gap_between_actions():
    from run import commands_in_gaps

    by_id = {program.id: program for program in PROGRAMS}
    assert commands_in_gaps(by_id["cli04"]) == (2, 1)  # echo + pub, then pub
    assert commands_in_gaps(by_id["cli05"]) == (2, 1, 1)  # echo + call, call, call
    assert commands_in_gaps(by_id["py01"]) == ()


def test_the_real_gap_may_be_longer_by_the_links_cost_per_command_and_never_the_other_way():
    def run(*times):
        return {"program": "x", "exit": [0], "end": {}, "actions": [
            {"t": t, "kind": "call", "name": "n", "payload": {}} for t in times]}

    assert compare(run(0, 1.0), run(0, 1.5)) == []  # within 0.5 s
    assert compare(run(0, 1.0), run(0, 1.9))  # 0.9 s more: refused without the allowance
    assert compare(run(0, 1.0), run(0, 1.9), link=0.2, commands=(2,)) == []  # 0.5 + 2 x 0.2
    assert compare(run(0, 1.0), run(0, 2.1), link=0.2, commands=(2,))  # still too far
    assert compare(run(0, 1.9), run(0, 1.0), link=0.2, commands=(2,))  # virtual slower: no allowance


def test_a_failed_row_says_what_its_program_printed_last(tmp_path, capsys, monkeypatch):
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    with open(tmp_path / "out", "w+b") as output:
        code = run.launch([sys.executable, "-c", "import sys\nfor n in range(30): print(n)\n"
                           "print('::error::the body: dropped', file=sys.stderr)\nsys.exit(1)"],
                          str(tmp_path), {"PYTHONUNBUFFERED": "1"}, 10, output)
        lines = run.tail(output)
    assert code == 1 and len(lines) == run.OUTPUT_LINES and lines[-1] == "::error::the body: dropped"
    run.name_failures([(PROGRAMS[0], "exit: 1 virtual, 0 real")], {PROGRAMS[0].id: lines})
    assert "\n    | ::error::the body: dropped" in capsys.readouterr().out


def test_renamed_command_keeps_only_the_same_arguments(monkeypatch):
    program = next(p for p in PROGRAMS if p.id == "cli01")
    monkeypatch.setattr(run, "source", lambda _: "lm doctor\n")
    old = run.digest(program)
    monkeypatch.setattr(run, "source", lambda _: "pai doctor\n")
    assert run.matches_recording(program, old, run.digest(program))
    monkeypatch.setattr(run, "source", lambda _: "pai doctor --features\n")
    assert not run.matches_recording(program, old, run.digest(program))


@pytest.mark.parametrize("case", ["steady", "warning", "lowered", "volume", "words", "changed", "drift"])
def test_py07_capture_is_a_fresh_checked_pair(monkeypatch, tmp_path, case):
    import capture_py07 as capture

    calls = []
    target = tmp_path / "pair"

    def fake(command, **kwargs):
        assert command[1:5] == [str(run.HERE / "run.py"), "--lamp", "fake:8765", "--real"]
        assert command[-1] == "py07"
        folder = Path(command[-2])
        assert folder != run.REAL and folder not in calls
        calls.append(folder)
        row = json.loads((run.REAL / "py07.json").read_text())
        row["source"] = run.digest(capture.ROW)
        if case == "words":
            row["output"] = ["private"]
        if case == "changed":
            row["source"] = "stale"
        if case == "drift" and len(calls) == 2:
            row["end"]["joints"]["base_yaw"] += 1
        (folder / "py07.json").write_text(json.dumps(row))
        return subprocess.CompletedProcess(command, 0, stderr=b"warning" if case == "warning" else b"")

    monkeypatch.setattr(subprocess, "run", fake)
    monkeypatch.setattr(run, "asked_to_sit", lambda _: case == "lowered")
    monkeypatch.setattr(capture, "state", lambda _: 40 if calls and case == "volume" else 30)
    if case == "steady":
        capture.capture("fake:8765", target)
        assert len(calls) == 2
        assert (target / "first/py07.json").read_bytes() == (target / "second/py07.json").read_bytes()
        with pytest.raises(FileExistsError):
            capture.capture("fake:8765", target)
    else:
        with pytest.raises(ValueError):
            capture.capture("fake:8765", target)
        if case != "drift":
            assert not list(target.iterdir())
        if case == "lowered":
            assert not calls
    assert all(not folder.exists() for folder in calls)


@pytest.mark.parametrize("topic", ["speaker/volume", "voice/privacy", "voice/mute"])
def test_py07_stops_before_motion_for_privacy_or_mute(monkeypatch, tmp_path, topic):
    import capture_py07 as capture

    class Lamp:
        def latest(self, name, timeout):
            return {"muted": name == topic, "volume": 50, "permitted": name != topic}

    monkeypatch.setattr(pai, "connect", lambda *a, **kw: nullcontext(Lamp()))
    monkeypatch.setattr(subprocess, "run", lambda *a, **kw: pytest.fail("started a capture"))
    with pytest.raises(ValueError):
        capture.capture("fake:8765", tmp_path / "blocked")


@pytest.mark.parametrize("pinned,failed", [("recorded", 0), ("another", 1)])
def test_a_known_stale_row_fails_no_run_only_while_its_recording_is_the_pinned_one(
        monkeypatch, tmp_path, capsys, pinned, failed):
    kept = json.loads((run.HERE / "real" / "py01.json").read_text())
    (tmp_path / "py01.json").write_text(json.dumps({**kept, "source": "0123456789abcdef"}))
    monkeypatch.setattr(run, "record", lambda *_: kept)
    monkeypatch.setattr(run, "fill_room", lambda: None)
    pin = "0123456789abcdef" if pinned == "recorded" else "fedcba9876543210"
    monkeypatch.setattr(run, "KNOWN_STALE", {"py01": (pin, "an older lesson 1")})
    monkeypatch.setattr(sys, "argv", ["run.py", "--strict", "--virtual", "ws://lamp", "--real", str(tmp_path), "py01"])
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    assert run.main() == failed
    out = capsys.readouterr().out
    assert ("py01: STALE (known: an older lesson 1)" in out) == (not failed)
    assert ("1 row(s) failed this run:" in out) == bool(failed)


def test_the_known_stale_marks_name_each_rows_current_recording():
    for row, (pinned, why) in run.KNOWN_STALE.items():
        assert row in {p.id for p in PROGRAMS} and why
        assert json.loads((run.HERE / "real" / f"{row}.json").read_text())["source"] == pinned, (
            f"{row} was recorded again: take its KNOWN_STALE line out")
