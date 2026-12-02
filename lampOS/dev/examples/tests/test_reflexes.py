"""Decision tests and real-client loopback checks; no physical-device claims."""
import copy
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import importlib.util
from pathlib import Path
from unittest.mock import create_autospec

import lamp
import pytest


def load_example(name):
    path = Path(__file__).resolve().parents[1] / f"{name}.py"
    spec = importlib.util.spec_from_file_location(f"reflex_{name}", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class FakeLamp:
    def __init__(self, events, state=None):
        self.events = events
        self.state = state
        self.now = 0.0
        self.closed = False
        self.dropped = 0
        self.calls = []
        self.published = []
        self.reads = []
        self.reply = {"sent": True}
        self.listener_closed = False

    def connect(self, address):
        self.address = address
        return self

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.closed = True

    def listen(self, topic, **options):
        self.subscription = topic, options
        owner = self

        class Listener:
            @property
            def dropped(self):
                return owner.dropped

            def __enter__(self):
                self.items = iter(owner.events)
                return self

            def __exit__(self, *args):
                owner.listener_closed = True

            def __iter__(self):
                return self

            def __next__(self):
                at, value = next(self.items)
                owner.now = at
                if callable(value):
                    value = value(owner)
                if isinstance(value, BaseException):
                    raise value
                return value

        return Listener()

    def call(self, service, request, **options):
        self.calls.append((self.now, service, copy.deepcopy(request), options))
        return self.reply

    def latest(self, topic, **options):
        self.reads.append((self.now, topic, options))
        return copy.deepcopy(self.state)

    def publish(self, topic, value):
        self.published.append((self.now, topic, copy.deepcopy(value)))
        self.state = copy.deepcopy(value)


@pytest.fixture
def load(monkeypatch):
    def prepare(name, events, state=None):
        fake = FakeLamp(events, state)
        for method in ("connect", "listen", "call", "latest", "publish"):
            checked = create_autospec(getattr(lamp, method), side_effect=getattr(fake, method))
            monkeypatch.setattr(lamp, method, checked)
        module = load_example(name)
        monkeypatch.setattr(module, "monotonic", lambda: fake.now)
        return module, fake

    return prepare


def test_real_connection_and_listener_support_cleanup_contract():
    assert isinstance(lamp.Lamp.closed, property)
    assert isinstance(lamp.Listener.dropped, property)
    for cls in (lamp.Lamp, lamp.Listener):
        assert callable(cls.__enter__) and callable(cls.__exit__)
    assert callable(lamp.Listener.__next__)


def face(track="a", **changes):
    return {"id": track, "xmin": .65, "xmax": .95, "ymin": .2,
            "ymax": .6, "confidence": .9, **changes}


def faces(*items):
    return {"faces": list(items)}


def moves(fake):
    return [(at, request["face"]) for at, _, request, _ in fake.calls if request["face"]]


def level(**changes):
    return {"level_db": -30, "floor_db": -65, "own_voice": False, **changes}


def clap(**changes):
    return {"peak_db": -20, "floor_db": -65, "short": True,
            "loud_ms": 60, "ago_ms": 300, **changes}


LIGHT = {"on": False, "colour": "warm", "level": 4}


def test_face_retained_snapshot_does_not_count(load):
    module, fake = load("turn_to_face", [(0, faces(face())), (.1, faces(face())), (.2, faces(face()))])
    module.main("test")
    assert moves(fake) == []
    assert fake.calls[-1][2] == {"face": None}
    assert fake.subscription == ("humans/faces/tracked", {"queue_size": 1, "timeout": 2})
    assert fake.closed and fake.listener_closed


def test_face_stable_track_largest_selection_and_rate_cap(load):
    first = face()
    larger = face("b", xmin=.05, xmax=.5, ymin=.1, ymax=.9)
    events = [(0, faces(first)), (.1, faces(first)), (.2, faces(first, larger)),
              (.3, faces(first, larger)), (.4, faces(first, larger)),
              (.79, faces(first, larger)), (.8, faces(first, larger)),
              (.9, faces(larger)), (1, faces(larger)), (1.3, faces(larger))]
    module, fake = load("turn_to_face", events)
    module.main()
    actual = moves(fake)
    assert [at for at, _ in actual] == [.3, .8, 1.3]
    assert actual[0][1] == pytest.approx({"x": .6, "y": -.2, "size": .4, "turned": 0})
    assert actual[-1][1]["x"] == pytest.approx(-.45)
    assert all(service == "body/gaze" and opts == {"timeout": .5}
               for _, service, _, opts in fake.calls)


@pytest.mark.parametrize("bad", [None, {}, {"faces": None}, faces(), faces(face(confidence=.1)),
                                    faces(face(xmin=-.1)), faces(face(ymax=.21)),
                                    faces(face(xmax=float("nan"))), faces(face(id="")),
                                    faces(face(xmin=True))])
def test_face_unknown_invalid_and_empty_reset_dwell(load, bad):
    events = [(0, faces()), (.1, faces(face())), (.2, faces(face())),
              (.3, bad), (.4, faces(face())), (.5, faces(face()))]
    module, fake = load("turn_to_face", events)
    module.main()
    assert not moves(fake)


def test_face_center_and_loss_clear_without_scanning(load):
    center = face(xmin=.4, xmax=.6, ymin=.3, ymax=.7)
    events = [(0, faces()), (.1, faces(face())), (.2, faces(face())),
              (.3, faces(face())), (.4, faces(center)), (.5, faces())]
    module, fake = load("turn_to_face", events)
    module.main()
    assert len(moves(fake)) == 1
    assert fake.calls[1][0:3] == (.4, "body/gaze", {"face": None})


def test_face_drop_resets_dwell(load):
    def dropped(fake):
        fake.dropped += 1
        return faces(face())
    module, fake = load("turn_to_face", [(0, faces()), (.1, faces(face())),
                                         (.2, faces(face())), (.3, dropped), (.4, faces(face()))])
    module.main()
    assert not moves(fake)


@pytest.mark.parametrize("reply", [{"error": "no such socket"}, {"sent": False}, None,
                                    {"sent": True, "error": "refused"}])
def test_face_refusal_is_not_completion(load, reply):
    module, fake = load("turn_to_face", [(0, faces())])
    fake.reply = reply
    with pytest.raises(RuntimeError, match="not sent"):
        module.main()
    assert fake.closed


def test_face_disconnect_does_not_try_cleanup_call(load):
    def disconnect(fake):
        fake.closed = True
        return ConnectionError("gone")
    module, fake = load("turn_to_face", [(0, faces()), (.1, disconnect)])
    with pytest.raises(ConnectionError):
        module.main()
    assert fake.calls == []


@pytest.mark.parametrize("state", [None, {}, {**LIGHT, "level": 0}, {**LIGHT, "on": 1}])
def test_sound_unknown_light_refuses(load, state):
    module, fake = load("sound_light", [(0, level())], state)
    with pytest.raises(RuntimeError, match="Known light/state"):
        module.main()
    assert not fake.published


def test_sound_own_voice_and_unknown_floor_never_change_light(load):
    module, fake = load("sound_light", [(0, level()), (.1, level(own_voice=True)),
                                        (.2, level(floor_db=None)), (.3, level(level_db=float("nan"))),
                                        (.4, level(own_voice=None))], LIGHT)
    module.main()
    assert not fake.published


def test_sound_smoothed_bounded_and_restored_on_timeout(load):
    events = [(index / 10, level()) for index in range(21)] + [(3, TimeoutError("silent"))]
    module, fake = load("sound_light", events, LIGHT)
    with pytest.raises(TimeoutError):
        module.main("test")
    updates = fake.published[:-1]
    assert updates and updates[0][2]["level"] == 1
    assert {item[2]["level"] for item in updates} == {1, 2, 3}
    assert all(b[0] - a[0] >= .25 for a, b in zip(updates, updates[1:]))
    assert all(item[1] == "light/command" and item[2]["colour"] == "warm" for item in updates)
    assert fake.published[-1][2] == LIGHT
    assert fake.subscription == ("ears/level", {"queue_size": 1, "timeout": 1})
    assert fake.closed and fake.listener_closed


def test_sound_leaves_another_writers_setting_alone(load):
    other = {"on": True, "colour": "blue", "level": 5}
    def change(fake):
        fake.state = other.copy()
        return level()
    module, fake = load("sound_light", [(0, level()), (.1, level()), (.5, change),
                                        (.6, level()), (.9, level())], LIGHT)
    module.main()
    assert fake.state == other
    assert len(fake.published) == 1


def test_sound_keyboard_interrupt_restores(load):
    module, fake = load("sound_light", [(0, level()), (.1, level()), (.2, KeyboardInterrupt())], LIGHT)
    with pytest.raises(KeyboardInterrupt):
        module.main()
    assert fake.published[-1][2] == LIGHT


@pytest.mark.parametrize("bad", [clap(short=False), clap(loud_ms=200), clap(loud_ms=-1),
                                    clap(ago_ms=1001), clap(ago_ms=-1), clap(peak_db=-41),
                                    clap(floor_db=-40), clap(peak_db=float("nan")),
                                    clap(floor_db=None), clap(short=1), {}])
def test_clap_long_stale_and_invalid_sounds_do_nothing(load, bad):
    module, fake = load("clap_light", [(0, bad)], LIGHT)
    module.main()
    assert not fake.published and not fake.reads


def test_clap_first_event_counts_double_suppressed_and_state_reread(load):
    other = {"on": True, "colour": "blue", "level": 5}
    def change(fake):
        fake.state = other.copy()
        return clap()
    module, fake = load("clap_light", [(0, clap()), (.2, clap()), (1.99, clap()), (2, change)], LIGHT)
    module.main()
    assert fake.published == [(0, "light/command", {**LIGHT, "on": True}),
                              (2, "light/command", {**other, "on": False})]
    assert len(fake.reads) == 2
    assert fake.subscription == ("ears/sudden", {"queue_size": 1, "timeout": None})


@pytest.mark.parametrize("state", [None, {}, {**LIGHT, "colour": "unknown"}, {**LIGHT, "level": True}])
def test_clap_unknown_state_refuses_without_retry(load, state):
    module, fake = load("clap_light", [(0, clap()), (3, clap())], state)
    with pytest.raises(RuntimeError, match="Known light/state"):
        module.main()
    assert len(fake.reads) == 1 and not fake.published


def test_face_initial_choice_is_largest_and_timeout_clears(load):
    bigger = face("b", xmin=.05, xmax=.5, ymin=.1, ymax=.9)
    events = [(0, faces()), (.1, faces(face(), bigger)), (.2, faces(face(), bigger)),
              (.3, faces(face(), bigger)), (2.3, TimeoutError("camera silent"))]
    module, fake = load("turn_to_face", events)
    with pytest.raises(TimeoutError):
        module.main()
    assert len(moves(fake)) == 1
    assert moves(fake)[0][1]["x"] == pytest.approx(-.45)
    assert fake.calls[-1][0:3] == (2.3, "body/gaze", {"face": None})


def test_face_slow_service_does_not_queue_or_retry(load, monkeypatch):
    events = [(0, faces()), (.1, faces(face())), (.2, faces(face())),
              (.3, faces(face())), (.9, faces(face())), (1.2, faces(face()))]
    module, fake = load("turn_to_face", events)
    def slow(service, request, **options):
        result = fake.call(service, request, **options)
        fake.now += .4
        return result
    monkeypatch.setattr(module.lamp, "call", slow)
    module.main()
    assert [at for at, _ in moves(fake)] == [.3, 1.2]


def test_clap_publication_failure_is_not_retried(load, monkeypatch):
    module, fake = load("clap_light", [(0, clap()), (3, clap())], LIGHT)
    attempts = []
    def fail(topic, value):
        attempts.append(value)
        raise ConnectionError("gone")
    monkeypatch.setattr(module.lamp, "publish", fail)
    with pytest.raises(ConnectionError):
        module.main()
    assert len(attempts) == 1
    assert fake.closed and fake.listener_closed


def test_sound_disconnect_skips_impossible_restore(load):
    def disconnect(fake):
        fake.closed = True
        return ConnectionError("gone")
    module, fake = load("sound_light", [(0, level()), (.1, level()), (.2, disconnect)], LIGHT)
    with pytest.raises(ConnectionError):
        module.main()
    assert len(fake.published) == 1


@contextmanager
def running_example(name):
    executor = ThreadPoolExecutor(max_workers=1)
    future = executor.submit(load_example(name).main)
    try:
        yield future
    finally:
        lamp.close()
        executor.shutdown(wait=True)


def observe_listener(monkeypatch):
    received = []
    real_next = lamp.Listener.__next__

    def observe(listener):
        message = real_next(listener)
        received.append(message)
        return message

    monkeypatch.setattr(lamp.Listener, "__next__", observe)
    return received


def test_face_real_client_calls_gaze_and_clears_on_timeout(bridge, monkeypatch):
    bridge.add_topic("humans/faces/tracked", kept=faces(face()))
    bridge.add_service("body/gaze", lambda request: {"sent": True})
    received = observe_listener(monkeypatch)
    with running_example("turn_to_face") as future:
        bridge.wait_for(lambda: len(received) == 1)
        assert not bridge.calls
        for count in range(2, 5):
            bridge.emit("humans/faces/tracked", faces(face()))
            bridge.wait_for(lambda: len(received) == count)
        bridge.wait_for(lambda: bool(bridge.calls))
        assert bridge.calls[0][0] == "body/gaze"
        assert bridge.calls[0][1]["face"] == pytest.approx(
            {"x": .6, "y": -.2, "size": .4, "turned": 0})
        with pytest.raises(lamp.Timeout):
            future.result(timeout=4)
    assert bridge.calls[-1] == ("body/gaze", {"face": None})
    assert not bridge.violations


def test_sound_real_client_publishes_and_restores_on_timeout(bridge, monkeypatch):
    bridge.add_topic("ears/level", kept=level())
    bridge.add_topic("light/state", kept=LIGHT)
    received = observe_listener(monkeypatch)
    with running_example("sound_light") as future:
        bridge.wait_for(lambda: len(received) == 1)
        assert not bridge.published
        bridge.emit("ears/level", level())
        bridge.wait_for(lambda: bool(bridge.published))
        command = {"on": True, "colour": "warm", "level": 1}
        assert bridge.published == [("light/command", command)]
        # Simulate the lamp applying the lasting command to its state topic.
        bridge.emit("light/state", command, keep=True)
        with pytest.raises(lamp.Timeout):
            future.result(timeout=3)
    assert bridge.published[-1] == ("light/command", LIGHT)
    assert not bridge.violations


def test_clap_real_client_first_event_toggles_latest_setting(bridge):
    bridge.add_topic("ears/sudden")
    bridge.add_topic("light/state", kept=LIGHT)
    with running_example("clap_light") as future:
        bridge.wait_for(lambda: "ears/sudden" in bridge.subscribed())
        bridge.emit("ears/sudden", clap())
        bridge.wait_for(lambda: bool(bridge.published))
        assert bridge.published == [("light/command", {**LIGHT, "on": True})]
        lamp.close()
        future.result(timeout=3)
    assert not bridge.violations
