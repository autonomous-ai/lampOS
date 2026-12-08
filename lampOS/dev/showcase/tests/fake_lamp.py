"""A fake lamp for the showcase programs: the kit's own fake bridge (lamp.testing.FakeBridge, the one lm sim
serves, from the lampos-kit installed) with the topics and services a lamp's bridge serves, in the shapes a
V2 lamp sends, a product lamp's body/limits (lamp.testing.LIMITS: a real lamp's, its head lifting 13 degrees
and dipping 1), and a body that holds a request to the rules body.md gives:

- a sent move: reach, speed, 1.5 to 10 s, the first and last frame standing ("Moves from files");
- who asks: only `source` and `priority` beside a gesture or a move, the priority one of person, safety,
  conversation, skill and idle, else the request is dropped; with none, it is the conversation's;
- one gesture at a time: one asked while another plays is dropped ("another gesture plays");
- an unprompted move (`skill` or `idle`) ends the moment a conversation begins ("ended: by conversation"),
  while the conversation's own play on ("Who may ask over whom").

It says began / over / dropped on body/gesture. An exact say leaves voice/state resting, as a lamp does.
Each takes a lamp's time, as lm sim's parts do: the body's own gestures lamp.testing.GESTURE_SECONDS, a move
its frames, a say SAY_SECONDS and SAY_SECONDS_A_CHARACTER a character; none with ``fast``.
The ears say the room's level every 100 ms (ears/level), its quiet as -55 dBFS; a test can have the next tenths
be loud ones (a clap's one, talk's many, the lamp's own voice). A test drives the room (presence, activity,
sound, music, air) and reads what a program did:
``lamp.calls`` (service, request), ``lamp.published`` (topic, payload), ``lamp.gestures``."""

from __future__ import annotations

import math
import os
import random
import threading
import time
from collections import deque
from typing import Any

from lamp.testing import GESTURE_SECONDS, LIMITS, SAY_SECONDS, SAY_SECONDS_A_CHARACTER, FakeBridge

STORE = "0123456789abcdef0123456789abcdef"
# A sent move's reach in counts (pitch, roll, yaw, shoulder, elbow) and top speeds in counts a second.
REACH = (200, 200, 250, 350, 350)
SPEEDS = (900, 1300, 1000, 800, 800)
CLIPS = GESTURE_SECONDS  # the body's own gestures, as long as lm sim plays them: nod 3.1 s, ...
PRIORITIES = ("person", "safety", "conversation", "skill", "idle")
MOOD_FIELDS = {"gesture", "mood", "level", "move", "source", "priority"}
TALKING = ("listening", "thinking", "speaking")


class FakeLamp(FakeBridge):
    def __init__(self, *, fast: bool = False, think_fast_text: str = "Good work today. Rest well.",
                 slow_answer: str = "Cook something simple, take a short walk, then read for half an hour.",
                 slow_delay: float = 2.0) -> None:
        self._probe_sleep = None
        self._native_wait_error = None
        self._native_waits = deque(maxlen=128)
        if os.environ.get("LAMP_HOST_WAIT_PROBE") == "1":
            import sys
            import sysconfig
            if (sys.platform != "darwin" or not sysconfig.get_config_var("HAVE_NANOSLEEP")
                    or sysconfig.get_config_var("HAVE_CLOCK_NANOSLEEP")):
                raise RuntimeError("native wait diagnostic requires Darwin nanosleep Python")
            from _host_wait_probe import measure
            self._probe_sleep = measure
        self._emissions: deque[tuple[float, str, float]] = deque(maxlen=512)
        self._tick_timings: deque[tuple[float, str, float]] = deque(maxlen=512)
        super().__init__(fast=fast)  # fast: gestures, moves and says at once, not in a lamp's time
        self.think_fast_text = think_fast_text
        self.slow_answer = slow_answer
        self.slow_delay = slow_delay
        self.clock_id = "f00dfeed-0000-4000-8000-000000000001"
        self.boot = time.monotonic() - 1000.0
        self.someone, self.by, self.nobody_since = False, "face", time.monotonic() - 600
        self.activity = "away"
        self.sitting_since = None
        self.voice = "resting"
        self.voice_kept = True  # False: no voice/state kept, as a lamp whose voice has said nothing since its bridge began
        self.light = {"on": True, "colour": "orange", "level": 2}
        self.music, self.beat_s, self.loud_db, self.floor_db = False, 0.5, 20.0, -55.0
        self.music_scores: list[float] = []  # music's ears/classes scores in turn (a laptop's speaker), else about 0.9
        self.co2 = 650
        self.senses_quiet = False  # a test stops the ears and the eyes publishing, as a stopped part does
        self.tenths: deque[tuple[float, bool]] = deque()  # the next ears/level windows: dB over the quiet, own voice
        self._room = threading.RLock()  # the room's state and its kept snapshot change together
        self.gestures: list[tuple[float, str, str, str]] = []  # (at, name, state, why)
        self._playing: dict[str, Any] | None = None  # {"name", "priority", "ended"}
        self.says: list[str] = []
        self.said_at: list[float] = []  # when each began to be said
        self.say_outcome: dict[str, Any] | None = None  # a test may make the voice refuse every say
        self.not_rendered = 0  # this many says are refused first, as a slow speech service refuses
        self.answer_mid_move = False  # think slow answers 0.15 s after a move has begun (the reviewer's probe)
        self.drop_why: str | None = None  # the body drops every gesture and move, saying this (asleep, say)
        latest = {
            "room/presence": "lamp_msgs/RoomPresence", "room/activity": "lamp_msgs/RoomActivity",
            "light/state": "lamp_msgs/Light", "light/command": "lamp_msgs/Light",
            "expression/state": "lamp_msgs/ExpressionState", "voice/state": "lamp_msgs/VoiceState",
            "air/state": "lamp_msgs/AirState", "ears/level": "lamp_msgs/RoomSound",
            "ears/classes": "lamp_msgs/SoundClasses", "voice/mute": "lamp_msgs/VoiceMute",
            "body/limits": "lamp_msgs/BodyLimits",
        }
        for topic, schema in latest.items():
            self.add_topic(topic, schema, kind="latest")
        events = {
            "ears/sudden": "lamp_msgs/SuddenSound", "room/stood_up": "lamp_msgs/StoodUp",
            "body/gesture": "lamp_msgs/BodyGesture", "light/request": "lamp_msgs/LightRequest",
            "voice/said": "lamp_msgs/Speech", "think/slow/events": "json", "tasks/step": "json",
        }
        for topic, schema in events.items():
            self.add_topic(topic, schema, kind="event")
        self._keep_all()
        self.add_service("body/mood", self._mood)
        self.add_service("body/gaze", lambda request: {"sent": True})
        self.add_service("voice/say", self._say)
        self.add_service("think/fast", self._think_fast)
        self.add_service("think/slow", self._think_slow)
        self._stop = threading.Event()
        threading.Thread(target=self._tick, daemon=True).start()

    @property
    def address(self) -> str:
        """Where a program reaches this lamp, as LAMP takes it: host:port."""
        host, port = self._server.socket.getsockname()[:2]
        return f"{host}:{port}"

    # The room, as a test sets it.

    def arrive(self, by: str = "face") -> None:
        with self._room:
            self.someone, self.by = True, by
            self.activity, self.sitting_since = "at_desk", time.monotonic()
            self._seen_now()

    def leave(self, side: str | None = "left") -> None:
        with self._room:
            sat = time.monotonic() - (self.sitting_since or time.monotonic())
            self.someone, self.nobody_since, self.activity, self.sitting_since = False, time.monotonic(), "away", None
            self._seen_now()
        self.emit("room/stood_up", {"sitting_s": int(sat), **({"side": side} if side else {})})

    def _seen_now(self) -> None:
        """As the eyes do when someone comes or goes: the kept values at once (so a program that subscribes
        next reads the room as it is now, never the empty desk before), and the news at once."""
        self._keep_all()
        if not self.senses_quiet:
            for topic in ("room/presence", "room/activity"):
                self.emit(topic, self.kept[topic])

    def stood_up(self, sitting_s: int, side: str = "right") -> None:
        self.emit("room/stood_up", {"sitting_s": sitting_s, "side": side})

    def clap(self, peak_db: float = -20.0) -> None:
        self.emit("ears/sudden", {"short": True, "loud_ms": 60, "ago_ms": 300, "peak_db": peak_db, "floor_db": -55.0})

    def clap_level(self, over_db: float = 18.0, *, tenths: int = 1, own_voice: bool = False) -> None:
        """A clap as ears/level hears it: the next tenth (or two) `over_db` over the quiet, then the quiet again;
        with `own_voice`, as the lamp's own voice is marked."""
        self.tenths.extend([(over_db, own_voice)] * tenths)

    def loud_clap(self) -> None:
        """A clap loud enough for ears/sudden too: its tenth in ears/level, and ears/sudden 300 ms after it began,
        once lamp-ears has watched it, saying so (ago_ms)."""
        self.clap_level(28.0)
        threading.Timer(0.3, self.clap).start()

    def talk(self, seconds: float, *, own_voice: bool = False) -> None:
        """Talk beside the lamp as ears/level hears it: syllables 8 to 24 dB over the quiet, tenth after tenth,
        never back to the quiet between them (or the lamp's own voice, so marked)."""
        syllables = (17, 22, 12, 19, 24, 9, 16, 21, 14, 8, 18, 23)
        self.tenths.extend((syllables[i % len(syllables)], own_voice) for i in range(round(seconds * 10)))

    def set_voice(self, state: str) -> None:
        """The voice's state; turning into a conversation ends an unprompted move playing."""
        was, self.voice, self.voice_kept = self.voice, state, True
        playing = self._playing
        if state in TALKING and was not in TALKING and playing and playing["priority"] in ("skill", "idle"):
            playing["ended"] = True
            self._playing = None
            self._gesture(playing["name"], "dropped", "ended: by conversation")
        self.emit("voice/state", {"state": state}, keep=True)

    # What the lamp says of itself.

    def _keep_all(self) -> None:
        with self._room:
            self._keep_all_now()

    def _keep_all_now(self) -> None:
        now = time.monotonic()
        nobody = 0 if self.someone else int(now - self.nobody_since)
        presence = {"someone": self.someone, "nobody_s": nobody, **({"by": self.by} if self.someone else {})}
        sitting = int(now - self.sitting_since) if self.sitting_since else 0
        activity = {"state": self.activity, "for_s": sitting, "sitting_s": sitting, "baseline": sitting > 120}
        self.kept.update({
            "body/limits": LIMITS,
            "room/presence": presence, "room/activity": activity, "light/state": dict(self.light),
            "light/command": dict(self.light), "voice/state": {"state": self.voice}, "voice/mute": {"muted": False},
            "expression/state": {"stamp": {"clock_id": self.clock_id, "at_us": int((now - self.boot) * 1e6),
                                           "sequence": 1}, "enabled": True, "asleep": False, "behaviours": ["breathing"]},
            "air/state": {"co2_ppm": int(self.co2), "feel": "fresh" if self.co2 < 800 else "fine" if self.co2 < 1200 else "stuffy",
                          "temperature": 30.0, "humidity": 40.0, "pm2_5": 5.0},
        })
        if not self.voice_kept:
            self.kept.pop("voice/state", None)

    def _tick(self) -> None:
        n = 0
        start = time.monotonic()
        next_tick = start + 0.1
        next_classes = start + 0.5
        classes_n = 0
        while True:
            wait_started = time.monotonic()
            requested = max(0.0, next_tick - wait_started)
            if self._stop.is_set():
                break
            # Timed condition waits overshoot on the hosted Mac. Keep the same
            # deadline with a sleep, checking shutdown before any work resumes.
            if requested:
                probe_sleep = getattr(self, "_probe_sleep", None)
                if probe_sleep is None:
                    time.sleep(requested)
                else:
                    try:
                        timing = probe_sleep(requested)
                    except BaseException as error:
                        self._native_wait_error = repr(error)
                        return
                    self._native_waits.append((time.monotonic(), timing))
            if self._stop.is_set():
                break
            now = time.monotonic()
            self._tick_timings.append((now, "wait_overshoot", max(0.0, now - wait_started - requested)))
            n += 1
            next_tick += 0.1
            if next_tick <= now:  # discard elapsed deadlines after an overrun
                next_tick = now + 0.1
            keep_started = time.monotonic()
            self._keep_all()
            kept_at = time.monotonic()
            self._tick_timings.append((kept_at, "keep_all", kept_at - keep_started))
            if n % 2 == 0:
                self.emit("expression/state", self.kept["expression/state"])
            if n % 10 == 0:
                self.emit("light/state", self.kept["light/state"])
                self.emit("air/state", self.kept["air/state"])
            states_at = time.monotonic()
            self._tick_timings.append((states_at, "state_sends", states_at - kept_at))
            if self.senses_quiet:
                continue
            t = now - start
            own = False
            if self.tenths:  # a tenth a test set: a clap, talk, the lamp's own voice
                over, own = self.tenths.popleft()
                level = self.floor_db + over + random.uniform(-1, 1)
            elif self.music:  # a beat: a rise of loud_db at each beat, falling off over it
                phase = (t % self.beat_s) / self.beat_s
                level = self.floor_db + self.loud_db * math.exp(-4 * phase) + random.uniform(-1, 1)
            else:
                level = self.floor_db + random.uniform(-1, 1)
            self.emit("ears/level", {"level_db": level, "floor_db": self.floor_db, "own_voice": own}, keep=True)
            if now >= next_classes:
                next_classes += 0.5
                if next_classes <= now:
                    next_classes = now + 0.5
                classes_n += 1
                if self.music and self.music_scores:
                    music = self.music_scores[classes_n % len(self.music_scores)]
                else:
                    music = (0.9 if self.music else 0.01) + random.uniform(-0.05, 0.05)
                self.emit("ears/classes", {"status": "scored", "scores": {"speech": 0.0, "music": music}, "own_voice": "unknown"}, keep=True)
            if n % 10 == 0:
                for topic in ("room/presence", "room/activity"):
                    self.emit(topic, self.kept[topic])

    def emit(self, topic: str, payload: Any, *, keep: bool = False) -> None:
        started = time.monotonic()
        super().emit(topic, payload, keep=keep)
        if topic in {"ears/level", "ears/classes", "voice/state"}:
            ended = time.monotonic()
            self._emissions.append((ended, topic, ended - started))
        if topic == "light/command" and isinstance(payload, dict):  # a client asked for the lasting light
            self.light = {k: payload[k] for k in ("on", "colour", "level")}
            self.kept["light/state"] = dict(self.light)
            super().emit("light/state", dict(self.light))

    def send_diagnostics(self) -> dict[str, Any]:
        """Bounded fake-sender timing only; this does not prove child callback delivery."""
        now = time.monotonic()
        trace = self._emissions.copy()
        result = {}
        for topic in ("ears/level", "ears/classes", "voice/state"):
            rows = [(at, elapsed) for at, name, elapsed in trace if name == topic and now - at <= 8.0]
            result[topic] = {
                "sent_last_8s": len(rows),
                "last_age_s": round(now - rows[-1][0], 4) if rows else None,
                "max_gap_s": round(max((b[0] - a[0] for a, b in zip(rows, rows[1:])), default=0), 4),
                "max_send_s": round(max((elapsed for _, elapsed in rows), default=0), 4),
            }
        ticks = self._tick_timings.copy()
        result["scheduler"] = {}
        for stage in ("wait_overshoot", "keep_all", "state_sends"):
            durations = [elapsed for at, name, elapsed in ticks if name == stage and now - at <= 8.0]
            result["scheduler"][stage] = {
                "count": len(durations),
                "max_s": round(max(durations, default=0), 4),
                "total_s": round(sum(durations), 4),
            }
        native = getattr(self, "_native_waits", deque()).copy()
        recent_native = [row for at, row in native if now - at <= 8.0]
        if recent_native:
            result["native_wait"] = {
                "count": len(recent_native),
                "slowest": sorted(recent_native, key=lambda row: (
                    row["release_to_native_s"] + row["native_overshoot_s"] + row["restore_gil_s"]
                ))[-3:],
            }
        return result

    # The body: a gesture or a move, held to body.md's rules.

    def _mood(self, request: dict[str, Any]) -> dict[str, Any]:
        priority = request.get("priority", "conversation")
        if set(request) - MOOD_FIELDS or priority not in PRIORITIES or ("gesture" in request) == ("move" in request):
            name = str(request.get("gesture") or (request.get("move") or {}).get("name") or "?")
            threading.Thread(target=self._play, args=(name, 0.0, "not a mood or a gesture this body has", priority),
                             daemon=True).start()
            return {"sent": True}
        if "gesture" in request:
            name, seconds, why = request["gesture"], CLIPS.get(request["gesture"], 3.0), None
            if name not in CLIPS:
                why = "not a mood or a gesture this body has"
        else:
            move = request["move"]
            name, frames, step = move["name"], move["frames"], move["step_ms"]
            seconds = (len(frames) - 1) * step / 1000
            why = check_move(name, frames, step)
        if why is None and self._playing is not None:
            why = "dropped: another gesture plays"
        why = why or self.drop_why
        threading.Thread(target=self._play, args=(name, seconds, why, priority), daemon=True).start()
        return {"sent": True}

    def _play(self, name: str, seconds: float, why: str | None, priority: str) -> None:
        time.sleep(0.05)
        if why is not None:
            self._gesture(name, "dropped", why)
            return
        playing = {"name": name, "priority": priority, "ended": False}
        self._playing = playing
        self._gesture(name, "began")
        time.sleep(0 if self.fast else seconds)
        if not playing["ended"]:  # one a conversation ended said so already
            self._playing = None
            self._gesture(name, "over")

    def _gesture(self, name: str, state: str, why: str | None = None) -> None:
        self.gestures.append((time.monotonic(), name, state, why or ""))
        self.emit("body/gesture", {"name": name, "state": state, **({"why": why} if why else {})})

    # The voice and the two brains.

    def _say(self, request: dict[str, Any]) -> dict[str, Any]:
        text = request.get("text") or ""
        if self.say_outcome is not None:
            return self.say_outcome
        if self.not_rendered > 0:
            self.not_rendered -= 1
            return {"outcome": "refused", "why": "not rendered: not within 6 s"}
        if not text or len(text.encode()) > 900 or any(not c.isprintable() for c in text):
            return {"outcome": "refused", "why": "no text, over 900 bytes, or a control character"}
        self.says.append(text)
        self.said_at.append(time.monotonic())
        self.emit("voice/said", {"text": text, "final": True})
        time.sleep(0 if self.fast else SAY_SECONDS + SAY_SECONDS_A_CHARACTER * len(text))  # as lm sim says it
        return {"outcome": "spoken"}

    def _think_fast(self, request: dict[str, Any]) -> dict[str, Any]:
        if not isinstance(request.get("prompt"), str):
            raise RuntimeError("think/fast takes {prompt, system?}")
        time.sleep(0.3)
        return {"text": self.think_fast_text}

    def _think_slow(self, request: dict[str, Any]) -> dict[str, Any]:
        # The bridge's think/slow as lm sim's agent takes it: {task, say?}, say true or false (#9418).
        if not isinstance(request, dict) or not isinstance(request.get("task"), str) or not set(request) <= {"task", "say"}:
            raise RuntimeError("expected {task: string, say?: bool}")
        if not isinstance(request.get("say", False), bool):
            raise RuntimeError("say is true or false")
        if "think/slow/events" not in self.subscribed():
            self.violations.append("think/slow called before subscribing to think/slow/events")
        threading.Thread(target=self._agent, daemon=True).start()
        return {"task_id": "42", "store": STORE}

    def _agent(self) -> None:
        def event(state: str, **more: Any) -> None:
            self.emit("think/slow/events", {"task_id": "42", "store": STORE, "state": state, "completion": "unverified", **more})

        def step(n: int, kind: str, tool: str = "") -> dict[str, Any]:
            return {"task": 42, "engine": "openclaw", "n": n, "at_unix_ms": int(time.time() * 1000), "kind": kind,
                    "tool": tool, "args": "", "result": "", "store_id": STORE, "ok": True}

        time.sleep(0.05)
        event("queued")
        event("starting")
        for n, (kind, tool) in enumerate((("call", "web_search"), ("call", "calendar"), ("reply", "")), 1):
            time.sleep(self.slow_delay / 3)
            event("working", step=step(n, kind, tool))
        if self.answer_mid_move:  # the answer lands while the thinking sway still plays
            deadline = time.monotonic() + 5
            while self._playing is None and time.monotonic() < deadline:
                time.sleep(0.01)
            time.sleep(0.15)
        event("finished", answer=self.slow_answer, untrusted=True)

    def close(self) -> None:
        self._stop.set()
        super().close()


def check_move(name: str, frames: list[list[int]], step_ms: int) -> str | None:
    """Why the body would refuse a sent move (body.md, "Moves from files"), or None."""
    prefix = "dropped: a move this body cannot play: "
    if not (1 <= len(name) <= 32) or name in CLIPS:
        return prefix + f"name {name!r}"
    if not 40 <= step_ms <= 1000:
        return prefix + f"step_ms {step_ms}"
    seconds = (len(frames) - 1) * step_ms / 1000
    if not 1.5 <= seconds <= 10:
        return prefix + f"{seconds:.2f} s, not 1.5 to 10"
    if any(frames[0]) or any(frames[-1]):
        return prefix + "it does not begin and end standing"
    for frame in frames:
        for joint, value in enumerate(frame):
            if abs(value) > REACH[joint]:
                return prefix + f"joint {joint} {value} counts, past {REACH[joint]}"
    for a, b in zip(frames, frames[1:]):
        for joint in range(5):
            if abs(b[joint] - a[joint]) - 1 > SPEEDS[joint] * step_ms / 1000:
                return prefix + f"joint {joint} faster than {SPEEDS[joint]} counts a second"
    return None
