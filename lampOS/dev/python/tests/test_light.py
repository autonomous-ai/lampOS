"""lamp.light(): the ring's light asked for on light/request with a claim on the lamp's own clock
(read from expression/state), renewed while held, and given back by release() or its with block."""

from __future__ import annotations

import inspect
import logging
import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path
from types import SimpleNamespace

import pytest

import lamp
from lamp.testing import FakeBody, FakeRing, lamp_bridge
from conftest import STALL


def asked(bridge) -> list[dict]:
    return [payload for topic, payload in bridge.published if topic == "light/request"]


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)


def control_light_clock(monkeypatch, conn, preparation, reading):
    """Control light arithmetic only; all transport/deadline reads keep real time."""
    caller = threading.get_ident()
    tick = [0.0]
    clocked = {inspect.unwrap(method).__code__ for method in (
        lamp.client.Glow.__init__, lamp.client.Glow._ask,
        lamp.client.Glow.held.fget, lamp.client.Glow.release,
        lamp.client.Lamp._lamp_now,
    )}

    def monotonic():
        if threading.get_ident() == caller and sys._getframe(1).f_code in clocked:
            return tick[0]
        return time.monotonic()

    monkeypatch.setattr(lamp.client, "time", SimpleNamespace(
        monotonic=monotonic, sleep=time.sleep,
    ))
    held_elsewhere, kept = conn._held_elsewhere, conn._kept

    def prepare(*args):
        held_elsewhere(*args)
        tick[0] += preparation  # after Glow's deadline starts, before its first request

    def read(*args, **kwargs):
        state = kept(*args, **kwargs)
        if args[0] == "expression/state":
            tick[0] += reading
        return state

    monkeypatch.setattr(conn, "_held_elsewhere", prepare)
    monkeypatch.setattr(conn, "_kept", read)


def test_light_clock_control_preserves_caller_transport_deadlines(monkeypatch, conn):
    with monkeypatch.context() as clock_patch:
        control_light_clock(clock_patch, conn, 0.125, 0.0625)
        # A pending call must see an already expired real deadline, even while
        # light arithmetic uses a clock starting at zero. Never block this test.
        pending = lamp.client._Call("fixture", 1)
        clock_patch.setattr(pending._done, "wait", lambda *_: pytest.fail("expired call waited"))
        assert not pending.wait_until(time.monotonic() - 1)
        before = time.monotonic()
        observed = lamp.client.time.monotonic()
        assert before <= observed <= time.monotonic()


@pytest.mark.parametrize("preparation, reading, until_us", [
    (0.0, 0.0, 5_002_000_000),
    (0.000019, 0.0, 5_001_999_981),  # reproduces the hosted 19 us shortfall
    (0.125, 0.0, 5_001_875_000),
    (0.0, 0.0625, 5_002_062_500),
    (0.125, 0.0625, 5_001_937_500),
])
def test_a_light_is_asked_for_with_a_claim_on_the_lamps_clock(bridge, conn, monkeypatch, preparation, reading, until_us):
    FakeBody(bridge).known_to(conn)
    with monkeypatch.context() as clock_patch:
        control_light_clock(clock_patch, conn, preparation, reading)
        glow = conn.light("pink", 4, seconds=2)
        until(lambda: asked(bridge))
        (request,) = asked(bridge)
        assert request["light"] == {"on": True, "colour": "pink", "level": 4}
        claim = request["claim"]
        assert (claim["source"], claim["priority"], claim["clock_id"]) == ("skill:move#a1b2c3-1", "skill", "boot-1203")
        # The fixed stamp advances by the read time; preparation already used part of the 2 s.
        assert claim["until_us"] == until_us
        assert glow.held
        glow.release()
        until(lambda: len(asked(bridge)) == 2)
        given_back = asked(bridge)[-1]["claim"]
        assert given_back["until_us"] == 5_000_000_000 + int(reading * 1e6) and not glow.held  # until now: it no longer holds
        glow.release()  # again: nothing more
        time.sleep(0.1)
        assert len(asked(bridge)) == 2


def test_a_light_held_long_is_asked_again_and_given_back_at_its_blocks_end(bridge, conn, monkeypatch):
    # A claim holds 30 s at most: one held until released is asked again while held, each time
    # for a little while, so it lapses soon after a program ends.
    monkeypatch.setattr(lamp.client, "_LIGHT_HOLD", 0.3)
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.1)
    FakeBody(bridge).known_to(conn)
    with conn.light("warm", 3, source="skill:moth", priority="conversation") as glow:
        until(lambda: len(asked(bridge)) >= 3)
        assert glow.held
    until(lambda: asked(bridge)[-1]["claim"]["until_us"] < 5_000_000_000 + 200_000)  # given back
    count = len(asked(bridge))
    last = asked(bridge)[-1]["claim"]
    # Its own claim on the ring, named for its owner, this run and its number.
    assert (last["source"], last["priority"]) == (glow._claim["source"], "conversation") == ("skill:moth#a1b2c3-1", "conversation")
    time.sleep(0.3)
    assert len(asked(bridge)) == count  # released: asked for no more
    lamp.connect("127.0.0.1", bridge.port)
    lamp.light("white", 1, seconds=0.2).release()  # the module's, on its default lamp


def test_a_light_the_lamp_cant_show_is_refused_before_anything_is_sent(bridge, conn):
    FakeBody(bridge).known_to(conn)
    for colour, level, said in (
        ("magenta", 3, "a colour is one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm"),
        ("Warm", 3, "a colour is one of"),
        ("warm", 0, "a level is 1 (the dimmest) to 5"),
        ("warm", 6, "a level is 1"),
        ("warm", True, "a level is 1"),
    ):
        with pytest.raises(ValueError, match=re.escape(said)):
            conn.light(colour, level)
    with pytest.raises(ValueError, match="a source names who asks"):
        conn.light("warm", 3, source="skill:\x85")
    with pytest.raises(ValueError, match="seconds is a number above 0"):
        conn.light("warm", 3, seconds=0)
    assert asked(bridge) == []
    assert len(lamp.COLOURS) == 10


def test_a_lamp_with_no_clock_says_so(bridge, conn):
    with pytest.raises(lamp.ServiceError, match="says no clock"):
        conn.light("warm", 3)  # this fake lamp has no expression/state


class Ring:
    """The ring's light requests as lamp-voice keeps them (crates/voice/src/ring_requests.rs,
    Requests::take and shown_at, the person's own light aside): one request a source, its newest;
    one that no longer holds (lamp_msgs Claim::holds_at) gives its source's back; the highest
    priority held shows, the newest claim of equal priority, a renewal keeping its claim's place;
    16 sources at most."""

    PRIORITIES = ("idle", "skill", "conversation", "safety", "person")

    def __init__(self) -> None:
        self.held: dict[str, tuple[dict, int]] = {}
        self.taken = 0

    @staticmethod
    def holds(request: dict, now_us: int) -> bool:
        return now_us < request["claim"]["until_us"] <= now_us + 30_000_000

    def take(self, request: dict, now_us: int) -> None:
        source = request["claim"]["source"]
        before = self.held.pop(source, None)
        renewed = before if before is not None and self.holds(before[0], now_us) else None
        if not self.holds(request, now_us):
            return  # given back
        self.held = {each: held for each, held in self.held.items() if self.holds(held[0], now_us)}
        if len(self.held) >= 16:
            return
        if renewed is None:
            self.taken += 1
        self.held[source] = (request, renewed[1] if renewed is not None else self.taken)

    def shown(self, now_us: int) -> str | None:
        holding = [held for held in self.held.values() if self.holds(held[0], now_us)]
        if not holding:
            return None
        request, _ = max(holding, key=lambda held: (self.PRIORITIES.index(held[0]["claim"]["priority"]), held[1]))
        return request["light"]["colour"]


@pytest.fixture
def ticking(bridge):
    """The lamp's clock going on, as expression/state's stamp does on a lamp (every 200 ms there,
    every 5 ms here), so a claim lapses on it."""
    stop, began = threading.Event(), time.monotonic()

    def tick() -> None:
        while not stop.wait(0.005):
            state = bridge.kept.get("expression/state")
            if state is not None:
                at = 5_000_000_000 + int((time.monotonic() - began) * 1e6)
                bridge.kept["expression/state"] = dict(state, stamp=dict(state["stamp"], at_us=at))

    thread = threading.Thread(target=tick, daemon=True)
    thread.start()
    yield
    stop.set()
    thread.join()


def ringed(conn) -> callable:
    """What the ring shows now, of every light/request this connection has sent, each taken just
    after the latest time on the lamp's clock that this program had read when it went: after its
    own (a give-back's until_us), as the ring takes what was asked before it."""
    sent: list[tuple[int, dict]] = []
    latest = [0]
    publish, lamp_now = conn._publish, conn._lamp_now  # every light asked goes through _publish

    def now() -> tuple[str, int]:
        clock, at = lamp_now()
        latest[0] = max(latest[0], at)
        return clock, latest[0]

    def recording(topic, message, *args, **kwargs):
        if topic == "light/request":
            sent.append((latest[0] + 1, message))
        return publish(topic, message, *args, **kwargs)

    conn._lamp_now, conn._publish = now, recording

    def shown() -> str | None:
        ring = Ring()
        for at, request in list(sent):
            ring.take(request, at)
        return ring.shown(now()[1] + 1)

    shown.sent = sent
    return shown


def test_a_light_released_under_another_shows_the_one_under_it_again(bridge, conn, ticking):
    # The second reader's P2 on #9479 at cec4185b14, scenario 1: every light of a program had its
    # one source, so the inner light's release took the outer one away, which held, as it said.
    FakeBody(bridge).known_to(conn)
    shown = ringed(conn)
    outer = conn.light("warm", 3, seconds=8)
    with conn.light("red", 5) as inner:
        assert shown() == "red"
        assert (outer._claim["source"], inner._claim["source"]) == ("skill:move#a1b2c3-1", "skill:move#a1b2c3-2")
    assert shown() == "warm" and outer.held
    outer.release()
    assert shown() is None


def test_lights_held_at_once_keep_their_places_at_each_renewal(bridge, conn, ticking, monkeypatch):
    # Scenario 2: two lights held at once took turns on the ring, one at each renewal.
    monkeypatch.setattr(lamp.client, "_LIGHT_HOLD", 0.4)
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.05)
    FakeBody(bridge).known_to(conn)
    shown = ringed(conn)
    first, second = conn.light("warm", 3), conn.light("red", 5)
    seen = set()
    deadline = time.monotonic() + 0.5
    while time.monotonic() < deadline:
        seen.add(shown())
        time.sleep(0.01)
    assert seen == {"red"} and len(shown.sent) >= 8  # renewed, and the newest shown throughout
    second.release()
    assert shown() == "warm"
    first.release()


def test_a_release_after_a_light_is_over_takes_nothing(bridge, conn, ticking):
    # Scenario 3: a light's release after its seconds ran out gave back its source, taking a newer
    # light of it away. Over, it holds nothing to give back.
    FakeBody(bridge).known_to(conn)
    shown = ringed(conn)
    over = conn.light("warm", 3, seconds=0.1)
    time.sleep(0.2)
    assert not over.held
    newer = conn.light("red", 5)
    count = len(shown.sent)
    over.release()
    assert len(shown.sent) == count and shown() == "red"
    newer.release()
    assert shown() is None


def test_a_light_of_a_source_another_holds_replaces_it(bridge, conn, ticking, monkeypatch):
    # One light an owner: a newer light given the same source replaces the older, which is given
    # back once the newer is asked and asks no more, so the two never take turns.
    monkeypatch.setattr(lamp.client, "_LIGHT_HOLD", 0.4)
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.05)
    FakeBody(bridge).known_to(conn)
    shown = ringed(conn)
    older = conn.light("warm", 3, source="skill:moth")
    newer = conn.light("red", 5, source="skill:moth")
    assert not older.held and newer.held
    count = len(shown.sent)
    older.release()  # given back already: nothing more
    time.sleep(0.3)
    assert shown() == "red"
    assert all(request["light"]["colour"] == "red" for _, request in shown.sent[count:])
    newer.release()
    assert shown() is None


def test_a_light_held_past_the_lamps_close_lapses_quietly(bridge, conn, monkeypatch, caplog):
    # The reader's P3 on #9479: a light held when its program closed the connection said "couldn't
    # be asked for again" at its next renewal. The program knows; the light lapses by itself.
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.05)
    FakeBody(bridge).known_to(conn)
    glow = conn.light("warm", 3)
    with caplog.at_level(logging.WARNING, logger="lamp"):
        conn.close()
        time.sleep(0.2)
    assert [record.getMessage() for record in caplog.records if "light" in record.getMessage()] == []
    assert glow._renewing is not None and not glow._renewing.is_alive()


def test_a_light_says_whether_the_ring_showed_it(bridge, conn, monkeypatch):
    # Confirmed by default (the RC1 developer's run, 3 Dec): the ring's own word on the light,
    # light/reached once shown, light/outranked when held under another, by its source.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.3 + STALL)
    FakeBody(bridge).known_to(conn)
    ring = FakeRing(bridge)
    until(lambda: {"light/reached", "light/outranked"} <= {each["topic"] for each in conn.topics()})
    with conn.light("cyan", 4) as glow:
        assert (glow.shown, glow.outranked_by) == (True, None)
    ring.says = "outranked"
    with conn.light("cyan", 4, seconds=2) as glow:
        assert (glow.shown, glow.outranked_by) == (False, "skill:dance")
    ring.says = None  # said neither, as while the lamp talks: not known, after a little while
    started = time.monotonic()
    with conn.light("cyan", 4) as glow:
        assert glow.shown is None and 0.25 + STALL < time.monotonic() - started < 1.0 + 2 * STALL
    ring.says = "reached"
    started = time.monotonic()
    with conn.light("cyan", 4, wait=False) as glow:  # asked, and nothing waited for
        assert glow.shown is None and time.monotonic() - started < 0.2 + STALL
    until(lambda: [topic for topic, _ in bridge.published].count("light/request") == 8)  # each asked and given back


def test_a_lamp_without_the_rings_word_is_not_waited_on(bridge, conn):
    FakeBody(bridge).known_to(conn)  # no light/reached nor light/outranked: a lamp before #1146
    started = time.monotonic()
    glow = conn.light("warm", 2, seconds=1)
    assert glow.shown is None and time.monotonic() - started < 0.3 + STALL
    glow.release()



def replaced_while_its_receipt_is_in_flight(bridge, conn, monkeypatch, *, old_source: str, old: tuple = ("warm", 3)):
    """Reviewer-three's probe on #9493 at 95e769fbcb: a light asked without waiting, its receipt
    from the ring on its way, then red 5 at skill:probe, which the ring says nothing of; the lamp's
    clock read just after the new listener subscribed, slowed so that the old receipt is in its
    inbox before the new request goes out."""
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    ring = FakeRing(bridge)
    until(lambda: "light/reached" in conn._channel_of)
    sent = threading.Event()
    bridge.on_publish.append(lambda topic, payload: sent.set() if topic == "light/request" else None)
    earlier = conn.light(*old, seconds=5, source=old_source, wait=False)
    assert sent.wait(2 + STALL)
    ring.says = None  # nothing for the new light: only the earlier one's receipt is coming
    clock = conn._lamp_now

    def slowed() -> tuple[str, int]:
        until(lambda: "light/reached" in bridge.subscribed())
        time.sleep(0.12)  # an ordinary clock read's or network's delay, after subscribing, before sending
        return clock()

    monkeypatch.setattr(conn, "_lamp_now", slowed)
    newer = conn.light("red", 5, seconds=5, source="skill:probe")
    return earlier, newer


def test_an_earlier_lights_receipt_never_confirms_its_replacement(bridge, conn, monkeypatch):
    # Reviewer-three's P2 on #9493: the old warm receipt said shown=True for red, which got none.
    earlier, newer = replaced_while_its_receipt_is_in_flight(bridge, conn, monkeypatch, old_source="skill:probe")
    assert (earlier.held, newer.shown, newer._light["colour"]) == (False, None, "red")


def test_another_sources_earlier_receipt_is_no_word_on_this_light(bridge, conn, monkeypatch):
    earlier, newer = replaced_while_its_receipt_is_in_flight(bridge, conn, monkeypatch, old_source="skill:other")
    assert (earlier.held, newer.shown) == (True, None)


def test_a_fresh_light_is_confirmed_by_its_own_receipt_and_none_is_unknown(bridge, conn, monkeypatch):
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    ring = FakeRing(bridge)
    until(lambda: "light/reached" in conn._channel_of)
    assert conn.light("red", 5, seconds=5, source="skill:control").shown is True
    ring.says = None
    assert conn.light("red", 5, seconds=5, source="skill:quiet").shown is None


def test_each_light_is_known_by_its_own_word_whatever_its_owner_asked_before(bridge, conn, monkeypatch):
    # Each light is its own claim on the ring, so the ring's word names it alone: the same light
    # asked again under one owner, or light/outranked after an earlier light of it, is this
    # light's. (Before 0.1.36 the owner was the ring's source too, and such a word wasn't known.)
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    ring = FakeRing(bridge)
    until(lambda: "light/reached" in conn._channel_of)
    assert conn.light("red", 5, seconds=5, source="skill:again").shown is True
    assert conn.light("red", 5, seconds=5, source="skill:again").shown is True  # its own word
    assert conn.light("blue", 2, seconds=5, source="skill:again").shown is True
    ring.says = "outranked"
    glow = conn.light("cyan", 4, seconds=5, source="skill:again")
    assert (glow.shown, glow.outranked_by) == (False, "skill:dance")


def late_receipt_of_the_first(bridge, *, at: int) -> list:
    """Each light asked for, as the fake hears it (give-backs left out); when the ``at``-th comes,
    the ring's receipt of the first, late (Builder #4's probes on #9506): after that one went out."""
    asks: list = []

    def heard(topic: str, payload) -> None:
        if topic != "light/request":
            return
        if payload["claim"]["until_us"] <= bridge.kept["expression/state"]["stamp"]["at_us"] + 100_000:
            return  # a give-back
        asks.append(payload)
        if len(asks) == at:
            bridge.emit("light/reached", {"source": asks[0]["claim"]["source"], "light": asks[0]["light"]})

    bridge.on_publish.append(heard)
    return asks


@pytest.mark.parametrize("first, second", [(("red", 5), ("blue", 2)), (("warm", 3), ("red", 5))])
def test_a_late_receipt_of_the_same_light_two_lights_ago_is_not_this_ones(bridge, conn, monkeypatch, first, second):
    # Builder #4's and Reviewer-three's P2s on #9506 at 27b9bbe718: red 5, blue 2, then red 5 again
    # under one owner (warm, red, warm), and only the first's receipt, late, after the third went
    # out: the third said shown=True, with no receipt of its own.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge, says=None)  # the ring says nothing of these: only the late receipt comes
    until(lambda: "light/reached" in conn._channel_of)
    asks = late_receipt_of_the_first(bridge, at=3)
    conn.light(*first, seconds=5, source="skill:aba", wait=False)
    conn.light(*second, seconds=5, source="skill:aba", wait=False)
    third = conn.light(*first, seconds=5, source="skill:aba")
    assert [each["light"]["colour"] for each in asks] == [first[0], second[0], first[0]]
    assert third.shown is None  # the first's receipt is the first's: none of its own
    third.release()


def test_a_late_receipt_of_another_connections_light_is_not_this_ones(bridge, conn, monkeypatch):
    # The ring is the lamp's, whichever connection asked: red 5 on one, given back, then blue 2
    # and red 5 on another under the same owner, the first red's receipt late.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge, says=None)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    try:
        until(lambda: "light/reached" in conn._channel_of and "light/reached" in other._channel_of)
        late_receipt_of_the_first(bridge, at=3)  # red, blue, red
        conn.light("red", 5, source="skill:moved", wait=False).release()
        other.light("blue", 2, seconds=5, source="skill:moved", wait=False)
        assert other.light("red", 5, seconds=5, source="skill:moved").shown is None
    finally:
        other.close()


def test_a_late_receipt_never_confirms_a_light_however_often_its_owner_came_back(bridge, conn, monkeypatch):
    # Builder #4's P2 on #9506 at 850c85ccf5: past 0.1.35's bound on what was asked under each
    # source (here 2), a source asked under again twice looked known again: red, two others,
    # blue, red, and only the first red's late receipt said the last shown=True. Each light is
    # its own claim now, with nothing to remember or lose.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    monkeypatch.setattr(lamp.client, "_ASKED_LIGHTS", 2, raising=False)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge, says=None)
    until(lambda: "light/reached" in conn._channel_of)
    late_receipt_of_the_first(bridge, at=5)  # red, green, green, blue, red
    conn.light("red", 5, seconds=10, source="skill:evicted", wait=False)
    for owner in ("skill:churn-1", "skill:churn-2"):
        conn.light("green", 1, seconds=10, source=owner, wait=False)
    conn.light("blue", 2, seconds=10, source="skill:evicted", wait=False)
    assert conn.light("red", 5, seconds=10, source="skill:evicted").shown is None


def test_two_connections_never_both_take_one_source(bridge, conn, monkeypatch):
    # Builder #4's P2 on #9506 at 27b9bbe718: the check that no other connection held the source,
    # and the taking of it, were two steps; two connections at once both passed the check (a
    # barrier just after it), and both held skill:shared.
    FakeBody(bridge).known_to(conn)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    checked = lamp.client.Lamp._held_elsewhere
    together = threading.Barrier(2, timeout=1.0)

    def check_then_meet(self, source, here):
        checked(self, source, here)
        try:
            together.wait()  # both past the check at once, if they can be
        except threading.BrokenBarrierError:
            pass

    monkeypatch.setattr(lamp.client.Lamp, "_held_elsewhere", check_then_meet)
    held: list = []
    refused: list = []

    def take(connection, colour) -> None:
        try:
            held.append(connection.light(colour, 5, source="skill:shared", wait=False))
        except ValueError as error:
            refused.append(str(error))

    try:
        threads = [threading.Thread(target=take, args=each) for each in ((conn, "red"), (other, "blue"))]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(5)
        assert len(held) == 1 and len(refused) == 1, (held, refused)
        assert "holds a light of source 'skill:shared': one source per program" in refused[0]
        held[0].release()
    finally:
        other.close()


def test_a_late_give_back_takes_only_its_own_light(bridge, conn, monkeypatch):
    # Builder #4's P2 on #9506 at 850c85ccf5: red's give-back held up past the 2 s 0.1.35 waited
    # for it (here 0.2 s), another connection took the owner and asked for blue, and the old
    # give-back, arriving after, withdrew blue's claim: both named one source. Each light is its
    # own claim now: a give-back, however late, names only its own.
    monkeypatch.setattr(lamp.client, "_GIVE_BACK_WAIT", 0.2, raising=False)
    FakeBody(bridge).known_to(conn)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    gate, held_up = threading.Event(), threading.Event()
    try:
        red = conn.light("red", 5, seconds=10, source="skill:handed", wait=False)
        until(lambda: len(asked(bridge)) == 1)
        send = conn._ws.send

        def slow(frame, *args, **kwargs):
            if isinstance(frame, bytes) and frame[:1] == b"\x01":  # a message, as a give-back is
                held_up.set()
                gate.wait(5)
            return send(frame, *args, **kwargs)

        monkeypatch.setattr(conn._ws, "send", slow)
        releasing = threading.Thread(target=red.release)
        releasing.start()
        assert held_up.wait(2 + STALL)
        releasing.join(3)
        assert not releasing.is_alive()
        blue = other.light("blue", 2, seconds=10, source="skill:handed", wait=False)
        until(lambda: len(asked(bridge)) == 2)
        gate.set()
        until(lambda: len(asked(bridge)) == 3)
        red_ask, blue_ask, red_back = asked(bridge)
        assert [each["light"]["colour"] for each in (red_ask, blue_ask, red_back)] == ["red", "blue", "red"]
        assert red_back["claim"]["source"] == red_ask["claim"]["source"] != blue_ask["claim"]["source"]
        assert blue.held
        blue.release()
    finally:
        gate.set()
        other.close()


def test_a_light_that_couldnt_be_asked_lets_its_source_go(bridge, conn):
    # Taken before it is asked, so a failure to ask gives the source back, for the program's other
    # connections too: here a lamp that says no clock.
    FakeBody(bridge).known_to(conn)
    clockless = lamp_bridge(fast=True)
    other = lamp.Lamp(f"ws://127.0.0.1:{clockless.port}")
    try:
        with pytest.raises(lamp.ServiceError, match="no clock"):
            other.light("red", 5, source="skill:given-back", wait=False)
        glow = conn.light("red", 5, source="skill:given-back", wait=False)
        assert glow.held
        glow.release()
    finally:
        other.close()
        clockless.close()


def test_replacements_of_one_owner_leave_one_light_held_and_the_rest_given_back(bridge, conn):
    # An independent pre-read's P2: with the older light's renewal (or release) in flight, two
    # replacements went warm, red, warm, and the newest said held. One replacement at a time:
    # each light asked for, then the one it replaces given back once that one's renewal in
    # flight has gone out; at the end one held, and every other's last word a give-back.
    FakeBody(bridge).known_to(conn)
    for in_flight in ("renewal", "release"):
        owner = f"skill:race-{in_flight}"
        warm = conn.light("warm", 3, source=owner, wait=False)
        warm._lock.acquire()  # its renewal (or release) under way, as on its own thread
        replacements: list = []
        threads = [
            threading.Thread(target=lambda colour=colour: replacements.append(conn.light(colour, 5, source=owner, wait=False)))
            for colour in ("red", "pink")
        ]
        for thread in threads:
            thread.start()
        time.sleep(0.2)  # the first asked, waiting to give warm back; the second waiting its turn
        clock, now = conn._lamp_now()
        until_us = now + (4_000_000 if in_flight == "renewal" else 0)
        conn._publish("light/request", {"claim": dict(warm._claim, clock_id=clock, until_us=until_us), "light": warm._light})
        warm._lock.release()
        for thread in threads:
            thread.join(3)
        held = [each for each in replacements if each.held]
        assert len(replacements) == 2 and len(held) == 1  # one held: the newest
        time.sleep(0.3)  # all that is going out, gone out
        last: dict = {}
        for topic, payload in list(bridge.published):
            if topic == "light/request":
                last[payload["claim"]["source"]] = payload
        mine = [warm, *replacements]
        given_back = {glow._claim["source"]: last[glow._claim["source"]]["claim"]["until_us"] <= now + 500_000 for glow in mine}
        assert given_back == {glow._claim["source"]: not glow.held for glow in mine}, given_back
        held[0].release()


def test_one_light_source_per_program(bridge, conn):
    # An independent pre-read's P2: warm on one connection and red on another under the same source,
    # then the first's release took the red light away while the second still said held.
    FakeBody(bridge).known_to(conn)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    try:
        warm = conn.light("warm", 3, source="skill:shared", wait=False)
        with pytest.raises(ValueError, match=re.escape("another connection of this program holds a light of source 'skill:shared': one source per program")):
            other.light("red", 5, source="skill:shared", wait=False)
        warm.release()
        # Both of warm's requests at the bridge before red is asked: two connections' messages
        # arrive in no set order (a macOS runner had red's in between).
        until(lambda: [p["claim"]["source"] for p in asked(bridge)].count(warm._claim["source"]) == 2)
        red = other.light("red", 5, source="skill:shared", wait=False)  # let go: its own now
        assert red.held
        red.release()
        claims = (warm._claim["source"], red._claim["source"])
        def shared():
            return [p for t, p in bridge.published if t == "light/request" and p["claim"]["source"] in claims]

        until(lambda: len(shared()) == 4)
        # Each asked, then given back, each under its own claim: red never under warm.
        # The two sockets may interleave; only each claim's own acquire/release order is fixed.
        assert claims[0] != claims[1]
        for source, colour in zip(claims, ("warm", "red")):
            acquired, released = [p for p in shared() if p["claim"]["source"] == source]
            assert (acquired["light"]["colour"], released["light"]["colour"]) == (colour, colour)
            assert acquired["claim"]["until_us"] > released["claim"]["until_us"]
        lingering = other.light("blue", 2, source="skill:closing", wait=False)
        other.close()  # a closed connection holds nothing
        assert lingering.held and conn.light("blue", 2, source="skill:closing", wait=False).held
    finally:
        other.close()


def test_two_programs_never_share_a_claim_on_the_ring(bridge):
    # Builder #4's P2 on #9506 at 3a32103ada: two programs in two processes, owners red and blue,
    # both said skill:move on the ring (the program's name and a number that each run began
    # again), so the first's give-back took the second's light. Each run has its own nonce, and
    # an owner given names the claim: two runs of one program don't share one either.
    FakeBody(bridge)
    program = (
        "import sys, lamp\n"
        "conn = lamp.Lamp(sys.argv[1])\n"
        "glow = conn.light(sys.argv[2], 3, seconds=20, source=sys.argv[3] or None, wait=False)\n"
        "conn.flush()\n"
        "print(glow._claim['source'], flush=True)\n"
        "sys.stdin.readline()\n"
        "glow.release()\n"
        "conn.flush()\n"
        "conn.close()\n"
    )
    env = {**os.environ, "PYTHONPATH": str(Path(lamp.__file__).resolve().parents[1])}
    for owners in (("skill:independent-red", "skill:independent-blue"), ("", "")):  # given, and not
        bridge.published.clear()
        runs: list = []
        claims: list = []
        try:
            for colour, owner in zip(("red", "blue"), owners):  # red asked first, then blue
                runs.append(subprocess.Popen(
                    [sys.executable, "-c", program, f"ws://127.0.0.1:{bridge.port}", colour, owner],
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env,
                ))
                claims.append(runs[-1].stdout.readline().strip())
                until(lambda: len(asked(bridge)) == len(runs))
            assert all(claims) and claims[0] != claims[1], claims
            runs[0].communicate("release\n", timeout=10)
            until(lambda: len(asked(bridge)) == 3)
            red_ask, blue_ask, red_back = asked(bridge)
            assert [each["light"]["colour"] for each in (red_ask, blue_ask, red_back)] == ["red", "blue", "red"]
            assert red_back["claim"]["source"] == red_ask["claim"]["source"] != blue_ask["claim"]["source"]
        finally:
            for run in runs:
                if run.poll() is None:
                    try:
                        run.communicate("release\n", timeout=10)
                    except subprocess.TimeoutExpired:
                        run.kill()
                        run.communicate()


def test_a_claims_name_keeps_within_the_bodys_source_bounds(monkeypatch):
    # crates/body moves.rs Source: 1 to 64 bytes, no control characters. A 64-byte owner is cut at
    # a character's edge to leave room for the run and the number.
    owner = "skill:" + "é" * 29  # 64 bytes
    for number in (1, 12, 123456789):
        name = lamp.client._claim_name(owner, number, "3fa9c1")
        assert len(name.encode()) <= 64 and name.endswith(f"#3fa9c1-{number}")
        assert name.startswith("skill:é") and not any(char.isprintable() is False for char in name)
    assert lamp.client._claim_name("skill:red", 2, "3fa9c1") == "skill:red#3fa9c1-2"
