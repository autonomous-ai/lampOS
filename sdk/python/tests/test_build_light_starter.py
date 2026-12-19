"""Build light's starter must not act on a build result that was kept from before it started.

`work/build` is a kept topic: a program that starts listening is handed the last message at once. After the
example has played that is `passed`, so a starter that celebrates on the first `passed` it hears celebrates
(and ends) before the learner presses "Try my program" (#11391). It must wait for a new `running` build first.
Both programs are run here with a stand-in `pai` that hands them the messages a listener would hear.
"""

import contextlib
import json
import sys
import types
from pathlib import Path

import pytest

SDK = Path(__file__).resolve().parents[2]
RETAINED = {"state": "passed", "run": 482}
RUNNING = {"state": "running", "run": 481}
FAILED = {"state": "failed", "run": 481}
PASSED = {"state": "passed", "run": 482}


def starter() -> str:
    scene = json.loads((SDK / "scenes" / "morning-work.json").read_text())
    moment = next(m for m in scene["moments"] if m["name"] == "build-light")
    return "\n".join(moment["starter"])


def mirror_program() -> str:
    return (SDK / "apps" / "mirror" / "dev" / "build-light.py").read_text()


def run(source: str, heard: list[dict], monkeypatch) -> list[tuple]:
    """What the program did with the lamp, hearing `heard` on work/build in that order."""
    done: list[tuple] = []
    fake = types.ModuleType("pai")

    @contextlib.contextmanager
    def nothing(*_args, **_kwargs):
        yield

    @contextlib.contextmanager
    def listen(topic):
        assert topic == "work/build"
        yield iter(heard)

    @contextlib.contextmanager
    def light(colour, level=3, **_kwargs):
        done.append(("light", colour))
        yield

    fake.connect = nothing
    fake.listen = listen
    fake.light = light
    fake.gesture = lambda name, **_kwargs: done.append(("gesture", name))
    fake.sleep = lambda _seconds: None
    monkeypatch.setitem(sys.modules, "pai", fake)
    exec(compile(source, "<build light>", "exec"), {"__name__": "__main__"})
    return done


@pytest.fixture(params=[starter, mirror_program], ids=["starter", "mirror"])
def source(request):
    return request.param()


def test_a_kept_result_alone_is_not_acted_on(source, monkeypatch):
    assert run(source, [RETAINED], monkeypatch) == []


def test_it_waits_for_a_new_build_then_reacts_to_its_result(source, monkeypatch):
    done = run(source, [RETAINED, RUNNING, FAILED, RUNNING, PASSED], monkeypatch)
    assert done == [("light", "red"), ("gesture", "shy"), ("light", "green"), ("gesture", "laugh")]


def test_a_build_that_passes_after_it_started_is_celebrated(source, monkeypatch):
    assert run(source, [RUNNING, PASSED], monkeypatch) == [("light", "green"), ("gesture", "laugh")]
