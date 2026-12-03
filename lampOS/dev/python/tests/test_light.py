"""lamp.light(): the ring's light asked for on light/request with a claim on the lamp's own clock
(read from expression/state), renewed while held, and given back by release() or its with block."""

from __future__ import annotations

import logging
import re
import threading
import time

import pytest

import lamp
from lamp.testing import FakeBody, FakeRing, lamp_bridge


def asked(bridge) -> list[dict]:
    return [payload for topic, payload in bridge.published if topic == "light/request"]


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.01)


def test_a_light_is_asked_for_with_a_claim_on_the_lamps_clock(bridge, conn):
    FakeBody(bridge).known_to(conn)
    glow = conn.light("pink", 4, seconds=2)
    until(lambda: asked(bridge))
    (request,) = asked(bridge)
    assert request["light"] == {"on": True, "colour": "pink", "level": 4}
    claim = request["claim"]
    assert (claim["source"], claim["priority"], claim["clock_id"]) == ("skill:move", "skill", "boot-1203")
    # Held 2 s on the lamp's clock (its stamp, moved on by the moment it took to read it).
    assert 5_000_000_000 + 2_000_000 <= claim["until_us"] < 5_000_000_000 + 2_500_000
    assert glow.held
    glow.release()
    until(lambda: len(asked(bridge)) == 2)
    given_back = asked(bridge)[-1]["claim"]
    assert given_back["until_us"] < 5_000_000_000 + 500_000 and not glow.held  # until now: it no longer holds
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
    assert (last["source"], last["priority"]) == ("skill:moth", "conversation")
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
        assert (outer._claim["source"], inner._claim["source"]) == ("skill:move", "skill:move#2")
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
    # One light a source, as the ring keeps them: a newer light given the same source replaces the
    # older, which asks no more and gives back nothing, so the two never take turns.
    monkeypatch.setattr(lamp.client, "_LIGHT_HOLD", 0.4)
    monkeypatch.setattr(lamp.client, "_LIGHT_RENEW", 0.05)
    FakeBody(bridge).known_to(conn)
    shown = ringed(conn)
    older = conn.light("warm", 3, source="skill:moth")
    newer = conn.light("red", 5, source="skill:moth")
    assert not older.held and newer.held
    count = len(shown.sent)
    older.release()  # nothing to give back: it would take the newer's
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
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.3)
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
        assert glow.shown is None and 0.25 < time.monotonic() - started < 1.0
    ring.says = "reached"
    started = time.monotonic()
    with conn.light("cyan", 4, wait=False) as glow:  # asked, and nothing waited for
        assert glow.shown is None and time.monotonic() - started < 0.2
    until(lambda: [topic for topic, _ in bridge.published].count("light/request") == 8)  # each asked and given back


def test_a_lamp_without_the_rings_word_is_not_waited_on(bridge, conn):
    FakeBody(bridge).known_to(conn)  # no light/reached nor light/outranked: a lamp before #1146
    started = time.monotonic()
    glow = conn.light("warm", 2, seconds=1)
    assert glow.shown is None and time.monotonic() - started < 0.3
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
    assert sent.wait(2)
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


def test_a_receipt_that_could_be_an_earlier_same_lights_is_not_known(bridge, conn, monkeypatch):
    # The ring's words name a source, never a request: the same light asked again under the same
    # source, or light/outranked (which names no light) after an earlier light of it, could be
    # the earlier one's word. Not known, never True or False.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    ring = FakeRing(bridge)
    until(lambda: "light/reached" in conn._channel_of)
    assert conn.light("red", 5, seconds=5, source="skill:again").shown is True
    assert conn.light("red", 5, seconds=5, source="skill:again").shown is None  # the same light: either's
    assert conn.light("blue", 2, seconds=5, source="skill:again").shown is True  # its own light named
    ring.says = "outranked"
    glow = conn.light("cyan", 4, seconds=5, source="skill:again")
    assert (glow.shown, glow.outranked_by) == (None, None)  # outranked names no light: either's
    glow = conn.light("cyan", 4, seconds=5, source="skill:alone")
    assert (glow.shown, glow.outranked_by) == (False, "skill:dance")  # no earlier light of its source



def late_receipt_of_the_first(bridge, source: str, *, at: int) -> list:
    """Each light asked for under ``source``, as the fake hears it; when the ``at``-th comes, the
    ring's receipt of the first, late (Builder #4's probe on #9506): after that request went out."""
    requests: list = []

    def heard(topic: str, payload) -> None:
        if topic == "light/request" and payload["claim"]["source"] == source:
            requests.append(payload)
            if len(requests) == at:
                bridge.emit("light/reached", {"source": source, "light": requests[0]["light"]})

    bridge.on_publish.append(heard)
    return requests


@pytest.mark.parametrize("first, second", [(("red", 5), ("blue", 2)), (("warm", 3), ("red", 5))])
def test_a_late_receipt_of_the_same_light_two_lights_ago_is_not_known(bridge, conn, monkeypatch, first, second):
    # Builder #4's and Reviewer-three's P2s on #9506 at 27b9bbe718: red 5, blue 2, then red 5 again
    # under one source (warm, red, warm), and only the first's receipt, late, after the third went
    # out: the third said shown=True, with no receipt of its own (only the light just before it
    # was kept).
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge, says=None)  # the ring says nothing of these: only the late receipt comes
    until(lambda: "light/reached" in conn._channel_of)
    requests = late_receipt_of_the_first(bridge, "skill:aba", at=3)
    conn.light(*first, seconds=5, source="skill:aba", wait=False)
    conn.light(*second, seconds=5, source="skill:aba", wait=False)
    third = conn.light(*first, seconds=5, source="skill:aba")
    assert [each["light"]["colour"] for each in requests] == [first[0], second[0], first[0]]
    assert third.shown is None  # the first's receipt or the third's: not known
    third.release()


def test_what_another_connection_asked_under_a_source_is_known_too(bridge, conn, monkeypatch):
    # The ring is the lamp's, whichever connection asked: red 5 on one, given back, then blue 2
    # and red 5 on another, the first red's receipt late.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge, says=None)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    try:
        until(lambda: "light/reached" in conn._channel_of and "light/reached" in other._channel_of)
        late_receipt_of_the_first(bridge, "skill:moved", at=4)  # red, its give-back, blue, red
        conn.light("red", 5, source="skill:moved", wait=False).release()
        other.light("blue", 2, seconds=5, source="skill:moved", wait=False)
        assert other.light("red", 5, seconds=5, source="skill:moved").shown is None
    finally:
        other.close()


def test_a_source_whose_lights_were_let_go_of_proves_nothing(bridge, conn, monkeypatch):
    # Builder #4's P2 on #9506: a missing history is no proof that a light is new. Past the bound,
    # a source asked under again may have had the same light: its receipt is not known. A light
    # of the program's own new source is still known, though the record was cut.
    monkeypatch.setattr(lamp.client, "_LIGHT_SEEN", 0.4)
    monkeypatch.setattr(lamp.client, "_ASKED_LIGHTS", 2)
    FakeBody(bridge).known_to(conn)
    FakeRing(bridge)  # says light/reached for each light it holds
    until(lambda: "light/reached" in conn._channel_of)
    assert conn.light("red", 5, seconds=5, source="skill:old").shown is True
    for source in ("skill:one", "skill:two"):  # skill:old let go of, past the bound of 2
        conn.light("green", 1, seconds=5, source=source, wait=False)
    assert conn.light("red", 5, seconds=5, source="skill:old").shown is None  # maybe the first's
    assert conn.light("red", 5, seconds=5).shown is True  # skill:move: never asked under before


def test_two_connections_never_both_take_one_source(bridge, conn, monkeypatch):
    # Builder #4's P2 on #9506 at 27b9bbe718: the check that no other connection held the source,
    # and the taking of it, were two steps; two connections at once both passed the check (a
    # barrier just after it), and both held skill:shared.
    FakeBody(bridge).known_to(conn)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    checked = lamp.client.Lamp._held_elsewhere
    together = threading.Barrier(2, timeout=1.0)

    def check_then_meet(self, source):
        checked(self, source)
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


def test_a_give_back_goes_out_before_another_connection_takes_its_source(bridge, conn, monkeypatch):
    # Reviewer-three's P2 on #9506 (replacement and release in order, across connections): red
    # given back on one connection, its give-back slow to go out, and blue asked on another under
    # the same source. Blue's request reached the bridge first, then red's give-back, which the
    # ring takes as the source let go: blue gone while it said held.
    FakeBody(bridge).known_to(conn)
    other = lamp.Lamp(f"ws://127.0.0.1:{bridge.port}")
    try:
        red = conn.light("red", 5, source="skill:handed", wait=False)
        until(lambda: len(asked(bridge)) == 1)
        held = threading.Event()
        send = conn._ws.send

        def slow(frame, *args, **kwargs):
            held.wait(5)  # the network, slow, on the first connection
            return send(frame, *args, **kwargs)

        monkeypatch.setattr(conn._ws, "send", slow)
        releasing = threading.Thread(target=red.release)
        releasing.start()
        time.sleep(0.1)  # its give-back queued, not gone out
        taken: list = []
        taking = threading.Thread(target=lambda: taken.append(other.light("blue", 2, source="skill:handed", wait=False)))
        taking.start()
        time.sleep(0.3)
        held.set()
        releasing.join(3)
        taking.join(3)
        until(lambda: len(asked(bridge)) == 3)
        said = [each["light"]["colour"] for each in asked(bridge)]
        assert said == ["red", "red", "blue"], said  # red asked, red given back, then blue
        assert taken and taken[0].held
        taken[0].release()
    finally:
        other.close()


def test_a_light_that_couldnt_be_asked_lets_its_source_go(bridge, conn):
    # Taken before it is asked, so a failure to ask gives the source back, for the program's other
    # connections too: here a lamp that says no clock.
    FakeBody(bridge).known_to(conn)
    clockless = lamp_bridge()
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


def test_replacements_of_one_source_go_out_in_order_whole(bridge, conn):
    # An independent pre-read's P2: with the older light's renewal (or release) in flight, two
    # replacements registered, the second asked for, then the renewal went out: warm, red, warm,
    # and the newest red said held. One replacement at a time, the older over before the newer asks.
    FakeBody(bridge).known_to(conn)
    for in_flight in ("renewal", "release"):
        source = f"skill:race-{in_flight}"
        warm = conn.light("warm", 3, source=source, wait=False)
        warm._lock.acquire()  # its renewal (or release) under way, as on its own thread
        replacements: list = []
        threads = [
            threading.Thread(target=lambda colour=colour: replacements.append(conn.light(colour, 5, source=source, wait=False)))
            for colour in ("red", "pink")
        ]
        for thread in threads:
            thread.start()
        time.sleep(0.2)  # both replacements begun, neither able to go past the older
        clock, now = conn._lamp_now()
        until_us = now + (4_000_000 if in_flight == "renewal" else 0)
        conn._publish("light/request", {"claim": dict(warm._claim, clock_id=clock, until_us=until_us), "light": warm._light})
        warm._lock.release()
        for thread in threads:
            thread.join(3)
        def asked() -> list:
            return [payload for topic, payload in bridge.published if topic == "light/request" and payload["claim"]["source"] == source]

        until(lambda: len(asked()) >= 3)
        time.sleep(0.3)  # all that is going out, gone out
        held = [each for each in replacements if each.held]
        assert len(replacements) == 2 and len(held) == 1  # one held: the newest
        said = [(each["light"]["colour"], each["claim"]["until_us"] > now) for each in asked()]
        # The older's in-flight word first, then each replacement in turn, the held one last.
        assert said[1:] == [("warm", in_flight == "renewal"), (replacements[0]._light["colour"], True),
                            (held[0]._light["colour"], True)], said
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
        red = other.light("red", 5, source="skill:shared", wait=False)  # let go: its own now
        assert red.held
        red.release()
        shared = lambda: [p["light"]["colour"] for t, p in bridge.published if t == "light/request" and p["claim"]["source"] == "skill:shared"]  # noqa: E731
        until(lambda: len(shared()) == 4)
        assert shared() == ["warm", "warm", "red", "red"]  # each asked, then given back: red never under warm
        lingering = other.light("blue", 2, source="skill:closing", wait=False)
        other.close()  # a closed connection holds nothing
        assert lingering.held and conn.light("blue", 2, source="skill:closing", wait=False).held
    finally:
        other.close()
