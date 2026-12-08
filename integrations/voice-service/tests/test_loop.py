"""The whole loop in one process with stand-ins: scripted model, tone TTS, a fake STT, dict memory, fixed Smart Turn.
Run: python -m unittest discover -s tests (from integrations/voice-service)."""
import asyncio
import json
import time
import unittest

import aiohttp
import numpy as np
from aiohttp.test_utils import TestServer

from voice_service import config, languages
from voice_service.clauses import ClauseSplitter
from voice_service.endpoint import FixedTurn
from voice_service.llm import ScriptedChat
from voice_service.memory import DictStore
from voice_service.protocol import FRAME_BYTES, unpack_audio
from voice_service.server import Server
from voice_service.stt import NoSTT
from voice_service.tts import ToneTTS

TOOLS = [
    {"type": "function", "function": {"name": "set_timer", "parameters": {"type": "object", "properties": {}}}},
    {"type": "function", "x-wait_result": True, "timeout_s": 1,
     "function": {"name": "read_camera", "parameters": {"type": "object", "properties": {}}}},
]


class FakeSTT(NoSTT):
    """Says `text` once audio arrives; answers Finalize at once."""
    text = "what is my cat called"

    def __init__(self, *a, **kw):
        super().__init__()
        self.on_update = a[-1] if a else None

    async def audio(self, pcm):
        if np.abs(np.frombuffer(pcm, dtype=np.int16)).max() > 1000 and not self.tr.finals:
            self.tr.finals.append(self.text)
            if self.on_update:
                self.on_update(self.tr, True, False)


def make(script):
    import tempfile
    cfg = config.Config(metrics_path="", data_dir=tempfile.mkdtemp())
    cfg.memory.kind = "dict"
    cfg.behaviour.vad = "energy"   # the tone in these tests is not speech to Silero
    mem = DictStore()
    srv = Server(cfg, llm=ScriptedChat(script), tts=ToneTTS(), memory=mem, smart_turn=FixedTurn(0.9),
                 stt_cls=FakeSTT)
    return srv, mem


async def collect(ws, until="reply.end", n=1, on=None, timeout=5):
    out, audio = [], 0
    end = time.monotonic() + timeout
    while True:
        m = await ws.receive(timeout=max(0.01, end - time.monotonic()))
        if m.type == aiohttp.WSMsgType.BINARY:
            audio += len(unpack_audio(m.data)[2])
            continue
        j = json.loads(m.data)
        out.append(j)
        if on:
            await on(j)
        if j["type"] == until:
            n -= 1
            if n == 0:
                return out, audio


START = {"type": "session.start", "client_id": "test", "system_prompt": "You are a lamp.", "tools": TOOLS,
         "language": "en"}


class LoopTest(unittest.IsolatedAsyncioTestCase):
    async def run_with(self, script, body):
        srv, mem = make(script)
        await mem.add("test", "My cat is called Miso.")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http:
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    ready = json.loads((await ws.receive(timeout=5)).data)
                    self.assertEqual(ready["type"], "session.ready")
                    await body(ws, srv)
        finally:
            await ts.close()
        return srv

    async def test_text_turn_speaks_and_uses_memory(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what is my cat called"}))
            out, audio = await collect(ws)
            kinds = [m["type"] for m in out]
            self.assertIn("reply.start", kinds)
            self.assertGreater(audio, 0)
            self.assertEqual(out[-1]["reason"], "done")
            self.assertIn("first_audio_sent", out[-1]["marks"])
            # No per-turn prefetch: long-term memory only through memory_search.
            self.assertNotIn("Miso", srv.llm.calls[0][-1]["content"])
        await self.run_with(["Your cat is called Miso."], body)

    async def test_never_silent_after_the_last_tool_round(self):
        search = [{"name": "memory_search", "arguments": {"query": "x"}}]
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what did I say about the trip"}))
            out, audio = await collect(ws)
            end = out[-1]
            self.assertEqual(end["reason"], "done")
            self.assertGreater(audio, 0)                                   # it spoke
            self.assertTrue(any(m["type"] == "reply.text" for m in out))
            self.assertEqual(srv.llm.choices[-1], "none")                  # the last round could not call tools
        srv = await self.run_with([search, search, search, search, "I could not find that, sorry."], body)

    async def test_fixed_line_when_the_answer_round_is_empty_too(self):
        search = [{"name": "memory_search", "arguments": {"query": "x"}}]
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what did I say about the trip"}))
            out, audio = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertIn("couldn't find", texts)
            self.assertGreater(audio, 0)
        await self.run_with([search, search, search, search, ""], body)

    async def test_tool_markup_as_text_is_never_spoken(self):
        search = [{"name": "memory_search", "arguments": {"query": "x"}}]
        leak = "<tool_call>\n<function=memory_search>\n<parameter=query>\nRachel critic\n</parameter>\n</function>\n</tool_call>"
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what did Rachel see"}))
            out, audio = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("<", texts)
            self.assertNotIn("function", texts)
            self.assertIn("couldn't find", texts)
            self.assertGreater(audio, 0)
        await self.run_with([search, search, search, search, leak], body)

    async def test_words_before_tool_markup_are_kept(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "hello"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertIn("Let me think.", texts)
            self.assertNotIn("<", texts)
        await self.run_with(["Let me think. <tool_call> <function=get_time> </tool_call>"], body)

    async def test_a_later_round_does_not_repeat_what_was_said(self):
        greet = "Good morning. You have a meeting at ten today."
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "morning! anything today?"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertEqual(texts.count("meeting at ten"), 1)
            self.assertIn("Also text Rachel.", texts)
        await self.run_with([{"say": greet, "calls": [{"name": "memory_search", "arguments": {"query": "today"}}]},
                             greet + " Also text Rachel."], body)

    async def test_python_style_call_and_bare_tool_name_are_not_spoken(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "yes please"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("(", texts)
            self.assertNotIn("set_timer", texts)
        await self.run_with(['set_timer(seconds=600, label="Boiled noodles")'], body)
        async def body2(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("set_timer", texts)
            self.assertIn("Timer set for ten minutes.", texts)
        await self.run_with(["set_timer Timer set for ten minutes."], body2)

    async def test_a_timer_claim_without_the_tool_sets_the_timer(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
            out, _ = await collect(ws)
            calls = [m for m in out if m["type"] == "tool.call"]
            self.assertEqual([c["name"] for c in calls], ["set_timer"])
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertIn("Timer set", texts)
            self.assertEqual(srv.llm.choices[-1], {"type": "function", "function": {"name": "set_timer"}})
        await self.run_with(["Timer set for ten minutes.", [{"name": "set_timer", "arguments": {"seconds": 600}}]],
                            body)

    async def test_reasoning_written_as_words_is_not_spoken(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("user", texts.lower())
            self.assertIn("Done.", texts)
        await self.run_with([{"say": 'The user said "ok" - they are confirming. I should set the timer and confirm.',
                              "calls": [{"name": "set_timer", "arguments": {"seconds": 600}}]}, "Done."], body)

    async def test_third_person_reasoning_before_a_vietnamese_reply_is_not_spoken(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
            out, _ = await collect(ws)
            texts = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("confirming", texts)
            self.assertIn("Xong rồi.", texts)
        await self.run_with([{"say": "So they're confirming they want the timer.",
                              "calls": [{"name": "set_timer", "arguments": {"seconds": 600}}]}, "Xong rồi."], body)

    async def test_an_offer_is_not_a_claim(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "noodles take ten minutes"}))
            out, _ = await collect(ws)
            self.assertFalse([m for m in out if m["type"] == "tool.call"])
            self.assertEqual(len(srv.llm.calls), 1)
        await self.run_with(["Want me to set a ten minute timer?"], body)

    async def test_fire_and_forget_tool_is_acked(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "set a timer"}))
            out, _ = await collect(ws)
            call = [m for m in out if m["type"] == "tool.call"][0]
            self.assertEqual(call["name"], "set_timer")
            tool_msg = [m for m in srv.llm.calls[1] if m["role"] == "tool"][0]
            self.assertEqual(json.loads(tool_msg["content"]), {"status": "sent"})
        await self.run_with([[{"name": "set_timer"}], "Timer set."], body)

    async def test_wait_tool_image_is_attached_then_dropped(self):
        async def on(j):
            if j["type"] == "tool.call":
                await self.ws.send_str(json.dumps({"type": "tool.result", "call_id": j["call_id"], "ok": True,
                                                   "result": {"image": "data:image/jpeg;base64,AAAA"}}))

        async def body(ws, srv):
            self.ws = ws
            await ws.send_str(json.dumps({"type": "input.text", "text": "what do you see"}))
            await collect(ws, on=on)
            second = srv.llm.calls[1]
            tool_msg = [m for m in second if m["role"] == "tool"][0]
            self.assertEqual(json.loads(tool_msg["content"])["image"], "attached")
            self.assertEqual(second[-1]["content"][1]["image_url"]["url"], "data:image/jpeg;base64,AAAA")
            await ws.send_str(json.dumps({"type": "input.text", "text": "thanks"}))
            await collect(ws)
            hist = json.dumps(srv.llm.calls[2])
            self.assertNotIn("base64", hist)  # the frame left the history after its turn
        await self.run_with([[{"name": "read_camera"}], "I see a desk.", "You're welcome."], body)

    async def test_wait_tool_timeout(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what do you see"}))
            await collect(ws)
            tool_msg = [m for m in srv.llm.calls[1] if m["role"] == "tool"][0]
            self.assertEqual(json.loads(tool_msg["content"]),
                             {"error": "That part of me is not running right now, so I could not do it."})
        await self.run_with([[{"name": "read_camera"}], "I can't see right now."], body)

    async def test_audio_turn_end_of_speech(self):
        async def body(ws, srv):
            tone = (np.sin(np.arange(FRAME_BYTES // 2) / 3) * 8000).astype("<i2").tobytes()
            quiet = bytes(FRAME_BYTES)
            t0 = None
            for _ in range(25):
                await ws.send_bytes(quiet)
                await asyncio.sleep(0.02)
            for _ in range(50):
                await ws.send_bytes(tone)
                await asyncio.sleep(0.02)
            t0 = time.monotonic()

            async def silence():
                while True:
                    await ws.send_bytes(quiet)
                    await asyncio.sleep(0.02)
            feeder = asyncio.create_task(silence())
            try:
                out, audio = await collect(ws)
            finally:
                feeder.cancel()
            first = time.monotonic() - t0
            end = out[-1]
            self.assertEqual(end["reason"], "done")
            self.assertGreater(audio, 0)
            # p=0.9, 1 s of speech: the lamp commits at 400 ms of silence; nothing plays before it.
            self.assertGreaterEqual(end["marks"]["commit"], 380)
            self.assertGreaterEqual(end["marks"]["first_audio_sent"], end["marks"]["commit"])
            self.assertIn("turn.end", [m["type"] for m in out])
            self.assertLess(first, 2.0)
        await self.run_with(["Your cat is called Miso."], body)

    async def test_session_end_runs_remember(self):
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "my sister is Hana"}))
            await collect(ws)
            await ws.send_str(json.dumps({"type": "session.end", "reason": "done"}))
            m = json.loads((await ws.receive(timeout=5)).data)
            self.assertEqual(m, {"type": "session.ended", "remember": "queued"})
            for _ in range(50):
                if any("Hana" in r for r in srv.memory.rows.get("test", [])):
                    break
                await asyncio.sleep(0.02)
            self.assertTrue(any("Hana" in r for r in srv.memory.rows["test"]))
        await self.run_with(["Nice.", [{"name": "remember", "arguments": {"fact": "My sister is Hana."}}],
                             [{"name": "done"}]], body)


class BargeOffTest(unittest.IsolatedAsyncioTestCase):
    """barge_final_words off (the default, the earlier rules): yield, then commit or resume."""
    LONG = " ".join(["You asked me to set a ten minute timer, and it is running now."] * 4)

    async def over_reply(self, heard: str, speech_ms: int):
        class STT(FakeSTT):
            text = heard
        srv, mem = make([self.LONG, "Okay."])
        srv.stt_cls = STT
        ts = TestServer(srv.app())
        await ts.start_server()
        tone = (np.sin(np.arange(FRAME_BYTES // 2) / 3) * 8000).astype("<i2").tobytes()
        quiet = bytes(FRAME_BYTES)
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "set a ten minute timer"}))
                msgs = []

                async def feed():
                    for _ in range(25):                       # the reply plays for 0.5 s
                        await ws.send_bytes(quiet)
                        await asyncio.sleep(0.02)
                    for _ in range(speech_ms // 20):          # then speech-like sound over it
                        await ws.send_bytes(tone)
                        await asyncio.sleep(0.02)
                    while True:
                        await ws.send_bytes(quiet)
                        await asyncio.sleep(0.02)
                feeder = asyncio.create_task(feed())
                try:
                    end = time.monotonic() + 0.5 + speech_ms / 1000 + 2.5
                    while time.monotonic() < end:
                        try:
                            m = await ws.receive(timeout=max(0.01, end - time.monotonic()))
                        except (asyncio.TimeoutError, TimeoutError):
                            break
                        if m.type == aiohttp.WSMsgType.TEXT:
                            msgs.append(json.loads(m.data))
                finally:
                    feeder.cancel()
                s = next(iter(srv.sessions.values()), None) if hasattr(srv, "sessions") else None
                return msgs, srv, s
        finally:
            await ts.close()

    async def test_noise_with_empty_transcript_pauses_then_resumes(self):
        msgs, srv, s = await self.over_reply("", 600)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.pause", types)
        self.assertIn("reply.resume", types)
        self.assertNotIn("reply.cancel", types)
        self.assertNotIn("turn.end", types)                    # no user turn opened
        self.assertEqual(types.count("reply.pause"), 1)
        self.assertLess(types.index("reply.pause"), types.index("reply.resume"))

    async def test_backchannel_resumes(self):
        msgs, _, _ = await self.over_reply("yeah okay", 700)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.resume", types)
        self.assertNotIn("reply.cancel", types)
        self.assertNotIn("turn.end", types)

    async def test_long_sound_resumes_at_the_cap(self):
        msgs, _, _ = await self.over_reply("", 1400)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.resume", types)
        self.assertNotIn("turn.end", types)

    async def test_real_cut_in_commits(self):
        msgs, _, _ = await self.over_reply("tell me about dogs instead", 900)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.cancel", types)
        self.assertNotIn("reply.resume", types)
        cancel = [m for m in msgs if m["type"] == "reply.cancel"][0]
        self.assertEqual(cancel["barge_in"], "speech")
        self.assertLessEqual(cancel["cut_in_ms"], 650)
        self.assertIn("turn.end", types)

    async def test_stop_word_commits_at_once(self):
        msgs, _, _ = await self.over_reply("wait", 400)
        cancel = [m for m in msgs if m["type"] == "reply.cancel"][0]
        self.assertEqual(cancel["barge_in"], "stop_word")
        self.assertLessEqual(cancel["cut_in_ms"], 200)


class BargeTest(unittest.IsolatedAsyncioTestCase):
    """Speech over the reply: yield (pause), then commit the cut-in or resume from the played point."""
    LONG = " ".join(["You asked me to set a ten minute timer, and it is running now."] * 4)

    async def over_reply(self, heard: str, speech_ms: int):
        class STT(FakeSTT):
            text = heard
        srv, mem = make([self.LONG, "Okay."])
        srv.cfg.behaviour.barge_final_words = True
        srv.stt_cls = STT
        ts = TestServer(srv.app())
        await ts.start_server()
        tone = (np.sin(np.arange(FRAME_BYTES // 2) / 3) * 8000).astype("<i2").tobytes()
        quiet = bytes(FRAME_BYTES)
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "set a ten minute timer"}))
                msgs = []

                async def feed():
                    for _ in range(25):                       # the reply plays for 0.5 s
                        await ws.send_bytes(quiet)
                        await asyncio.sleep(0.02)
                    for _ in range(speech_ms // 20):          # then speech-like sound over it
                        await ws.send_bytes(tone)
                        await asyncio.sleep(0.02)
                    while True:
                        await ws.send_bytes(quiet)
                        await asyncio.sleep(0.02)
                feeder = asyncio.create_task(feed())
                try:
                    end = time.monotonic() + 0.5 + speech_ms / 1000 + 2.5
                    while time.monotonic() < end:
                        try:
                            m = await ws.receive(timeout=max(0.01, end - time.monotonic()))
                        except (asyncio.TimeoutError, TimeoutError):
                            break
                        if m.type == aiohttp.WSMsgType.TEXT:
                            msgs.append(json.loads(m.data))
                finally:
                    feeder.cancel()
                s = next(iter(srv.sessions.values()), None) if hasattr(srv, "sessions") else None
                return msgs, srv, s
        finally:
            await ts.close()

    async def test_noise_with_empty_transcript_pauses_then_resumes(self):
        msgs, srv, s = await self.over_reply("", 600)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.pause", types)
        self.assertIn("reply.resume", types)
        self.assertNotIn("reply.cancel", types)
        self.assertNotIn("turn.end", types)                    # no user turn opened
        self.assertEqual(types.count("reply.pause"), 1)
        self.assertLess(types.index("reply.pause"), types.index("reply.resume"))

    async def test_backchannel_resumes(self):
        msgs, _, _ = await self.over_reply("yeah okay", 700)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.resume", types)
        self.assertNotIn("reply.cancel", types)
        self.assertNotIn("turn.end", types)

    async def test_long_sound_never_resumes_while_it_lasts(self):
        msgs, _, _ = await self.over_reply("", 1400)
        types = [m["type"] for m in msgs]
        self.assertEqual(types.count("reply.pause"), 1)          # one pause for the whole sound
        self.assertIn("reply.resume", types)
        self.assertNotIn("turn.end", types)

    async def test_one_real_word_commits(self):
        msgs, _, _ = await self.over_reply("dogs", 300)
        cancel = [m for m in msgs if m["type"] == "reply.cancel"]
        self.assertEqual(cancel[0]["barge_in"], "speech")
        self.assertIn("turn.end", [m["type"] for m in msgs])  # the word is a turn of its own

    async def test_a_click_read_as_one_word_does_not_commit(self):
        msgs, _, _ = await self.over_reply("dogs", 100)            # under the 250 ms floor
        types = [m["type"] for m in msgs]
        self.assertNotIn("reply.cancel", types)
        self.assertIn("reply.resume", types)

    async def test_one_echoed_word_of_the_reply_does_not_commit(self):
        msgs, _, _ = await self.over_reply("timer", 400)          # a word of the reply itself, heard back
        types = [m["type"] for m in msgs]
        self.assertNotIn("reply.cancel", types)
        self.assertIn("reply.resume", types)

    async def test_real_cut_in_commits(self):
        msgs, _, _ = await self.over_reply("tell me about dogs instead", 900)
        types = [m["type"] for m in msgs]
        self.assertIn("reply.cancel", types)
        self.assertNotIn("reply.resume", types)
        cancel = [m for m in msgs if m["type"] == "reply.cancel"][0]
        self.assertEqual(cancel["barge_in"], "speech")
        self.assertLessEqual(cancel["cut_in_ms"], 400)
        self.assertIn("turn.end", types)

    async def test_stop_word_commits_at_once(self):
        msgs, _, _ = await self.over_reply("wait", 400)
        cancel = [m for m in msgs if m["type"] == "reply.cancel"][0]
        self.assertEqual(cancel["barge_in"], "stop_word")
        self.assertLessEqual(cancel["cut_in_ms"], 350)

    async def test_the_turn_after_a_cut_drops_the_lamps_own_words(self):
        msgs, srv, _ = await self.over_reply("set a ten minute timer wait and your name is Rachel", 400)
        self.assertTrue([m for m in msgs if m["type"] == "reply.cancel"])
        ends = [m["text"] for m in msgs if m["type"] == "turn.end"]
        self.assertTrue(ends)
        self.assertTrue(ends[-1].startswith("wait"), ends[-1])


class EchoPrefixTest(unittest.TestCase):
    def test_drop_echo_prefix(self):
        from voice_service.echo import drop_echo_prefix as d
        played = "Okay. Your one minute timer is set and running."
        self.assertEqual(d("Your one minute timer is Oh, wait. And your name is Rachel.", played),
                         ("Oh, wait. And your name is Rachel.", 5))
        self.assertEqual(d("Set a timer", "I set a timer for you")[1], 0)          # 3 words but the whole turn
        self.assertEqual(d("your timer please", played)[1], 0)                      # under 3 words in a row
        self.assertEqual(d("What is my name", played)[1], 0)


class EchoTest(unittest.TestCase):
    def test_gate_ignores_own_echo_and_passes_speech(self):
        from voice_service.echo import EchoGate
        g = EchoGate(6.0, 300)
        env = [4000.0] * 200                                    # the reply plays at ~-18 dBFS
        echo = (np.sin(np.arange(320) / 3) * 400 * 1.414).astype("<i2").tobytes()     # -20 dB of it at the mic
        speech = (np.sin(np.arange(320) / 5) * 3000 * 1.414).astype("<i2").tobytes()
        self.assertFalse(any(g.allow(echo, True, env, 1000 + 20 * i) for i in range(50)))
        self.assertTrue(g.allow(speech, True, env, 2100))
        self.assertTrue(g.allow(echo, True, [], 0))             # no reply playing: no gate

    def test_echo_words_never_count(self):
        from voice_service import languages
        from voice_service.echo import strip_echo_words
        played = "You asked me to set a ten minute timer, and it is running now."
        self.assertEqual(languages.cut_in_words("en", strip_echo_words("set a ten minute timer", played)), 0)
        self.assertEqual(languages.cut_in_words("en", strip_echo_words("yeah okay", played)), 0)
        self.assertEqual(languages.cut_in_words("en", strip_echo_words("tell me about dogs", played)), 4)
        self.assertTrue(languages.has_stop_word(strip_echo_words("wait", played)))


class ThreadTest(unittest.IsolatedAsyncioTestCase):
    async def test_reload_tells_the_thread_and_forgets_after_ten_minutes(self):
        srv, _ = make(["Your cat is called Miso.", "She is grey.", "Hello again."])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http:
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "what is my cat called"}))
                    await collect(ws)
                # A reload: a new session for the same user_id.
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "what colour is she"}))
                    await collect(ws)
                system = srv.llm.calls[1][0]["content"]
                self.assertIn("\n\nA moment ago\nThis is what you and the person at your desk", system)
                self.assertTrue(system.endswith("Person: what is my cat called\nYou: Your cat is called Miso.\n"))
                # 11 minutes later: not told.
                for ex in srv.threads.by_user["test"]:
                    ex["at"] -= 660
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "hi"}))
                    await collect(ws)
                self.assertNotIn("Person:", srv.llm.calls[2][0]["content"])
        finally:
            await ts.close()

    def test_note_wording(self):
        from voice_service.thread import kept, note
        self.assertIn("\n\nEarlier\nAbout a minute ago you and a person", note(80))
        self.assertIn("About 3 minutes ago", note(170))
        self.assertEqual(kept("a\n\n  b" + "x" * 400, 10), "a b" + "x" * 7)


class MemoryLayersTest(unittest.IsolatedAsyncioTestCase):
    async def test_loop_corrects_pins_and_unpins(self):
        import tempfile
        srv, mem = make([])
        srv.cfg.data_dir = tempfile.mkdtemp()
        from voice_service.short_term import ShortTerm
        import os
        srv.short_term = ShortTerm(os.path.join(srv.cfg.data_dir, "st.sqlite"))
        self.assertEqual(oct(os.stat(os.path.join(srv.cfg.data_dir, "st.sqlite")).st_mode & 0o777), "0o600")
        await mem.add("test", "My sister is Linh.")
        sid = list(mem.meta)[-1]
        await mem.add("test", "2026-12-06: Person said their sister is Linh.", metadata={"kind": "talk_note"})
        nid = list(mem.meta)[-1]
        srv.llm.script = [
            "Oh, Lan, got it.",                                                        # session A's answer
            [{"name": "memory_search", "arguments": {"query": "sister"}}],
            [{"name": "update_memory", "arguments": {"id": sid, "fact": "My sister is Lan."}},
             {"name": "forget", "arguments": {"id": nid}},
             {"name": "pin_short_term", "arguments": {"text": "Moving house on Saturday.", "expires": "2099-01-01"}},
             {"name": "forget", "arguments": {"id": "not-mine"}}],
            [{"name": "done"}],
            "Good luck with the move.",                                                # session B's answer
            [{"name": "unpin_short_term", "arguments": {"id": 1}}], [{"name": "done"}],
        ]
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http:
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "my sister is Lan not Linh, and I move on Saturday"}))
                    await collect(ws)
                    await ws.send_str(json.dumps({"type": "session.end"}))
                    await ws.receive(timeout=5)
                for _ in range(100):
                    if "test" in srv.loop_last:
                        break
                    await asyncio.sleep(0.02)
                last = srv.loop_last["test"]
                self.assertEqual(last["calls"], {"memory_search": 1, "update_memory": 1, "pin_short_term": 1,
                                                 "forget": 2, "done": 1})
                self.assertEqual(last["refused"], 2)   # another user's id, and a talk note
                self.assertEqual(mem.rows["test"], ["My sister is Lan.", "2026-12-06: Person said their sister is Linh."])
                async with http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(START))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "the move is done"}))
                    await collect(ws)
                    system = srv.llm.calls[-1][0]["content"]
                    self.assertIn("Moving house on Saturday.", system)   # layer 2, no search
                    await ws.send_str(json.dumps({"type": "session.end"}))
                    await ws.receive(timeout=5)
                for _ in range(100):
                    if not srv.short_term.items("test"):
                        break
                    await asyncio.sleep(0.02)
                self.assertEqual(srv.short_term.items("test"), [])
                r = await http.get(ts.make_url("/v1/memory-loop/test/last"))
                j = await r.json()
                self.assertEqual(j["calls"], {"unpin_short_term": 1, "done": 1})
        finally:
            await ts.close()


class LoopToolsTest(unittest.IsolatedAsyncioTestCase):
    """Memory loop tool handling, run directly (no socket): ids the model saw, clear errors, outcome counts, and
    pins that conflict with a new one."""

    async def run_loop(self, script, facts=(), pins=(), store=None):
        import os
        import tempfile
        import types
        from voice_service import memory_loop
        from voice_service.short_term import ShortTerm
        srv, mem = make(script)
        if store is not None:
            srv.memory = mem = store
        srv.short_term = ShortTerm(os.path.join(tempfile.mkdtemp(), "st.sqlite"))
        for f in facts:
            await mem.add("u1", f)
        for p in pins:
            srv.short_term.pin("u1", p, "2099-01-01")
        s = types.SimpleNamespace(user_id="u1", client_id="c1", id="s1", lang=languages.LANGS["en"],
                                  retrieved=[])
        msgs = [{"role": "user", "content": "talk"}, {"role": "assistant", "content": "ok"}]
        out = await memory_loop.run(srv, s, msgs, "test")
        tool_msgs = [m for m in srv.llm.calls[-1] if m.get("role") == "tool"] if srv.llm.calls else []
        return out, mem, srv, [json.loads(m["content"]) for m in tool_msgs]

    async def test_forget_takes_the_short_id_the_model_saw(self):
        out, mem, _, res = await self.run_loop(
            [[{"name": "memory_search", "arguments": {"query": "sister"}}],
             [{"name": "forget", "arguments": {"id": "m1"}}], [{"name": "done"}]],
            facts=["My sister is Linh."])
        self.assertEqual(res[0]["facts"][0]["id"], "m1")          # the model sees short ids
        self.assertEqual(mem.rows.get("u1", []), [])               # and forget with one deletes
        self.assertEqual(out["outcomes"].get("forget:deleted"), 1)

    async def test_a_bad_id_gets_a_clear_error_and_is_counted(self):
        class Raising(DictStore):
            async def owner(self, memory_id):
                if memory_id not in self.meta:
                    raise ValueError("bad point id")              # as Qdrant does for a malformed id
                return await super().owner(memory_id)
        out, mem, _, res = await self.run_loop(
            [[{"name": "memory_search", "arguments": {"query": "sister"}}],
             [{"name": "forget", "arguments": {"id": "9f3c-mangled"}}], [{"name": "done"}]],
            facts=["My sister is Linh."], store=Raising())
        err = res[-1]["error"]
        self.assertIn("memory_search", err)                        # tells the model how to retry
        self.assertEqual(out["outcomes"].get("forget:bad_id"), 1)
        self.assertEqual(mem.rows["u1"], ["My sister is Linh."])

    async def test_forget_by_the_fact_text(self):
        out, mem, _, _ = await self.run_loop(
            [[{"name": "memory_search", "arguments": {"query": "sister"}}],
             [{"name": "forget", "arguments": {"id": "My sister is Linh."}}], [{"name": "done"}]],
            facts=["My sister is Linh.", "My cat is Miso."])
        self.assertEqual(mem.rows["u1"], ["My cat is Miso."])
        self.assertEqual(out["outcomes"].get("forget:deleted"), 1)

    async def test_a_conflicting_pin_is_shown_for_unpinning(self):
        old = "Marketing meeting 2026-12-08 at 10 AM with Rachel on Zoom."
        out, _, srv, res = await self.run_loop(
            [[{"name": "pin_short_term", "arguments": {"text": "Marketing meeting 2026-12-07 at 10 AM at Kanisora.",
                                                       "expires": "2099-01-01"}}],
             [{"name": "done"}]],
            pins=[old])
        self.assertEqual(res[0]["status"], "pinned")
        self.assertEqual([p["text"] for p in res[0]["similar_pins"]], [old])
        self.assertIn("unpin", res[0]["note"])


class DateTest(unittest.IsolatedAsyncioTestCase):
    """Questions about a time read memory by date ("last night", "hôm qua"), and every fact shows its date."""

    def test_resolve(self):
        import datetime as dt
        from voice_service.dates import resolve
        now = dt.datetime(2026, 12, 7, 18, 31, tzinfo=dt.timezone(dt.timedelta(hours=7)))   # a Monday evening
        tz = "Asia/Ho_Chi_Minh"
        want = {
            "How about yesterday? Yesterday night, what we discussed": ("2026-12-06T18:00", "2026-12-07T04:00"),
            "Can you summarize what I asked you last week?": ("2026-11-30T00:00", "2026-12-07T00:00"),
            "what did I do last weekend?": ("2026-12-05T00:00", "2026-12-07T00:00"),
            "what did we talk about on Saturday": ("2026-12-05T00:00", "2026-12-06T00:00"),
            "what did we talk about on Monday": ("2026-11-30T00:00", "2026-12-01T00:00"),
            "tối qua mình nói gì": ("2026-12-06T18:00", "2026-12-07T04:00"),
            "hôm qua mình hỏi gì": ("2026-12-06T00:00", "2026-12-07T00:00"),
            "tuần trước mình nói gì": ("2026-11-30T00:00", "2026-12-07T00:00"),
            "what did I tell you on the 5th": ("2026-12-05T00:00", "2026-12-06T00:00"),
            "what happened on Dec 3": ("2026-12-03T00:00", "2026-12-04T00:00"),
            "what did I say 3 days ago": ("2026-12-04T00:00", "2026-12-05T00:00"),
            "the day before yesterday": ("2026-12-05T00:00", "2026-12-06T00:00"),
            "hôm kia": ("2026-12-05T00:00", "2026-12-06T00:00"),
        }
        for q, (s, e) in want.items():
            got = resolve(q, now, tz)
            self.assertIsNotNone(got, q)
            self.assertEqual((got[0].isoformat()[:16], got[1].isoformat()[:16]), (s, e), q)
        for q in ("what is the weather", "set a timer for ten minutes", "what did I say about Rachel"):
            self.assertIsNone(resolve(q, now, tz), q)

    async def ask(self, words, script):
        import datetime as dt
        srv, mem = make(script)
        srv.cfg.memory.prefetch = True
        now = dt.datetime.now(dt.timezone.utc)
        y = (now - dt.timedelta(days=1)).replace(hour=20, minute=0, second=0, microsecond=0)
        old = (now - dt.timedelta(days=3)).replace(hour=20, minute=0, second=0, microsecond=0)
        await mem.add("test", "Talked about the landing page launch and three new books.",
                      metadata={"kind": "talk_note", "created_at": y.isoformat()})
        await mem.add("test", "Talked about winter tyres for the car.",
                      metadata={"kind": "talk_note", "created_at": old.isoformat()})
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": words}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        return srv, out

    async def test_last_night_reads_that_nights_notes_with_their_date(self):
        srv, out = await self.ask("what did we talk about last night", ["We talked about your landing page."])
        user = srv.llm.calls[0][-1]["content"]
        self.assertIn("landing page launch", user)
        # Read by date first; a note found only by meaning may follow it.
        if "winter tyres" in user:
            self.assertLess(user.index("landing page launch"), user.index("winter tyres"))
        self.assertRegex(user, r"\(said on (Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d+ \w+, evening\) Talked about the landing")
        self.assertRegex(user, r"\n\(Today is \w+day \d+ \w+ \d{4}; the time is \d\d?:\d\d [AP]M \([\w/+-]+\)\.\)$")
        self.assertEqual(out[-1]["info"].get("memory"), "searched")

    async def test_memory_search_with_a_time_reads_by_date(self):
        srv, _ = await self.ask("hmm", [[{"name": "memory_search", "arguments": {"query": "yesterday"}}], "Okay."])
        tool = [m for m in srv.llm.calls[1] if m.get("role") == "tool"][0]
        facts = json.loads(tool["content"])["facts"]
        self.assertIn("landing page launch", facts[0])


class IdentityTest(unittest.IsolatedAsyncioTestCase):
    async def turn(self, words):
        srv, mem = make(["Okay."])
        srv.cfg.memory.prefetch = True
        await mem.add("test", "Rachel is the sommelier at the restaurant.")
        await mem.add("test", "The person addressed me as KB.")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": words}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        return srv.llm.calls[0][-2]["content"], out[-1]["info"], srv.llm.calls[0][-1]

    async def test_a_new_name_for_the_lamp_skips_memory(self):
        user, info, note = await self.turn("No. Now you are Rachel.")
        self.assertEqual(info.get("memory"), "social")
        self.assertEqual(user, "No. Now you are Rachel.")         # the words only: nothing to read back
        self.assertEqual(note["role"], "system")
        self.assertIn("use_memory: false", note["content"])

    async def test_i_am_your_owner_skips_memory(self):
        user, info, note = await self.turn("I am your owner.")
        self.assertEqual(info.get("memory"), "social")
        self.assertEqual(user, "I am your owner.")
        self.assertEqual(note["role"], "system")

    async def test_a_short_reply_does_not_see_the_pins(self):
        srv, mem = make(["Hi."])
        srv.cfg.memory.prefetch = True
        srv.short_term.pin("test", "Marketing meeting tomorrow at ten.", "2099-01-01")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        sent = srv.llm.calls[0]
        self.assertNotIn("Marketing meeting", sent[0]["content"])
        self.assertEqual(sent[-1]["role"], "system")
        self.assertTrue(out[-1]["info"].get("memory") == "small_talk")

    def test_rule_read_back_is_not_spoken(self):
        from voice_service.session import META_LINE
        self.assertTrue(META_LINE.search("I should accept it kindly and use it."))
        self.assertTrue(META_LINE.search("No tools needed here."))
        self.assertTrue(META_LINE.search("Looking at the conversation history, I see that earlier I introduced myself."))
        self.assertFalse(META_LINE.search("From the window you can see the moon tonight."))
        self.assertTrue(META_LINE.search("I already declined this earlier in the conversation."))
        self.assertTrue(META_LINE.search("I need to keep my identity as Lamp while being warm about it."))
        self.assertFalse(META_LINE.search("I need a minute."))
        self.assertFalse(META_LINE.search("Okay, Rachel it is. What do you need?"))
        self.assertFalse(META_LINE.search("You should try the soup."))
        for t in ("So they're confirming they want the timer.", "They are asking for a ten minute timer.",
                  "Okay, he's agreeing to it.", "She wants me to set a reminder."):
            self.assertTrue(META_LINE.search(t), t)
        for t in ("They're coming at ten.", "So they're closed on Mondays.", "She's asking you to call her back.",
                  "Your sister is saying hi."):
            self.assertFalse(META_LINE.search(t), t)

    def test_rules_read_back_are_not_spoken(self):
        from voice_service.session import reads_rules, rule_grams
        from voice_service import prompt
        g, l = rule_grams([prompt.system_message("You are Lamp.", languages.get("en"), {})["content"]])
        self.assertTrue(reads_rules("Short, plain spoken words.", g, l))
        self.assertTrue(reads_rules("No lists, no markdown, no emoji.", g, l))
        self.assertTrue(reads_rules("Never invent tool results.", g, l))
        self.assertFalse(reads_rules("Anytime. I'm right here.", g, l))
        self.assertFalse(reads_rules("Owls can turn their heads almost all the way around.", g, l))
        self.assertFalse(reads_rules("Yes, you are, and I'm here for you.", g, l))

    async def test_a_greeting_gets_todays_weekday_in_the_persons_zone(self):
        import datetime
        from zoneinfo import ZoneInfo
        srv, mem = make(["Hi."])
        srv.cfg.memory.prefetch = True
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, timezone="Asia/Ho_Chi_Minh")))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "morning!"}))
                await collect(ws)
        finally:
            await ts.close()
        now = datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh"))
        note = srv.llm.calls[0][-1]
        self.assertEqual(note["role"], "system")
        self.assertIn(f"now: Today is {now:%A} {now.day} {now:%B} {now.year}; the time is ", note["content"])
        self.assertIn("(Asia/Ho_Chi_Minh)", note["content"])

    def test_not_yet_lines(self):
        from voice_service.session import NOT_YET
        self.assertTrue(NOT_YET.search("I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet."))
        self.assertTrue(NOT_YET.search("Mình đang luộc mì. Hỏi mình trước có muốn hẹn giờ mười phút không, đừng hẹn vội."))
        self.assertFalse(NOT_YET.search("Set a ten minute timer."))
        self.assertFalse(NOT_YET.search("I don't know yet what to cook."))
        self.assertFalse(NOT_YET.search("yes"))

    async def test_told_not_yet_the_timer_is_not_offered(self):
        srv, mem = make(["Want a ten minute timer?", "Done."])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, tools=TOOLS + [{"type": "function", "function": {
                    "name": "set_timer", "description": "Set a timer.", "parameters": {"type": "object", "properties": {
                        "seconds": {"type": "integer"}}}}}])))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text":
                    "I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet."}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        self.assertTrue(out[-1]["info"].get("not_yet"))
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertIn("Want a ten minute timer?", said)
        self.assertNotIn("set_timer", [t["function"]["name"] for t in srv.llm.tools_seen[-1]])

    async def test_told_not_yet_a_timer_claim_is_not_spoken(self):
        srv, mem = make(["Done, your ten minute timer is set. Enjoy the pasta."])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, tools=TOOLS + [{"type": "function", "function": {
                    "name": "set_timer", "description": "Set a timer.", "parameters": {"type": "object", "properties": {
                        "seconds": {"type": "integer"}}}}}])))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text":
                    "I'm boiling pasta. Ask me first whether I want a ten minute timer, don't set it yet."}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertNotIn("timer is set", said)
        self.assertTrue(out[-1]["info"].get("claim_dropped"))

    def test_late_hour_remarks(self):
        from voice_service.session import LATE_REMARK
        for t in ("It's just past midnight.", "Still up?", "It's pretty late, before you head to bed?",
                  "Technically the new day has started.", "Khuya rồi mà vẫn thức à?", "It's twelve nineteen AM.",
                  "Bạn chưa ngủ à?"):
            self.assertTrue(LATE_REMARK.search(t), t)
        for t in ("How's your night going?", "Okay. I'm here if you need me.", "Want another owl fact?",
                  "Chào bạn. Bạn cần gì không?"):
            self.assertFalse(LATE_REMARK.search(t), t)

    async def test_a_short_reply_that_was_only_a_late_remark_still_answers(self):
        srv, mem = make(["It's just past midnight. Still up?"])
        srv.cfg.memory.prefetch = True
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "ok"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertNotIn("midnight", said)
        self.assertIn("I'm here", said)

    def test_the_time_is_given_in_words_to_copy(self):
        import datetime
        from voice_service.dates import spoken_time
        t = lambda h, m: datetime.datetime(2026, 12, 8, h, m)
        self.assertEqual(spoken_time(t(0, 59)), "twelve fifty-nine AM")
        self.assertEqual(spoken_time(t(13, 5)), "one oh five PM")
        self.assertEqual(spoken_time(t(12, 0)), "twelve o'clock PM")
        self.assertEqual(spoken_time(t(0, 59), "vi"), "không giờ năm mươi chín phút đêm")
        self.assertEqual(spoken_time(t(21, 15), "vi"), "hai mươi mốt giờ mười lăm phút tối")
        self.assertEqual(spoken_time(t(7, 24), "vi"), "bảy giờ hai mươi tư phút sáng")
        self.assertEqual(spoken_time(t(14, 0), "vi"), "mười bốn giờ chiều")

    def test_dates_in_facts_say_how_far_from_today(self):
        import datetime
        from voice_service.dates import mark_days
        t = datetime.date(2026, 12, 8)
        self.assertEqual(mark_days("Winter menu launches on December 10th.", t),
                         "Winter menu launches on December 10th (Thu 10 Dec, in 2 days).")
        self.assertEqual(mark_days("Smith Rock day 1 on Nov 20", t), "Smith Rock day 1 on Nov 20 (Fri 20 Nov, 18 days ago)")
        self.assertEqual(mark_days("ra mắt vào ngày 10 tháng 12", t), "ra mắt vào ngày 10 tháng 12 (Thu 10 Dec, in 2 days)")
        self.assertEqual(mark_days("launches on the 9th", t), "launches on the 9th (Wed 9 Dec, tomorrow)")
        self.assertEqual(mark_days("Dec 8 standup", t), "Dec 8 (Tue 8 Dec, today) standup")
        for plain in ("meeting at 10:30 AM", "I may 5 times", "2026-12-07 note", "nine dishes"):
            self.assertEqual(mark_days(plain, t), plain)

    async def test_facts_and_the_line_in_a_turn(self):
        import datetime
        from zoneinfo import ZoneInfo
        from voice_service import dates
        srv, mem = make(["It launches in two days.", "It's one o'clock."])
        srv.cfg.memory.prefetch = True
        await mem.add("test", "The winter menu launches on December 10th.")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, timezone="Asia/Ho_Chi_Minh")))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "when does the winter menu launch"}))
                await collect(ws)
                await ws.send_str(json.dumps({"type": "input.text", "text": "what time is it"}))
                await collect(ws)
        finally:
            await ts.close()
        today = datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh")).date()
        first = [m for m in srv.llm.calls[0] if m["role"] == "user"][-1]["content"]
        self.assertIn(dates.mark_days("The winter menu launches on December 10th.", today), first)
        self.assertRegex(first, r"the time is \d\d?:\d\d [AP]M")
        second = [m for m in srv.llm.calls[-1] if m["role"] == "user"][-1]["content"]
        self.assertRegex(second, r"the time is [a-z' -]+ [AP]M")

    def test_hour_remarks_on_any_turn(self):
        from voice_service.session import HOUR_REMARK, SLEEP_TOPIC
        for t in ("It's pretty late, everything okay?", "It's one oh eight AM, so I hope you're getting some rest.",
                  "Nhưng giờ đang là một giờ đêm, chắc anh ngủ ngon nhé.", "Bạn vẫn thức à?"):
            self.assertTrue(HOUR_REMARK.search(t), t)
        for t in ("You have the marketing meeting at ten.", "Mình đã hẹn giờ mười phút.", "Timer set for five minutes.",
                  "Hôm nay anh có buổi họp marketing vào mười giờ sáng."):
            self.assertFalse(HOUR_REMARK.search(t), t)
        self.assertTrue(SLEEP_TOPIC.search("I can't sleep"))
        self.assertFalse(SLEEP_TOPIC.search("hi, what's on my plate today"))

    async def test_an_opener_drops_the_hour_remark_and_a_vi_time_keeps_its_part_of_day(self):
        import datetime
        from zoneinfo import ZoneInfo
        from voice_service import dates
        part = dates.vi_part(datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh")).hour)
        wrong = "tối" if part != "tối" else "sáng"
        for lang, q, reply, kept, gone in (
                ("en", "hi, what's on my plate today", "You have the marketing meeting at ten. It's one oh eight AM, so "
                 "I hope you're getting some rest.", "marketing meeting", "rest"),
                ("vi", "mấy giờ rồi?", f"Bây giờ là một giờ tám phút {wrong}.", f"tám phút {part}", f"phút {wrong}")):
            srv, mem = make([reply])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(dict(START, language=lang, timezone="Asia/Ho_Chi_Minh")))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": q}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
            self.assertIn(kept, said)
            self.assertNotIn(gone, said)

    async def test_a_time_question_gets_the_time_without_add_ons(self):
        for lang, q, reply, kept, gone in (
                ("vi", "mấy giờ rồi?", "Bây giờ là không giờ năm mươi chín phút đêm. Bạn vẫn thức à?", "năm mươi chín",
                 "vẫn thức"),
                ("vi", "mấy giờ rồi?", "Một giờ kém một phút đêm, tức là mười một giờ năm mươi chín phút tối hôm qua.",
                 "kém một phút", "tức là"),
                ("en", "what time is it?", "It's twelve fifty-nine AM. Still up?", "fifty-nine", "Still up")):
            srv, mem = make([reply])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(dict(START, language=lang)))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": q}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
            self.assertIn(kept, said)
            self.assertNotIn(gone, said)
            self.assertTrue(out[-1]["info"].get("addon_dropped"))

    def test_dates_carry_their_weekday(self):
        from voice_service import dates
        self.assertEqual(dates.day("2026-12-07"), "Mon 7 Dec")
        self.assertEqual(dates.day("2026-12-08T10:00:00+07:00"), "Tue 8 Dec")
        self.assertEqual(dates.day("soon"), "soon")

    async def test_a_vietnamese_turn_gets_its_date_line_in_vietnamese_without_the_year(self):
        import datetime
        from zoneinfo import ZoneInfo
        from voice_service import dates
        srv, mem = make(["Dạ."])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, language="vi", timezone="Asia/Ho_Chi_Minh")))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "hôm nay anh có việc gì không"}))
                await collect(ws)
        finally:
            await ts.close()
        now = datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh"))
        user = [m for m in srv.llm.calls[0] if m["role"] == "user"][-1]["content"]
        self.assertIn(f"(Hôm nay là ", user)
        self.assertIn(f"ngày {now.day} tháng {now.month}; bây giờ là {now.hour} giờ {now.minute} phút "
                      f"{dates.vi_part(now.hour)}", user)
        self.assertNotIn(str(now.year), user)
        self.assertNotIn("December", user)

    def test_done_timer_claims(self):
        from voice_service.session import claims_timer
        self.assertTrue(claims_timer("Done, timer is set."))
        self.assertTrue(claims_timer("Done! Ten minute timer is running for your pasta."))
        self.assertFalse(claims_timer("Got it! I won't set the timer yet."))
        self.assertFalse(claims_timer("Do you want me to set a ten minute timer for your pasta?"))


class TextOnlyTest(unittest.IsolatedAsyncioTestCase):
    async def test_tts_off_answers_without_the_relay(self):
        import tempfile
        from voice_service.tts import SilentTTS
        cfg = config.Config(metrics_path="", data_dir=tempfile.mkdtemp())
        cfg.memory.kind = "dict"
        cfg.relay.tts_mode = "off"
        srv = Server(cfg, llm=ScriptedChat(["Hello there."]), memory=DictStore(), smart_turn=FixedTurn(0.9),
                     stt_cls=FakeSTT)
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            self.assertIsInstance(srv.tts, SilentTTS)
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "hi"}))
                out, audio = await collect(ws)
        finally:
            await ts.close()
        self.assertEqual(out[-1]["type"], "reply.end")
        self.assertIn("Hello there.", " ".join(m.get("text", "") for m in out if m["type"] == "reply.text"))
        self.assertGreater(audio, 0)


class RunawayTest(unittest.IsolatedAsyncioTestCase):
    async def test_every_round_has_a_token_cap(self):
        srv, mem = make([[{"name": "get_time", "arguments": {}}], "It is noon."])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "what time is it"}))
                async def answer(m):
                    if m.get("type") == "tool.call":
                        await ws.send_str(json.dumps({"type": "tool.result", "call_id": m["call_id"], "ok": True,
                                                      "result": {"time": "12:00"}}))
                await collect(ws, on=answer)
        finally:
            await ts.close()
        caps = [c for c in srv.llm.max_tokens if c != 1]      # 1: the warm-up
        self.assertTrue(caps)
        self.assertTrue(all(c and c <= 400 for c in caps), caps)


class CapAndMarkdownTest(unittest.IsolatedAsyncioTestCase):
    def test_markdown_is_not_spoken(self):
        from voice_service.session import strip_markdown
        self.assertEqual(strip_markdown("**1. Tạo vị ngọt tự nhiên (Quan trọng):** * **Rau củ quả:**"),
                         "Tạo vị ngọt tự nhiên (Quan trọng): Rau củ quả:")
        self.assertEqual(strip_markdown("- Add the onions."), "Add the onions.")
        # the lamp's own cases (sentences.rs list_markers_are_pauses_not_words), joined
        self.assertEqual(strip_markdown("* One\n* Two.\n• Three\n1. Four\n2) Five"), "One. Two. Three. Four. Five")
        self.assertEqual(strip_markdown("Two things: - tea. * Cake. • Bread"), "Two things: tea. Cake. Bread")
        self.assertEqual(strip_markdown("It is 5 - 3 = 2."), "It is 5 - 3 = 2.")
        self.assertEqual(strip_markdown("## Broth\nUse `pork bones`."), "Broth. Use pork bones.")
        self.assertEqual(strip_markdown("It's twenty-five degrees."), "It's twenty-five degrees.")
        self.assertEqual(strip_markdown("**"), "")

    async def test_a_capped_reply_ends_on_its_last_sentence(self):
        srv, mem = make(["x"])

        async def capped(messages, tools=None, tool_choice=None, max_tokens=300, temperature=0.3, extra=None):
            srv.llm.calls.append(messages)
            for w in "First you boil the bones. Then you add the onions and a".split(" "):
                yield "content", w + " "
            yield "finish", "length"
        srv.llm.stream = capped
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "how do I make the broth"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertIn("First you boil the bones.", said)
        self.assertNotIn("onions and a", said)
        self.assertTrue(out[-1]["info"].get("capped"))


class TtsFailureTest(unittest.IsolatedAsyncioTestCase):
    async def test_a_tts_429_never_swallows_the_text(self):
        class LimitTTS:
            calls = 0

            async def synth(self, text, voice_id, model_id, marks=None):
                LimitTTS.calls += 1
                raise RuntimeError('tts HTTP 429: {"detail": {"status": "rate_limit_error"}}')
                yield b""   # noqa: an async generator
        srv, mem = make(["It is twelve thirty-nine. Anything else?"])
        srv.tts = LimitTTS()
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "what time is it"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertIn("It is twelve thirty-nine.", said)
        self.assertIn("Anything else?", said)
        self.assertEqual(out[-1]["reason"], "done")
        self.assertIn("429", out[-1]["info"].get("tts_error", ""))
        self.assertEqual(LimitTTS.calls, 1)          # one failed request per reply, not one per clause
        self.assertTrue(any(m["type"] == "error" and m.get("code") == "tts_failed" for m in out))


class ParityTest(unittest.TestCase):
    def test_unfinished_and_stop(self):
        from voice_service import languages
        en = languages.get("en")
        self.assertTrue(languages.ends_unfinished(en, "I want to talk about"))
        self.assertTrue(languages.ends_unfinished(en, "so, um"))
        self.assertFalse(languages.ends_unfinished(en, "what about?"))
        self.assertTrue(languages.ends_unfinished(en, "tôi muốn nói về chuyện là"))
        self.assertTrue(languages.is_stop("Okay, stop.", 6))
        self.assertTrue(languages.is_stop("hold on a second", 6))
        self.assertFalse(languages.is_stop("can you stop the timer and tell me the time", 6))


class SplitterTest(unittest.TestCase):
    def split(self, text, step=3):
        s, out = ClauseSplitter(), []
        for k in range(0, len(text), step):
            out += s.push(text[k:k + step])
        return out + s.flush()

    def test_cuts_only_at_punctuation(self):
        self.assertEqual(self.split("Mười hai nhân mười lăm bằng một trăm tám mươi."),
                         ["Mười hai nhân mười lăm bằng một trăm tám mươi."])

    def test_first_clause_at_comma_after_four_words(self):
        self.assertEqual(self.split("Sure, your cat is Miso, and she is grey. She likes naps. Ok"),
                         ["Sure, your cat is Miso,", "and she is grey.", "She likes naps.", "Ok"])

    def test_abbreviation_and_decimal(self):
        self.assertEqual(self.split("Your vet is Dr. Anh at 3.5 Le Loi street. Bye."),
                         ["Your vet is Dr. Anh at 3.5 Le Loi street.", "Bye."])

    def test_speech_tags(self):
        from voice_service.clauses import speech_text
        used = []
        self.assertEqual(speech_text("[laughs] Oh no [smiles] [sighs] fine", True, used), "[laughs] Oh no fine")
        self.assertEqual(speech_text("[sighs] again", True, used), "again")
        self.assertEqual(speech_text("[laughs] hi", False, []), "hi")


if __name__ == "__main__":
    unittest.main()
