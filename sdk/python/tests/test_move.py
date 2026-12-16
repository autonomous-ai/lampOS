"""pai.move(): degrees from standing in, the body's encoder counts out, on body/mood."""

from __future__ import annotations

import json
import logging
import re
import sys
import threading
import time

import pytest

import pai
from pai.testing import LIMITS, LIMITS_APP_REACH, LIMITS_WITH_REACH, STANDING, FakeBody
from conftest import STALL

# Each pose and the counts lamp-school's toCounts (sdk/apps/lamp-school/src/lamp/body.ts) gives for it, worked
# out by Node from its own expression, Math.round((deg * WAY[i]) / (360 / 4096)) with WAY
# [-1, 1, 1, 1, 1]: the same pose is the same counts on Mirror and here.
LAMP_SCHOOL = [
    ([10, -5, 2.5, 45, -90], [-114, -57, 28, 512, -1024]),
    # Half a count each way: a half goes up (Python's round() would give 0, 0, 0, 2, -2).
    ([45 / 1024, 45 / 1024, -45 / 1024, 2.5 * 45 / 512, -2.5 * 45 / 512], [0, 1, 0, 3, -2]),
    ([-15, 7.3, -22, 30.05, 0.04], [171, 83, -250, 342, 0]),
]


@pytest.mark.parametrize(("degrees", "counts"), LAMP_SCHOOL)
def test_degrees_become_the_bodys_counts_as_lamp_school_makes_them(degrees, counts):
    assert pai.move_counts([degrees]) == [counts]


def test_the_heads_pitch_is_up_and_the_rest_go_with_their_counts():
    assert pai.MOVE_JOINTS == ("head_pitch", "head_roll", "base_yaw", "shoulder", "elbow")
    turn = 4096 / 360
    up, right = pai.move_counts([[90, 0, 0, 0, 0], [0, 0, 90, 0, 0]])
    assert up == [round(-90 * turn), 0, 0, 0, 0]  # the head up is fewer counts
    assert right == [0, 0, round(90 * turn), 0, 0]  # the base to the robot's right is more


def test_move_sends_exactly_the_bodys_move_on_body_mood(bridge, conn):
    nod_up = [[0, 0, 0, 0, 0], [10, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
    assert conn.move(nod_up, step_ms=750, name="nod-up", wait=False) == {"sent": True}  # sent, not waited for
    assert bridge.calls == [
        (
            "body/mood",
            {"move": {"name": "nod-up", "step_ms": 750, "frames": [[0, 0, 0, 0, 0], [-114, 0, 0, 0, 0], [0, 0, 0, 0, 0]]}},
        )
    ]


def test_the_module_moves_its_default_lamp_with_the_defaults(bridge):
    # Confirmed by default, as pai move is (the RC1 developer's run, 3 Dec): played, or why not.
    FakeBody(bridge).known_to(pai.connect("127.0.0.1", bridge.port))
    # Tuples are frames too; 30 degrees of the shoulder and elbow, 341 counts, within the 350 a robot's body
    # takes (45, 512 counts, it refuses: pai sim's body now does too).
    frames = [(0, 0, 0, 0, 0), (0, 0, 0, 30, -30), (0, 0, 0, 30, -30), (0, 0, 0, 0, 0)]
    assert pai.move(frames) == {"name": "move", "state": "over"}
    leant = [0, 0, 0, 341, -341]
    assert bridge.calls == [("body/mood", {"move": {"name": "move", "step_ms": 600, "frames": [[0] * 5, leant, leant, [0] * 5]}})]
    assert pai.move(frames, wait=False) == {"sent": True}  # sent, and nothing waited for


def test_a_frame_of_the_wrong_length_or_kind_is_refused_before_anything_is_sent(bridge, conn):
    with pytest.raises(ValueError, match="frame 1 has 4 values, not 5"):
        conn.move([[0, 0, 0, 0, 0], [1, 2, 3, 4], [0, 0, 0, 0, 0]])
    with pytest.raises(ValueError, match="a move has frames"):
        conn.move([])
    with pytest.raises(TypeError, match="frame 0 is not five numbers"):
        conn.move([5])
    with pytest.raises(TypeError, match="a list of frames"):
        conn.move("nod")
    with pytest.raises(TypeError, match="frame 0's base_yaw is not a number"):
        conn.move([[0, 0, "left", 0, 0]])
    with pytest.raises(TypeError, match="frame 0's head_pitch is not a number"):
        conn.move([[True, 0, 0, 0, 0]])
    with pytest.raises(ValueError, match="frame 0's elbow is nan"):
        conn.move([[0, 0, 0, 0, float("nan")]])
    with pytest.raises(ValueError, match="step_ms 0 is not from 40 to 1000"):
        conn.move([[0, 0, 0, 0, 0]], step_ms=0)
    with pytest.raises(ValueError, match="step_ms is a whole number"):
        conn.move([[0, 0, 0, 0, 0]], step_ms=7.5)  # type: ignore[arg-type]
    assert bridge.calls == []


def test_what_every_move_keeps_is_checked_and_reach_is_left_to_the_body(bridge, conn):
    # What the body asks of every move (moves.rs, check_reach) is refused here, unsent, in its words.
    up = [[0, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
    for bad, said in (
        (dict(frames=up, step_ms=39), "step_ms 39 is not from 40 to 1000"),
        (dict(frames=up, step_ms=1001), "step_ms 1001 is not from 40 to 1000"),
        (dict(frames=up, step_ms=40), "it lasts 80 ms (3 frames, 40 ms apart), not 1500 to 10000"),
        (dict(frames=[[0] * 5] * 12, step_ms=1000), "it lasts 11000 ms"),
        (dict(frames=[[0] * 5, [5, 0, 0, 0, 0]], step_ms=1000, ), "begins and ends standing"),
        (dict(frames=[[1, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0] * 5], step_ms=1000), "begins and ends standing"),
        (dict(frames=up, step_ms=750, name="Look Up"), "'Look Up' is not a move's name"),
        (dict(frames=up, step_ms=750, name="x" * 33), "is not a move's name: 1 to 32 of a-z, 0-9, - and _"),
    ):
        with pytest.raises(ValueError, match=re.escape(said)):
            conn.move(**bad)
    assert bridge.calls == []
    # A sliver of a degree is no count: it still ends standing.
    assert conn.move([[0, 0, 0, 0, 0.01], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]], step_ms=750, name="look_up-2", wait=False) == {"sent": True}
    # Past any robot's reach, on a robot that says none: still sent; the body judges and says so on body/gesture.
    assert conn.move([[0, 0, 0, 0, 0], [0, 0, 0, 0, 170], [0, 0, 0, 0, 0]], step_ms=750, wait=False) == {"sent": True}
    assert bridge.calls[1][1]["move"]["frames"][1] == [0, 0, 0, 0, 1934]


LOOK = [[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0], [3, 0, -15, 0, 0], [0, 0, 0, 0, 0]]


def test_a_move_waited_for_returns_the_bodys_word_once_it_is_over(bridge, conn):
    # FT-2 and FT-8: "sent: true" said only that the body had it; a drop came 7 s later, unseen.
    body = FakeBody(bridge).known_to(conn)
    assert conn.move(LOOK, name="look", wait=True) == {"name": "look", "state": "over"}
    assert body.asked == [{"move": {"name": "look", "step_ms": 600, "frames": pai.move_counts(LOOK)}}]
    pai.connect("127.0.0.1", bridge.port)  # the module waits the same way
    assert pai.move(LOOK, wait=True) == {"name": "move", "state": "over"}


def test_a_move_the_body_dropped_raises_saying_why(bridge, conn):
    body = FakeBody(bridge, drop=True, why="dropped: busy, conversation").known_to(conn)
    with pytest.raises(pai.ServiceError, match="^the body dropped look: busy, conversation$"):
        conn.move(LOOK, name="look", wait=True)
    body.why, body.after = None, 0.3  # as a robot asleep drops it: later, and saying nothing
    body.sleeps(True)
    with pytest.raises(pai.ServiceError, match=re.escape("the body dropped look: the robot is asleep (night-sleep holds the body)")):
        conn.move(LOOK, name="look", wait=True)
    body.why = "dropped: asleep"
    with pytest.raises(pai.ServiceError, match=re.escape("the body dropped look: the robot is asleep (night-sleep holds the body)")):
        conn.move(LOOK, name="look", wait=True)
    body.why = None
    body.sleeps(False)
    with pytest.raises(pai.ServiceError, match="the body dropped look: the body gave no reason"):
        conn.move(LOOK, name="look", wait=True)


def test_a_move_the_body_says_nothing_of_times_out(bridge, conn):
    FakeBody(bridge, silent=True).known_to(conn)
    started = time.monotonic()
    with pytest.raises(pai.Timeout, match="the body said nothing of look within 0.4 s: it may not have played"):
        conn.move(LOOK, name="look", wait=True, timeout=0.4)
    assert time.monotonic() - started < 1.0 + STALL


def test_waiting_needs_the_bodys_word(bridge, conn, monkeypatch):
    monkeypatch.setattr(pai.client, "_RESCAN_WAIT", 0.1)
    with pytest.raises(pai.ServiceError, match="says nothing of its gestures"):
        conn.move(LOOK, wait=True)
    assert bridge.calls == []  # nothing sent that couldn't be followed


def test_a_frame_past_a_joints_reach_is_a_warning(bridge, conn, caplog):
    # FT-10: the body keeps each joint to its reach (body/limits); a frame past it played "over"
    # and moved nothing. Said by joint and frame, from the robot's own limits.
    FakeBody(bridge).known_to(conn)
    with caplog.at_level(logging.WARNING, logger="pai"):
        assert conn.move([[0, 0, 0, 0, 0], [20, 0, 15, 0, 0], [-3, 0, -50, 40, 0], [0, 0, 0, 0, 0]], wait=False) == {"sent": True}
    said = [record.getMessage() for record in caplog.records]
    assert said == [
        "pai: frame 1 asks head_pitch for 20.0° up, past its reach on this robot (1.3° down to 13.2° up from standing): it goes only as far as it reaches",
        "pai: frame 2 asks base_yaw for 50.0° left, past its reach on this robot (42.2° left to 42.2° right from standing): it goes only as far as it reaches",
        "pai: frame 2 asks shoulder for +40.0°, past its reach on this robot (-89.0° to +36.9° from standing): it goes only as far as it reaches",
    ]
    caplog.clear()
    with caplog.at_level(logging.WARNING, logger="pai"):
        conn.move(LOOK)
    assert caplog.records == []


def test_a_joint_resting_outside_its_window_is_no_warning(bridge, conn, caplog):
    # The team's run (3 Dec): every move warned "head_pitch is at 26.4° up now, outside its reach"
    # though it drove the head 3°, within reach: a robot at rest sits outside that window (folded),
    # and moves from there as usual. Only a frame driving a joint past its reach is said.
    FakeBody(bridge).known_to(conn)
    bridge.kept["body/joint_states"] = dict(STANDING, position=[-0.0138, 0.7731, 0.6765, -0.0092, -0.5384])
    with caplog.at_level(logging.WARNING, logger="pai"):
        conn.move(LOOK)
    assert caplog.records == []


def test_a_programs_moves_are_named_after_it_the_same_each_run(bridge, conn, monkeypatch):
    # TEAM-10: the body keeps one move a name and 64 names until it restarts; a new name each run
    # filled it, and every later move was dropped. A program's moves are named after its file.
    body = FakeBody(bridge).known_to(conn)
    for first, name in (
        ("/home/me/kit/Peek Left.py", "peek-left"),
        ("06-move.py", "06-move"),
        ("", "move"),  # a prompt
        ("-c", "move"),
        ("/x/site-packages/pytest/__main__.py", "pytest"),  # python -m pytest: its package's folder
        ("/x/ipykernel_launcher.py", "move"),
        ("/x/" + "a" * 40 + ".py", "a" * 32),
    ):
        monkeypatch.setattr(sys, "argv", [first])
        assert pai.client.program_move_name() == name
    monkeypatch.setattr(sys, "argv", ["/home/me/peek.py"])
    conn.move(LOOK)
    conn.move(LOOK, wait=True)
    assert [asked["move"]["name"] for asked in body.asked] == ["peek", "peek"]


def test_a_program_sending_many_move_names_is_told(bridge, conn, caplog):
    FakeBody(bridge).known_to(conn)
    with caplog.at_level(logging.WARNING, logger="pai"):
        for n in range(10):
            conn.move(LOOK, name=f"look-{n}", wait=False)
            conn.move(LOOK, name="look-0", wait=False)  # a name again is no new one
    said = [record.getMessage() for record in caplog.records]
    assert said == [
        "pai: this program has sent moves of 9 names; the body keeps 64 at most, each until it restarts, and drops a "
        "new one past that: a move's name is like a file name: reuse it; changing the frames under the same name "
        "replaces the move"
    ]


def test_an_earlier_moves_over_never_ends_the_wait_for_this_one(bridge, conn):
    # Builder #3's P2 on #9427 at 2450d01675: an over of an earlier send of the same name, told
    # after this request, ended the wait as "over", hiding this move's drop.
    body = FakeBody(bridge, stale=True, drop=True).known_to(conn)
    with pytest.raises(pai.ServiceError, match="^the body dropped look: "):
        conn.move(LOOK, name="look", wait=True)
    body.drop = False  # and played: its own began, then its over
    assert conn.move(LOOK, name="look", wait=True) == {"name": "look", "state": "over"}



def test_what_came_before_the_request_went_out_is_not_its_word(bridge, conn, monkeypatch):
    # The Reviewer's P2 on #9427 at f57c8bf0e6: the writer held behind an earlier publish, so the
    # request still queued and the bridge with no call yet, an earlier send's began and over
    # came; then the body dropped this one. The wait took the old over as this one's.
    FakeBody(bridge, drop=True, why="dropped: busy, skill").known_to(conn)
    keeper = conn.listen("body/gesture", timeout=5)  # body/gesture listened to already
    bridge.wait_for(lambda: "body/gesture" in bridge.subscribed())
    holding, release = threading.Event(), threading.Event()
    send = conn._ws.send

    def held(message, *args, **kwargs):
        if isinstance(message, bytes) and message[:1] == b"\x01":  # the publish: the writer is held on it
            holding.set()
            release.wait(3)
        return send(message, *args, **kwargs)

    monkeypatch.setattr(conn._ws, "send", held)
    conn.publish("my/note", {"n": 1})
    assert holding.wait(3)
    outcome: list[BaseException | None] = []
    waiting = threading.Thread(target=lambda: outcome.append(raised(lambda: conn.move(LOOK, name="look", wait=True, timeout=5))))
    waiting.start()
    until(lambda: any(kind is None and frame[:1] == b"\x02" for kind, _, frame, *_ in conn._outbox._frames))  # queued
    assert [service for service, _ in bridge.calls] == []
    bridge.emit("body/gesture", {"name": "look", "state": "began"})  # an earlier send's, told now
    bridge.emit("body/gesture", {"name": "look", "state": "over"})
    time.sleep(0.2)  # come, while the request waits to go out
    release.set()
    waiting.join(5)
    keeper.close()
    assert isinstance(outcome[0], pai.ServiceError) and str(outcome[0]) == "the body dropped look: busy, skill"


def paused_after_sending(conn, monkeypatch, until_said, after: float = 0.2) -> None:
    """The writer, having written a service call whole, stops before it can look again: until
    ``until_said`` (an Event) is set, then ``after`` seconds more, the body's word on it read."""
    send = conn._ws.send

    def paused(message, *args, **kwargs):
        sent = send(message, *args, **kwargs)
        if isinstance(message, bytes) and message[:1] == b"\x02":
            until_said.wait(3)
            time.sleep(after)
        return sent

    monkeypatch.setattr(conn._ws, "send", paused)


def test_the_bodys_word_read_before_the_writer_looks_again_is_never_erased(bridge, conn, monkeypatch):
    # The Reviewer's P2 on #9427 at b95db25c63: the request written, its real began and over read
    # before the writer drew the boundary, then erased: a move that played timed out. Its word is
    # kept; come as it was written, it can't be told from an earlier one's, so it is not sure.
    body = FakeBody(bridge).known_to(conn)
    paused_after_sending(conn, monkeypatch, body.told)
    with pytest.raises(pai.ServiceError, match="^not sure whether look played: the body's word on it came as the request went out"):
        conn.move(LOOK, name="look", wait=True, timeout=5)


def test_a_refusal_read_before_the_writer_looks_again_is_reported(bridge, conn, monkeypatch):
    # The same, with a real refusal (busy), then a later pair of the same name: it returned over.
    # Builder #3 met it through #9429's unchanged new_gesture.py: the refusal is said.
    body = FakeBody(bridge, drop=True, why="dropped: busy, conversation").known_to(conn)
    paused_after_sending(conn, monkeypatch, body.told)

    def later_pair() -> None:
        body.told.wait(3)
        time.sleep(0.3)
        bridge.emit("body/gesture", {"name": "look", "state": "began"})
        bridge.emit("body/gesture", {"name": "look", "state": "over"})

    threading.Thread(target=later_pair, daemon=True).start()
    with pytest.raises(pai.ServiceError, match="^the body dropped look: busy, conversation$"):
        conn.move(LOOK, name="look", wait=True, timeout=5)


def test_waiting_to_see_the_request_written_keeps_to_the_moves_deadline(bridge, conn, monkeypatch):
    # The Reviewer's P2 at b95db25c63: that wait took up to 2 s whatever the deadline;
    # move(timeout=.04) returned after 261 ms.
    FakeBody(bridge, silent=True).known_to(conn)
    forever = threading.Event()
    paused_after_sending(conn, monkeypatch, forever, after=0)
    threading.Timer(0.25, forever.set).start()  # the writer looks again 250 ms after writing
    started = time.monotonic()
    with pytest.raises(pai.Timeout, match="^not sure whether look played: its request wasn't seen written within 0.08 s"):
        conn.move(LOOK, name="look", wait=True, timeout=0.08)
    assert time.monotonic() - started < 0.2 + STALL


def test_a_move_says_who_asks_and_how_much_it_matters(bridge, conn):
    # TEAM-12: a program that gives way to talk asks as a skill; pai.move couldn't say so.
    body = FakeBody(bridge).known_to(conn)
    assert conn.move(LOOK, name="look", wait=True, priority="skill", source="skill:showcase") == {"name": "look", "state": "over"}
    assert body.asked[-1]["source"] == "skill:showcase" and body.asked[-1]["priority"] == "skill"
    conn.move(LOOK, name="look")
    assert "source" not in body.asked[-1] and "priority" not in body.asked[-1]
    for bad, said in (
        (dict(priority="boss"), "a priority is one of idle, skill, conversation, safety, person"),
        (dict(priority="Skill"), "a priority is one of"),
        (dict(source=""), "a source names who asks"),
        (dict(source="x" * 65), "1 to 64 bytes"),
        (dict(source="skill:\nmine"), "no control characters"),
    ):
        with pytest.raises(ValueError, match=said):
            conn.move(LOOK, name="look", **bad)


def raised(do):
    try:
        do()
    except BaseException as error:  # noqa: BLE001 - what it raised is the test's
        return error
    return None


def until(ready, timeout: float = 3.0) -> None:
    deadline = time.monotonic() + timeout
    while not ready():
        assert time.monotonic() < deadline, "waited in vain"
        time.sleep(0.005)


def test_a_wait_whose_events_overflowed_is_never_played(bridge, conn, monkeypatch):
    # Builder #3's regression (#9429 c7352449539): 101 events before they were read, the first this
    # move's drop; the inbox of 100 lost it, and the wait said "over".
    monkeypatch.setattr(pai.client, "_GESTURE_EVENTS", 100, raising=False)  # 0.1.17 had 100 fixed
    FakeBody(bridge, flood=101).known_to(conn)
    with pytest.raises(pai.ServiceError, match=r"^not sure whether look played: the body's messages came faster than they were read"):
        conn.move(LOOK, name="look", wait=True)
    monkeypatch.setattr(pai.client, "_GESTURE_EVENTS", 1000)  # room for them all: the drop is read
    with pytest.raises(pai.ServiceError, match="^the body dropped look: held by a hand$"):
        conn.move(LOOK, name="look", wait=True)


def test_a_drop_lost_as_the_wait_takes_its_next_message_is_never_played(bridge, conn, monkeypatch):
    # The Reviewer's P2 on #9427 at bf2be1ca89: the inbox overflowed between the loss check and
    # the take, the real refusal lost, and a surviving over returned played (dropped=2). The
    # loss is taken with each message, under one lock, and checked again before "played".
    monkeypatch.setattr(pai.client, "_GESTURE_EVENTS", 1)
    body = FakeBody(bridge, silent=True).known_to(conn)
    take = pai.client._NumberedInbox.take_numbered
    takes: list[int] = []

    def racing(self, timeout):
        takes.append(1)
        if len(takes) == 2:  # its began taken, the loss checked: now its refusal, lost for room, then an over
            for event in ({"name": "look", "state": "dropped", "why": "dropped: busy, conversation"}, {"name": "look", "state": "over"}):
                with conn._order:  # numbered as the reader numbers what it receives
                    conn._received += 1
                    number = conn._received
                self.offer(("body/gesture", "json", json.dumps(event).encode()), number)
        return take(self, timeout)

    monkeypatch.setattr(pai.client._NumberedInbox, "take_numbered", racing)

    def began() -> None:
        until(lambda: body.asked)
        bridge.emit("body/gesture", {"name": "look", "state": "began"})

    threading.Thread(target=began, daemon=True).start()
    with pytest.raises(pai.ServiceError, match="^not sure whether look played: the body's messages came faster"):
        conn.move(LOOK, name="look", wait=True, timeout=3)


def test_what_the_reader_received_before_the_request_was_written_stays_before_it(bridge, conn, monkeypatch):
    # The second reader's P2 at bf2be1ca89: events were numbered as they were put in the inbox, after
    # the reader received them; a reader slow to get to them let an earlier move's pair be numbered
    # after both write marks, and the wait said played with no word on this move at all.
    FakeBody(bridge, silent=True).known_to(conn)
    keeper = conn.listen("body/gesture", timeout=5)
    bridge.wait_for(lambda: "body/gesture" in bridge.subscribed())
    held_writer, release_writer = threading.Event(), threading.Event()
    slow_reader, release_reader = threading.Event(), threading.Event()
    send, deliver = conn._ws.send, conn._deliver

    def holding(message, *args, **kwargs):
        if isinstance(message, bytes) and message[:1] == b"\x01":
            held_writer.set()
            release_writer.wait(3)
        return send(message, *args, **kwargs)

    def slow(*args):  # received already; the reader gets to it only later
        slow_reader.set()
        release_reader.wait(3)
        return deliver(*args)

    monkeypatch.setattr(conn._ws, "send", holding)
    conn.publish("my/note", {"n": 1})
    assert held_writer.wait(3)
    outcome: list[BaseException | None] = []
    waiting = threading.Thread(target=lambda: outcome.append(raised(lambda: conn.move(LOOK, name="look", wait=True, timeout=1.5))))
    waiting.start()
    until(lambda: any(kind is None and frame[:1] == b"\x02" for kind, _, frame, *_ in conn._outbox._frames))
    monkeypatch.setattr(conn, "_deliver", slow)
    bridge.emit("body/gesture", {"name": "look", "state": "began"})  # an earlier move's, received now
    bridge.emit("body/gesture", {"name": "look", "state": "over"})
    assert slow_reader.wait(3)
    time.sleep(0.1)
    release_writer.set()  # the request is written, both marks taken, as the reader still holds them
    time.sleep(0.3)
    monkeypatch.setattr(conn, "_deliver", deliver)
    release_reader.set()
    waiting.join(5)
    keeper.close()
    assert isinstance(outcome[0], pai.Timeout), outcome  # no word on this move came: never played


def test_a_wait_that_names_its_source_takes_no_other_askers_word(bridge, conn):
    # The second reader's P2: two waits of the same name, one asked as skill:first and one as
    # skill:second, both returned the first's over. With a source given, its source must match.
    body = FakeBody(bridge, silent=True).known_to(conn)
    outcomes: dict[str, object] = {}

    def wait(source: str) -> None:
        outcomes[source] = raised(lambda: outcomes.setdefault(f"{source} got", conn.move(LOOK, wait=True, timeout=1.5, source=source)))

    waits = [threading.Thread(target=wait, args=(source,)) for source in ("skill:first", "skill:second")]
    for each in waits:
        each.start()
    until(lambda: len(body.asked) == 2)
    time.sleep(0.2)  # both written
    bridge.emit("body/gesture", {"name": "move", "state": "began", "source": "skill:first"})
    bridge.emit("body/gesture", {"name": "move", "state": "over", "source": "skill:first"})
    for each in waits:
        each.join(5)
    assert outcomes["skill:first got"] == {"name": "move", "state": "over", "source": "skill:first"}
    assert isinstance(outcomes["skill:second"], pai.Timeout) and "skill:second got" not in outcomes


def test_no_timeout_and_the_write_unseen_is_a_timeout_not_a_crash(bridge, conn, monkeypatch):
    # The second reader's P2: move(timeout=None) with the write's second mark still pending raised
    # TypeError formatting None.
    monkeypatch.setattr(pai.client, "_FLUSH", 0.2)
    FakeBody(bridge, silent=True).known_to(conn)
    forever = threading.Event()
    paused_after_sending(conn, monkeypatch, forever, after=0)
    try:
        with pytest.raises(pai.Timeout, match="^not sure whether look played: its request wasn't seen written within 0.2 s$"):
            conn.move(LOOK, name="look", wait=True, timeout=None)
    finally:
        forever.set()


def test_why_a_move_dropped_is_asked_within_the_moves_own_time(bridge, conn):
    # The second reader's P2: a drop with no reason read whether the robot sleeps with a second for
    # each read, whatever the move's timeout (0.1 s took 1.0 s).
    FakeBody(bridge, drop=True, after=0.01).known_to(conn)
    del bridge.kept["expression/state"]  # there, keeping nothing: a read waits its whole time
    started = time.monotonic()
    with pytest.raises(pai.ServiceError, match="^the body dropped look: "):
        conn.move(LOOK, name="look", wait=True, timeout=0.3 + STALL)  # the drop must beat it
    assert time.monotonic() - started < 0.6 + 2 * STALL


def test_a_source_is_refused_as_the_body_would_refuse_it(bridge, conn):
    # The second reader's P2: C1 control characters (U+0080 to U+009F) were taken; the body's
    # Source::new refuses them (Rust's char::is_control), so who asked silently went missing.
    FakeBody(bridge).known_to(conn)
    for bad in ("skill:nel\x85", "skill:csi\x9b", "skill:osc\x9d", "skill:\x00", "skill:\x7f"):
        with pytest.raises(ValueError, match="no control characters"):
            conn.move(LOOK, name="look", source=bad)
    conn.move(LOOK, name="look", source="skill:café ☕")  # anything else that is text goes


def test_a_folder_apps_moves_are_named_after_its_folder_or_its_app(monkeypatch, tmp_path):
    # The team's run: every folder app (main.py) moved as "main", each replacing the others' move.
    folder = tmp_path / "Moth Light"
    folder.mkdir()
    monkeypatch.setattr(sys, "argv", [str(folder / "main.py")])
    monkeypatch.delenv("LAMP_APP", raising=False)
    assert pai.client.program_move_name() == "moth-light"
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "peek.py")])
    assert pai.client.program_move_name() == "peek"
    monkeypatch.setenv("LAMP_APP", "curtain-call")  # deployed: the app's own name on the robot
    assert pai.client.program_move_name() == "curtain-call"
    assert pai.deployed() == "curtain-call"
    monkeypatch.setenv("PAI_APP", "new-app")
    assert pai.deployed() == pai.client.program_move_name() == "new-app"
    monkeypatch.setenv("PAI_APP", "")
    assert pai.deployed() is None and pai.client.program_move_name() == "peek"
    monkeypatch.delenv("LAMP_APP")
    monkeypatch.delenv("PAI_APP")
    assert pai.deployed() is None


REFUSED = (
    "a move this body cannot play: frame 1 takes joint 2 300 counts, farther than 250, this robot's yaw reach (--reach)"
)


def test_a_drop_says_the_bodys_reason_first_and_guesses_nothing_then(bridge, conn):
    # #9484 (first/kit-drop-why at eff22f4a90): the body says each drop's and end's reason in plain
    # words on body/gesture, whatever its switches, last; its why only under its arbitration. The
    # RC1 developer's run: 14 of 19 drops lost their reason. The messages as the body's tests have them.
    body = FakeBody(bridge, drop=True).known_to(conn)
    for fields, said in (
        ({"reason": "a hand holds it"}, "a hand holds it"),  # --arbitration off, as the product runs
        ({"reason": "paused"}, "paused"),
        ({"reason": "another gesture plays"}, "another gesture plays"),
        ({"reason": "ended by a hand"}, "ended by a hand"),
        ({"source": "skill:dance", "why": "dropped: busy, skill", "by": "skill:stretch-break", "reason": "busy, skill"},
         "busy, skill"),
        ({"why": f"dropped: {REFUSED}", "mark": "00000000000000aa", "reason": REFUSED}, REFUSED),
    ):
        body.fields = fields
        with pytest.raises(pai.ServiceError) as raised:
            conn.move(LOOK, name="look")
        said = said.replace("takes joint 2 300 counts, farther than 250", "asks base_yaw for 26.4° right, farther than 250 counts, which is 22.0° right")
        assert str(raised.value) == f"the body dropped look: {said.replace(' (--reach)', '')}"  # never the 64 names' guess
    body.fields = {"reason": "asleep"}
    body.sleeps(True)
    with pytest.raises(pai.ServiceError, match=re.escape("the body dropped look: the robot is asleep (night-sleep holds the body)")):
        conn.move(LOOK, name="look")
    body.sleeps(False)
    names = 'move "look": 64 moves of other names were sent already, none of a new name until the body restarts'
    body.fields = {"reason": f"a move this body cannot play: {names}"}
    with pytest.raises(pai.ServiceError, match=re.escape(f"{names}: reuse a move's name, or restart the body")):
        conn.move(LOOK, name="look")
    body.fields = {}  # neither: only then the guess, said as one
    with pytest.raises(pai.ServiceError, match=re.escape("the body gave no reason; maybe this name is new to it")):
        conn.move(LOOK, name="look")


def test_a_frame_past_a_joints_move_reach_is_refused_before_it_is_sent(bridge, conn, caplog):
    # #9484 (first/kit-drop-why at 61f547d774): body/limits says each joint's move reach, what a
    # move sent is held to (the product's: the base 250 counts, the head 200, the arm 350); a -25
    # degree yaw was refused by the body with no warning here (3 Dec). Refused here, sent never.
    FakeBody(bridge, limits=LIMITS_WITH_REACH).known_to(conn)
    yaw = "22.0° left to 22.0° right from standing"
    for frame, said in (
        ([0, 0, 25, 0, 0], f"frame 1 asks base_yaw for 25.0° right, farther than a move may take it on this robot ({yaw})"),
        ([0, 0, -25, 0, 0], f"frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this robot ({yaw})"),
        ([20, 0, -25, 0, 0],
         "frame 1 asks head_pitch for 20.0° up, farther than a move may take it on this robot (17.6° down to 17.6° up "
         f"from standing); frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this robot ({yaw})"),
    ):
        with pytest.raises(ValueError) as raised:
            conn.move([[0] * 5, frame, [0] * 5], step_ms=750)
        assert str(raised.value) == f"{said}: the body refuses such a move, so it wasn't sent"
    assert [service for service, _ in bridge.calls] == []
    # Within it, played; past a joint's least or most but within the reach (the head's pitch: 200
    # counts of reach, 150 up of window), the body goes only as far as it reaches, as before.
    with caplog.at_level(logging.WARNING, logger="pai"):
        assert conn.move([[0] * 5, [15, 0, 20, 0, 0], [0] * 5], step_ms=750) == {"name": "move", "state": "over"}
    assert [record.getMessage() for record in caplog.records] == [
        "pai: frame 1 asks head_pitch for 15.0° up, past its reach on this robot (1.3° down to 13.2° up from standing): "
        "it goes only as far as it reaches"
    ]


def test_each_way_of_a_joints_move_reach_is_its_own(bridge, conn):
    # With the app's reach, each side is its own (moves.rs Reach::of_hardware): the shoulder 918
    # counts back and 378 forward, the head 400 up and 1000 down.
    FakeBody(bridge, limits=LIMITS_APP_REACH).known_to(conn)
    with pytest.raises(ValueError, match=re.escape("frame 1 asks shoulder for +40.0°, farther than a move may take it on this robot (-80.7° to +33.2° from standing)")):
        conn.move([[0] * 5, [0, 0, 0, 40, 0], [0] * 5], step_ms=750)
    with pytest.raises(ValueError, match=re.escape("frame 1 asks head_pitch for 40.0° up, farther than a move may take it on this robot (87.9° down to 35.2° up from standing)")):
        conn.move([[0] * 5, [40, 0, 0, 0, 0], [0] * 5], step_ms=750)
    assert conn.move([[0] * 5, [0, 0, 0, -40, 0], [0] * 5], step_ms=750, wait=False) == {"sent": True}  # 455 of the 918 back


def test_a_gesture_is_one_of_the_bodys_and_waited_for(bridge, conn):
    # The RC1 developer's run (3 Dec): an unknown gesture name waited 30 s (the body only notes it
    # in its journal). Confirmed by default, as a move is.
    body = FakeBody(bridge).known_to(conn)
    assert pai.GESTURES == ("nod", "headshake", "greeting", "laugh", "shy", "stretching")
    assert conn.gesture("nod") == {"name": "nod", "state": "over"}
    assert conn.gesture("shy", wait=False, priority="skill", source="skill:peek") == {"sent": True}
    assert body.asked == [{"gesture": "nod"}, {"gesture": "shy", "source": "skill:peek", "priority": "skill"}]
    for name, said in (
        ("nodd", "the body's gestures are nod, headshake, greeting, laugh, shy and stretching, not 'nodd'; did you mean 'nod'?"),
        ("dance", "not 'dance'; a move of your own is pai.move()"),
        (None, "not None; a move of your own is pai.move()"),
    ):
        with pytest.raises(ValueError, match=re.escape(said)):
            conn.gesture(name)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="a priority is one of"):
        conn.gesture("nod", priority="urgent")
    body.drop, body.reason = True, "a hand holds it"
    with pytest.raises(pai.ServiceError, match=r"^the body dropped nod: a hand holds it$"):
        conn.gesture("nod")
    assert len(body.asked) == 3  # nothing sent for what was refused here


def test_a_gesture_is_checked_against_the_names_the_body_says(bridge, conn):
    # #9484 (first/kit-drop-why at 9582b16a8f): body/limits names the body's own gestures, its
    # clips and its --moves; checked against them, a near one said.
    body = FakeBody(bridge, limits=dict(LIMITS, gestures=["nod", "wiggle"])).known_to(conn)
    assert conn.gesture("wiggle") == {"name": "wiggle", "state": "over"}
    with pytest.raises(ValueError, match=re.escape("the body's gestures are nod and wiggle, not 'wigle'; did you mean 'wiggle'?")):
        conn.gesture("wigle")
    with pytest.raises(ValueError, match=re.escape("not 'laugh'; a move of your own is pai.move()")):
        conn.gesture("laugh")  # one of the product's six, but not this body's
    assert body.asked == [{"gesture": "wiggle"}]



def test_a_gesture_is_never_sent_past_its_one_deadline(bridge, conn):
    # An independent pre-read's P2: with body/limits there but silent, gesture("nod", timeout=0.05)
    # took 1.067 s reading the body's names, and still sent the gesture (wait=False: 1.009 s, sent).
    body = FakeBody(bridge).known_to(conn)
    bridge.kept.pop("body/limits")  # there, and says nothing yet
    for wait in (True, False):
        started = time.monotonic()
        with pytest.raises(pai.Timeout, match=re.escape("nod wasn't sent: its 0.05 s went on reading the body's gestures")):
            conn.gesture("nod", timeout=0.05, wait=wait)
        assert time.monotonic() - started < 0.4 + STALL
    assert body.asked == [] and [service for service, _ in bridge.calls] == []
    assert conn.gesture("nod", timeout=3) == {"name": "nod", "state": "over"}  # time enough: the six, and played


@pytest.mark.parametrize(
    "body, said",
    [
        (
            "a move this body cannot play: frame 2 takes joint 2 341 counts, farther than 250, this robot's yaw reach (--reach)",
            "a move this body cannot play: frame 2 asks base_yaw for 30.0° right, farther than 250 counts, which is 22.0° right, this robot's yaw reach",
        ),
        (
            "frame 1 takes joint 0 -205 counts, farther than 200, this robot's reach",
            "frame 1 asks head_pitch for 18.0° down, farther than 200 counts, which is 17.6° down, this robot's reach",
        ),
        (
            "frame 1 asks joint 2 for 900 counts a second, faster than 600",
            "frame 1 asks base_yaw to turn 79° a second, faster than 53° a second: raise step_ms or move less",
        ),
        ("it lasts 1200 ms, not 1500 to 10000", "it lasts 1200 ms, not 1500 to 10000: it lasts (frames - 1) x step_ms"),
        ("a hand holds it", "a hand holds it"),
    ],
)
def test_the_bodys_refusal_of_a_move_is_said_in_degrees_by_joint(body, said):
    from pai import client

    way = client._said("head_pitch", -205).split()[-1]
    assert client._in_degrees(body) == said.replace("18.0° down", f"18.0° {way}").replace("17.6° down", f"17.6° {way}")
