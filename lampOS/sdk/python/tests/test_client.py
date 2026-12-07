"""The SDK against the fake lamp: pairing, hello, events, actions, leases and
refusals, as docs/control.md says them. No lamp needed."""

from __future__ import annotations

import asyncio
import base64
import datetime
import hashlib
import hmac
import json
import re
import stat
from pathlib import Path

import pytest

from lampos import Keyring, Lamp, LampError, NotPaired, Subscription, WrongLamp, errors, poses_to_frames, schema
from lampos.testing import FakeLamp

REPO_SCHEMA = Path(__file__).resolve().parents[3] / "docs" / "control.schema.json"


def _example_env() -> dict[str, str]:
    """This environment, with this checkout's lampos first on the path: an example run in its own
    folder imports the lampos under test, installed or not (a relative PYTHONPATH=src means
    nothing there)."""
    import os

    src = str(Path(__file__).resolve().parents[1] / "src")
    return {**os.environ, "PYTHONPATH": os.pathsep.join(filter(None, (src, os.environ.get("PYTHONPATH"))))}
REPO_MODEL = REPO_SCHEMA.with_name("lamp.model.json")


# A move the body plays (and lamp-control takes): 4 frames of 500 ms, 1.5 s in
# all, from rest and back, well inside each joint's reach and speed.
PLAYABLE = [[0, 0, 0, 0, 0], [20, 0, 30, 0, 0], [20, 0, 30, 0, 0], [0, 0, 0, 0, 0]]


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, timeout=20))


async def paired(fake: FakeLamp, folder: Path) -> Keyring:
    ring = Keyring(folder)
    await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, name="test laptop", keyring=ring)
    return ring


def test_the_packaged_schema_is_the_repositorys():
    # Outside the repository (an installed copy) there is nothing to compare;
    # the lampOS SDK job in CI runs it in the repository.
    if not REPO_SCHEMA.exists():
        pytest.skip("docs/control.schema.json is not beside this copy")
    assert json.loads(REPO_SCHEMA.read_text()) == schema.schema()


def test_the_packaged_model_is_the_repositorys_and_names_the_protocols_joints():
    from lampos import model

    if not REPO_MODEL.exists():
        pytest.skip("docs/lamp.model.json is not beside this copy")
    assert json.loads(REPO_MODEL.read_text()) == model()
    targets = schema.schema()["$defs"]["joints"]["properties"]["targets"]["properties"]
    assert sorted(joint["name"] for joint in model()["joints"]) == sorted(targets)
    # A fresh copy each call.
    model()["joints"].clear()
    assert len(model()["joints"]) == 5


def test_the_packaged_hardware_is_the_repositorys():
    from lampos import hardware

    repo = REPO_MODEL.with_name("lamp.hardware.json")
    if not repo.exists():
        pytest.skip("docs/lamp.hardware.json is not beside this copy")
    assert json.loads(repo.read_text()) == hardware()


def test_proofs_name_what_they_are_for():
    from lampos.keys import HELLO, PAIR, proof

    assert (PAIR, HELLO) == (b"lampos/v1/pair\0", b"lampos/v1/hello\0")
    key, nonce = bytes(32), bytes(range(32))
    assert proof("12345678", bytes(32), key, nonce) != hmac.new(b"12345678", key + nonce, hashlib.sha256).digest()


def test_every_op_has_a_call_and_every_error_code_a_class():
    calls = {"lease.take", "lease.renew", "lease.release", "pair", "hello", "subscribe", "unsubscribe", "get"}
    # A dotted op that is a program's own action is a call named for what it
    # does, as a Python name can't hold a dot (the JS SDK's test has the same).
    named = {
        "sound.upload": "upload_sound", "sound.list": "sounds", "sound.remove": "remove_sound",
        "skill.push": "push_skill", "skill.list": "skills", "skill.remove": "remove_skill",
        "app.push": "push_app", "app.list": "apps", "app.remove": "remove_app",
        "turn.start": "start_turn", "turn.end": "end_turn", "listen.set": "set_listening",
    }
    for op in schema.ops():
        assert op in calls or callable(getattr(Lamp, named.get(op, op.replace(".", "_")), None)), op
    for code in schema.error_codes():
        assert errors.BY_CODE[code].code == code
    assert errors.from_reply({"code": "rate", "why": "x", "retry_ms": 900}).retry_ms == 900
    assert isinstance(errors.from_reply({"code": "no_grant", "why": "x"}), errors.BY_CODE["no_grant"])


def test_pairing_keeps_the_key_private_and_the_lamp_pinned(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "light")) as fake:
            ring = await paired(fake, tmp_path)
            pairing = ring.pairing()
            assert (pairing.lamp, pairing.fp, pairing.grants) == ("lamp-fake", fake.pin, ["body", "light"])
            assert fake.clients[pairing.client]["name"] == "test laptop"

    run(go())
    assert stat.S_IMODE((tmp_path / "key").stat().st_mode) == 0o600
    assert "12345678" not in (tmp_path / "lamps.json").read_text()


def test_the_lamps_language_comes_from_hello_and_is_english_when_it_says_none(tmp_path):
    async def go():
        for said, shown in (("en", "en"), ("vi", "vi"), ("ko", "ko"), ("fr", "fr"), ("da", "da"), (None, "en"), ("klingon", "en")):
            async with FakeLamp(language=said) as fake:
                ring = await paired(fake, tmp_path / f"{said}")
                async with await Lamp.connect(keyring=ring) as lamp:
                    assert lamp.language == shown, said
                    assert lamp.info.get("language") == said, said

    run(go())


def test_the_lamps_build_comes_from_hello_and_is_none_when_it_says_none(tmp_path):
    async def go():
        for said in ("143+ab12cd34ef56", None):
            async with FakeLamp(build=said) as fake:
                ring = await paired(fake, tmp_path / f"{said}")
                async with await Lamp.connect(keyring=ring) as lamp:
                    assert lamp.build == said
                    assert lamp.info.get("build") == said

    run(go())


def test_a_wrong_code_is_refused_and_nothing_is_kept(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            with pytest.raises(errors.BY_CODE["unpaired"]):
                await Lamp.pair("87654321", fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(tmp_path))
            with pytest.raises(LampError):
                await Lamp.pair("1234", fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(tmp_path))

    run(go())
    assert Keyring(tmp_path).pairings() == {}


def test_another_certificate_than_the_pinned_one_is_refused(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            # Another certificate than the pin: refused before any frame is sent.
            with pytest.raises(WrongLamp):
                await Lamp.pair(fake.code, fake.host, pin="0" * 64, port=fake.port, keyring=Keyring(tmp_path))
            # No pin, or a short one (mDNS's hint): no pairing, and no connection.
            for pin in ("", fake.fp):
                with pytest.raises(WrongLamp):
                    await Lamp.pair(fake.code, fake.host, pin=pin, port=fake.port, keyring=Keyring(tmp_path))
            assert fake.received == []
            ring = await paired(fake, tmp_path)
        # The same lamp with a new certificate (a reflashed lamp, or another
        # machine at its address) is not trusted.
        async with FakeLamp() as other:
            pairing = ring.pairing()
            pairing.port = other.port
            ring.remember(pairing)
            with pytest.raises(WrongLamp):
                await Lamp.connect(keyring=ring)

    run(go())


def test_the_debug_log_redacts_what_would_pair_or_hello_as_this_computer():
    from lampos import debug

    frame = {
        "id": 1, "op": "pair", "name": "laptop", "key": "K" * 44, "proof": "P" * 44,
        "lamp": {"id": "lamp-1", "fp": "f" * 16}, "nonce": "N" * 44,
        "skills": [{"sig": "S" * 88}, {"pin": "a" * 64}],
        "text": "Build passed.", "data": "D" * 1000,
    }
    shown = debug.redact(frame)
    for field in ("key", "proof", "nonce"):
        assert shown[field] == "<redacted>"
    assert shown["lamp"] == {"id": "lamp-1", "fp": "<redacted>"}
    assert shown["skills"] == [{"sig": "<redacted>"}, {"pin": "<redacted>"}]
    # Fails closed: a field nobody decided (a newer lamp's) is hidden, at any depth.
    unknown = debug.redact({"ev": "lamp.changed", "ticket": "t0ps3cret", "lamp": {"id": "lamp-1", "badge": "b4dge"}})
    assert unknown == {"ev": "lamp.changed", "ticket": "<not shown>", "lamp": {"id": "lamp-1", "badge": "<not shown>"}}
    # A control-socket hello's one-run token is a secret too.
    assert debug.redact({"op": "hello", "token": "T" * 43})["token"] == "<redacted>"
    # What a lamp sends beyond the schema's own fields is decided too.
    for sample in ({"re": 3, "ok": True, "to": "body", "move": "glad-lift", "light": True},
                  {"re": 1, "ok": True, "limits": {"rates": "off", "refused": [{"most": 20, "within_ms": 1_000}], "phrases": [{"most": 6, "within_ms": 60_000}]}},
                  {"re": 2, "ok": True, "state": {"mood": {"energy": 0.5, "warmth": 0.6, "awake": True, "asleep": False},
                                                  "light": {"on": True, "colour": "warm", "level": 3,
                                                            "shows": {"on": True, "colour": "warm", "level": 3}}}},
                  {"ev": "hand", "seen": True, "x": 0.4, "y": 0.5, "size": 0.12, "open": True, "confidence": 0.9},
                  {"re": 4, "ok": True, "to": "body", "follow": "hand"},
                  {"re": 5, "ok": True, "limits": {"say": {"most": 6, "within_ms": 60_000}, "hold_max_ms": 30_000, "lease_max_ms": 600_000,
                                                   "take_max_ms": 600_000, "say_max_chars": 300,
                                                   "quiet_hours": {"from": "22:00", "to": "07:00"}}},
                  {"re": 6, "ok": True, "state": {"volume": {"level": 40, "muted": False}, "body": {
                      "known": True, "stands": True, "speed_deg_s": 4.4, "acceleration_deg_s2": 35.2, "load_limit": None,
                      "heat_stop_c": 69, "counts_per_turn": 4096,
                      "joints": {"yaw": {"counts": 2026, "deg": 1.0, "min_deg": -3.5, "max_deg": 3.5, "min_counts": 1975,
                                         "max_counts": 2055, "home_counts": 2015, "folded_counts": None, "stand_counts": None}}}}},
                  {"re": 7, "ok": True, "state": {"body": {"known": False, "why": "the body has not said its limits in the last 15 s"}}}):
        assert "<not shown>" not in json.dumps(debug.redact(sample)), sample
    assert shown["text"].startswith("<13 chars, tag ") and "Build" not in shown["text"]
    # Keyed for this run: the same text tags the same, and the unkeyed SHA-256's start isn't it.
    import hashlib

    assert debug.redact({"text": "Build passed."})["text"] == shown["text"]
    assert hashlib.sha256(b"Build passed.").hexdigest()[:8] not in shown["text"]
    assert shown["data"] == "<1000 chars>"
    assert frame["key"] == "K" * 44  # the frame itself is left as it was
    # A pair request's code is the owner's one-time code; a reply's is a refusal's, kept.
    assert debug.redact({"id": 1, "op": "pair", "code": "12345678"})["code"] == "<redacted>"
    refused = {"re": 4, "ok": False, "error": {"code": "no_lease", "why": "take a body lease first"}}
    assert debug.redact(refused) == refused


def test_every_field_of_the_protocol_is_decided_for_the_debug_log():
    from lampos import debug

    names = set()

    def walk(value):
        if isinstance(value, dict):
            names.update(value.get("properties", {}))
            for item in value.values():
                walk(item)
        elif isinstance(value, list):
            for item in value:
                walk(item)

    walk(schema.schema())
    assert names, "the schema's fields"
    # A new field in the schema is put in SECRET, SUMMARISED or SHOWN before it can reach a log.
    assert not names - (debug.SECRET | debug.SUMMARISED | debug.SHOWN), names - (debug.SECRET | debug.SUMMARISED | debug.SHOWN)
    assert not debug.SECRET & debug.SHOWN and not debug.SUMMARISED & debug.SHOWN


def test_lampos_log_debug_logs_each_frame_with_its_secrets_redacted(tmp_path, monkeypatch, capsys):
    from lampos.keys import b64

    async def session():
        async with FakeLamp(grants=("light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                await lamp.say("The secret plan is ready.")
                await lamp.light("warm", 3, 1_000)
                await lamp.on("phrase.heard", lambda event: None, phrases=["good night lamp"])
            return fake, ring

    monkeypatch.delenv("LAMPOS_LOG", raising=False)
    run(session())
    assert "lampos " not in capsys.readouterr().err  # off by default

    monkeypatch.setenv("LAMPOS_LOG", "debug")
    fake, ring = run(session())
    err = capsys.readouterr().err
    lines = [line for line in err.splitlines() if line.startswith("lampos ")]
    assert lines and all(line.startswith(("lampos -> ", "lampos <- ")) for line in lines)
    sent = [json.loads(line[len("lampos -> "):]) for line in lines if line.startswith("lampos -> ")]
    assert {"pair", "hello", "say", "light", "subscribe"} <= {frame["op"] for frame in sent}
    assert any(line.startswith("lampos <- ") and '"ev":"welcome"' in line for line in lines)
    assert any(frame.get("op") == "say" and frame["text"].startswith("<25 chars, tag ") for frame in sent)
    assert any(frame.get("op") == "light" and frame["colour"] == "warm" for frame in sent)
    # Nothing that pairs, says hello or pins the lamp, and not the words said.
    for secret in (fake.code, fake.pin, fake.pin[:16], b64(ring.public()), "The secret plan"):
        assert secret not in err
    assert '"nonce":"<redacted>"' in err and '"sig":"<redacted>"' in err and '"proof":"<redacted>"' in err


def test_connect_without_a_pairing_says_so(tmp_path):
    with pytest.raises(NotPaired):
        run(Lamp.connect(keyring=Keyring(tmp_path)))


def test_hello_with_another_computers_key_is_unpaired(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path / "a")
            stranger = Keyring(tmp_path / "b")
            stranger.remember(ring.pairing())
            with pytest.raises(errors.BY_CODE["unpaired"]):
                await Lamp.connect(keyring=stranger)

    run(go())


def test_every_error_code_says_what_to_do_and_both_sdks_say_the_same():
    """Each code the schema has comes with what to do, on the error and in the
    README, in the same words as the JS SDK's (errors.js)."""
    assert set(errors.WHAT_TO_DO) == set(schema.error_codes())
    refused = errors.from_reply({"code": "no_grant", "why": "not granted: look"})
    assert refused.what_to_do == errors.WHAT_TO_DO["no_grant"] and str(refused) == "no_grant: not granted: look"
    assert errors.LampError("x", code="closed").what_to_do == ""
    readme = (Path(__file__).resolve().parents[1] / "README.md").read_text()
    for code, line in errors.WHAT_TO_DO.items():
        assert f"| `{code}` | {line} |" in readme, code
    js = Path(__file__).resolve().parents[2] / "js" / "src" / "errors.js"
    if js.exists():
        said = dict(re.findall(r'^  ([a-z_]+): (".*"),$', js.read_text(), re.M))
        assert {code: json.loads(line) for code, line in said.items()} == errors.WHAT_TO_DO


def test_request_tells_its_id_before_sending_so_an_early_done_can_be_matched(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                told: list[int] = []
                done = asyncio.get_running_loop().create_future()
                lamp.on("done", lambda event: done.set_result(event) if told and event["re"] == told[0] else None)
                reply = await lamp.request("say", on_id=told.append, text="Hello.")
                assert told == [reply["re"]]
                assert (await asyncio.wait_for(done, 5))["re"] == told[0]

    run(go())


def test_a_name_that_is_no_event_says_which_event_it_meant(tmp_path):
    """`lease.ended` is the event `lease` (state `lost`), the end of a look is
    `done`; `lease` and `done` come with no subscription (blue's desk-app log)."""

    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(LampError) as lost:
                    lamp.on("lease.ended", lambda event: None)
                assert lost.value.code == "bad_request"
                assert "no event 'lease.ended'" in str(lost.value)
                assert "lamp.on('lease', handler)" in str(lost.value)
                assert "lost" in str(lost.value)
                with pytest.raises(LampError) as end:
                    lamp.on("done.finished", lambda event: None)
                assert "lamp.on('done', handler)" in str(end.value)
                with pytest.raises(LampError) as other:
                    lamp.on("camera.zoomed", lambda event: None)
                assert "person.arrived" in str(other.value) and "'lease' or 'done'" in str(other.value)
                # `on` also takes the streams' events: its list is all it accepts.
                assert "camera.frame" in str(other.value) and "microphone.audio" in str(other.value)
                # Not a subscription: `lease` and `done` are sent without one.
                with pytest.raises(LampError) as sub:
                    await lamp.subscribe(["lease"])
                assert "without subscribing" in str(sub.value)
                assert fake.asked("subscribe") == []

    asyncio.run(go())


def test_greet_a_person_who_arrives(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                greeted = asyncio.Event()
                heard = []

                async def greet(event):
                    heard.append(event)
                    await lamp.gesture("greeting")
                    greeted.set()

                lamp.on("person.arrived", greet)
                while not fake.asked("subscribe"):
                    await asyncio.sleep(0.01)
                await fake.emit("person.arrived", count=1, near=0.3)
                await greeted.wait()
            assert fake.asked("gesture") == [{"name": "greeting"}]
            # `at` as lamp-control stamps it: UTC, to the second, ending Z.
            assert re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ", heard[0]["at"]), heard[0]["at"]

    run(go())


def test_keep_connected_carries_a_program_across_the_lamps_restart(tmp_path):
    """The lamp restarts on every update and the connection closes: a program
    under `keep_connected` connects again, runs its setup again, and hears
    the next arrival."""

    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            arrivals = asyncio.Queue()
            setups = []

            async def setup(lamp):
                setups.append(lamp)
                # A lease held when the lamp goes: closing after it is quiet.
                await lamp.lease("body").take()
                await lamp.on("person.arrived", arrivals.put_nowait)

            kept = asyncio.ensure_future(Lamp.keep_connected(setup, keyring=ring, pauses=(0.05, 0.1)))
            try:
                for round_ in (1, 2, 3):
                    while len(fake.asked("subscribe")) < round_:
                        await asyncio.sleep(0.01)
                    await fake.emit("person.arrived", count=round_, near=0.3)
                    assert (await asyncio.wait_for(arrivals.get(), 5))["count"] == round_
                    if round_ < 3:
                        await fake.restart()
                assert len(setups) == 3 and len({id(lamp) for lamp in setups}) == 3
                assert not kept.done()
            finally:
                kept.cancel()
            with pytest.raises(asyncio.CancelledError):
                await kept

    run(go())


def test_the_fake_refuses_a_body_state_subscription_without_the_body_grant_as_the_lamp_does(tmp_path):
    """lamp-control's `EventKind::needs` gives `body.state` the body grant; the fake's table lacked it, so a program paired
    for speech alone could subscribe to it here and meet the refusal only on a lamp (the try-it run on lamp-75c9, 13 Nov;
    the JS fake got it in #6779)."""

    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "a")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(LampError) as refused:
                    await lamp.on("body.state", print)
                assert refused.value.code == "no_grant" and "body" in str(refused.value)
        async with FakeLamp(grants=("light", "body")) as fake:
            ring = await paired(fake, tmp_path / "b")
            async with await Lamp.connect(keyring=ring) as lamp:
                await lamp.on("body.state", print)

    run(go())


def test_keep_connected_subscribes_to_phrase_heard_again_with_all_its_phrases(tmp_path):
    """#8126: a plain `connect` has no reconnect, so a dropped connection loses its phrases for good; under
    `keep_connected` the setup runs on the new connection, and each of its `subscribe`s carries the program's whole
    phrase list, 16 given one at a time or all at once."""
    phrases = sorted(f"start workout {n:02d}" for n in range(16))

    async def go():
        async with FakeLamp(grants=("hear",)) as fake:
            ring = await paired(fake, tmp_path)

            async def setup(lamp):
                for phrase in phrases[:8]:
                    await lamp.on("phrase.heard", print, phrases=[phrase])
                await lamp.on("phrase.heard", print, phrases=phrases[8:])

            kept = asyncio.ensure_future(Lamp.keep_connected(setup, keyring=ring, pauses=(0.05, 0.1)))
            try:
                for round_ in (1, 2):
                    while len(fake.asked("subscribe")) < 9 * round_:
                        await asyncio.sleep(0.01)
                    if round_ == 1:
                        await fake.restart()
                last = fake.asked("subscribe")[-1]
                assert last["events"] == ["phrase.heard"] and last["phrases"] == phrases, last
                assert fake.asked("subscribe")[8]["phrases"] == phrases
            finally:
                kept.cancel()
            with pytest.raises(asyncio.CancelledError):
                await kept

    run(go())


def test_keep_connected_stops_on_what_connecting_again_cant_mend(tmp_path):
    """No pairing, and an error in the program's own setup, end it at once;
    it doesn't retry them."""

    async def go():
        with pytest.raises(NotPaired):
            await asyncio.wait_for(Lamp.keep_connected(lambda lamp: None, keyring=Keyring(tmp_path / "none")), 5)
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "a")

            async def setup(lamp):
                raise ValueError("the program's own mistake")

            with pytest.raises(ValueError):
                await asyncio.wait_for(Lamp.keep_connected(setup, keyring=ring, pauses=(0.05,)), 5)
            # A subscription the lamp refuses (no `look` grant) comes out of
            # it too, instead of connecting again and again.
            with pytest.raises(LampError) as refused:
                await asyncio.wait_for(
                    Lamp.keep_connected(lambda lamp: lamp.on("person.arrived", print), keyring=ring, pauses=(0.05,)), 5
                )
            assert refused.value.code == "no_grant"
            assert [r["op"] for r in fake.received].count("hello") == 2

    run(go())


def test_phrases_go_with_their_subscription_and_events_carry_only_the_phrase(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                heard = asyncio.Queue()
                lamp.on("phrase.heard", heard.put_nowait, phrases=["good night lamp"])
                while not fake.asked("subscribe"):
                    await asyncio.sleep(0.01)
                assert fake.asked("subscribe") == [{"events": ["phrase.heard"], "phrases": ["good night lamp"]}]
                await fake.emit("phrase.heard", phrase="good night lamp")
                assert (await heard.get())["phrase"] == "good night lamp"

    run(go())


def test_a_phrase_handler_hears_only_its_own_phrases_and_one_with_none_hears_all(tmp_path):
    """The study-buddy friction log, 10 Nov: two handlers with their own phrases both fired on every phrase."""

    async def go():
        async with FakeLamp(grants=("body", "light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                started, finished, any_phrase = [], [], []
                start = lambda event: started.append(event["phrase"])  # noqa: E731

                async def finish(event):  # a coroutine handler is filtered the same way
                    finished.append(event["phrase"])

                lamp.on("phrase.heard", start, phrases=["start studying"])
                lamp.on("phrase.heard", finish, phrases=["all done here"])
                lamp.on("phrase.heard", lambda event: any_phrase.append(event["phrase"]))
                while len(fake.asked("subscribe")) < 3:
                    await asyncio.sleep(0.01)
                await fake.emit("phrase.heard", phrase="start studying")
                await fake.emit("phrase.heard", phrase="All Done Here")  # the case the lamp says is not the handler's business
                await asyncio.sleep(0.2)
                assert started == ["start studying"]
                assert finished == ["All Done Here"]
                assert any_phrase == ["start studying", "All Done Here"]
                # off() takes a filtered handler off by the handler itself.
                lamp.off("phrase.heard", start)
                await fake.emit("phrase.heard", phrase="start studying")
                await asyncio.sleep(0.2)
                assert started == ["start studying"]

    run(go())


def test_phrases_compare_lowercased_as_the_lamp_and_the_js_sdk_do_not_case_folded(tmp_path):
    """lamp-control lowercases (`str::to_lowercase`); `casefold()` would turn "Straße" into "strasse" and the JS SDK's
    `toLowerCase()` would not: one rule everywhere."""

    async def go():
        async with FakeLamp(grants=("body", "light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                heard = []
                lamp.on("phrase.heard", lambda event: heard.append(event["phrase"]), phrases=["Große Straße"])
                while not fake.asked("subscribe"):
                    await asyncio.sleep(0.01)
                await fake.emit("phrase.heard", phrase="große straße")  # what the lamp says: lowercased
                await fake.emit("phrase.heard", phrase="GROSSE STRASSE")  # not the same lowercase: not this handler's
                await asyncio.sleep(0.2)
                assert heard == ["große straße"]

    run(go())


# The lamp's floor and its words (lamp-control's PHRASE_MIN_LETTERS, #3901),
# with the phrases Fourteen tried there: a short one never leaves the computer.
SHORT_PHRASES = ["is a", "it is", "ok lamp", "you are", "i want to", "t\u00f4i mu\u1ed1n"]
# The Hindi lines have vowel signs, which the lamp counts as letters: the
# SDK must never be stricter than the lamp (Nine's and harness-reviewer's P2).
LONG_PHRASES = ["thank you", "what is the", "i don't know", "t\u00f4i kh\u00f4ng", "12345678", "नमस्ते दोस्त", "सुनो लैंप"]


def test_a_phrase_under_the_lamps_floor_is_refused_before_sending(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for phrase in SHORT_PHRASES:
                    with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                        lamp.on("phrase.heard", print, phrases=[phrase, "good night lamp"])
                    assert raised.value.why == f'phrases: "{phrase}" is too short: 8 letters at least'
                    with pytest.raises(errors.BY_CODE["bad_request"]):
                        await lamp.subscribe(["phrase.heard"], [phrase])
                assert fake.asked("subscribe") == []
                await lamp.subscribe(["phrase.heard"], LONG_PHRASES)
                assert fake.asked("subscribe") == [{"events": ["phrase.heard"], "phrases": LONG_PHRASES}]
                # The refused on() kept no handler and no phrase.
                assert lamp._phrases == [] and not lamp._handlers.get("phrase.heard")

    run(go())


def test_the_fake_answers_express_as_lamp_control_does(tmp_path):
    # blue's P2 on #4020: the skill's three feelings, each its move, and any
    # other name bad_request.
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                answer = await lamp.express("glad")
                assert (answer["to"], answer["move"], answer["light"]) == ("body", "glad-lift", True)
                assert (await lamp.express("glad", 0.25))["move"] == "glad-lift-50"
                assert (await lamp.express("low", 0.25))["move"] == "low-droop-75"
                assert (await lamp.express("glad", 0.0625))["move"] == "glad-lift-25"
                with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                    await lamp.express("happy")
                assert raised.value.why == "feeling: one of glad, lively, low"

    run(go())


def test_the_fake_answers_look_as_lamp_control_does(tmp_path):
    # blue's P2 and P3 on #4023: `face` and `name` refused in parts.rs's
    # words; an angle taken by the body, its `done` with where it got to.
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                dones = []
                lamp.on("done", dones.append)
                async with lamp.lease("body", for_ms=5000):
                    with pytest.raises(errors.BY_CODE["refused"]) as raised:
                        await lamp.look("name")
                    assert "the lamp has no sound direction" in raised.value.why
                    # A face: taken, then dropped "no face in view" while the
                    # fake sees none.
                    assert (await lamp.look("face"))["to"] == "body"
                    for _ in range(50):
                        if dones:
                            break
                        await asyncio.sleep(0.01)
                    assert (dones[0]["how"], dones[0]["why"]) == ("dropped", "no face in view")
                    dones.clear()
                    assert (await lamp.look(yaw=-10, pitch=5))["to"] == "body"
                    for _ in range(50):
                        if dones:
                            break
                        await asyncio.sleep(0.01)
                (done,) = dones
                assert (done["how"], done["yaw"], done["pitch"], done["clamped"]) == ("finished", -10.0, 5.0, False)

    run(go())


def test_a_look_or_joints_waits_for_the_bodys_done_and_says_when_a_conversation_drops_it(tmp_path):
    """lamp-75c9, 9 Nov 14:33: a `joints` asked while a conversation had the
    lease suspended was answered `{"to": "body"}` by the door and refused by
    the body ("the body is not held"); without a wait, nothing told the
    program. With `wait`, the body's `done` comes back."""
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000) as lease:
                    there = await lamp.look(yaw=-10, pitch=5, wait=True)
                    assert (there["ev"], there["how"], there["yaw"], there["pitch"]) == ("done", "finished", -10.0, 5.0)
                    aimed = await lamp.joints(lease, 300, wait=True, pitch=2.0, yaw=-4.0)
                    assert (aimed["how"], aimed["yaw"], aimed["pitch"]) == ("finished", -4.0, 2.0)
                    # Without `wait`, only the door's answer, as before.
                    assert (await lamp.joints(lease, 300, yaw=1.0))["to"] == "body"
                    # A conversation suspends the lease: the door refuses a
                    # body op as the suspension it is (session.rs), not as
                    # "take a lease first" nor "another computer".
                    await fake.lease_event(lease.id, "suspended", "conversation")
                    while lease.state != "suspended":
                        await asyncio.sleep(0.01)
                    with pytest.raises(errors.BY_CODE["busy"], match="suspended while someone talks"):
                        await lamp.joints(lease, 300, wait=True, yaw=-13.0)
                    with pytest.raises(errors.BY_CODE["busy"], match="your lease on the body is suspended"):
                        await lamp.look(yaw=3, pitch=1, wait=True)
                    await fake.lease_event(lease.id, "held")
                    while lease.state != "held":
                        await asyncio.sleep(0.01)
                    assert (await lamp.look(at="ahead", wait=True))["how"] == "finished"
                    # A look at the hand has no `done` to wait for.
                    with pytest.raises(errors.BY_CODE["bad_request"], match="follow_hand"):
                        await lamp.look("hand", wait=True)
            assert fake.asked("joints")[0] == {"lease": "l_1", "targets": {"pitch": 2.0, "yaw": -4.0}, "within_ms": 300}

    run(go())

def test_a_look_taken_just_before_a_conversation_is_dropped_by_the_body_in_its_done(tmp_path):
    """The race the door cannot see: a look taken, then the conversation
    suspends the lease before the body answers: the body's `done` says it was
    dropped (body_lease.rs `done_of`), and the program's wait ends with it."""
    async def go():
        async with FakeLamp(grants=("body", "look"), auto_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000) as lease:
                    waiting = asyncio.ensure_future(lamp.look(yaw=3, pitch=1, wait=True))
                    while not fake.asked("look"):
                        await asyncio.sleep(0.01)
                    await fake.lease_event(lease.id, "suspended", "conversation")
                    await fake.done(fake.requests[-1]["id"], "dropped", "the body is not held")
                    dropped = await waiting
                    assert (dropped["how"], dropped["why"]) == ("dropped", "the body is not held")

    run(go())


def test_a_waiting_look_ends_a_hand_follow_when_taken_not_at_its_done(tmp_path):
    """Reviewer-two's P2 on #5837: lamp-control ends a hand-follow as soon as
    another look is taken, so the SDK does too, before the wait for the
    body's `done`. A cancelled wait can't leave it following, a refused look
    leaves it be, and the fake's `joints` is held to the door's rules."""
    from lampos.testing import JOINTS_UNKNOWN, JOINTS_WAIT

    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                following = await lamp.follow_hand().start()
                assert following.following
                fake.auto_done = False
                # Taken, with its `done` held back: the follow ends at once.
                look = asyncio.ensure_future(lamp.look(yaw=2, pitch=1, wait=True))
                while not fake.asked("look")[1:]:
                    await asyncio.sleep(0.01)
                while following.following:
                    await asyncio.sleep(0.01)
                assert not look.done()
                # The wait cancelled, then its `done`: nothing comes back.
                look.cancel()
                await fake.done(fake.requests[-1]["id"])
                await asyncio.sleep(0.05)
                assert not following.following
                fake.auto_done = True
                # A refused look leaves a following alone.
                again = await lamp.follow_hand().start()
                with pytest.raises(errors.BY_CODE["refused"]):
                    await lamp.look("name", wait=True)
                assert again.following
                await again.stop()
                async with lamp.lease("body", for_ms=5000) as lease:
                    # Roll, shoulder and elbow wait for the body's goal stream.
                    with pytest.raises(errors.BY_CODE["refused"]) as raised:
                        await lamp.joints(lease, 300, wait=True, elbow=4.0)
                    assert raised.value.why == JOINTS_WAIT
                    # A joint not named stays where `get` `body` says it is.
                    body = (await lamp.get("body"))["body"]["joints"]
                    done = await lamp.joints(lease, 300, wait=True, yaw=-3.0)
                    assert (done["yaw"], done["pitch"]) == (-3.0, body["pitch"]["deg"])
                    # Unknown where the head is: name both, as the door says.
                    fake.state["body"]["joints"]["pitch"]["deg"] = None
                    with pytest.raises(errors.BY_CODE["refused"]) as raised:
                        await lamp.joints(lease, 300, wait=True, yaw=-3.0)
                    assert raised.value.why == JOINTS_UNKNOWN
                    assert (await lamp.joints(lease, 300, wait=True, yaw=-3.0, pitch=1.0))["how"] == "finished"

    run(go())

def test_actions_send_the_schemas_fields_and_wait_for_done(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                await lamp.light("warm", 3, 10_000, pattern="breathe")
                await lamp.say("Build passed.")
                await lamp.express("glad")
                # The lamp says `motion_done`: the wait returns the gesture's `done`.
                ended = await lamp.gesture("nod", wait=True)
                assert (ended["ev"], ended["how"]) == ("done", "finished")
                await lamp.stop()
            assert fake.asked("light") == [{"colour": "warm", "level": 3, "pattern": "breathe", "for_ms": 10000}]
            assert fake.asked("say") == [{"text": "Build passed."}]
            assert fake.asked("express") == [{"feeling": "glad"}]
            assert fake.asked("stop") == [{}]

    run(go())


def test_names_outside_the_schema_never_leave_this_computer(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for call in (lamp.gesture("Nod"), lamp.gesture("../nod"), lamp.light("magenta", 3, 1000)):
                    with pytest.raises(errors.LampError) as refused:
                        await call
                    assert refused.value.code == "bad_request"
                with pytest.raises(LampError):
                    lamp.on("camera.zoomed", print)
            assert not [frame for frame in fake.received if frame.get("op") in ("gesture", "light")]

    run(go())


def test_any_gesture_name_the_door_takes_is_sent_idle_and_scanning_too(tmp_path):
    # The owner's "no limits for developers" (30 Oct): the door takes any
    # gesture name of the right shape, so the client never refuses one first.
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for name in ("idle", "scanning", "a_new_clip"):
                    await lamp.gesture(name)
            assert fake.asked("gesture") == [{"name": "idle"}, {"name": "scanning"}, {"name": "a_new_clip"}]

    run(go())


def test_a_say_is_held_to_the_voices_900_bytes_here_as_on_the_lamp(tmp_path):
    # 900 UTF-8 bytes, lamp-control's SAY_MAX_BYTES (the voice's own), in
    # bytes: 300 three-byte letters are 900, one more is over.
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for text in ("a" * 900, "ế" * 300):
                    await lamp.say(text)
                for text in ("a" * 901, "ế" * 301):
                    with pytest.raises(LampError) as refused:
                        await lamp.say(text)
                    assert refused.value.code == "bad_request"
                    assert "text: at most 900 bytes as the voice takes it" in str(refused.value)
                # A newline or tab is a control character, refused as the door does.
                for text in ("two\nlines", "a\ttab"):
                    with pytest.raises(LampError) as refused:
                        await lamp.say(text)
                    assert refused.value.code == "bad_request"
                    assert "text: words, no control characters" in str(refused.value)
            assert fake.asked("say") == [{"text": "a" * 900}, {"text": "ế" * 300}]

    run(go())


def test_a_move_needs_a_body_lease_which_renews_itself_and_is_released(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_lease"]):
                    await lamp.look(yaw=-10, pitch=5)
                async with lamp.lease("body", for_ms=1000, why="test") as lease:
                    assert lease.held
                    await lamp.look(yaw=-10, pitch=5)
                    await lamp.joints(lease, 300, pitch=4.0, yaw=-12.0)
                    await asyncio.sleep(1.2)
                    assert len(fake.asked("lease.renew")) >= 2
                assert fake.leases == {}
            assert fake.asked("look") == [{"at": {"yaw": -10, "pitch": 5}}]
            assert fake.asked("joints") == [{"lease": "l_1", "targets": {"pitch": 4.0, "yaw": -12.0}, "within_ms": 300}]
            assert fake.asked("lease.release") == [{"lease": "l_1"}]

    run(go())


def test_a_lease_the_lamp_takes_back_is_lost_with_its_why(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=1000) as lease:
                    await fake.lose_lease(lease.id, "hand")
                    while lease.state != "lost":
                        await asyncio.sleep(0.01)
                    assert lease.lost_why == "hand"
                    with pytest.raises(errors.BY_CODE["no_lease"]):
                        await lamp.move(PLAYABLE, 500)
                assert fake.asked("lease.release") == []

    run(go())


def test_a_lease_whose_connection_closed_is_lost_not_held(tmp_path):
    """The lamp ends a computer's leases when its last connection closes and
    tells nobody; `Lease.state` must not go on saying `held` (the lead's
    4-lamp show, 10 Nov: held, then no_lease on the next look)."""

    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                lease = lamp.lease("body", for_ms=60_000)
                await lease.take()
                assert lease.held
                await fake.restart()
                await asyncio.wait_for(lamp.wait_closed(), timeout=5)
                assert lease.state == "lost"
                assert lease.lost_why == "the connection closed"
                assert not lease.held

    run(go())


def test_refusals_are_typed_and_say_when_to_try_again(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.say("hello")
                fake.refuse_next("gesture", "rate", "motion: 1 each second", retry_ms=500)
                with pytest.raises(errors.BY_CODE["rate"]) as refused:
                    await lamp.gesture("nod")
                assert refused.value.retry_ms == 500
                fake.refuse_next("gesture", "private", "the privacy switch is closed")
                with pytest.raises(errors.BY_CODE["private"]):
                    await lamp.gesture("nod")

    run(go())


def test_get_answers_the_states_asked(tmp_path):
    async def go():
        async with FakeLamp(grants=("look",)) as fake:
            fake.state["presence"] = {"count": 2, "near": 0.4, "facing": True}
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                state = await lamp.get("presence", "lamp")
            # As lamp-control answers: the states by the names asked, `lamp` included, and nothing else.
            assert state == {"presence": {"count": 2, "near": 0.4, "facing": True},
                             "lamp": {"talking": False, "paused": False, "private": False, "asleep": False, "muted_after_fault": False}}

    run(go())



def test_lamp_said_needs_the_speech_grant_and_comes_with_who_had_it_said(tmp_path):
    """Every line the lamp says out loud, as `lamp.said` (the `speech` grant):
    its text, who had it said, where it came from, and `cut` when it was cut
    short. The debug log never shows the text."""

    async def go():
        async with FakeLamp(grants=("speech",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                said: asyncio.Queue = asyncio.Queue()
                await lamp.on("lamp.said", said.put_nowait)
                await fake.emit("lamp.said", text="It is a long", by="lamp", source="reply", cut=True)
                event = await said.get()
                assert (event["text"], event["by"], event["source"], event["cut"]) == ("It is a long", "lamp", "reply", True)
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path / "other")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(LampError, match="no_grant"):
                    await lamp.on("lamp.said", lambda event: None)

    run(go())


def test_the_debug_log_never_shows_what_the_lamp_said(monkeypatch, capsys):
    from lampos import debug

    monkeypatch.setenv("LAMPOS_LOG", "debug")
    debug.frame("<-", {"ev": "lamp.said", "text": "Your mail says the code is 4821", "by": "lamp", "source": "reply", "cut": True})
    err = capsys.readouterr().err
    assert "4821" not in err and "by" in err, err


def test_air_and_device_need_their_grants_and_air_changed_comes_on_a_new_reading(tmp_path):
    from lampos.testing import AIR, DEVICE

    async def go():
        async with FakeLamp(grants=("air", "device")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert await lamp.air() == AIR
                assert await lamp.device() == DEVICE
                heard: asyncio.Queue = asyncio.Queue()
                await lamp.on("air.changed", heard.put_nowait)
                await fake.set_air(pm2_5=41.0, co2_ppm=1350, feel="stuffy")
                event = await heard.get()
                assert (event["pm2_5"], event["co2_ppm"], event["feel"]) == (41.0, 1350, "stuffy")
                assert await lamp.air() == {"pm2_5": 41.0, "co2_ppm": 1350, "feel": "stuffy", "known": True}
                # No sensor: known false, nothing else.
                await fake.set_air()
                assert await lamp.air() == {"known": False}
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "other")
            async with await Lamp.connect(keyring=ring) as lamp:
                for call in (lamp.air, lamp.device):
                    with pytest.raises(LampError, match="no_grant"):
                        await call()

    run(go())


def test_the_fakes_light_state_shows_pixels_while_a_computer_holds_its_own(tmp_path):
    """`shows.pixels` (docs/control.md): the pixels as asked of the ring (each at the
    brightness), while that light lasts; the nearest named light beside them as
    lamp-control names it (parts.rs `nearest_light`, the real lamp's own answer for
    these: purple, level 4); none for a named light, once it lapses, or for no pixels."""
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                now = [100.0]
                fake.clock = lambda: now[0]
                pixels = ["#000000"] * 32
                pixels[0], pixels[31] = "#ff0000", "#0010ff"
                await lamp.ring(pixels, for_ms=4_000, brightness=80)
                shows = (await lamp.get("light"))["light"]["shows"]
                assert shows["pixels"][0] == "#cc0000" and shows["pixels"][31] == "#000dcc" and len(shows["pixels"]) == 32
                assert (shows["on"], shows["colour"], shows["level"]) == (True, "purple", 4)
                # A named light replaces it: no pixels.
                await lamp.light("green", 3, 2_000)
                assert (await lamp.get("light"))["light"]["shows"] == {"on": True, "colour": "green", "level": 3}
                # Pixels again, then they lapse: the person's own, no pixels.
                fake.state["light"] = {"on": True, "colour": "warm", "level": 1}
                await lamp.ring(pixels, for_ms=1_500)
                assert "pixels" in (await lamp.get("light"))["light"]["shows"]
                now[0] += 1.6
                assert (await lamp.get("light"))["light"]["shows"] == {"on": True, "colour": "warm", "level": 1}
                # All dark: the light is off, warm, level 1, and still the pixels asked.
                await lamp.ring(["#000000"] * 32, for_ms=1_000)
                dark = (await lamp.get("light"))["light"]["shows"]
                assert (dark["on"], dark["colour"], dark["level"]) == (False, "warm", 1) and dark["pixels"] == ["#000000"] * 32

    run(go())


def test_the_debug_log_shows_a_light_s_pixels_as_they_are():
    from lampos import debug

    reply = {"re": 2, "ok": True, "state": {"light": {"on": True, "colour": "purple", "level": 4,
                                                      "shows": {"on": True, "colour": "purple", "level": 4,
                                                                "pixels": ["#cc0000"] + ["#000000"] * 30 + ["#000dcc"]}}}}
    shown = debug.redact(reply)
    assert shown["state"]["light"]["shows"]["pixels"][0] == "#cc0000", shown
    assert "<not shown>" not in str(shown), shown


def test_the_fakes_light_state_shows_what_the_ring_draws(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                now = [100.0]
                fake.clock = lambda: now[0]
                # Nothing heard yet: null, as lamp-control answers.
                assert await lamp.get("light", "mood") == {"light": None, "mood": None}
                fake.state["light"] = {"on": True, "colour": "warm", "level": 3}
                own = {"on": True, "colour": "warm", "level": 3}
                assert await lamp.get("light") == {"light": {**own, "shows": own}}
                await lamp.light("green", 2, 5_000, pattern="breathe")
                shows = {"on": True, "colour": "green", "level": 2}  # no pattern in it
                assert await lamp.get("light") == {"light": {**own, "shows": shows}}
                now[0] += 5.0  # it lapses: the person's own again
                assert await lamp.get("light") == {"light": {**own, "shows": own}}
                fake.state["light"] = {}
                await lamp.light("blue", 4, 2_000)
                assert await lamp.get("light") == {"light": {"shows": {"on": True, "colour": "blue", "level": 4}}}

    run(go())


def test_light_off_is_a_black_ring_for_a_while(tmp_path):
    """No level 0 for `light`: the way to put the light out is a ring of
    black pixels (blue's bedtime app)."""

    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                count = lamp.ring_pixels
                assert count
                await lamp.light_off(for_ms=5_000)
                asked = fake.asked("light")[-1]
                assert asked["pixels"] == ["#000000"] * count and asked["for_ms"] == 5_000
                # By default 30 s, the longest a light asks.
                await lamp.light_off()
                assert fake.asked("light")[-1]["for_ms"] == 30_000

    run(go())


def test_get_replies_with_light_and_shows_are_the_schemas():
    jsonschema = pytest.importorskip("jsonschema")
    validator = jsonschema.Draft202012Validator({**schema.schema(), "$ref": "#/$defs/reply"})
    own = {"on": True, "colour": "warm", "level": 3}
    for light in ({}, None, own, {"shows": own}, {**own, "shows": {"on": True, "colour": "green", "level": 2}}):
        assert not list(validator.iter_errors({"re": 1, "ok": True, "state": {"light": light}})), light
    assert list(validator.iter_errors({"re": 1, "ok": True, "state": {"light": {"shows": {"on": True}}}}))

def test_get_replies_with_body_and_volume_are_the_schemas():
    jsonschema = pytest.importorskip("jsonschema")
    validator = jsonschema.Draft202012Validator({**schema.schema(), "$ref": "#/$defs/reply"})
    yaw = {"counts": None, "deg": None, "min_deg": -3.5, "max_deg": 3.5, "min_counts": 1975, "max_counts": 2055,
           "home_counts": 2015, "folded_counts": None, "stand_counts": None}
    body = {"known": True, "joints": {"yaw": yaw}, "stands": True, "speed_deg_s": 4.4, "acceleration_deg_s2": 35.2,
            "load_limit": 0.6, "heat_stop_c": 69, "counts_per_turn": 4096.0}
    for state in ({"body": {"known": False, "why": "the body has not said its limits in the last 15 s"}},
                  {"body": body}, {"volume": None}, {"volume": {"level": 40, "muted": False}}):
        assert not list(validator.iter_errors({"re": 1, "ok": True, "state": state})), state
    assert list(validator.iter_errors({"re": 1, "ok": True, "state": {"body": {**body, "joints": {"knee": yaw}}}}))


def test_the_examples_compile_and_call_only_what_the_client_has():
    import ast

    examples = sorted((Path(__file__).resolve().parents[1] / "examples").glob("*.py"))
    assert len(examples) >= 5
    for example in examples:
        if example.name.startswith("ros_"):  # `lamp` there is lampos.ros.client.Lamp; tests/ros runs it
            continue
        tree = ast.parse(example.read_text(), str(example))
        for node in ast.walk(tree):
            if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id == "lamp":
                # `info`, `grants` and `limits` are set per connection, at hello.
                assert hasattr(Lamp, node.attr) or node.attr in ("info", "grants", "limits"), f"{example.name}: lamp.{node.attr}"


def test_the_tour_runs_every_step_against_a_fake_lamp(tmp_path):
    """examples/tour.py, run as a developer would, against a fake lamp that
    grants everything and routes everything: each step is taken."""
    import os
    import sys

    tour = Path(__file__).resolve().parents[1] / "examples" / "tour.py"

    async def go():
        async with FakeLamp(grants=tuple(schema.grants())) as fake:
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(tmp_path))
            ran = await asyncio.create_subprocess_exec(
                sys.executable, str(tour), env={**_example_env(), "LAMPOS_HOME": str(tmp_path)},
                stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT,
            )
            said = (await ran.communicate())[0].decode()
            assert ran.returncode == 0, said
            # A step's refusal prints as "name: refused, …" (`limits` has a
            # `refused` window, so the word alone isn't one).
            assert ": refused," not in said, said
            for op in ("get", "light", "say", "gesture", "express", "look", "joints", "stop"):
                assert fake.asked(op), (op, said)
            assert fake.asked("joints")[0]["targets"] == {"pitch": 5}

    asyncio.run(asyncio.wait_for(go(), 60))


def test_the_camera_example_saves_a_picture_and_a_frame(tmp_path):
    """examples/camera.py, run as a developer would: with the `camera` grant
    it saves both JPEGs; without it, it says the lamp refused and exits 1."""
    import os
    import sys

    from lampos.testing import FAKE_JPEG

    example = Path(__file__).resolve().parents[1] / "examples" / "camera.py"

    async def go(grants, home, cwd):
        async with FakeLamp(grants=grants) as fake:
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(home))
            ran = await asyncio.create_subprocess_exec(
                sys.executable, str(example), "0.5", cwd=cwd,
                env={**_example_env(), "LAMPOS_HOME": str(home)},
                stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT,
            )
            said = (await ran.communicate())[0].decode()
            return ran.returncode, said, fake

    work = tmp_path / "with"
    work.mkdir()
    code, said, fake = asyncio.run(asyncio.wait_for(go(("camera",), tmp_path / "a", work), 60))
    assert code == 0, said
    assert (work / "snapshot.jpg").read_bytes() == FAKE_JPEG
    assert (work / "last-frame.jpg").read_bytes() == FAKE_JPEG
    assert [r["on"] for r in fake.asked("camera.stream")] == [True, False], said

    work = tmp_path / "without"
    work.mkdir()
    code, said, _ = asyncio.run(asyncio.wait_for(go(("light",), tmp_path / "b", work), 60))
    assert code == 1, said
    assert "snapshot: refused," in said and "Traceback" not in said, said
    assert not (work / "snapshot.jpg").exists()


def test_the_readme_reference_names_every_public_call_command_and_option():
    import argparse
    import inspect

    from lampos import cli
    from lampos.client import Lease

    readme = (Path(__file__).resolve().parents[1] / "README.md").read_text()
    reference = readme[readme.index("## Reference"):]
    for cls in (Lamp, Lease):
        for name, member in vars(cls).items():
            if not name.startswith("_") and (callable(member) or isinstance(member, (property, staticmethod, classmethod))):
                assert f"{name}" in reference and (f".{name}(" in reference or f".{name}`" in reference or f".{name}," in reference), f"{cls.__name__}.{name}"
    for name in ("info", "grants", "limits", "find", "LAMPOS_HOME"):
        assert name in reference, name
    for code in schema.error_codes():
        assert f"`{code}`" in reference, code
    for gesture in schema.gestures():
        assert f"`{gesture}`" in reference, gesture
    for colour in schema.colours():
        assert f"`{colour}`" in reference, colour
    # Every command and option of `lamp`, read from its own parser.
    def walk(parser, words):
        for action in parser._actions:
            if isinstance(action, argparse._SubParsersAction):
                for command, sub in action.choices.items():
                    assert f"lamp {' '.join(words + [command])}" in reference, f"lamp {' '.join(words + [command])}"
                    walk(sub, words + [command])
            else:
                for option in action.option_strings:
                    if option not in ("-h", "--help"):
                        assert option in reference, f"lamp {' '.join(words)} {option}"

    walk(cli.parser(), [])
    # Everything a computer can read: every event the schema lists, the two
    # that come unasked, and every state `get` answers.
    readable = readme[readme.index("## Everything you can read"):readme.index("## Reference")]
    for event in (*schema.events(), "lease", "done"):
        assert f"| `{event}`" in readable, event
    for state in schema.states():
        assert f"| `{state}`" in readable, state
    assert "### Never readable" in readable


# Moves the body would drop, and its words for each (lamp_body::moves::check;
# the JS SDK's test has the same list).
UNPLAYABLE = [
    ([[0, 0, 0, 0, 0], [20, 0, 0, 0, 0], [20, 0, 0, 0, 0], [0, 0, 0, 0, 0]], 200, "frames: a move this body cannot play: it lasts 600 ms, not 1500 to 10000"),
    ([[0, 0, 0, 0, 0], [0, 0, 1301, 0, 0], [0, 0, 0, 0, 0]], 1000, "frames: a move this body cannot play: frame 1 takes joint 2 1301 counts, farther than 1300, this lamp's yaw reach (--reach)"),
    ([[0, 0, 0, 0, 0], [5, 0, 0, 0, 0], [0, 0, 0, 0, 0]], 1000, None),  # 2 s: one the body plays
    ([[0, 0, 0, 0, 0]] * 7 + [[0, 0, 0, 0, 300]] * 8 + [[0, 0, 0, 0, 0]], 100, "frames: a move this body cannot play: frame 7 asks joint 4 for 3000 counts a second, faster than 800"),
    ([[1, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0], [0, 0, 0, 0, 0]], 500, "frames: start and end at home, all five 0"),
]



def test_the_move_rules_are_the_bodys_and_lamp_controls_own():
    """lampos.moves holds the numbers lamp-body's moves.rs and lamp-control's
    protocol.rs hold: read from the Rust, so a change there fails here."""
    import re

    from lampos import moves

    crates = Path(__file__).resolve().parents[3] / "crates"
    body, door = crates / "body" / "src" / "moves.rs", crates / "control" / "src" / "protocol.rs"
    if not (body.exists() and door.exists()):
        pytest.skip("the Rust crates are not beside this copy")
    body, door = body.read_text(), door.read_text()

    def numbers(text):
        return [float(n.replace("_", "")) for n in re.findall(r"[0-9][0-9_]*(?:\.[0-9]+)?", text)]

    farthest = re.search(r"pub const FARTHEST: \[i16; 5\] = \[([^\]]*)\]", body).group(1)
    ceiling = re.search(r"pub const CEILING: \[u16; 5\] = \[([^\]]*)\]", body).group(1)
    fastest = re.search(r"pub const FASTEST: \[f32; 5\] = \[([^\]]*)\]", body).group(1)
    assert numbers(farthest) == list(moves.SKILL_FARTHEST)
    assert numbers(ceiling) == list(moves.MOVE_FARTHEST)
    assert numbers(fastest) == list(moves.MOVE_FASTEST)
    shortest = numbers(re.search(r"const SHORTEST_US: u64 = ([0-9_]+);", body).group(1))[0]
    longest = numbers(re.search(r"const LONGEST_US: u64 = ([0-9_]+);", body).group(1))[0]
    assert (shortest / 1000, longest / 1000) == moves.MOVE_LASTS_MS
    body_step = numbers(re.search(r"if !\(([0-9_]+)\.\.=([0-9_]+)\)\.contains\(&file\.step_ms\)", body).group(0))[:2]
    door_step = numbers(re.search(r"pub const STEP_MS: [^=]*= ([0-9_]+)\.\.=([0-9_]+);", door).group(0))[-2:]
    frames = numbers(re.search(r"pub const FRAMES_MIN: usize = ([0-9_]+);", door).group(1))[0]
    assert body_step == door_step == list(moves.MOVE_STEP_MS)
    assert frames == moves.MOVE_FRAMES_MIN

@pytest.mark.parametrize("schema_check", [True, False])
def test_the_fake_refuses_a_move_whose_frames_lamp_control_cannot_parse_and_keeps_the_connection(tmp_path, monkeypatch, schema_check):
    import lampos.client
    import lampos.testing

    # Sent past the client's own check, as another computer's code might; and
    # with or without the fake's schema check (jsonschema may not be installed).
    monkeypatch.setattr(lampos.client, "_check", lambda op, fields: None)

    async def go():
        async with FakeLamp() as fake:
            if not schema_check:
                fake._validator = None
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000):
                    for middle in ([1, 2], None, [0, 0, "a", 0, 0], [0, 0, 1.5, 0, 0], [0, 0, True, 0, 0]):
                        frames = [[0, 0, 0, 0, 0], middle, [0, 0, 0, 0, 0], [0, 0, 0, 0, 0]]
                        with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                            await lamp.request("move", step_ms=500, frames=frames)
                        if not schema_check:
                            assert raised.value.why == "frames: each frame is five whole counts"
                    for step_ms in (1.5, "500"):
                        with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                            await lamp.request("move", step_ms=step_ms, frames=PLAYABLE)
                        if not schema_check:
                            assert raised.value.why == "step_ms: a whole number of ms"
                    await lamp.move(PLAYABLE, 500)
                assert len(fake.asked("move")) == 1

    run(go())


def test_a_move_may_say_it_waits_for_the_one_playing_sent_only_when_asked(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000):
                    await lamp.move(PLAYABLE, 500)
                    await lamp.move(PLAYABLE, 500, queue=True)
                    with pytest.raises(errors.BY_CODE["bad_request"]):
                        await lamp.request("move", step_ms=500, frames=PLAYABLE, queue="yes")
                moves = fake.asked("move")
                assert "queue" not in moves[0] and moves[1]["queue"] is True

    run(go())


def test_the_fake_refuses_a_move_the_body_would_drop_with_its_words_before_the_lease(tmp_path):
    from lampos.moves import move_refusal

    assert move_refusal(500, PLAYABLE) is None
    for frames, step_ms, refusal in UNPLAYABLE:
        assert move_refusal(step_ms, frames) == refusal, (frames, step_ms)
    assert move_refusal(20, PLAYABLE) == "step_ms: from 40 to 1000"
    assert move_refusal(500, [[0, 0, 0, 0, 0]]) == "frames: at least 2"

    async def go():
        # An app-reach lamp takes a move up to the ceiling (the 1301 above is past it).
        async with FakeLamp(app_reach=True) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                # Refused before the lease is asked for, as lamp-control's protocol.rs checks it.
                with pytest.raises(errors.BY_CODE["bad_request"], match="a move this body cannot play: it lasts 600 ms"):
                    await lamp.move(UNPLAYABLE[0][0], 200)
                async with lamp.lease("body", for_ms=5000):
                    for frames, step_ms, refusal in UNPLAYABLE:
                        if refusal is None:
                            await lamp.move(frames, step_ms)
                            continue
                        with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                            await lamp.move(frames, step_ms)
                        assert raised.value.why == refusal
                    await lamp.move(PLAYABLE, 500)
                assert len(fake.asked("move")) == 2

    run(go())


LIGHT_REFUSALS = [
    ({"rgb": "#ff8000", "for_ms": 1000, "fade_ms": 500}, "fade_ms: from 1000 to 60000"),
    ({"rgb": "#ff8000", "for_ms": 1000, "fade_ms": 60001}, "fade_ms: from 1000 to 60000"),
    ({"rgb": "#ff8000", "for_ms": 30001}, "for_ms: from 1 to 30000"),
    ({"rgb": "#ff8000", "for_ms": 0}, "for_ms: from 1 to 30000"),
    ({"rgb": "#ff8000", "for_ms": 1000, "brightness": 101}, "brightness: from 0 to 100"),
    ({"rgb": "ff8000", "for_ms": 1000}, "rgb: #rrggbb"),
    ({"pixels": ["#000000"] * 31, "for_ms": 1000}, "pixels: 32 of them, one per pixel of the ring"),
    ({"pixels": ["#000000"] * 33, "for_ms": 1000}, "pixels: 32 of them, one per pixel of the ring"),
    ({"pixels": ["#000000"] * 31 + ["red"], "for_ms": 1000}, "pixels: each #rrggbb"),
    ({"pixels": ["#000000"] * 31 + ["#00000"], "for_ms": 1000}, "pixels: each #rrggbb"),
    ({"rgb": "#ff8000", "colour": "red", "level": 3, "for_ms": 1000}, "one of colour, rgb or pixels"),
    ({"for_ms": 1000}, "one of colour, rgb or pixels"),
    ({"colour": "mauve", "level": 3, "for_ms": 1000}, "colour: one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm"),
    ({"colour": "red", "level": 6, "for_ms": 1000}, "level: from 1 to 5, with colour"),
    ({"colour": "red", "for_ms": 1000}, "level: from 1 to 5, with colour"),
    ({"colour": "red", "level": 3, "brightness": 50, "for_ms": 1000}, "brightness goes with rgb or pixels; colour has level"),
    ({"rgb": "#ff8000", "level": 3, "for_ms": 1000}, "level and pattern go with colour"),
]
LIGHT_TAKEN = [
    {"rgb": "#FF8000", "for_ms": 1, "fade_ms": 1000},
    {"rgb": "#ff8000", "for_ms": 30000, "fade_ms": 60000, "brightness": 0},
    {"pixels": ["#000000"] * 32, "for_ms": 1000, "brightness": 100},
    {"colour": "warm", "level": 3, "for_ms": 1000},
]


def test_light_refusal_is_lamp_controls_words_in_its_order():
    from lampos.testing import light_refusal

    for fields, refusal in LIGHT_REFUSALS:
        assert light_refusal({"op": "light", **fields}) == refusal, fields
    for fields in LIGHT_TAKEN:
        assert light_refusal({"op": "light", **fields}) is None, fields


@pytest.mark.parametrize("schema_check", [True, False])
def test_the_fake_refuses_a_light_the_lamp_would_refuse_with_or_without_jsonschema(tmp_path, monkeypatch, schema_check):
    import lampos.client

    # Sent past the client's own check, as another computer's code might (a ring
    # light with a fade of 500 ms was refused by a real lamp but taken by this
    # fake when jsonschema was not installed).
    monkeypatch.setattr(lampos.client, "_check", lambda op, fields: None)

    async def go():
        async with FakeLamp() as fake:
            if not schema_check:
                fake._validator = None
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for fields, refusal in LIGHT_REFUSALS:
                    with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                        await lamp.request("light", **fields)
                    if not schema_check or "colour" not in fields:
                        assert raised.value.why == refusal, fields
                for fields in LIGHT_TAKEN:
                    await lamp.request("light", **fields)
                # The connection is still good, and only the taken lights were shown.
                assert len(fake.asked("light")) == len(LIGHT_TAKEN)

    run(go())


def test_poses_become_a_move_the_body_plays_eased_there_and_back():
    from lampos import poses_to_frames
    from lampos.moves import COUNTS_PER_DEGREE, MOVE_FASTEST, move_why

    frames = poses_to_frames([{"pitch": 10}, {"pitch": -5, "yaw": 8}], step_ms=50, hold_ms=400)
    assert move_why(50, frames) is None
    assert frames[0] == frames[-1] == [0, 0, 0, 0, 0]
    # Up is positive for pitch, as `get("body")` and `joints` count it: fewer counts.
    up, down_right = [-round(10 * COUNTS_PER_DEGREE), 0, 0, 0, 0], [round(5 * COUNTS_PER_DEGREE), 0, round(8 * COUNTS_PER_DEGREE), 0, 0]
    # Each pose is reached exactly and held 400 ms: 8 frames at 50 ms, and the step into it.
    for pose in (up, down_right):
        at = frames.index(pose)
        assert frames[at:at + 9] == [pose] * 9, pose
    # Eased: the first and last steps of an ease are the gentlest, and no
    # joint is asked more than 80% of its fastest plus a count of rounding.
    assert abs(frames[1][0]) < abs(frames[2][0] - frames[1][0])
    for before, after in zip(frames, frames[1:]):
        for joint in range(5):
            assert abs(after[joint] - before[joint]) <= MOVE_FASTEST[joint] * 0.8 * 0.05 + 1
    # A small pose is slowed to a move's shortest, 1.5 s, never sped up.
    small = poses_to_frames([{"yaw": 1}], hold_ms=0)
    assert (len(small) - 1) * 50 >= 1_500 and move_why(50, small) is None
    # Every ease takes at least 0.4 s: no jerk, however small the turn.
    assert len(poses_to_frames([{"roll": 0.5}] * 3, hold_ms=0)) - 1 == 4 * 8


def test_poses_a_move_cannot_make_are_refused_with_the_joint_before_sending(tmp_path):
    from lampos import poses_to_frames

    for poses, words in (
        ([], "at least one pose"),
        ([{}], "name at least one of pitch, roll, yaw, shoulder, elbow"),
        ([{"nose": 3}], "'nose' is not a joint"),
        ([{"pitch": True}], "pitch must be a number of degrees"),
        ([{"pitch": float("nan")}], "pitch must be a number of degrees"),
        ([{"pitch": 130}], "pitch 130° is farther than a move may take it, 114.3° either way"),
        ([{"yaw": -130}], "yaw -130° is farther than a move may take it, 114.3° either way"),
        ([{"shoulder": 30, "elbow": -30}] * 12, "longer than a move's 10000"),
    ):
        with pytest.raises(errors.BY_CODE["bad_request"], match=re.escape(words)):
            poses_to_frames(poses)
    with pytest.raises(errors.BY_CODE["bad_request"], match="hold_ms"):
        poses_to_frames([{"yaw": 2}], hold_ms=-1)

    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000):
                    with pytest.raises(LampError, match="farther than a move may take it") as raised:
                        await lamp.move_poses([{"pitch": 130}])
                    assert raised.value.code == "bad_request"
                    assert fake.asked("move") == []
                    await lamp.move_poses([{"pitch": 10}, {"yaw": -8}], hold_ms=200)
                sent = fake.asked("move")
                assert len(sent) == 1 and sent[0]["step_ms"] == 50
                assert sent[0]["frames"] == poses_to_frames([{"pitch": 10}, {"yaw": -8}], hold_ms=200)

    run(go())


def test_off_takes_a_handler_off_and_unsubscribes_the_last(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                seen = []
                first, second = (lambda e: seen.append(1)), (lambda e: seen.append(2))
                lamp.on("touch", first)
                lamp.on("touch", second)
                while len(fake.asked("subscribe")) < 2:
                    await asyncio.sleep(0.01)
                lamp.off("touch", first)
                await fake.emit("touch", kind="pet")
                while not seen:
                    await asyncio.sleep(0.01)
                assert seen == [2] and fake.asked("unsubscribe") == []
                lamp.off("touch", second)
                while not fake.asked("unsubscribe"):
                    await asyncio.sleep(0.01)
                assert fake.asked("unsubscribe") == [{"events": ["touch"]}]

    run(go())


def test_the_fake_says_done_and_lease_changes_to_whoever_they_are_for(tmp_path):
    async def go():
        async with FakeLamp(auto_done=False, grants=("body", "light", "speak", "hear")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000) as lease:
                    # A turn, whose `done` the test says.
                    waiting = asyncio.ensure_future(lamp.start_turn(wait=True))
                    while not fake.asked("turn.start"):
                        await asyncio.sleep(0.01)
                    await fake.lease_event(lease.id, "suspended", "conversation")
                    while lease.state != "suspended":
                        await asyncio.sleep(0.01)
                    await fake.done(fake.requests[-1]["id"], "cut_short", "conversation")
                    assert (await waiting)["how"] == "cut_short"
                    await fake.lease_event(lease.id, "held")
                    while not lease.held:
                        await asyncio.sleep(0.01)

    run(go())


def test_the_proof_holds_the_pin_so_a_relayed_one_fails_at_the_lamp():
    from lampos.keys import PAIR, proof

    key, nonce = bytes(32), bytes(range(32))
    pin, other = bytes([1]) * 32, bytes([2]) * 32
    assert proof("12345678", pin, key, nonce) == hmac.new(b"12345678", PAIR + pin + key + nonce, hashlib.sha256).digest()
    assert proof("12345678", pin, key, nonce) != proof("12345678", other, key, nonce)


def test_a_welcome_nonce_not_32_bytes_is_refused():
    from lampos.keys import unb64

    with pytest.raises(ValueError):
        unb64("AAAA", 32)
    with pytest.raises(ValueError):
        unb64("A" * 43 + "!", 32)
    assert unb64("A" * 43 + "=", 32) == bytes(32)


def test_the_pairing_store_is_this_users_alone_whatever_the_umask(tmp_path):
    import os

    old = os.umask(0o002)
    try:
        folder = tmp_path / "lampos"
        ring = Keyring(folder)
        ring.public()
        from lampos.keys import Pairing

        ring.remember(Pairing(lamp="l", client="c_1", grants=[], fp="0" * 64, host="h", port=1))
        # A folder made group-writable before is closed again.
        os.chmod(folder, 0o775)
        ring.remember(Pairing(lamp="l", client="c_1", grants=[], fp="1" * 64, host="h", port=1))
    finally:
        os.umask(old)
    assert stat.S_IMODE(folder.stat().st_mode) == 0o700
    assert stat.S_IMODE((folder / "key").stat().st_mode) == 0o600
    assert stat.S_IMODE((folder / "lamps.json").stat().st_mode) == 0o600


def test_lamp_fake_pairs_here_and_says_an_arrival(tmp_path, monkeypatch):
    import argparse

    from lampos import cli

    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path))

    async def go():
        faking = asyncio.ensure_future(cli._fake(argparse.Namespace(every=1.5, cycles=2)))
        while not (tmp_path / "lamps.json").exists():
            await asyncio.sleep(0.02)
        async with await Lamp.connect() as lamp:
            assert set(lamp.grants) == set(schema.grants())
            arrived = asyncio.Event()
            lamp.on("person.arrived", lambda event: arrived.set())
            await arrived.wait()
        assert await faking == 0

    run(go())


def test_a_connection_that_only_listens_pings_so_the_lamp_keeps_it_open(tmp_path, monkeypatch):
    from lampos import client

    monkeypatch.setattr(client, "KEEPALIVE_S", 0.05)

    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                lamp.on("person.arrived", lambda event: None)
                # The latency is measured from a ping's pong: 0 until one came back.
                while lamp._ws.latency == 0:
                    await asyncio.sleep(0.02)

    run(go())


def test_a_refused_subscription_is_raised_never_lost(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                # Awaited: the lamp's refusal, typed.
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.on("person.arrived", lambda event: None)
                assert "person.arrived" not in lamp._handlers, "a refused on() keeps no handler"
            async with await Lamp.connect(keyring=ring) as lamp:
                # Not awaited, as a plain listener writes it: wait_closed
                # raises it rather than waiting forever.
                lamp.on("person.arrived", lambda event: None)
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await asyncio.wait_for(lamp.wait_closed(), timeout=5)

    run(go())


def test_an_awaited_refusal_handled_by_the_caller_is_not_raised_again(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                try:
                    await lamp.on("person.arrived", lambda event: None)
                except errors.BY_CODE["no_grant"]:
                    await lamp.on("touch", lambda event: None)
                # Still listening: wait_closed waits for the close.
                with pytest.raises(asyncio.TimeoutError):
                    await asyncio.wait_for(lamp.wait_closed(), timeout=0.5)

    run(go())


def test_a_subscription_cut_by_a_closed_connection_is_no_refusal(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                cut = asyncio.get_running_loop().create_future()
                cut.set_exception(LampError("the connection to the lamp closed", code="closed"))
                lamp._subscribed(Subscription(cut), "touch", lambda event: None)
                assert lamp._refusals == []

    run(go())


def test_a_refused_waiting_action_leaves_nothing_behind(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.gesture("nod", wait=True)
                assert lamp._done == {}

    run(go())


def test_a_cancelled_wait_closed_leaves_no_wait_running(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                before = len(asyncio.all_tasks())
                for _ in range(8):
                    waiting = asyncio.ensure_future(lamp.wait_closed())
                    await asyncio.sleep(0.01)
                    waiting.cancel()
                    with pytest.raises(asyncio.CancelledError):
                        await waiting
                await asyncio.sleep(0)
                assert len(asyncio.all_tasks()) == before

    run(go())


def test_a_refusal_awaited_after_it_came_is_the_callers_alone(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                subscription = lamp.on("person.arrived", lambda event: None)
                # The refusal comes, and is kept for wait_closed, before the await.
                for _ in range(200):
                    if lamp._refusals:
                        break
                    await asyncio.sleep(0.01)
                assert subscription.done() and lamp._refusals
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await subscription
                with pytest.raises(asyncio.TimeoutError):
                    await asyncio.wait_for(lamp.wait_closed(), timeout=0.5)

    run(go())


def test_a_waiting_gesture_or_move_returns_at_the_bodys_answer(tmp_path):
    async def go():
        # A lamp-control from before #4209 (no `motion_done` in hello's
        # limits): `{"re":N,"ok":true,"to":"body"}` and no `done` after it;
        # auto_done off, so nothing else ever comes.
        async with FakeLamp(auto_done=False, motion_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000):
                    nod = await asyncio.wait_for(lamp.gesture("nod", wait=True), timeout=2)
                    move = await asyncio.wait_for(lamp.move(PLAYABLE, 500, wait=True), timeout=2)
                assert (nod["ok"], nod["to"]) == (True, "body")
                assert (move["ok"], move["to"]) == (True, "body")
                assert lamp._done == {}

    run(go())


def test_a_waiting_motion_ends_at_its_done_where_the_lamp_says_motion_done(tmp_path):
    async def go():
        # #4209: hello's limits say `motion_done`, so `wait=True` returns the
        # `done` the lamp sends once the body says what became of the motion:
        # `finished` at its end, or `dropped` with the body's why.
        async with FakeLamp(auto_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert lamp.limits["motion_done"] is True
                async with lamp.lease("body", for_ms=5000):
                    nod = asyncio.ensure_future(lamp.gesture("nod", wait=True))
                    await asyncio.sleep(0.2)
                    assert not nod.done(), "a wait that ended before the motion's done"
                    asked = next(r for r in fake.requests if r["op"] == "gesture")
                    await fake.done(asked["id"])
                    assert (await asyncio.wait_for(nod, timeout=2))["how"] == "finished"
                    move = asyncio.ensure_future(lamp.move(PLAYABLE, 500, wait=True))
                    await asyncio.sleep(0.2)
                    asked = next(r for r in fake.requests if r["op"] == "move")
                    await fake.done(asked["id"], "dropped", "dropped: the person is using the lamp")
                    dropped = await asyncio.wait_for(move, timeout=2)
                assert (dropped["how"], dropped["why"]) == ("dropped", "dropped: the person is using the lamp")
                glad = asyncio.ensure_future(lamp.express("glad", wait=True))
                await asyncio.sleep(0.2)
                assert not glad.done(), "an express's wait that ended before its move's done"
                asked = next(r for r in fake.requests if r["op"] == "express")
                await fake.done(asked["id"])
                assert (await asyncio.wait_for(glad, timeout=2))["how"] == "finished"
                # Too slight to move: no move, no `done`, the answer at once.
                still = await asyncio.wait_for(lamp.express("glad", 0.01, wait=True), timeout=2)
                assert (still["to"], still["move"]) == ("body", None)
                assert lamp._done == {}

    run(go())


def test_a_waiting_say_ends_at_its_done(tmp_path):
    async def go():
        # A say's `done` comes once the voice has said it: `wait=True`
        # returns it, `dropped` with the voice's why too.
        async with FakeLamp(auto_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                said = asyncio.ensure_future(lamp.say("Word for word.", wait=True))
                await asyncio.sleep(0.2)
                assert not said.done(), "a say's wait that ended before its done"
                await fake.done(next(r["id"] for r in fake.requests if r["op"] == "say"))
                assert (await asyncio.wait_for(said, timeout=2))["how"] == "finished"
                dropped = asyncio.ensure_future(lamp.say("Not now.", wait=True))
                await asyncio.sleep(0.2)
                asked = [r["id"] for r in fake.requests if r["op"] == "say"][-1]
                await fake.done(asked, "dropped", "dropped: the lamp is private")
                assert (await asyncio.wait_for(dropped, timeout=2))["how"] == "dropped"
                assert lamp._done == {}

    run(go())


def test_every_refusal_nobody_awaited_reaches_wait_closed_in_turn(tmp_path):
    async def go():
        # The reviewer-lead's case on #3829: two refused, one awaited and
        # handled; the other still comes out of wait_closed, never lost.
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                a = lamp.on("person.arrived", lambda event: None)
                b = lamp.on("sound.heard", lambda event: None)
                for _ in range(200):
                    if len(lamp._refusals) == 2:
                        break
                    await asyncio.sleep(0.01)
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await a
                with pytest.raises(errors.BY_CODE["no_grant"]) as raised:
                    await asyncio.wait_for(lamp.wait_closed(), timeout=2)
                assert raised.value is b.task.exception()
                # Both are spent: now it waits for the close.
                with pytest.raises(asyncio.TimeoutError):
                    await asyncio.wait_for(lamp.wait_closed(), timeout=0.3)

    run(go())


def test_wait_closed_woken_by_a_refusal_taken_elsewhere_keeps_waiting(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                waiting = asyncio.ensure_future(lamp.wait_closed())
                await asyncio.sleep(0.01)
                # A refusal is kept, waking wait_closed; in the same turn an
                # await takes it back, before wait_closed runs again (the
                # reviewer-lead's P3 on #3829). The list says, not the wake.
                lamp._refusals.append(LampError("not granted", code="no_grant"))
                lamp._refused.set()
                lamp._refusals.clear()
                await asyncio.sleep(0.2)
                assert not waiting.done(), "wait_closed returned as if the lamp had closed"
                waiting.cancel()

    run(go())


def test_a_waiting_gesture_keeps_no_done(tmp_path):
    async def go():
        async with FakeLamp(auto_done=False, motion_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                pending = asyncio.ensure_future(lamp.gesture("nod", wait=True))
                await asyncio.sleep(0)
                assert lamp._done == {}, "a done kept for an action that gets none"
                await pending

    run(go())


def test_a_request_after_the_lamp_has_gone_raises_closed(tmp_path):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            lamp = await Lamp.connect(keyring=ring)
            await lamp._ws.close()
            with pytest.raises(LampError) as raised:
                await asyncio.wait_for(lamp.get("light"), timeout=2)
            assert raised.value.code == "closed"
            assert lamp._waiting == {}

    run(go())


def test_a_send_cut_after_the_reader_failed_its_future_leaves_nothing_unread(tmp_path):
    async def go():
        # Reviewer-two's P3 on #3829: the reader ends during send and fails
        # the waiting future first; the send then raises ConnectionClosed.
        from websockets.exceptions import ConnectionClosedOK

        unread = []
        loop = asyncio.get_running_loop()
        loop.set_exception_handler(lambda loop, context: unread.append(context.get("message")))
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            lamp = await Lamp.connect(keyring=ring)

            async def send(_text):
                for future in lamp._waiting.values():
                    future.set_exception(LampError("the connection to the lamp closed", code="closed"))
                raise ConnectionClosedOK(None, None)

            lamp._ws.send = send

            async def ask() -> str:
                try:
                    await lamp.get("light")
                except LampError as error:
                    return error.code
                return "answered"

            assert await ask() == "closed"
            await lamp._ws.close()
        import gc

        # The future is gone with the request's frame; asyncio reports an
        # unread exception only when it is collected.
        gc.collect()
        await asyncio.sleep(0)
        assert not [m for m in unread if m and "never retrieved" in m], unread

    run(go())


def test_a_fake_like_lamp_control_refuses_what_it_doesnt_route(tmp_path):
    async def go():
        from lampos.testing import LAMP_CONTROL_REFUSES

        async with FakeLamp(grants=schema.grants(), refuses=LAMP_CONTROL_REFUSES) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["refused"]) as raised:
                    async with lamp.lease("body", for_ms=5000):
                        await lamp.play("wave")
                assert raised.value.why == "not routed yet: waits for client packages"
                await lamp.express("glad")
                assert (await lamp.gesture("nod"))["to"] == "body"
                await lamp.light("warm", 3, 1_000)
                # The hum is routed, as lamp-control's sound.
                assert (await lamp.sound("hum"))["to"] == "voice"

    run(go())


def test_the_fake_checks_the_lease_before_the_routing_refusal(tmp_path):
    # As lamp-control's session.rs: no lease is no_lease, and only a held
    # lease reaches the "not routed yet" refusal (Reviewer-two's P3 on #3903).
    async def go():
        from lampos.testing import LAMP_CONTROL_REFUSES

        async with FakeLamp(grants=schema.grants(), refuses=LAMP_CONTROL_REFUSES) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_lease"]):
                    await lamp.play("wave")
                async with lamp.lease("body", for_ms=5000):
                    with pytest.raises(errors.BY_CODE["refused"]) as raised:
                        await lamp.play("wave")
                    assert raised.value.why == "not routed yet: waits for client packages"

    run(go())


def test_the_fake_takes_look_and_yaw_and_pitch_as_a_stable_lamp_does(tmp_path):
    # As lamp-control on stable 10824 (parts.rs `joints`, the product
    # lamp-body's lease socket): look ahead or at an angle is taken, joints
    # naming only yaw and pitch go, and one naming roll, shoulder or elbow is
    # refused whole in its words; face and name stay "not in this release".
    async def go():
        from lampos.testing import JOINTS_WAIT, LAMP_CONTROL_REFUSES

        async with FakeLamp(
            grants=schema.grants(), refuses=LAMP_CONTROL_REFUSES, face_look=False
        ) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000) as lease:
                    assert (await lamp.look(yaw=5, pitch=2))["to"] == "body"
                    assert (await lamp.joints(lease, 300, yaw=-3.0, pitch=1.0))["to"] == "body"
                    for joint in ("roll", "shoulder", "elbow"):
                        with pytest.raises(errors.BY_CODE["refused"]) as raised:
                            await lamp.joints(lease, 300, yaw=0.0, **{joint: 1.0})
                        assert raised.value.why == JOINTS_WAIT
                    with pytest.raises(errors.BY_CODE["refused"]) as raised:
                        await lamp.look("face")
                    assert raised.value.why == "not in this release: look at a face or a name"
            # The refused joints never reached the body; one did.
            assert [r["op"] for r in fake.requests].count("joints") == 1

    run(go())


def test_the_fakes_light_keeps_lamp_controls_pattern_levels_and_the_rings_pulse_gap(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for pattern, level, why in [
                    ("breathe", 1, "a breath's low is from 1 to under the light's level"),
                    ("candle", 2, "a candle flickers at level 3 and up"),
                    ("pulse", 1, "a pulse is seen at level 2 and up"),
                ]:
                    with pytest.raises(errors.BY_CODE["refused"], match=why):
                        await lamp.light("warm", level, 5_000, pattern=pattern)
                assert fake.asked("light") == []
                assert (await lamp.light("warm", 1, 5_000))["to"] == "ring"
                assert (await lamp.light("green", 2, 5_000, pattern="breathe"))["to"] == "ring"
                now = [1000.0]
                fake.clock = lambda: now[0]
                await lamp.light("red", 3, 5_000, pattern="pulse")
                now[0] += 59
                await lamp.light("red", 3, 5_000, pattern="pulse")  # answered, but the ring drops it
                now[0] += 2
                await lamp.light("red", 3, 5_000, pattern="pulse")
                assert [r["colour"] for _, r in fake.pulses_played] == ["red", "red"]
                assert len(fake.pulses_dropped) == 1
                assert len(fake.asked("light")) == 5

    run(go())


def test_hand_events_need_the_look_grant_and_carry_only_where_the_hand_is(tmp_path):
    from lampos.testing import hand_events, hand_track

    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.on("hand", lambda event: None)
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path / "2")
            async with await Lamp.connect(keyring=ring) as lamp:
                seen = []
                await lamp.on("hand", seen.append)
                track = hand_track("circle", seconds=2, hz=15)
                said = [event for _, event in hand_events(track)]
                await fake.emit_hand_track(track)
                while len(seen) < len(said):
                    await asyncio.sleep(0.01)
        assert [{k: v for k, v in e.items() if k not in ("ev", "at")} for e in seen] == said
        assert set(said[0]) == {"seen", "x", "y", "size", "open", "confidence"} and said[-1] == {"seen": False}

    run(go())


def test_hand_events_are_told_by_change_four_a_second_at_most_and_gone_after_a_second():
    from lampos.testing import hand_events, hand_track

    # A hand held still is told once, then gone 1 to 1.25 s after its last
    # message (the check runs every 250 ms), rounded to 2 places.
    track = hand_track("still", seconds=2, hz=15)
    still = hand_events(track)
    assert [event["seen"] for _, event in still] == [True, False]
    assert 1_000_000 <= still[1][0] - track[-1]["t"] < 1_250_000
    assert still[0][1]["x"] == round(track[0]["x"], 2) and still[0][1]["confidence"] == round(track[0]["confidence"], 2)
    # A waving hand moves more than 0.05 between frames: told every 250 ms, the newest.
    wave = hand_track("wave", seconds=2, hz=15)
    told = [(at, event) for at, event in hand_events(wave) if event["seen"]]
    assert len(told) >= 6 and all(b[0] - a[0] >= 250_000 for a, b in zip(told, told[1:]))
    assert all(set(event) == {"seen", "x", "y", "size", "open", "confidence"} for _, event in told)
    # Closing the hand is told (250 ms after the last told at most), and a
    # gap over 1 s is a gone and a new hand.
    closing = hand_track("still", seconds=1, hz=10) + hand_track("still", seconds=1, hz=10, open=False, t0=1_000_000)
    assert [e["open"] for _, e in hand_events(closing) if e["seen"]] == [True, False]
    gap = hand_track("still", seconds=0.5, hz=10) + hand_track("still", seconds=0.5, hz=10, t0=3_000_000)
    assert [e["seen"] for _, e in hand_events(gap)] == [True, False, True, False]
    # Under 0.5 confidence is no hand.
    unsure = [{**hand, "confidence": 0.3} for hand in hand_track("still", seconds=1)]
    assert hand_events(unsure) == []


def test_synthetic_hand_tracks_are_in_the_topics_shape_and_repeat_by_seed():
    from lampos.testing import HAND_PATHS, hand_track

    for path in HAND_PATHS:
        track = hand_track(path, seconds=2, hz=15, seed=3)
        assert len(track) == 30 and track == hand_track(path, seconds=2, hz=15, seed=3)
        assert set(track[0]) == {"x", "y", "size", "open", "confidence", "t"}
        assert track[1]["t"] - track[0]["t"] == round(1_000_000 / 15)
        for hand in track:
            assert 0 <= hand["x"] <= 1 and 0 <= hand["y"] <= 1 and 0 < hand["size"] < 1
            assert 0.5 <= hand["confidence"] <= 1
    wave = hand_track("wave", seconds=2, hz=15)
    assert max(h["x"] for h in wave) - min(h["x"] for h in wave) > 0.5
    with pytest.raises(ValueError):
        hand_track("scan")


def test_the_fakes_hand_events_are_the_schemas():
    from lampos.testing import hand_events, hand_track

    jsonschema = pytest.importorskip("jsonschema")
    validator = jsonschema.Draft202012Validator({**schema.schema(), "$ref": "#/$defs/event"})
    for _, event in hand_events(hand_track("circle", seconds=2)):
        assert not list(validator.iter_errors({"ev": "hand", **event}))
    assert list(validator.iter_errors({"ev": "hand", "seen": True, "x": 0.5}))


def test_follow_hand_follows_under_its_own_lease_and_waits_while_the_hand_is_gone(tmp_path):
    from lampos.testing import hand_track

    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.follow_hand(for_ms=1000, why="test") as following:
                    assert following.following and fake.following
                    await fake.emit_hand_track(hand_track("wave", seconds=0.5))
                    await asyncio.sleep(0.05)
                    assert following.following and fake.following
                    await lamp.look("ahead")
                    ended = await following.wait()
                    assert not following.following
                assert (ended["how"], ended["why"]) == ("cut_short", "another look")
                assert fake.leases == {} and fake.following == {}
            assert fake.asked("look") == [{"at": "hand"}, {"at": "ahead"}]
            assert fake.asked("lease.take") == [{"parts": ["body"], "for_ms": 1000, "why": "test"}]

    run(go())


def test_follow_hand_stops_when_asked_at_a_stop_or_when_the_lamp_takes_the_body_back(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                following = await lamp.follow_hand().start()
                assert (await following.stop())["how"] == "finished"
                assert fake.leases == {} and fake.following == {}
                following = await lamp.follow_hand().start()
                await lamp.stop()
                assert (await following.wait())["why"] == "stop"
                # The client's stop lets go of its lease too.
                assert fake.leases == {} and not following.lease.held
                await following.stop()
                following = await lamp.follow_hand().start()
                await fake.lose_lease(following.lease.id, "hand")
                ended = await following.wait()
                assert (ended["how"], ended["why"]) == ("cut_short", "hand")
                await following.stop()
                assert fake.asked("lease.release") == [{"lease": "l_1"}, {"lease": "l_2"}]

    run(go())


def test_follow_hand_keeps_its_lease_after_another_look_and_a_new_follow_lets_it_go(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                first = await lamp.follow_hand().start()
                await lamp.look("ahead")
                assert await first.wait() == {"how": "cut_short", "why": "another look"}
                # The look runs under the following's lease, so it is still held.
                assert first.lease.held and len(fake.leases) == 1
                # A new following lets go of it first, rather than being refused busy.
                second = await lamp.follow_hand().start()
                assert second.following and not first.lease.held and len(fake.leases) == 1
                # And one still following ends the same way.
                third = await lamp.follow_hand().start()
                assert await second.wait() == {"how": "cut_short", "why": "another look"}
                assert third.following and not second.lease.held and len(fake.leases) == 1
                await third.stop()
                assert fake.leases == {}

    run(go())


def test_a_second_pulse_within_a_minute_shows_without_its_pulse_and_a_refused_light_never(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                now = [100.0]
                fake.clock = lambda: now[0]
                await lamp.light("red", 3, 30_000, pattern="pulse")
                now[0] += 10
                await lamp.light("blue", 2, 30_000, pattern="pulse")  # within a minute: shown, no pulse
                assert (await lamp.get("light"))["light"]["shows"] == {"on": True, "colour": "blue", "level": 2}
                assert len(fake.pulses_played) == 1 and len(fake.pulses_dropped) == 1
                with pytest.raises(errors.BY_CODE["refused"]):
                    await lamp.light("green", 1, 30_000, pattern="breathe")  # refused: never shown
                assert (await lamp.get("light"))["light"]["shows"]["colour"] == "blue"

    run(go())


def test_follow_hand_needs_the_look_grant_and_lets_go_of_its_lease_when_refused(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.follow_hand().start()
                assert fake.leases == {}

    run(go())


def test_every_sdk_part_says_the_same_version():
    """The Python SDK's, the JS SDK's and lamp-mcp's six copies of the version
    agree, and lamp-mcp asks for at least this lampos, so a bump can't miss one
    (harness-reviewer's P3 on #4303)."""
    import re

    import lampos

    sdk = Path(__file__).resolve().parents[2]
    files = {
        "python/pyproject.toml": r'^version = "([0-9.]+)"',
        "python/src/lampos/__init__.py": r'^__version__ = "([0-9.]+)"',
        "js/package.json": r'^  "version": "([0-9.]+)",',
        "mcp/pyproject.toml": r'^version = "([0-9.]+)"',
        "mcp/src/lamp_mcp/__init__.py": r'^__version__ = "([0-9.]+)"',
        "mcp/src/lamp_mcp/server.py": r'^        return "([0-9.]+)"$',
    }
    if not all((sdk / path).exists() for path in files):
        pytest.skip("the other SDKs are not beside this copy")
    found = {path: re.findall(pattern, (sdk / path).read_text(), re.M) for path, pattern in files.items()}
    assert all(len(versions) == 1 for versions in found.values()), found
    versions = {path: versions[0] for path, versions in found.items()}
    assert set(versions.values()) == {lampos.__version__}, versions
    major_minor = ".".join(lampos.__version__.split(".")[:2])
    assert f'"lampos>={major_minor}"' in (sdk / "mcp/pyproject.toml").read_text()


def test_a_look_at_the_hand_is_answered_as_lamp_control_does_with_no_done(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "look")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body"):
                    reply = await lamp.request("look", at="hand")
                    assert (reply["to"], reply["follow"]) == ("body", "hand")
                    assert fake.following
                    await lamp.request("look", at="ahead")
                    assert not fake.following
                    await lamp.request("look", at="hand")
                    await lamp.stop()
                    assert not fake.following

    run(go())


# The same track and the same events in both SDKs' tests (and lamp-control's
# watch.rs): across, closed, then gone.
FIXED_TRACK = [
    {"x": 0.1 + n * 0.02, "y": 0.5, "size": 0.125, "open": n < 30, "confidence": 0.875, "t": n * 66_667} for n in range(40)
]
FIXED_EVENTS = [[0, {"seen": True, "x": 0.1, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [250000, {"seen": True, "x": 0.16, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [500000, {"seen": True, "x": 0.24, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [750000, {"seen": True, "x": 0.32, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [1000000, {"seen": True, "x": 0.38, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [1250000, {"seen": True, "x": 0.46, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [1500000, {"seen": True, "x": 0.54, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [1750000, {"seen": True, "x": 0.62, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [2000000, {"seen": True, "x": 0.68, "y": 0.5, "size": 0.13, "open": True, "confidence": 0.88}], [2250000, {"seen": True, "x": 0.76, "y": 0.5, "size": 0.13, "open": False, "confidence": 0.88}], [2500000, {"seen": True, "x": 0.84, "y": 0.5, "size": 0.13, "open": False, "confidence": 0.88}], [3750000, {"seen": False}]]


def test_a_fixed_track_tells_the_same_hand_events_in_both_sdks():
    from lampos.testing import hand_events

    assert [[at, event] for at, event in hand_events(FIXED_TRACK)] == FIXED_EVENTS


def test_follow_hand_lets_go_on_a_lamp_that_takes_the_look_without_following(tmp_path):
    async def go():
        async with FakeLamp(grants=("body", "look"), follows_hand=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["refused"], match="doesn't follow a hand yet"):
                    await lamp.follow_hand().start()
                assert fake.leases == {} and fake.following == {}
                assert fake.asked("lease.release") == [{"lease": "l_1"}]

    run(go())


def test_a_look_at_the_hand_needs_the_bodys_lease_socket_as_other_looks_do(tmp_path):
    # lamp-control without --lease-socket refuses every look, `hand` too
    # (parts.rs: "the body's lease socket"), and follow_hand lets go of its lease.
    # No product unit runs without it since stable 10824; LAMP_CONTROL_REFUSES
    # takes look, so this lamp is named here.
    no_lease_socket = {"look": "the body's lease socket is not on here"}

    async def go():
        async with FakeLamp(grants=("body", "look"), refuses=no_lease_socket) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body"):
                    for at in ("ahead", "hand"):
                        with pytest.raises(errors.BY_CODE["refused"], match="lease socket"):
                            await lamp.look(at)
                with pytest.raises(errors.BY_CODE["refused"]):
                    await lamp.follow_hand().start()
                assert not fake.leases

    run(go())


def test_a_say_is_exact_unless_rephrase_is_asked(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                await lamp.say("Build passed, 3 tests.")
                await lamp.say("Tell them the build passed.", rephrase=True)
                assert fake.asked("say") == [
                    {"text": "Build passed, 3 tests."},
                    {"text": "Tell them the build passed.", "rephrase": True},
                ]

    run(go())


def _skill(folder: Path, name: str, rules: str = 'version = "0.1.0"\n[permissions]\nlight = true\n') -> Path:
    path = folder / name
    path.mkdir(parents=True)
    (path / "SKILL.md").write_text(f"---\nname: {name}\ndescription: A test skill.\n---\n")
    (path / "skill.toml").write_text(rules)
    (path / ".DS_Store").write_bytes(b"\0mac")
    return path


def test_lamp_skill_push_list_and_remove_run_as_the_js_clis_do(tmp_path):
    import os
    import sys

    async def lamp_cli(home: Path, *args: str) -> tuple[int, str, str]:
        # A process of its own, as a person runs it; the fake answers on
        # this event loop meanwhile.
        process = await asyncio.create_subprocess_exec(
            sys.executable, "-m", "lampos.cli", *args,
            env={**_example_env(), "LAMPOS_HOME": str(home)},
            stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.PIPE,
        )
        out, err = await process.communicate()
        return process.returncode, out.decode().strip(), err.decode().strip()

    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            home = tmp_path / "home"
            await paired(fake, home)
            assert await lamp_cli(home, "skill", "push", str(_skill(tmp_path, "desk-wave"))) == (0, "desk-wave 0.1.0 pushed, on", "")
            assert (await lamp_cli(home, "skill", "list"))[1] == "desk-wave\t0.1.0\ton"
            assert (await lamp_cli(home, "skill", "remove", "desk-wave"))[1] == "desk-wave removed"
            assert (await lamp_cli(home, "skill", "list"))[1] == ""
            core = await lamp_cli(home, "skill", "push", str(_skill(tmp_path, "core", 'version = "0.1.0"\nkind = "core"\n')))
            assert (core[0], core[2]) == (1, 'lamp: refused: kind = "core": a pushed skill is installable')
            assert fake.asked("skill.remove") == [{"name": "desk-wave"}]

    run(go())


def test_the_fake_camera_gives_the_picture_a_test_sets(tmp_path):
    """An app that reads its picture (a brightness meter) needs a real image: `fake.picture` is
    what a snapshot and a stream's frames carry; the default is the smallest whole JPEG."""

    async def go():
        async with FakeLamp(grants=("camera",)) as fake:
            fake.picture = b"\xff\xd8not-really-but-mine\xff\xd9"
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert await lamp.camera_snapshot() == fake.picture
                frames = asyncio.Queue()
                lamp.on("camera.frame", frames.put_nowait)
                await lamp.camera_stream(fps=3)
                frame = await asyncio.wait_for(frames.get(), 5)
                assert base64.b64decode(frame["jpeg"]) == fake.picture

    run(go())


def test_the_camera_gives_a_picture_and_a_stream_with_the_camera_grant_only(tmp_path):
    async def go():
        from lampos.testing import FAKE_JPEG

        async with FakeLamp(grants=("light", "camera")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert await lamp.camera_snapshot() == FAKE_JPEG
                frames = asyncio.Queue()
                lamp.on("camera.frame", frames.put_nowait)
                started = await lamp.camera_stream(fps=3)
                assert (started["stream"], started["fps"]) == ("on", 3)
                frame = await asyncio.wait_for(frames.get(), 5)
                assert base64.b64decode(frame["jpeg"]) == FAKE_JPEG
                assert (await lamp.camera_stream(False))["stream"] == "off"
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path / "plain")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.camera_snapshot()

    run(go())


def test_pose_sends_the_jpeg_in_base64_and_answers_the_17_keypoints(tmp_path):
    async def go():
        from lampos.client import POSE_KEYPOINTS
        from lampos.testing import FAKE_JPEG

        async with FakeLamp(grants=("camera",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                answer = await lamp.pose(FAKE_JPEG)
                assert fake.asked("pose") == [{"jpeg": base64.b64encode(FAKE_JPEG).decode()}]
                assert set(answer) == {"pose", "width", "height", "model", "ms"}
                assert (answer["width"], answer["height"], answer["model"]) == (640, 480, "fake-movenet")
                assert len(answer["pose"]["keypoints"]) == len(POSE_KEYPOINTS) == 17
                assert set(answer["ms"]) == {"decode", "npu", "post", "total"}
                fake.pose = None
                assert (await lamp.pose(FAKE_JPEG))["pose"] is None
                with pytest.raises(errors.BY_CODE["bad_request"], match="not a JPEG"):
                    await lamp.pose(b"GIF89a")
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "plain")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.pose(FAKE_JPEG)

    run(go())


def test_pose_checks_the_size_before_sending_and_keeps_the_lamps_refusals(tmp_path):
    async def go():
        from lampos.client import POSE_JPEG_MAX_BYTES, POSE_JPEG_MAX_CHARS
        from lampos.testing import FAKE_JPEG

        assert POSE_JPEG_MAX_BYTES == 150 * 1024
        assert len(base64.b64encode(b"\xff" * POSE_JPEG_MAX_BYTES)) == POSE_JPEG_MAX_CHARS
        async with FakeLamp(grants=("camera",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(LampError, match="over the 153600") as too_big:
                    await lamp.pose(b"\xff\xd8" + b"\0" * POSE_JPEG_MAX_BYTES)
                assert too_big.value.code == "bad_request"
                with pytest.raises(LampError, match="empty"):
                    await lamp.pose(b"")
                assert fake.asked("pose") == []
                # The biggest that fits goes.
                await lamp.pose(b"\xff\xd8" + b"\0" * (POSE_JPEG_MAX_BYTES - 2))
                fake.refuse_next("pose", "preparing", "fetching the pose model", 2000)
                with pytest.raises(errors.BY_CODE["preparing"]) as preparing:
                    await lamp.pose(FAKE_JPEG)
                assert (preparing.value.retry_ms, type(preparing.value).__name__) == (2000, "PreparingError")
                assert "retry_ms" in preparing.value.what_to_do
                fake.refuse_next("pose", "unavailable", "this lamp has no NPU")
                with pytest.raises(errors.BY_CODE["unavailable"]) as unavailable:
                    await lamp.pose(FAKE_JPEG)
                assert unavailable.value.retry_ms is None
                fake.refuse_next("pose", "off", "the NPU service is off on this lamp: switch LAMP_NPU")
                with pytest.raises(errors.BY_CODE["off"]):
                    await lamp.pose(FAKE_JPEG)
                # A code from a newer lamp is still a LampError with its code.
                fake.refuse_next("pose", "warming_up", "a code this SDK has never heard")
                with pytest.raises(LampError) as unknown:
                    await lamp.pose(FAKE_JPEG)
                assert (unknown.value.code, unknown.value.what_to_do) == ("warming_up", "")
                await fake.set_private(True)
                with pytest.raises(errors.BY_CODE["private"]):
                    await lamp.pose(FAKE_JPEG)

    run(go())


async def until(check, *, within=5.0):
    """Until `check()` holds, polling the fake lamp's record."""
    deadline = asyncio.get_running_loop().time() + within
    while not check():
        assert asyncio.get_running_loop().time() < deadline, "the fake lamp never got it"
        await asyncio.sleep(0.01)


def test_a_turn_starts_with_its_prompt_ends_by_its_computer_and_needs_speak_and_hear(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak", "hear"), auto_done=False) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["busy"], match="not this computer's turn"):
                    await lamp.end_turn()
                assert (await lamp.start_turn("Shall we go over today's list?"))["to"] == "voice"
                [started] = [r["id"] for r in fake.requests if r["op"] == "turn.start"]
                ended = await lamp.end_turn()
                assert (ended["turn"], ended["started"]) == ("ended", started)
                # Waiting, the turn's `done` is its answer.
                waiting = asyncio.ensure_future(lamp.start_turn(wait=True))
                await until(lambda: len(fake.asked("turn.start")) == 2)
                await fake.done(fake.turns[ring.pairing().client], "dropped", "dropped: nobody spoke")
                assert (await waiting)["why"] == "dropped: nobody spoke"
            assert fake.asked("turn.start") == [{"prompt": "Shall we go over today's list?"}, {}]
            assert fake.asked("turn.end") == [{}]
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path / "speak")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"], match="hear"):
                    await lamp.start_turn()
        async with FakeLamp(grants=("speak", "hear")) as fake:
            ring = await paired(fake, tmp_path / "both")
            async with await Lamp.connect(keyring=ring) as lamp:
                # Taken and finished at once with auto_done; the turn is over.
                assert (await lamp.start_turn("Ready?", wait=True))["how"] == "finished"
                with pytest.raises(errors.BY_CODE["busy"]):
                    await lamp.end_turn()

    run(go())


def test_an_agent_task_needs_the_agent_grant_answers_its_number_and_tells_its_steps_to_its_computer(tmp_path):
    async def go():
        async with FakeLamp(grants=("agent",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                progress: asyncio.Queue = asyncio.Queue()
                done: asyncio.Queue = asyncio.Queue()
                await lamp.on("task.progress", progress.put_nowait)
                await lamp.on("task.done", done.put_nowait)
                answer = await lamp.agent_task("Tidy my downloads folder")
                assert answer == {"task": 1, "engine": "openclaw"}
                step = await progress.get()
                assert (step["task"], step["n"], step["kind"], step["result"]) == (1, 1, "reply", "done in the fake")
                finished = await done.get()
                assert (finished["state"], finished["result"]) == ("finished", "done in the fake")
                assert (await lamp.agent_task("And the desktop"))["task"] == 2
                with pytest.raises(errors.BY_CODE["bad_request"], match="1 to 2000"):
                    await lamp.agent_task("   ")
                # Too long is refused here, against the schema, before it is sent.
                with pytest.raises(errors.BY_CODE["bad_request"]):
                    await lamp.agent_task("x" * 2001)
                fake.refuse_next("agent.task", "off", "Starting tasks from a computer is off on this lamp.")
                with pytest.raises(LampError, match="off"):
                    await lamp.agent_task("Anything")
            assert fake.asked("agent.task")[:2] == [{"text": "Tidy my downloads folder"}, {"text": "And the desktop"}]
        async with FakeLamp(grants=("speak", "hear")) as fake:
            ring = await paired(fake, tmp_path / "none")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"], match="agent"):
                    await lamp.agent_task("Tidy my downloads folder")
                with pytest.raises(errors.BY_CODE["no_grant"], match="agent"):
                    await lamp.on("task.done", lambda event: None)

    run(go())


def test_the_camera_stream_asks_up_to_30_a_second_and_31_is_refused_before_sending(tmp_path):
    async def go():
        async with FakeLamp(grants=("light", "camera")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                started = await lamp.camera_stream(fps=30)
                assert started["fps"] == 30 and "fps_now" in started
                with pytest.raises(LampError):
                    await lamp.camera_stream(fps=31)

    run(go())


def test_a_skill_is_packed_as_lamp_skills_packs_it(tmp_path):
    import io
    import tarfile

    from lampos.push import pack

    folder = _skill(tmp_path, "desk-wave")
    (folder / "moves").mkdir()
    (folder / "moves" / "wave.json").write_text("{}")
    package = pack(folder)
    assert package.name == "desk-wave" and package.version == "0.1.0"
    assert pack(folder).data == package.data, "the same folder packs to the same bytes"
    with tarfile.open(fileobj=io.BytesIO(package.data)) as tar:
        members = tar.getmembers()
        manifest = json.loads(tar.extractfile("lamp-skill.json").read())
    assert [m.name for m in members] == ["lamp-skill.json", "desk-wave/SKILL.md", "desk-wave/moves/wave.json", "desk-wave/skill.toml"]
    assert all(m.isfile() and m.mode == 0o644 and m.mtime == 0 and m.uid == m.gid == 0 for m in members)
    assert [f["path"] for f in manifest["files"]] == ["SKILL.md", "moves/wave.json", "skill.toml"]
    assert manifest["format"] == 1 and manifest["version"] == "0.1.0"


def test_a_skill_is_pushed_in_parts_listed_and_removed(tmp_path, monkeypatch):
    from lampos import push

    monkeypatch.setattr(push, "PART_BYTES", 600)  # several parts from a small skill
    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                skill = await lamp.push_skill(_skill(tmp_path, "desk-wave"))
                assert (skill["name"], skill["version"], skill["on"]) == ("desk-wave", "0.1.0", True)
                pushes = fake.asked("skill.push")
                assert len(pushes) > 1 and [p["part"] for p in pushes] == list(range(len(pushes)))
                (listed,) = await lamp.skills()
                # The helper's own shape (lamp-skills `list_pushed_by`): never the
                # pushing computer's id.
                assert sorted(listed) == ["author", "held", "name", "on", "pushed_at", "pushed_at_unix_ms", "sha256", "version"]
                assert listed["name"] == "desk-wave"
                at = datetime.datetime.strptime(listed["pushed_at"], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)
                assert int(at.timestamp() * 1000) == listed["pushed_at_unix_ms"]
                await lamp.remove_skill("desk-wave")
                assert await lamp.skills() == []

    run(go())


def _move_file(path: Path, name: str, yaw: int = 100) -> None:
    """A recorded move: an 8 s lean of `yaw` counts and back, no step over half of it."""
    path.parent.mkdir(exist_ok=True)
    frames = [[0, 0, count, 0, 0] for count in (0, yaw // 2, yaw, yaw // 2, 0, yaw // 2, yaw, yaw // 2, 0)]
    path.write_text(json.dumps({"name": name, "step_ms": 1000, "frames": frames}))


def test_a_package_whose_moves_fail_the_check_still_installs_and_the_answer_names_them(tmp_path):
    """`lamp skill check` and `push_skill` warn of a recorded move the body
    would refuse (never stricter than the lamp) and send the skill; the lamp
    installs it and says which moves it left out and why. A lamp that says
    nothing of moves gets the check's own list, with `kept` None."""

    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                folder = _skill(tmp_path, "desk-bad")
                _move_file(folder / "moves" / "ok.json", "ok")
                _move_file(folder / "moves" / "far.json", "far", 1400)
                with pytest.warns(UserWarning, match="moves/far.json.*farther than.*leaves it out"):
                    skill = await lamp.push_skill(folder)
                assert skill["name"] == "desk-bad"
                assert skill["moves"]["kept"] == ["ok"]
                assert [(left["name"], "farther than" in left["why"]) for left in skill["moves"]["left_out"]] == [("far", True)]
                assert [listed["name"] for listed in await lamp.skills()] == ["desk-bad"]
                # A lamp that doesn't tell of moves: the check's own list.
                request = lamp.request

                async def old_lamp(op, **fields):
                    reply = await request(op, **fields)
                    reply.pop("moves", None)
                    return reply

                lamp.request = old_lamp
                other = _skill(tmp_path, "desk-old")
                _move_file(other / "moves" / "far.json", "far", 1400)
                with pytest.warns(UserWarning):
                    told = await lamp.push_skill(other)
                assert told["moves"]["kept"] is None
                assert [left["name"] for left in told["moves"]["left_out"]] == ["far"]

    run(go())


def test_a_waiting_play_ends_at_the_answer_or_the_done_as_a_move_does(tmp_path):
    """`play` is sent as a `move`: its wait ends at the answer on a lamp
    that does not say `motion_done`, and at the body's `done` (told by the
    test here) on one that does (Second's composition check on #6039)."""
    from lampos.errors import LampError

    async def go():
        for motion_done in (False, True):
            async with FakeLamp(grants=("body", "light", "skills"), motion_done=motion_done, auto_done=False) as fake:
                ring = await paired(fake, tmp_path / f"keys-{motion_done}")
                async with await Lamp.connect(keyring=ring) as lamp:
                    one = _skill(tmp_path, "desk-wave-on" if motion_done else "desk-wave-off")
                    _move_file(one / "moves" / "wave.json", "wave")
                    await lamp.push_skill(one)
                    async with lamp.lease("body", for_ms=5000):
                        waiting = asyncio.ensure_future(lamp.play("wave", wait=True))
                        if not motion_done:
                            assert (await asyncio.wait_for(waiting, 2))["to"] == "body"
                        else:
                            await until(lambda: fake.asked("play"))
                            await asyncio.sleep(0.05)
                            assert not waiting.done()
                            await fake.done(fake.requests[-1]["id"], "finished")
                            assert (await asyncio.wait_for(waiting, 2))["how"] == "finished"

    run(go())


def test_a_recorded_move_of_a_pushed_skill_is_played_by_name(tmp_path):
    """lamp-control keeps a pushed package's `moves/` when the skill installs
    (the answer names the kept and the left out) and `play` sends one as a
    `move`; a name in two skills is refused naming them unless `skill` says
    which; a removed skill's moves are gone."""
    from lampos.errors import LampError, NoLeaseError

    async def go():
        async with FakeLamp(grants=("body", "light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                one = _skill(tmp_path, "desk-wave")
                _move_file(one / "moves" / "wave.json", "wave")
                _move_file(one / "moves" / "wiggle.json", "wiggle", 120)
                skill = await lamp.push_skill(one)
                assert skill["name"] == "desk-wave"
                assert skill["moves"] == {"kept": ["wave", "wiggle"], "left_out": []}
                # The listing is the helper's shape: the moves are the door's, not the skill's.
                assert "moves" not in (await lamp.skills())[0]
                # Taken only under a body lease, as a move is.
                with pytest.raises(NoLeaseError):
                    await lamp.play("wave")
                async with lamp.lease("body", for_ms=5000):
                    assert (await lamp.play("wave"))["to"] == "body"
                    assert fake.asked("play") == [{"name": "wave"}]
                    # A wait ends at the body's `done`, as `move`'s does where the lamp says `motion_done`.
                    assert (await asyncio.wait_for(lamp.play("wave", wait=True), 2))["how"] == "finished"
                    with pytest.raises(LampError, match="no move nothing in your pushed skills: skill.push one with moves/nothing.json"):
                        await lamp.play("nothing")
                    # The same name in a second skill: refused, naming both.
                    two = _skill(tmp_path, "desk-greet")
                    _move_file(two / "moves" / "wave.json", "wave", 90)
                    await lamp.push_skill(two)
                    with pytest.raises(LampError, match=r"more than one of your skills \(desk-greet, desk-wave\): say which with skill"):
                        await lamp.play("wave")
                    assert (await lamp.play("wave", skill="desk-greet"))["to"] == "body"
                    assert fake.asked("play")[-1] == {"name": "wave", "skill": "desk-greet"}
                    with pytest.raises(LampError, match="no skill gamma of yours has recorded moves"):
                        await lamp.play("wave", skill="gamma")
                    with pytest.raises(LampError, match="no move wiggle in your skill desk-greet"):
                        await lamp.play("wiggle", skill="desk-greet")
                    await lamp.remove_skill("desk-wave")
                    with pytest.raises(LampError, match="no move wiggle in your pushed skills"):
                        await lamp.play("wiggle")

    run(go())


def test_a_push_beyond_the_pairing_is_refused_before_a_byte_is_sent(tmp_path):
    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.push_skill(_skill(tmp_path, "mover", 'version = "0.1.0"\n[permissions]\nbody = true\n'))
                with pytest.raises(LampError) as broken:
                    await lamp.push_skill(_skill(tmp_path, "broken", 'version = "0.1.0"\nverison = 1\n'))
                assert broken.value.code == "bad_request"
                assert fake.asked("skill.push") == []
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "keys2")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.push_skill(_skill(tmp_path / "b", "lit"))
                assert fake.asked("skill.push") == []

    run(go())


def test_a_push_without_the_check_extra_leaves_the_shape_to_the_lamp(tmp_path, monkeypatch):
    import sys

    from lampos.skillcheck import check

    # As `pip install lampos` without `[check]`: no jsonschema to import.
    monkeypatch.setitem(sys.modules, "jsonschema", None)
    folder = _skill(tmp_path, "desk-wave")
    report = check(folder)
    assert not report.ok and "needs jsonschema" in report.errors[0]
    pushed = check(folder, shape_required=False)
    assert pushed.ok and any("the lamp checks it" in warning for warning in pushed.warnings)

    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.warns(UserWarning, match="the lamp checks it"):
                    skill = await lamp.push_skill(folder)
                assert skill["name"] == "desk-wave" and fake.asked("skill.push")

    run(go())


def test_the_readmes_push_example_is_checked_and_pushed_with_skills_and_speak(tmp_path):
    from lampos.push import pack
    from lampos.skillcheck import check

    example = Path(__file__).resolve().parents[2] / "examples" / "hello-skill"
    assert check(example).ok
    package = pack(example)
    assert len(package.data) <= 1024 * 1024 and len(package.parts()) == 1
    for readme in ("python", "js"):
        text = (Path(__file__).resolve().parents[2] / readme / "README.md").read_text()
        assert "examples/hello-skill" in text and "relaxing-music" not in text, readme

    async def go():
        async with FakeLamp(grants=("light", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.push_skill(example)
                assert fake.asked("skill.push") == []
        async with FakeLamp(grants=("speak", "skills")) as fake:
            ring = await paired(fake, tmp_path / "keys2")
            async with await Lamp.connect(keyring=ring) as lamp:
                skill = await lamp.push_skill(example)
                assert (skill["name"], skill["version"]) == ("hello-skill", "1.0.0")

    run(go())


def test_the_computers_mute_is_held_lifted_and_ended_by_a_hand_or_its_going(tmp_path):
    async def go():
        async with FakeLamp(grants=("hear",)) as fake:
            ring = await paired(fake, tmp_path)
            client = None
            async with await Lamp.connect(keyring=ring) as lamp:
                client = ring.pairing().client
                assert (await lamp.set_listening(True))["mute"] == "nothing_held"
                assert (await lamp.set_listening(False))["mute"] == "held"
                assert (await lamp.set_listening(False))["mute"] == "held"
                # A stop doesn't lift it.
                await lamp.stop()
                assert client in fake.mutes
                assert (await lamp.set_listening(True))["mute"] == "lifted"
                # A hand on the head lifts it, said on the listen.set that held it.
                dones = []
                lamp.on("done", dones.append)
                await lamp.set_listening(False)
                held = fake.mutes[client][1]
                await fake.hand_on_head()
                await until(lambda: dones)
                assert dones == [{"ev": "done", "re": held, "how": "cut_short", "why": "a hand on the head"}]
                assert (await lamp.set_listening(True))["mute"] == "nothing_held"
                await lamp.set_listening(False)
            # The computer gone lifts it.
            await until(lambda: client not in fake.mutes)
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path / "speak")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"], match="hear"):
                    await lamp.set_listening(False)

    run(go())


def test_a_fast_binary_frame_is_its_header_and_the_jpeg_as_data():
    from lampos.client import binary_frame

    header = json.dumps({"ev": "camera.frame", "bytes": 4, "width": 640, "height": 480, "fps_now": 24.8}).encode()
    jpeg = bytes([0xFF, 0xD8, 0xFF, 0xD9])
    frame = binary_frame(len(header).to_bytes(4, "big") + header + jpeg)
    assert (frame["ev"], frame["width"], frame["fps_now"]) == ("camera.frame", 640, 24.8)
    assert frame["data"] == jpeg


def _wav(seconds: float, level: int = 1_000) -> bytes:
    import io
    import wave

    out = io.BytesIO()
    with wave.open(out, "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(24_000)
        file.writeframes(level.to_bytes(2, "little", signed=True) * int(24_000 * seconds))
    return out.getvalue()


def test_notes_are_set_read_listed_and_deleted_as_this_computers_own(tmp_path):
    async def go():
        async with FakeLamp(grants=("notes",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert lamp.limits["notes"]["keys_max"] == 256
                assert await lamp.notes.get("mood") is None
                assert await lamp.notes.get("mood", default="calm") == "calm"
                assert await lamp.notes.set("mood", {"calm": [1, 2, 3]}) == {"key": "mood", "bytes": 16}
                assert await lamp.notes.get("mood") == {"calm": [1, 2, 3]}
                # A stored null is found, not a missing key.
                await lamp.notes.set("nothing", None)
                assert await lamp.notes.get("nothing", default="missing") is None
                await lamp.notes.set("mode", 7)
                listed = await lamp.notes.list("mo")
                assert listed["keys"] == [{"key": "mode", "bytes": 1}, {"key": "mood", "bytes": 16}]
                assert (listed["count"], listed["total"]) == (2, 3)
                assert listed["keys_max"] == 256 and listed["bytes_max"] == 262_144
                assert (await lamp.notes.list())["count"] == 3
                assert await lamp.notes.delete("mood") is True
                assert await lamp.notes.delete("mood") is False
                assert fake.asked("notes.delete") == [{"key": "mood"}, {"key": "mood"}]
                # The same calls by their op names, as every op has one.
                assert await lamp.notes_get("mode") == 7
                assert (await lamp.notes_list("m"))["count"] == 1

    run(go())


def test_notes_are_held_to_the_lamps_bounds_and_belong_to_one_computer(tmp_path):
    async def go():
        async with FakeLamp(grants=("notes",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["bad_request"]):
                    await lamp.notes.set("a b", 1)
                with pytest.raises(errors.BY_CODE["bad_request"]):
                    await lamp.notes.set("", 1)
                with pytest.raises(errors.BY_CODE["bad_request"]):
                    await lamp.notes.get("k" * 65)
                with pytest.raises(errors.BY_CODE["bad_request"]):
                    await lamp.notes.list("a/b")
                big = "x" * (16_384 - 2)
                assert (await lamp.notes.set("big", big))["bytes"] == 16_384
                with pytest.raises(errors.BY_CODE["bad_request"], match="16384"):
                    await lamp.notes.set("big", big + "x")
                assert await lamp.notes.get("big") == big
                await lamp.notes.delete("big")
                for at in range(256):
                    await lamp.notes.set(f"k{at:04}", at)
                with pytest.raises(errors.BY_CODE["refused"], match="full"):
                    await lamp.notes.set("one-more", 1)
                await lamp.notes.set("k0000", "replaced")
                client = ring.pairing().client
                # Another computer's notes are its own: the fake keeps them apart.
                assert set(fake.notes) == {client}
                fake.revoke(client)
                assert fake.notes.get(client) in (None, {})

    run(go())


def test_notes_need_their_grant(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for call in (lamp.notes.get("k"), lamp.notes.set("k", 1), lamp.notes.delete("k"), lamp.notes.list()):
                    with pytest.raises(errors.BY_CODE["no_grant"]):
                        await call

    run(go())


def test_a_clip_is_uploaded_in_parts_played_listed_and_removed(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                # 2 s, about 96 KB: three parts of 36 KiB.
                clip = _wav(2)
                path = tmp_path / "chime.wav"
                path.write_bytes(clip)
                kept = await lamp.upload_sound("chime", path)
                assert kept == {"name": "chime", "bytes": len(clip), "ms": 2_000}
                parts = fake.asked("sound.upload")
                assert [p["part"] for p in parts] == [0, 1, 2] and {p["parts"] for p in parts} == {3}
                assert all(len(p["data"]) <= 49_152 for p in parts)
                assert await lamp.sounds() == [kept]
                await lamp.sound("chime")
                await lamp.sound("hum")
                assert fake.asked("sound") == [{"name": "chime"}, {"name": "hum"}]
                await lamp.remove_sound("chime")
                assert await lamp.sounds() == []
                with pytest.raises(errors.BY_CODE["refused"], match="no clip named chime"):
                    await lamp.sound("chime")
                with pytest.raises(errors.BY_CODE["bad_request"], match="not a WAV"):
                    await lamp.upload_sound("bad", b"not a wav")
                # The lamp's loudness cap, in its words (sounds.rs `check_clip`;
                # lamp-75c9 refused a louder clip so, 9 Nov).
                with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                    await lamp.upload_sound("loud", _wav(0.5, level=1_100))
                assert raised.value.why == "clip: louder than -30 dBFS RMS over 10 ms"
                click = bytearray(_wav(0.5, level=0))
                click[44:46] = (9_000).to_bytes(2, "little", signed=True)
                with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                    await lamp.upload_sound("click", bytes(click))
                assert raised.value.why == "clip: a peak past -12 dBFS"
                assert await lamp.sounds() == []
                # A file shorter than its header says, by an odd or an even count
                # of bytes: refused as sounds.rs's hound says, and the connection
                # goes on (Reviewer-two's P2 on #5800).
                for short in (1, 2):
                    with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                        await lamp.upload_sound("short", _wav(0.01, level=0)[:-short])
                    assert raised.value.why == "clip: a WAV file cut short"
                    assert await lamp.sounds() == []

    run(go())


@pytest.mark.parametrize(
    "rules, code, says",
    [
        ('kind = "core"\n', "refused", "installable"),
        ('kind = "addon"\n', "refused", "installable"),
        # As the door answers the helper's hear and sound refusal (push.rs).
        ('[permissions]\ntopics = ["voice/heard"]\n', "no_grant", "format 2's phrase"),
        ('[permissions]\ntopics = ["ears/classes"]\n', "no_grant", "format 2's phrase"),
        ('[permissions]\ntopics = ["room/activity"]\n', "refused", "raw topic"),
        ('[permissions]\ntopics = ["humans/faces/tracked"]\n', "no_grant", "look grant"),
        ('[permissions]\nmessages = true\n', "refused", "outside the protocol"),
        ('[permissions]\nspeak = true\n', "no_grant", "speak grant"),
    ],
)
def test_a_push_refuses_on_the_computer_what_the_lamp_refuses(tmp_path, rules, code, says):
    from lampos.push import asks_beyond

    folder = _skill(tmp_path, "pushed", 'version = "0.1.0"\n' + rules)
    # Only a grant the pairing lacks is no_grant, as the lamp answers.
    assert asks_beyond(folder, ["body", "light", "skills"])[0] == code
    assert says in asks_beyond(folder, ["body", "light", "skills"])[1]


def test_a_picture_or_presence_skill_is_left_to_the_lamp(tmp_path):
    from lampos.push import asks_beyond

    seer = _skill(tmp_path, "seer", 'version = "0.1.0"\n[permissions]\ncamera = true\n')
    assert asks_beyond(seer, ["skills"]) is None
    there = _skill(tmp_path, "there", 'version = "0.1.0"\n[permissions]\ntopics = ["humans/faces/tracked"]\n')
    assert asks_beyond(there, ["look", "skills"]) is None


def test_a_push_takes_every_topic_lamp_skills_takes(tmp_path):
    # Reviewer-lead's P2 on #4029: lamp-skills' PUSHED_TOPICS (#3879) takes the
    # topics the protocol's events need no grant for, so a pairing with none
    # but `skills` pushes them, and never stricter than the lamp.
    from lampos.push import asks_beyond

    for topic in ("clock/local", "voice/state", "lamp/pause", "controls/touch"):
        folder = _skill(tmp_path / topic.replace("/", "-"), "open", f'version = "0.1.0"\n[permissions]\ntopics = ["{topic}"]\n')
        assert asks_beyond(folder, ["skills"]) is None


# harness-reviewer's P3 on #4029: the tar crate's layout, byte for byte (seven
# octal digits and a NUL for the checksum, two zero blocks and no record
# padding at the end), so this, the JS SDK and `lamp-skills pack` give one
# SHA-256 for one folder. The JS test pins the same digest.
PACKED_SHA256 = "4b956fc5e58e17f1165e68ccb16024df1a135a14e65d50b94febe372bf4a8321"


def test_a_skill_packs_to_the_bytes_lamp_skills_writes(tmp_path):
    import io
    import re
    import tarfile

    from lampos.push import pack

    folder = tmp_path / "desk-golden"
    (folder / "moves").mkdir(parents=True)
    (folder / "SKILL.md").write_text("---\nname: desk-golden\ndescription: A test skill.\n---\n")
    (folder / "skill.toml").write_text('version = "0.1.0"\n[permissions]\nlight = true\n')
    (folder / "moves" / "wave.json").write_text("{}")
    data = pack(folder).data
    assert hashlib.sha256(data).hexdigest() == PACKED_SHA256
    assert re.fullmatch(rb"[0-7]{7}\0", data[148:156])
    assert len(data) == 4 * 1024 + 1024 and data[-1024:] == bytes(1024)
    names = [member.name for member in tarfile.open(fileobj=io.BytesIO(data))]
    assert names == ["lamp-skill.json", "desk-golden/SKILL.md", "desk-golden/moves/wave.json", "desk-golden/skill.toml"]


def test_a_path_lamp_skills_refuses_or_no_header_holds_is_refused_before_packing(tmp_path):
    # Reviewer-lead's P3 on #4029: lamp-skills' path rule (package.rs
    # `path_ok`) first, then the tar crate's ustar cut, never a corrupt header.
    import io
    import tarfile

    from lampos.push import pack

    def folder(name, path):
        root = tmp_path / name
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / "skill.toml").write_text('version = "0.1.0"\n')
        (root / path).write_text("{}")
        return root

    with pytest.raises(LampError) as raised:
        pack(folder("desk-part", "m" * 101 + ".json"))
    assert "at most 4 parts" in raised.value.why
    with pytest.raises(LampError) as raised:
        pack(folder("desk-deep", "a/b/c/d/e.json"))
    assert "at most 4 parts" in raised.value.why
    # Cut after its 100-byte folder: the prefix holds the folder, the name the file.
    data = pack(folder("desk-long", "a" * 100 + "/w.json")).data
    names = [member.name for member in tarfile.open(fileobj=io.BytesIO(data))]
    assert "desk-long/" + "a" * 100 + "/w.json" in names
    # The last `/` within 155 bytes leaves a 107-byte name: a GNU entry in the crate.
    with pytest.raises(LampError) as raised:
        pack(folder("desk-over", "a" * 100 + "/" + "b" * 100 + "/c.json"))
    assert "longer than a tar header holds" in raised.value.why


def test_a_turns_prompt_is_summarised_in_the_debug_log_as_a_says_text():
    from lampos import debug

    shown = debug.redact({"id": 1, "op": "turn.start", "prompt": "Build passed."})
    assert shown["prompt"] == debug.redact({"text": "Build passed."})["text"]
    assert debug.redact({"re": 2, "ok": True, "turn": "ended", "started": 1}) == {"re": 2, "ok": True, "turn": "ended", "started": 1}
    assert debug.redact({"re": 3, "ok": True, "mute": "held"}) == {"re": 3, "ok": True, "mute": "held"}


def test_the_ring_is_lit_pixel_by_pixel_and_in_one_colour_of_ones_own(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert lamp.ring_pixels == 32
                pixels = ["#000000"] * 32
                pixels[0] = (255, 0, 0)
                said = await lamp.ring(pixels, for_ms=3000, brightness=50)
                assert (said["to"], said["pixels"]) == ("ring", 32)
                assert (await lamp.light_rgb((0, 0, 255), for_ms=1000))["to"] == "ring"
                asked = fake.asked("light")
                assert asked[0]["pixels"][0] == "#ff0000" and asked[0]["brightness"] == 50
                assert asked[1] == {"rgb": "#0000ff", "for_ms": 1000}
                for wrong in (["#000000"] * 31, [(256, 0, 0)] * 32):
                    with pytest.raises(LampError) as refused:
                        await lamp.ring(wrong, for_ms=1000)
                    assert refused.value.code == "bad_request"

    run(go())


def test_the_volume_is_set_stepped_muted_and_told_when_the_person_changes_it(tmp_path):
    async def go():
        async with FakeLamp(grants=("speak",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert await lamp.get("volume") == {"volume": {"level": 50, "muted": False}}
                assert await lamp.volume(to=35) == {"level": 35, "muted": False}
                assert await lamp.volume(step="up") == {"level": 55, "muted": False}
                assert await lamp.volume(mute=True) == {"level": 0, "muted": True}
                assert await lamp.volume(mute=False) == {"level": 55, "muted": False}
                for wrong in ({}, {"to": 10, "mute": True}):
                    with pytest.raises(LampError) as refused:
                        await lamp.volume(**wrong)
                    assert refused.value.code == "bad_request"
                heard = asyncio.Queue()
                lamp.on("volume.changed", heard.put)
                while not fake.asked("subscribe"):
                    await asyncio.sleep(0.01)
                # The person says "quieter" to the lamp.
                await fake.set_volume(30)
                event = await heard.get()
                assert (event["level"], event["muted"]) == (30, False)

    run(go())


def test_the_microphone_streams_20_ms_blocks_with_the_microphone_grant_only_and_ends_when_private(tmp_path):
    async def go():
        async with FakeLamp(grants=("light", "microphone")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                blocks, ended = asyncio.Queue(), asyncio.Queue()
                lamp.on("microphone.audio", blocks.put_nowait)
                lamp.on("microphone.ended", ended.put_nowait)
                started = await lamp.microphone_stream()
                assert {k: started[k] for k in ("stream", "sample_rate", "channels", "format", "block_ms", "source")} == {
                    "stream": "on", "sample_rate": 16000, "channels": 1, "format": "s16le", "block_ms": 20, "source": "mic1",
                }
                first = await asyncio.wait_for(blocks.get(), 5)
                assert (first["ev"], first["lost"], first["format"], first["bytes"]) == ("microphone.audio", 0, "s16le", 640)
                assert isinstance(first["data"], bytes) and len(first["data"]) == 640
                # Blocks lost on the way are said in the next one.
                fake.lose_audio(4)
                while (await asyncio.wait_for(blocks.get(), 5))["lost"] != 4:
                    pass
                # Off: no more blocks, and no event.
                assert (await lamp.microphone_stream(False))["stream"] == "off"
                await asyncio.sleep(0.05)
                while not blocks.empty():
                    blocks.get_nowait()
                await asyncio.sleep(0.08)
                assert blocks.empty() and ended.empty()
                # Private: a stream ends at once, and a new one is refused.
                await lamp.microphone_stream(True)
                await fake.set_private()
                assert await asyncio.wait_for(ended.get(), 5) == {"ev": "microphone.ended", "why": "the lamp is private"}
                with pytest.raises(errors.BY_CODE["private"]):
                    await lamp.microphone_stream(True)
                # Someone else in view: the same, with its own why.
                await fake.set_private(False)
                await lamp.microphone_stream(True)
                await fake.set_in_view(2)
                assert await asyncio.wait_for(ended.get(), 5) == {"ev": "microphone.ended", "why": "someone else is here"}
                with pytest.raises(errors.BY_CODE["refused"], match="someone else"):
                    await lamp.microphone_stream(True)
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path / "plain")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]):
                    await lamp.microphone_stream(True)

    run(go())


def test_the_volume_needs_the_speak_grant(tmp_path):
    async def go():
        async with FakeLamp(grants=("body",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                for asking in (lamp.volume(to=10), lamp.get("volume")):
                    with pytest.raises(LampError) as refused:
                        await asking
                    assert refused.value.code == "no_grant"

    run(go())


def test_the_fake_turns_once_toward_a_face_in_view(tmp_path):
    # The next build (row 34): a look at a face is one turn toward the face
    # the body sees, its `done` saying where the head got to.
    async def go():
        async with FakeLamp(grants=schema.grants(), face={"yaw": 12.0, "pitch": -4.0}) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                dones = []
                lamp.on("done", dones.append)
                async with lamp.lease("body", for_ms=5000):
                    assert (await lamp.look("face"))["to"] == "body"
                    for _ in range(50):
                        if dones:
                            break
                        await asyncio.sleep(0.01)
                    assert (dones[0]["how"], dones[0]["yaw"], dones[0]["pitch"]) == ("finished", 12.0, -4.0)

    run(go())


# Every example but the tour (which has its own test), run from sdk/python as
# the README runs it, against a fake lamp that grants everything: its
# arguments, the event it waits for (said once it has subscribed), the ops it exists to send
# (with the fields that say what it asks), and the
# one refusal it may print: `look` at a face is not in this release
# (docs/control.md), so follow.py asks and is told so. A new example needs its
# row, so none is left untried. It is a smoke test: a long-running example is
# stopped once it has sent its ops, so it shows the example starts and asks
# what it is for, not that it ends well (a camera's saved file, say). One that
# saves files runs in the test's own
# folder instead (WRITES_FILES), so nothing is left in the repository.
WRITES_FILES = {"camera.py"}
EXAMPLE_RUNS = {
    "air.py": ([], "air", (("get", {"state": ["air"]}), ("light", {"colour": "orange", "level": 2, "pattern": "breathe"}))),
    "ask_the_person.py": ([], None, (("turn.start", {"prompt": "Shall we go over today's list?"}),)),
    "camera.py": (["1"], None, ("camera.snapshot", ("camera.stream", {"on": True, "fps": 5}))),
    "ci_light.py": (["pass"], None, (("light", {"colour": "green", "level": 3, "pattern": "breathe"}),)),
    # Its three poses, eased as the SDK eases them.
    "curious.py": ([], None, (
        "lease.take",
        ("move", {"frames": poses_to_frames([{"pitch": 3}, {"pitch": 2, "yaw": -3}, {"pitch": 2, "yaw": 3}], hold_ms=400)}),
    )),
    "follow.py": ([], "arrived", ("lease.take", ("look", {"at": "face"}))),
    "follow_hand.py": ([], "hand", ("lease.take", ("look", {"at": "hand"}))),
    "heat_watch.py": ([], "hot", (("light", {"colour": "orange", "level": 2, "pattern": "pulse"}),)),
    # Stuffy air, a short wait (DESK_STUFFY_AFTER_S below), one line said, then the glow.
    "desk_health.py": ([], "stuffy", ("say", ("light", {"colour": "orange", "level": 2, "pattern": "breathe"}))),
    "greet.py": ([], "arrived", (("gesture", {"name": "greeting"}),)),
    "notes.py": ([], None, (("notes.get", {"key": "runs"}), ("notes.set", {"key": "runs", "value": 1}), ("light", {"colour": "warm", "level": 1}))),
    # A long stretch at the desk (SIT_AFTER_S below): one slow tilt, counted in the day's note.
    "posture.py": ([], "arrived", (
        "lease.take",
        ("move", {"frames": poses_to_frames([{"roll": 3, "pitch": 1}, {"roll": -2}], hold_ms=600)}),
        ("notes.set", {"value": 1}),
    )),
    "phrase.py": ([], "phrase", (("light", {"colour": "warm", "level": 2, "pattern": "breathe"}), ("gesture", {"name": "nod"}))),
    "pomodoro.py": ([], None, (("light", {"colour": "warm", "level": 2}),)),
    "push_skill.py": (["../examples/hello-skill"], None, ("skill.push",)),
    # Pixel 0 white, a green pixel walking, the whole ring blue, given back.
    # An arrival is counted in the day's note, quietly: no say, no light.
    "visitors.py": ([], "arrived", (("notes.get", {}), ("notes.set", {"value": 1}))),
    "touch.py": ([], "tap", (("light", {"colour": "warm", "level": 3}),)),
    "ring_walk.py": (["50"], None, (
        ("light", {"pixels": lambda px: isinstance(px, list) and px[0] == "#ffffff" and set(px[1:]) == {"#000000"}}),
        ("light", {"pixels": lambda px: isinstance(px, list) and px.count("#00ff00") == 1}),
        ("light", {"rgb": "#0000ff", "brightness": 50}),
        "stop",
    )),
}


def _sent(fake, op) -> bool:
    """An op an example must send: its name, or (name, fields), each field the
    value the lamp must have been sent or a check of it. examples.test.js's `sent` too."""
    name, fields = (op, {}) if isinstance(op, str) else op
    return any(
        all(want(asked.get(key)) if callable(want) else asked.get(key) == want for key, want in fields.items())
        for asked in fake.asked(name)
    )


def test_every_example_runs_against_a_fake_lamp_and_sends_what_it_is_for(tmp_path):
    """A refused call an example only prints (`not now: …`) or a handler's
    error would pass a compile check; here each example must reach its ops."""
    import os
    import signal
    import sys

    from lampos.testing import hand_track

    examples = Path(__file__).resolve().parents[1] / "examples"
    # ros_latency.py is the ROS interface's and has its own test (tests/ros).
    assert {path.name for path in examples.glob("*.py")} - {"tour.py", "ros_latency.py"} == set(EXAMPLE_RUNS)
    nudges = {
        "air": lambda fake: fake.set_air(pm2_5=41.0, co2_ppm=1350, feel="stuffy"),
        "stuffy": lambda fake: fake.set_air(co2_ppm=1500, feel="stuffy"),
        "arrived": lambda fake: fake.emit("person.arrived", count=1, near=0.3),
        # Paced as a lamp says them, as the JS test does: all at once, the
        # track's last `seen: false` can land before the example waits for a
        # hand, and it waits on for one (Python 3.10 CI on #5864).
        "hand": lambda fake: fake.emit_hand_track(hand_track("wave", seconds=1.0), realtime=True),
        "hot": lambda fake: fake.emit("body.state", joints={"yaw": {"deg": 0.0, "temp_c": 41}, "elbow": {"deg": 30.0, "temp_c": 66}}, lamp={"light": "off", "talking": False, "private": False}),
        "phrase": lambda fake: fake.emit("phrase.heard", phrase="good night lamp"),
        "tap": lambda fake: fake.emit("touch", kind="tap"),
    }

    async def one(name, home):
        args, nudge, ops, *refusal = EXAMPLE_RUNS[name]
        async with FakeLamp(grants=tuple(schema.grants())) as fake:
            await Lamp.pair(fake.code, fake.host, pin=fake.pin, port=fake.port, keyring=Keyring(home))
            ran = await asyncio.create_subprocess_exec(
                sys.executable, str(examples / name), *args, cwd=home if name in WRITES_FILES else examples.parent,
                env={**_example_env(), "LAMPOS_HOME": str(home), "PYTHONUNBUFFERED": "1", "DESK_STUFFY_AFTER_S": "1", "SIT_AFTER_S": "1"},
                stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT,
            )
            said = asyncio.ensure_future(ran.communicate())
            try:
                deadline = asyncio.get_running_loop().time() + 15
                if nudge:
                    while not fake.asked("subscribe") and not said.done():
                        assert asyncio.get_running_loop().time() < deadline, name
                        await asyncio.sleep(0.01)
                    await nudges[nudge](fake)
                while not all(_sent(fake, op) for op in ops) and not said.done():
                    if asyncio.get_running_loop().time() > deadline:
                        break
                    await asyncio.sleep(0.02)
                # A moment for what it prints after its last op, then it is stopped.
                if not said.done():
                    await asyncio.sleep(0.5)
            finally:
                # Stopped however this ends, so a failed check leaves no example
                # running (Reviewer-two's P3 on #5834).
                if ran.returncode is None:
                    ran.send_signal(signal.SIGTERM)
            out = (await said)[0].decode()
            assert "Traceback" not in out, (name, out)
            assert ("not now" not in out) if not refusal else (refusal[0] in out), (name, out)
            assert ran.returncode in (0, -signal.SIGTERM), (name, ran.returncode, out)
            for op in ops:
                assert _sent(fake, op), (name, op, out)

    async def go():
        await asyncio.gather(*(one(name, tmp_path / name) for name in sorted(EXAMPLE_RUNS)))

    run(go())


# The same poses give the same frames in both SDKs: this digest is
# client.test.js's too.
POSES_CASES = '[[[{"pitch":10},{"pitch":-5,"yaw":8}],400],[[{"yaw":1}],0],[[{"shoulder":20,"elbow":-12.5},{"roll":-2.25,"pitch":3}],250],[[{"roll":0.5},{"roll":0.5},{"roll":0.5}],0]]'
POSES_DIGEST = "e35bf686207b90cb4ba49373a765e63f0beeaade9e4b63165e8c09e0ae5ae765"


def test_poses_make_the_same_frames_as_the_js_sdk():
    from lampos import poses_to_frames

    made = [poses_to_frames(poses, hold_ms=hold_ms) for poses, hold_ms in json.loads(POSES_CASES)]
    assert hashlib.sha256(json.dumps(made, separators=(",", ":")).encode()).hexdigest() == POSES_DIGEST


def test_the_pose_degrees_are_lamp_controls_own():
    """A degree's counts and each joint's sign, read against lamp-body's
    lease.rs and lamp-control's body_info.rs, so a change there fails here."""
    from lampos.moves import _POSE_SIGN, COUNTS_PER_DEGREE, POSE_JOINTS

    crates = Path(__file__).resolve().parents[3] / "crates"
    lease, info = crates / "body" / "src" / "lease.rs", crates / "control" / "src" / "body_info.rs"
    if not lease.exists() or not info.exists():
        pytest.skip("the Rust crates are not beside this copy")
    assert "pub const COUNTS_PER_DEGREE: f32 = 4_096.0 / 360.0;" in lease.read_text()
    assert COUNTS_PER_DEGREE == 4_096 / 360
    grows = dict(re.findall(r'\("[a-z_]+", "([a-z]+)", (true|false)\)', info.read_text()))
    assert {name: (1 if grows[name] == "true" else -1) for name in POSE_JOINTS} == dict(zip(POSE_JOINTS, _POSE_SIGN))


def test_a_microphone_block_is_its_header_and_the_samples_as_data():
    from lampos.client import binary_frame
    from lampos.testing import tone_block

    samples = tone_block(7)
    header = json.dumps({"ev": "microphone.audio", "sequence": 7, "lost": 2, "sample_rate": 16000, "channels": 1,
                         "format": "s16le", "bytes": len(samples)}).encode()
    block = binary_frame(len(header).to_bytes(4, "big") + header + samples)
    assert (block["ev"], block["sequence"], block["lost"]) == ("microphone.audio", 7, 2)
    assert block["data"] == samples and len(samples) == 640


def test_fake_connect_gives_a_connected_lamp_with_its_own_keyring_and_cleans_up(tmp_path, monkeypatch):
    monkeypatch.setenv("LAMPOS_HOME", str(tmp_path / "home"))  # a test must not touch the developer's own

    async def scenario():
        async with FakeLamp() as fake:
            lamp = await fake.connect()
            third = await fake.connect()
            other = await fake.connect(name="second computer")
            names = [client["name"] for client in fake.clients.values()]
            assert names == ["test app 1", "test app 2", "second computer"], names
            await third.close()
            reply = await lamp.say("hello")
            assert fake.asked("say") == [{"text": "hello"}]
            assert reply["ok"] and other is not lamp
            await other.close()  # the test closed one itself: the fake's exit must not trip on it
            folders = list(fake._folders)
            assert len(folders) == 3 and all(Path(folder).is_dir() for folder in folders)
        return lamp, folders

    lamp, folders = run(scenario())
    assert not any(Path(folder).exists() for folder in folders)  # their keyrings are gone
    assert not (tmp_path / "home").exists()  # LAMPOS_HOME was never written
    with pytest.raises(LampError):
        run(lamp.say("after the fake is gone"))


def test_a_fake_lamp_with_grants_all_takes_every_grant_the_protocol_names_and_the_default_stays_narrow():
    async def scenario():
        async with FakeLamp() as narrow:
            lamp = await narrow.connect()
            with pytest.raises(errors.NoGrantError):
                await lamp.on("phrase.heard", lambda event: None, phrases=["good night lamp"])
        async with FakeLamp(grants="all") as wide:
            lamp = await wide.connect()
            await lamp.on("phrase.heard", lambda event: None, phrases=["good night lamp"])
            return wide.grants

    assert run(scenario()) == list(schema.grants())
    for slip in ("hear", "All", ""):
        with pytest.raises(ValueError):
            FakeLamp(grants=slip)


def test_a_missing_camera_grant_says_the_app_does_not_grant_it_and_another_keeps_its_short_words(tmp_path):
    async def go():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path / "light")
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.BY_CODE["no_grant"]) as camera:
                    await lamp.camera_snapshot()
                assert camera.value.why == "not granted: camera (only the owner can add it: with a new pairing code that names it, or by changing the grants of this computer)"
                with pytest.raises(errors.BY_CODE["no_grant"]) as say:
                    await lamp.say("x")
                assert say.value.why == "not granted: speak"

    run(go())


def test_the_fake_holds_a_move_to_the_caps_every_shipped_lamp_has_unless_told_it_has_app_reach(tmp_path):
    """A program that passes its fake test with a sway the shipped lamps refuse
    would fail on the lamp: the default fake takes a yaw of 250 counts at most."""
    ramp = [0, 150, 300, 450, 600, 681]
    sway = [[0, 0, n, 0, 0] for n in ramp + ramp[::-1]]

    async def go(app_reach):
        async with FakeLamp(app_reach=app_reach) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                async with lamp.lease("body", for_ms=5000):
                    if app_reach:
                        await lamp.move(sway, 200)
                        return None
                    with pytest.raises(errors.BY_CODE["bad_request"]) as raised:
                        await lamp.move(sway, 200)
                    return raised.value.why

    why = run(go(False))
    assert why is not None and "joint 2 300 counts, farther than 250, this lamp's yaw reach (--reach)" in why
    assert run(go(True)) is None


def test_a_close_the_lamp_explains_is_logged_once_with_its_reason(tmp_path, caplog):
    async def go():
        async with FakeLamp() as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with caplog.at_level("WARNING", logger="lampos"):
                    await fake.restart()
                    await asyncio.wait_for(lamp.wait_closed(), timeout=5)
                assert lamp.close_reason == "the lamp restarts"

    run(go())
    lines = [r.getMessage() for r in caplog.records if r.name == "lampos"]
    assert lines == ["the lamp closed the connection: the lamp restarts"]


def test_a_skills_run_connects_on_the_control_socket_with_its_token(monkeypatch):
    """`Lamp.local(token)`: the token's grants and no more, the run it is for, refused without a good token, the
    environment's token and socket when none are given, and its connection closed when the run ends."""

    async def go():
        async with FakeLamp(local=True, grants=("body", "light")) as fake:
            token = fake.mint_token(["light"], run="r1", skill="water")
            async with await Lamp.local(token, path=fake.local_path) as lamp:
                assert (lamp.grants, lamp.run, lamp.skill) == (["light"], "r1", "water")
                assert (await lamp.light("warm", 3, 1000))["to"] == "ring"
                with pytest.raises(errors.BY_CODE["no_grant"], match="not granted: body"):
                    await lamp.gesture("nod")
                await fake.end_run("r1")
                await asyncio.wait_for(lamp.wait_closed(), timeout=5)
                assert lamp.close_reason == "the run ended"
            for bad in ("A" * 43, token):
                with pytest.raises(errors.BY_CODE["no_grant"], match="no token for this run"):
                    await Lamp.local(bad, path=fake.local_path)
            monkeypatch.delenv("LAMP_CONTROL_TOKEN", raising=False)
            with pytest.raises(errors.BY_CODE["no_grant"], match="LAMP_CONTROL_TOKEN"):
                await Lamp.local(path=fake.local_path)
            second = fake.mint_token(["body"], run="r2")
            monkeypatch.setenv("LAMP_CONTROL_TOKEN", second)
            monkeypatch.setenv("LAMP_CONTROL_SOCKET", fake.local_path)
            async with await Lamp.local() as lamp:
                assert (lamp.grants, lamp.run) == (["body"], "r2")
            # A second mint for one run replaces the first.
            third = fake.mint_token(["light"], run="r2")
            with pytest.raises(errors.BY_CODE["no_grant"]):
                await Lamp.local(second, path=fake.local_path)
            async with await Lamp.local(third, path=fake.local_path) as lamp:
                assert lamp.grants == ["light"]

    run(go())


def test_the_control_socket_is_not_for_pairing(tmp_path):
    async def go():
        async with FakeLamp(local=True) as fake:
            from websockets.asyncio.client import unix_connect

            ws = await unix_connect(fake.local_path, uri="ws://localhost/v1")
            await ws.recv()
            await ws.send(json.dumps({"id": 1, "op": "pair", "name": "x", "key": "A" * 43 + "=", "proof": "A" * 43 + "="}))
            reply = json.loads(await ws.recv())
            assert (reply["error"]["code"], reply["error"]["why"]) == ("bad_request", "this socket is not for pairing: it is a skill run's"), reply
            await ws.close()

    run(go())


def test_the_control_socket_refuses_a_real_clients_id_or_signature_beside_a_token(tmp_path):
    """As lamp-control: a hello here is client c_0, the zero signature and the token; any other id or signature is
    `bad_request`, not a token refusal."""

    async def go():
        async with FakeLamp(local=True) as fake:
            from websockets.asyncio.client import unix_connect

            token = fake.mint_token(["light"])
            zero = base64.b64encode(bytes(64)).decode()
            for client, sig in (("c_1", zero), ("c_0", base64.b64encode(b"\x01" * 64).decode())):
                ws = await unix_connect(fake.local_path, uri="ws://localhost/v1")
                await ws.recv()
                await ws.send(json.dumps({"id": 1, "op": "hello", "client": client, "sig": sig, "token": token}))
                reply = json.loads(await ws.recv())
                assert reply["error"]["code"] == "bad_request", reply
                assert reply["error"]["why"] == "on this socket hello is client c_0, a zero sig and the token", reply
                await ws.close()

    run(go())


def test_a_token_is_never_logged_by_the_debug_trace(monkeypatch, capsys):
    from lampos import debug

    monkeypatch.setattr(debug, "on", lambda: True)
    debug.frame("->", {"id": 0, "op": "hello", "client": "c_0", "sig": "x", "token": "SECRETTOKEN" + "A" * 32})
    seen = capsys.readouterr().err
    assert "SECRETTOKEN" not in seen, seen


def test_a_token_on_the_tls_door_is_refused_as_the_lamp_does():
    async def go():
        async with FakeLamp(local=True) as fake:
            token = fake.mint_token(["light"], run="r1")
            from lampos.client import _open
            from lampos.keys import b64

            ws = await _open(fake.host, fake.port, fake.pin)
            await ws.recv()
            await ws.send(json.dumps({"id": 1, "op": "hello", "client": "c_0", "sig": b64(bytes(64)), "token": token}))
            reply = json.loads(await ws.recv())
            assert (reply["error"]["code"], reply["error"]["why"]) == ("bad_request", "token: only on a skill run's socket"), reply
            await ws.close()

    run(go())


def test_a_newcomers_first_guesses_work_speak_is_say_light_has_defaults_and_ring_takes_one_colour(tmp_path):
    async def go():
        async with FakeLamp(grants=("light", "speak")) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                assert (await lamp.speak("hi"))["to"] == "voice"
                await lamp.light("warm")
                await lamp.ring("#ff0000")
                await lamp.ring((0, 0, 255), for_ms=1_000)
                await lamp.ring("red", for_ms=2_000)
                named, whole, tuple_, red = fake.asked("light")
                assert (red["colour"], red["level"], red["for_ms"]) == ("red", 3, 2_000)
                assert (named["colour"], named["level"], named["for_ms"]) == ("warm", 3, 5_000)
                assert (whole["rgb"], whole["for_ms"]) == ("#ff0000", 5_000)
                assert (tuple_["rgb"], tuple_["for_ms"]) == ("#0000ff", 1_000)
                assert fake.asked("say")[0]["text"] == "hi"
                # Pixels still need one per pixel of the ring.
                with pytest.raises(LampError):
                    await lamp.ring(["#000000"] * 31)

    run(go())


def test_ros_needs_the_bus_grant_the_layer_on_and_answers_the_protocol_and_caps(tmp_path):
    async def session():
        async with FakeLamp(grants=("light",), ros=True) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.NoGrantError) as raised:
                    await lamp.ros()
                assert "bus" in str(raised.value)
        async with FakeLamp(grants=("bus", "look"), ros=True) as fake:
            ring = await paired(fake, tmp_path / "second")
            async with await Lamp.connect(keyring=ring) as lamp:
                answer = await lamp.ros()
                assert answer["protocol"] == "foxglove.websocket.v1"
                assert answer["grants"] == ["bus", "look"]
                assert answer["caps"]["connections"] == 16
            # After the ok the connection speaks only Foxglove frames (docs/ros-door.md): a refusal is on a fresh one.
            fake.refuse_next("ros", "rate", "this computer already holds 4 ros connections", retry_ms=1000)
            async with await Lamp.connect(keyring=ring) as again:
                with pytest.raises(errors.RateError):
                    await again.ros()

    asyncio.run(session())


def test_think_fast_needs_the_agent_grant_and_answers_the_models_text(tmp_path):
    async def session():
        async with FakeLamp(grants=("light",)) as fake:
            ring = await paired(fake, tmp_path)
            async with await Lamp.connect(keyring=ring) as lamp:
                with pytest.raises(errors.NoGrantError):
                    await lamp.think_fast("What is one and one?")
        async with FakeLamp(grants=("agent",)) as fake:
            ring = await paired(fake, tmp_path / "second")
            async with await Lamp.connect(keyring=ring) as lamp:
                assert await lamp.think_fast("What is one and one?", system="Be brief.") == "fake model: What is one and one?"
                with pytest.raises(errors.BadRequestError):
                    await lamp.think_fast("   ")
                fake.refuse_next("think.fast", "off", "Thinking fast is off on this lamp.")
                with pytest.raises(errors.OffError):
                    await lamp.think_fast("anything")

    asyncio.run(session())
