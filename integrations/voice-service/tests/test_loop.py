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
        leak = "<tool_call>\n<function=memory_search>\n<parameter=query>\nMia critic\n</parameter>\n</function>\n</tool_call>"
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "what did Mia see"}))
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
            self.assertIn("Also text Mia.", texts)
        await self.run_with([{"say": greet, "calls": [{"name": "memory_search", "arguments": {"query": "today"}}]},
                             greet + " Also text Mia."], body)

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

    async def test_a_searched_answer_brings_its_sources_to_the_page_not_the_speech(self):
        cite = [{"index": 1, "title": "BBC Weather - Hanoi", "url": "https://www.bbc.com/weather/1581130", "cited": False},
                {"index": 2, "title": "bad", "url": "javascript:alert(1)"}]
        async def body(ws, srv):
            await ws.send_str(json.dumps({"type": "input.text", "text": "weather in Hanoi right now"}))
            out, _ = await collect(ws)
            said = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertNotIn("bbc.com", said)
            self.assertEqual(out[-1]["info"].get("citations"),
                             [{"title": "BBC Weather - Hanoi", "url": "https://www.bbc.com/weather/1581130"}])
            rules = srv.llm.calls[0][0]["content"]
            self.assertIn("After a web search, say the site's own name as the result gives it, without .vn or .com unless asked, and when its figure is from", rules)
            self.assertIn("give it plainly in one or two short sentences with that source and time, then stop", rules)
            self.assertIn("Say temperatures in Celsius unless asked for Fahrenheit.", rules)
            self.assertIn("For any now or today question (weather, prices, rates, news), prefer results dated today", rules)
            self.assertIn("never stop at 'nothing from today' when the results hold a figure", rules)
            self.assertIn("Say a price in the unit the result gives for that very figure (1 lượng, a tael, is 10 chỉ)", rules)
            self.assertIn("never add an unasked comparison or remark from them", rules)
            self.assertIn("plans or past talks (remind me what I planned, what did I tell you) use memory_search, never web_search", rules)
        await self.run_with([{"say": "Cloudy, thirty-two degrees, from BBC Weather this morning.", "cite": cite}], body)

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
        msgs, srv, _ = await self.over_reply("set a ten minute timer wait and your name is Mia", 400)
        self.assertTrue([m for m in msgs if m["type"] == "reply.cancel"])
        ends = [m["text"] for m in msgs if m["type"] == "turn.end"]
        self.assertTrue(ends)
        self.assertTrue(ends[-1].startswith("wait"), ends[-1])


class EchoPrefixTest(unittest.TestCase):
    def test_drop_echo_prefix(self):
        from voice_service.echo import drop_echo_prefix as d
        played = "Okay. Your one minute timer is set and running."
        self.assertEqual(d("Your one minute timer is Oh, wait. And your name is Mia.", played),
                         ("Oh, wait. And your name is Mia.", 5))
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
        old = "Team meeting 2026-12-08 at 10 AM with Mia on video."
        out, _, srv, res = await self.run_loop(
            [[{"name": "pin_short_term", "arguments": {"text": "Team meeting 2026-12-07 at 10 AM at the cafe.",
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
        for q in ("what is the weather", "set a timer for ten minutes", "what did I say about Mia"):
            self.assertIsNone(resolve(q, now, tz), q)

    async def ask(self, words, script):
        import datetime as dt
        srv, mem = make(script)
        srv.cfg.memory.prefetch = True
        now = dt.datetime.now(dt.timezone.utc)
        y = (now - dt.timedelta(days=1)).replace(hour=20, minute=0, second=0, microsecond=0)
        old = (now - dt.timedelta(days=3)).replace(hour=20, minute=0, second=0, microsecond=0)
        await mem.add("test", "Talked about the new website launch and three new books.",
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
        srv, out = await self.ask("what did we talk about last night", ["We talked about your new website."])
        user = srv.llm.calls[0][-1]["content"]
        # The facts sit in their own block before the turn, never in the person's message beside the date line.
        notes = srv.llm.calls[0][-2]
        self.assertEqual(notes["role"], "system")
        self.assertTrue(notes["content"].startswith("Notes from earlier talks. Not today.\n"))
        notes = notes["content"]
        self.assertNotIn("new website", user)
        self.assertIn("new website launch", notes)
        # Read by date first; a note found only by meaning may follow it.
        if "winter tyres" in notes:
            self.assertLess(notes.index("new website launch"), notes.index("winter tyres"))
        self.assertRegex(notes, r"\(said on (Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d+ \w+, evening\) Talked about the new website")
        self.assertRegex(user, r"\n\(Today is \w+day \d+ \w+ \d{4}; the time is \d\d?:\d\d [AP]M \([\w/+-]+\)\.\)$")
        self.assertEqual(out[-1]["info"].get("memory"), "searched")

    async def test_memory_search_with_a_time_reads_by_date(self):
        srv, _ = await self.ask("hmm", [[{"name": "memory_search", "arguments": {"query": "yesterday"}}], "Okay."])
        tool = [m for m in srv.llm.calls[1] if m.get("role") == "tool"][0]
        facts = json.loads(tool["content"])["facts"]
        self.assertIn("new website launch", facts[0])


class IdentityTest(unittest.IsolatedAsyncioTestCase):
    async def turn(self, words):
        srv, mem = make(["Okay."])
        srv.cfg.memory.prefetch = True
        await mem.add("test", "Mia is the teacher at the school.")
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
        user, info, note = await self.turn("No. Now you are Mia.")
        self.assertEqual(info.get("memory"), "social")
        self.assertEqual(user, "No. Now you are Mia.")         # the words only: nothing to read back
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
        srv.short_term.pin("test", "Team meeting tomorrow at ten.", "2099-01-01")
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
        self.assertNotIn("Team meeting", sent[0]["content"])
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
        self.assertFalse(META_LINE.search("Okay, Mia it is. What do you need?"))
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
        self.assertEqual(spoken_time(t(0, 59), "vi"), "mười hai giờ năm mươi chín phút đêm")
        self.assertEqual(spoken_time(t(21, 15), "vi"), "chín giờ mười lăm phút tối")
        self.assertEqual(spoken_time(t(7, 24), "vi"), "bảy giờ hai mươi tư phút sáng")
        self.assertEqual(spoken_time(t(14, 0), "vi"), "hai giờ chiều")

    def test_vietnamese_time_around_midnight_as_people_say_it(self):
        import datetime
        from voice_service.dates import spoken_time, _vi
        for h, hour, part in ((23, "mười một", "đêm"), (0, "mười hai", "đêm"), (1, "một", "đêm")):
            for m in range(60):
                said = spoken_time(datetime.datetime(2026, 12, 8, h, m), "vi")
                want = (f"{hour} giờ lẻ {_vi(m)} phút {part}" if 0 < m < 10 else f"{hour} giờ {_vi(m)} phút {part}"
                        if m else f"{hour} giờ {part}")
                self.assertEqual(said, want)
                self.assertNotIn("không", said)
        self.assertEqual(spoken_time(datetime.datetime(2026, 12, 8, 0, 13), "vi"), "mười hai giờ mười ba phút đêm")
        self.assertEqual(spoken_time(datetime.datetime(2026, 12, 8, 0, 21), "vi"), "mười hai giờ hai mươi mốt phút đêm")

    def test_a_vietnamese_year_is_read_as_a_year_and_other_numbers_stay(self):
        from voice_service.dates import vi_year
        from voice_service.session import fix_vi_year
        self.assertEqual(vi_year(2026), "hai nghìn không trăm hai mươi sáu")
        self.assertEqual(vi_year(2005), "hai nghìn không trăm lẻ năm")
        self.assertEqual(vi_year(2000), "hai nghìn")
        self.assertEqual(fix_vi_year("Năm nay là năm hai nghìn hai mươi hai mươi sáu.", 2026),
                         ("Năm nay là năm hai nghìn không trăm hai mươi sáu.", 1))
        self.assertEqual(fix_vi_year("hai ngàn hai mươi lăm,", 2026), ("hai ngàn không trăm hai mươi lăm,", 1))
        for keep in ("năm hai nghìn không trăm hai mươi sáu.", "Giá là hai nghìn hai trăm hai mươi sáu đồng.",
                     "hai nghìn hai mươi sáu người."):
            self.assertEqual(fix_vi_year(keep, 2026), (keep, 0))

    def test_a_vietnamese_time_answer_keeps_the_hour_given(self):
        import datetime
        from voice_service.session import VI_HOUR
        from voice_service.dates import vi_clock
        at = vi_clock(datetime.datetime(2026, 12, 8, 0, 13))
        for wrong in ("Bây giờ là mười ba giờ mười ba phút đêm.", "Bây giờ là chín giờ mười ba phút đêm.",
                      "Bây giờ là không giờ mười ba phút đêm.", "Bây giờ là mười hai giờ đêm."):
            self.assertEqual(VI_HOUR.sub(at, wrong, count=1), "Bây giờ là mười hai giờ mười ba phút đêm.")
        at = vi_clock(datetime.datetime(2026, 12, 8, 1, 1))
        # 01:01 in the gate: the minute's number lost, or the minute dropped for a date.
        self.assertEqual(VI_HOUR.sub(at, "một giờ lẻ phút đêm.", count=1), "một giờ lẻ một phút đêm.")
        self.assertEqual(VI_HOUR.sub(at, "Bây giờ là một giờ đêm mùng tám tháng mười hai.", count=1),
                         "Bây giờ là một giờ lẻ một phút đêm mùng tám tháng mười hai.")
        self.assertEqual(VI_HOUR.sub(at, "Còn hai giờ nữa.", count=1), "Còn hai giờ nữa.")

    def test_vietnamese_minutes_one_to_nine_with_le(self):
        import datetime
        from voice_service.dates import spoken_time, _vi
        for h, hour, part in ((0, "mười hai", "đêm"), (1, "một", "đêm"), (13, "một", "chiều")):
            for m in range(10):
                said = spoken_time(datetime.datetime(2026, 12, 8, h, m), "vi")
                self.assertEqual(said, f"{hour} giờ lẻ {_vi(m)} phút {part}" if m else f"{hour} giờ {part}")
        self.assertEqual(spoken_time(datetime.datetime(2026, 12, 8, 1, 1), "vi"), "một giờ lẻ một phút đêm")

    def test_dates_in_facts_say_how_far_from_today(self):
        import datetime
        from voice_service.dates import mark_days
        t = datetime.date(2026, 12, 8)
        self.assertEqual(mark_days("Spring sale launches on December 10th.", t),
                         "Spring sale launches on December 10th (in 2 days).")
        self.assertEqual(mark_days("Hill Trail day 1 on Nov 20", t), "Hill Trail day 1 on Nov 20 (18 days ago)")
        # The carrier of the night openers' "ngày hai mươi": no second date beside it, only how far it is.
        self.assertEqual(mark_days("Tối 20/11 sẽ nấu gì đó đơn giản", t, "vi"), "Tối 20/11 (18 ngày trước) sẽ nấu gì đó đơn giản")
        self.assertEqual(mark_days("ra mắt vào ngày 10 tháng 12", t, "vi"), "ra mắt vào ngày 10 tháng 12 (2 ngày nữa)")
        self.assertEqual(mark_days("launches on the 9th", t), "launches on the 9th (tomorrow)")
        self.assertEqual(mark_days("Dec 8 standup", t), "Dec 8 (today) standup")
        self.assertEqual(mark_days("meeting 2026-12-07 note", t), "meeting 2026-12-07 (yesterday) note")
        for plain in ("meeting at 10:30 AM", "I may 5 times", "2026-12-07: note", "nine dishes"):
            self.assertEqual(mark_days(plain, t), plain)

    async def test_facts_and_the_line_in_a_turn(self):
        import datetime
        from zoneinfo import ZoneInfo
        from voice_service import dates
        srv, mem = make(["It launches in two days.", "It's one o'clock."])
        srv.cfg.memory.prefetch = True
        await mem.add("test", "The spring sale launches on December 10th.")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, timezone="Asia/Ho_Chi_Minh")))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "when does the spring sale launch"}))
                await collect(ws)
                await ws.send_str(json.dumps({"type": "input.text", "text": "what time is it"}))
                await collect(ws)
        finally:
            await ts.close()
        today = datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh")).date()
        first = [m for m in srv.llm.calls[0] if m["role"] == "user"][-1]["content"]
        notes = srv.llm.calls[0][-2]["content"]
        self.assertIn(dates.mark_days("The spring sale launches on December 10th.", today), notes)
        self.assertNotIn("spring sale launches", first)
        self.assertRegex(first, r"the time is \d\d?:\d\d [AP]M")
        second = [m for m in srv.llm.calls[-1] if m["role"] == "user"][-1]["content"]
        self.assertRegex(second, r"the time is [a-z' -]+ [AP]M")

    async def test_an_opener_about_today_gets_only_notes_dated_today_or_tomorrow(self):
        import datetime
        from zoneinfo import ZoneInfo
        today = datetime.datetime.now(ZoneInfo("Asia/Ho_Chi_Minh")).date()
        far = today - datetime.timedelta(days=18)
        srv, mem = make(["Chào anh.", "Dạ."])
        srv.cfg.memory.prefetch = True
        await mem.add("test", f"Dentist appointment on {today:%B} {today.day} at nine anh có việc.")
        await mem.add("test", f"Tối {far.day}/{far.month} anh có việc nấu cơm.")
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(dict(START, language="vi", timezone="Asia/Ho_Chi_Minh")))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "chào em, hôm nay anh có việc gì không?"}))
                out, _ = await collect(ws)
                await ws.send_str(json.dumps({"type": "input.text", "text": "anh có việc gì nấu cơm không"}))
                await collect(ws)
        finally:
            await ts.close()
        opener = "\n".join(m["content"] for m in srv.llm.calls[0] if m["role"] == "system")
        self.assertIn("Dentist appointment", opener)
        self.assertNotIn("nấu cơm", opener)
        self.assertEqual(out[-1]["info"].get("opener_facts"), 1)
        later = "\n".join(m["content"] for m in srv.llm.calls[-1] if m["role"] == "system")
        self.assertIn("nấu cơm", later)          # the every-turn search keeps every note on later turns

    async def test_a_time_answer_is_never_cut_and_starts_with_a_capital(self):
        # The 00:02 answers began "mười hai giờ hai phút đêm." (the model's own words, no filter count).
        # The hour itself is put back to the real clock (VI_HOUR), so only the capital and the head are checked.
        for reply, want in (("mười hai giờ hai phút đêm.", ""), ("Bây giờ là mười hai giờ hai phút đêm.", "Bây giờ là")):
            srv, mem = make([reply])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(dict(START, language="vi", timezone="Asia/Ho_Chi_Minh")))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "mấy giờ rồi?"}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertTrue(said.startswith(want) and said[:1].isupper(), said)
            info = out[-1]["info"]
            for k in ("late_dropped", "rules_dropped", "meta_dropped"):
                self.assertNotIn(k, info)

    async def test_an_hour_remark_is_cut_without_the_greeting_or_the_date_beside_it(self):
        # The night openers that came out broken: "mà hôm nay anh có cuộc họp ..." (greeting and first piece gone)
        # and "Hôm nay là họp nhóm ..." (the date gone with the remark beside it).
        q = "chào em, hôm nay anh có việc gì không?"
        for reply, kept, gone in (
                ("Chào anh. Giờ đang là nửa đêm rồi, mà hôm nay anh có cuộc họp nhóm lúc mười giờ sáng với "
                 "Mia, Lan với Nam đó.", ["Chào anh.", "Hôm nay anh có cuộc họp nhóm"], ["nửa đêm", " mà hôm"]),
                ("Chào anh. Hôm nay là thứ Ba, ngày 8 tháng 12, giờ đang là không giờ năm phút đêm. Anh có họp "
                 "nhóm lúc mười giờ sáng với Mia, Lan và Nam.",
                 ["Chào anh.", "Hôm nay là thứ Ba", "ngày 8 tháng 12", "Anh có họp nhóm"], ["giờ đang là"]),
                ("Chào anh, khuya rồi mà hôm nay anh có cuộc họp nhóm lúc mười giờ sáng.",
                 ["Chào anh", "hôm nay anh có cuộc họp nhóm"], ["khuya"])):
            srv, mem = make([reply])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(dict(START, language="vi", timezone="Asia/Ho_Chi_Minh")))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": q}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            for k in kept:
                self.assertIn(k, said, said)
            for g in gone:
                self.assertNotIn(g, said, said)
            self.assertTrue(out[-1]["info"].get("late_dropped"))

    async def test_after_a_cut_the_next_piece_keeps_its_place_in_the_sentence(self):
        # 00:22 openers: "Chào anh, Hôm nay anh có ..." (a capital mid-sentence), "nhưng bây giờ mới có một giờ đêm?"
        # and "hơn mười hai giờ đêm" kept.
        for reply, want, gone in (
                ("Chào anh, khuya rồi, mà hôm nay anh có họp nhóm lúc mười giờ sáng.",
                 "nay anh có họp nhóm", ["khuya", ", Hôm", " mà "]),
                ("Chào anh, nhưng bây giờ mới có một giờ đêm? Hôm nay anh có họp nhóm lúc mười giờ sáng.",
                 "Chào anh. Hôm nay anh có họp nhóm", ["một giờ đêm"]),
                ("Chào anh. Hôm nay là thứ ba, hơn mười hai giờ đêm rồi. Anh có họp nhóm lúc mười giờ sáng.",
                 "Hôm nay là thứ ba, anh có họp nhóm", ["mười hai giờ đêm"])):
            srv, mem = make([reply])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps(dict(START, language="vi", timezone="Asia/Ho_Chi_Minh")))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "chào em, hôm nay anh có việc gì không?"}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m["text"] for m in out if m["type"] == "reply.text")
            self.assertIn(want, said, said)
            for g in gone:
                self.assertNotIn(g, said, said)

    def test_cut_remarks_keeps_the_rest(self):
        from voice_service.session import cut_remarks, HOUR_REMARK
        self.assertEqual(cut_remarks("You have the meeting at ten. It's one oh eight AM, so I hope you're getting some "
                                     "rest.", HOUR_REMARK)[0], "You have the meeting at ten.")
        self.assertEqual(cut_remarks("Hey! It's pretty late, but I'm here. What's up?", HOUR_REMARK)[0],
                         "Hey! I'm here. What's up?")
        self.assertEqual(cut_remarks("Your meeting is at ten AM today.", HOUR_REMARK), ("Your meeting is at ten AM today.", 0, False))

    def test_a_pin_with_a_date_says_not_today(self):
        import datetime
        from voice_service.dates import mark_pin_days
        t = datetime.date(2026, 12, 8)
        self.assertEqual(mark_pin_days("Lock in the spring sale before Dec 10 launch.", t),
                         "Lock in the spring sale before Dec 10 (Thu 10 Dec, in 2 days, not today) launch.")
        self.assertEqual(mark_pin_days("Ra mắt menu ngày 10/12", t, "vi"),
                         "Ra mắt menu ngày 10/12 (thứ năm 10/12, 2 ngày nữa, không phải hôm nay)")
        self.assertEqual(mark_pin_days("Team meeting Dec 8 at ten", t), "Team meeting Dec 8 (Tue 8 Dec, today) at ten")

    def test_hour_remarks_on_any_turn(self):
        from voice_service.session import HOUR_REMARK, SLEEP_TOPIC
        for t in ("It's pretty late, everything okay?", "It's one oh eight AM, so I hope you're getting some rest.",
                  "Nhưng giờ đang là một giờ đêm, chắc anh ngủ ngon nhé.", "Bạn vẫn thức à?"):
            self.assertTrue(HOUR_REMARK.search(t), t)
        for t in ("You have the team meeting at ten.", "Mình đã hẹn giờ mười phút.", "Timer set for five minutes.",
                  "Hôm nay anh có buổi họp nhóm vào mười giờ sáng."):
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
                ("en", "hi, what's on my plate today", "You have the team meeting at ten. It's one oh eight AM, so "
                 "I hope you're getting some rest.", "team meeting", "rest"),
                ("vi", "mấy giờ rồi?", f"Bây giờ là một giờ tám phút {wrong}.", f"phút {part}", f"phút {wrong}")):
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
                ("vi", "mấy giờ rồi?", "Bây giờ là không giờ năm mươi chín phút đêm. Bạn vẫn thức à?", "Bây giờ là",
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
        # The date as one date on its own line, then the time (the minute may turn during the test).
        thu = dates.WEEKDAYS["vi"][now.weekday()]
        thu = f"thứ {thu[4:].capitalize()}" if thu.startswith("thứ ") else thu.capitalize()
        y = now - datetime.timedelta(days=1)
        hq = dates.WEEKDAYS["vi"][y.weekday()]
        hq = f"thứ {hq[4:].capitalize()}" if hq.startswith("thứ ") else hq.capitalize()
        self.assertIn(f"\n(Hôm nay: {thu}, {now.day}/{now.month}/{now.year}; hôm qua: {hq}, {y.day}/{y.month}.)\n(Bây giờ là ",
                      user)
        self.assertRegex(user, r"\n\(Bây giờ là (1[0-2]|[1-9]) giờ \d+ phút (sáng|trưa|chiều|tối|đêm)\.\)$")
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
        self.assertEqual(strip_markdown("Here are some highlights:."), "Here are some highlights.")   # eb3c gate
        self.assertEqual(strip_markdown("Here are some highlights:\n- one\n- two"), "Here are some highlights. one. two")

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


    async def test_html_tags_are_neither_spoken_nor_sent_as_text(self):
        # Qwen under a bench prompt opened with <strong> and a <details> box.
        srv, mem = make(['<strong>Hà Nội</strong> hôm nay ba mươi hai độ. <details><summary>Nguồn tham khảo</summary>'
                         'Theo <a href="https://www.bbc.com/weather/a.b">BBC Weather</a>.</details> Nhớ mang ô nhé.'])
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps(START))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "thời tiết Hà Nội"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertNotIn("<", said)
        self.assertNotIn(">", said)
        self.assertNotIn("Nguồn tham khảo", said)
        self.assertNotIn("bbc.com", said)
        for words in ("Hà Nội hôm nay ba mươi hai độ.", "Theo BBC Weather.", "Nhớ mang ô nhé."):
            self.assertIn(words, said)
        self.assertGreaterEqual(out[-1]["info"].get("html_dropped", 0), 8)

    def test_a_site_is_spoken_by_its_name_with_its_space(self):
        from voice_service.session import speak_sites
        # "Theocafef.vn hôm nay" came from the model's own tokens once.
        self.assertEqual(speak_sites("Theocafef.vn hôm nay, vàng SJC"), "Theo cafef hôm nay, vàng SJC")
        self.assertEqual(speak_sites("theo m.cafef.vn,"), "theo cafef,")
        self.assertEqual(speak_sites("from www.bbc.com this morning."), "from bbc this morning.")
        self.assertEqual(speak_sites("Theo VnExpress.net, Hà Nội"), "Theo VnExpress, Hà Nội")
        for keep in ("email me at a@b.com.", "vnexpress.net/thoi-tiet", "Version 2.5 is out.", "Theory of mind"):
            self.assertEqual(speak_sites(keep), keep)

    async def test_chinese_characters_are_neither_spoken_nor_sent_in_vi_or_en(self):
        from voice_service.session import cjk_number, strip_cjk
        # Qwen in a vi news answer: "nhẫn tr九千九百九十九".
        self.assertEqual(cjk_number("九九九九"), 9999)
        self.assertEqual(cjk_number("九千九百九十九"), 9999)
        self.assertEqual(cjk_number("二十三"), 23)
        self.assertEqual(cjk_number("一万二千"), 12000)
        self.assertEqual(cjk_number("三百零五"), 305)
        self.assertEqual(strip_cjk("Vàng 九九九九 giá cao", "vi"), ("Vàng bốn số chín giá cao", 4))
        self.assertEqual(strip_cjk("Price is 九九九九 today，ok。", "en"), ("Price is 9999 today, ok.", 6))
        self.assertEqual(strip_cjk("你好 world", "en"), ("world", 2))
        self.assertEqual(strip_cjk("日本語です", "ja"), ("日本語です", 0))
        self.assertEqual(strip_cjk("Bình thường", "vi"), ("Bình thường", 0))
        out = await self._typed(["Giá nhẫn tròn 九千九百九十九 hôm nay tăng nhẹ。 Theo VnExpress."], "giá vàng nhẫn hôm nay",
                                lang="vi")
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertEqual(said, "Giá nhẫn tròn bốn số chín hôm nay tăng nhẹ. Theo VnExpress.")
        self.assertGreaterEqual(out[-1]["info"].get("cjk_dropped", 0), 8)
        rules = self.last_llm.calls[0][0]["content"]
        self.assertIn("never write Chinese, Japanese or Korean characters", rules)

    def test_a_rightly_read_year_is_not_a_rule_read_back(self):
        from voice_service import prompt
        from voice_service.session import reads_rules, rule_grams
        # 1b74: both pieces of a "năm 2025" answer were dropped as copies of the numbers rule's example.
        for code, said, back in (
                ("vi", "Mình chưa có ghi chú nào từ năm hai nghìn không trăm hai mươi lăm.",
                 "Short, plain spoken words. No lists, no markdown, no emoji."),
                ("vi", "Ghi chú sớm nhất của mình là từ cuối năm hai nghìn không trăm hai mươi sáu.",
                 "Say temperatures in Celsius unless asked for Fahrenheit."),
                ("en", "Giá khoảng một phẩy năm triệu.", "Never invent tool results.")):
            g, lines = rule_grams([prompt.system_message("You are Lamp.", languages.get(code), {"status": "ok"})["content"]])
            self.assertFalse(reads_rules(said, g, lines), said)
            self.assertTrue(reads_rules(back, g, lines), back)

    async def test_a_year_with_nothing_stored_says_what_the_notes_cover(self):
        out = None
        search = [{"name": "memory_search", "arguments": {"query": "năm 2025"}}]
        srv, mem = make([search, "Năm hai nghìn không trăm hai mươi lăm mình chưa ghi lại gì, ghi chú bắt đầu từ tháng mười hai."])
        await mem.add("test", "Người dùng thích cà phê sữa.", metadata={"created_at": "2026-12-01T03:00:00+00:00"})
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps({**START, "language": "vi", "timezone": "Asia/Ho_Chi_Minh"}))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": "năm 2025 mình đã kể gì với em?"}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertIn("ghi chú bắt đầu từ tháng mười hai", said)
        self.assertFalse(out[-1]["info"].get("no_answer_line"))
        self.assertFalse(out[-1]["info"].get("rules_dropped"))
        tool = next(m for m in srv.llm.calls[1] if m["role"] == "tool")
        self.assertIn("Nothing was told in năm 2025; the notes start Tue 1 Dec", tool["content"])

    def test_a_time_today_already_gone_by_is_marked_past(self):
        import datetime
        from voice_service.dates import mark_days, mark_pin_days, resolve
        now = datetime.datetime(2026, 12, 8, 14, 2)
        today = now.date()
        # 1b74 at 14:0x: "a team meeting today at ten AM" on 2 of 4.
        self.assertEqual(mark_pin_days("Team meeting 2026-12-08 at 10 AM with the team", today, "en", now),
                         "Team meeting 2026-12-08 (Tue 8 Dec, today, already past) at 10 AM with the team")
        self.assertEqual(mark_pin_days("Team meeting 2026-12-08 at 4 PM", today, "en", now),
                         "Team meeting 2026-12-08 (Tue 8 Dec, today) at 4 PM")
        self.assertEqual(mark_days("team meeting 10 AM today.", today, "en", now),
                         "team meeting 10 AM today (already past).")
        self.assertEqual(mark_days("Họp ngày 8/12 lúc 10 giờ sáng", today, "vi", now), "Họp ngày 8/12 (hôm nay, đã qua) lúc 10 giờ sáng")
        self.assertEqual(mark_days("Họp ngày 8/12 lúc 3 giờ chiều", today, "vi", now), "Họp ngày 8/12 (hôm nay) lúc 3 giờ chiều")
        self.assertEqual(mark_days("Dec 8 3 people came", today, "en", now), "Dec 8 (today) 3 people came")
        utc = datetime.datetime(2026, 12, 8, 7, 0, tzinfo=datetime.timezone.utc)
        self.assertEqual(resolve("năm 2025 mình đã kể gì với em?", utc, "Asia/Ho_Chi_Minh")[2], "năm 2025")
        self.assertIsNone(resolve("kế hoạch năm 2026 của mình là gì?", utc, "Asia/Ho_Chi_Minh"))
        self.assertEqual(resolve("what did I tell you last year", utc)[0].year, 2025)

    async def test_a_table_shaped_search_answer_is_said_as_words(self):
        # Petrol: Qwen wrote a long price table after a search (it can run into max_tokens).
        cite = [{"index": 1, "title": "Giá xăng dầu hôm nay", "url": "https://vnexpress.net/gia-xang", "cited": True}]
        table = ("Theo VnExpress hôm nay:\n| Loại | Giá |\n|---|---|\n| RON 95 | mười chín nghìn |\n"
                 "| E5 | mười bảy nghìn tám trăm |\n")
        out = await self._typed([{"say": table, "cite": cite}], "giá xăng hôm nay bao nhiêu?", lang="vi")
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertNotIn("|", said)
        self.assertNotIn("--", said)
        self.assertIn("RON 95, mười chín nghìn.", said)
        self.assertEqual(out[-1]["info"].get("citations")[0]["url"], "https://vnexpress.net/gia-xang")
        rules = self.last_llm.calls[0][0]["content"]
        self.assertIn("never a table or a list of prices, only the one or two figures asked", rules)

    def test_a_less_than_sign_is_text_not_a_tag(self):
        from voice_service.session import TagFilter, strip_markdown
        f = TagFilter()
        streamed = "".join(f.push(w) for w in ["x ", "< ", "5, ", "<3 ", "<str", "ong>", "ok", "</", "b>"]) + f.flush()
        self.assertEqual(strip_markdown(streamed), "x < 5, <3 ok")
        self.assertEqual(strip_markdown("<em>Yes</em>, it is."), "Yes, it is.")


    async def test_with_no_timer_tool_a_reminder_is_never_claimed_done(self):
        # A probe with tools: [] got "Sure, I'll remind you in ten minutes. Done." with nothing to set it.
        for lang, said_line, script in (
                ("en", "I can't set reminders or timers here.", "Sure, I'll remind you in ten minutes. Done."),
                ("vi", "Ở đây mình chưa đặt được lời nhắc hay hẹn giờ.", "Được, mình sẽ nhắc bạn sau mười phút. Xong rồi.")):
            srv, mem = make([script])
            ts = TestServer(srv.app())
            await ts.start_server()
            try:
                async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                    await ws.send_str(json.dumps({**START, "tools": [], "language": lang}))
                    await ws.receive(timeout=5)
                    await ws.send_str(json.dumps({"type": "input.text", "text": "remind me in ten minutes"}))
                    out, _ = await collect(ws)
            finally:
                await ts.close()
            said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
            self.assertIn(said_line, said, lang)
            self.assertNotIn("remind you", said)
            self.assertNotIn("sẽ nhắc", said)
            self.assertNotIn("Done", said)
            self.assertNotIn("Xong", said)
            self.assertEqual(said.count(said_line), 1)
            self.assertGreaterEqual(out[-1]["info"].get("no_tool_claim", 0), 2)
            rules = srv.llm.calls[0][0]["content"]
            self.assertIn("Say an action is done only when you called its tool", rules)
            self.assertIn("never that you noted it, nor that time has passed", rules)


    async def test_a_reminder_asked_with_no_tool_gets_one_line_and_nothing_made_up(self):
        # c8ab with tools: []: "I can't ... I've noted it down." and "It's been ten minutes since you asked, so
        # you might want to check the oven now." after the can't.
        script = "I can't set a reminder here. I've noted it down. It's been ten minutes since you asked, check the oven."
        out = await self._typed([script], "remind me in ten minutes to check the oven", tools=[])
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertEqual(said, "I can't set reminders or timers here.")
        self.assertTrue(out[-1]["info"].get("no_tool_ask"))
        # The span first and the remind word after it (eb3c: the vi turn got an honest answer, not the one line).
        out = await self._typed(["Mình không có công cụ đặt báo thức ở đây. Bạn tự đặt giờ nhé."],
                                "mười phút nữa nhắc mình uống nước nhé", tools=[], lang="vi")
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertEqual(said, "Ở đây mình chưa đặt được lời nhắc hay hẹn giờ.")
        # A memory question with "remind me" is not a reminder.
        out = await self._typed(["You planned a trip to Da Lat."], "remind me what I planned for next year", tools=[])
        said = " ".join(m.get("text", "") for m in out if m["type"] == "reply.text")
        self.assertEqual(said, "You planned a trip to Da Lat.")
        self.assertFalse(out[-1]["info"].get("no_tool_ask"))

    async def _typed(self, script, words, tools=None, lang="en"):
        srv, mem = make(script)
        ts = TestServer(srv.app())
        await ts.start_server()
        try:
            async with aiohttp.ClientSession() as http, http.ws_connect(ts.make_url("/v1/voice")) as ws:
                await ws.send_str(json.dumps({**START, "tools": TOOLS if tools is None else tools, "language": lang}))
                await ws.receive(timeout=5)
                await ws.send_str(json.dumps({"type": "input.text", "text": words}))
                out, _ = await collect(ws)
        finally:
            await ts.close()
        self.last_llm = srv.llm
        return out

    async def test_a_time_from_now_is_given_in_words(self):
        import datetime
        from voice_service.dates import later_line
        at = datetime.datetime(2026, 12, 8, 13, 3)
        # At 13:03 "mười phút nữa" was worked out as "hai giờ mười ba phút chiều".
        self.assertEqual(later_line("nhắc mình mười phút nữa nhé", at, "vi"), "mười phút nữa là một giờ mười ba phút chiều")
        self.assertEqual(later_line("sau hai tiếng", at, "vi"), "hai tiếng nữa là ba giờ lẻ ba phút chiều")
        self.assertEqual(later_line("nửa tiếng nữa", at, "vi"), "ba mươi phút nữa là một giờ ba mươi ba phút chiều")
        self.assertEqual(later_line("remind me in ten minutes", at), "in ten minutes it will be one thirteen PM")
        self.assertEqual(later_line("in an hour", at), "in one hour it will be two oh three PM")
        for none, lang in (("lúc ba giờ chiều", "vi"), ("back in a minute", "en"), ("what time is it", "en")):
            self.assertEqual(later_line(none, at, lang), "")
        out = await self._typed(["Okay."], "remind me in ten minutes")
        turn = self.last_llm.calls[0][-1]["content"]
        self.assertRegex(turn, r"\(In ten minutes it will be [a-z -]+ (AM|PM)\.\)")
        self.assertTrue(out[-1]["info"].get("later_line"))

    def test_vietnamese_years_and_decimal_amounts_read_right(self):
        from voice_service.session import fix_vi_decimals, fix_vi_year
        self.assertEqual(fix_vi_year("Hôm nay là tám tháng mười hai hai hai sáu, giá vàng", 2026)[0],
                         "Hôm nay là tám tháng mười hai năm hai nghìn không trăm hai mươi sáu, giá vàng")
        self.assertEqual(fix_vi_year("ngày tám tháng mười hai hai không hai sáu.", 2026)[0],
                         "ngày tám tháng mười hai năm hai nghìn không trăm hai mươi sáu.")
        self.assertEqual(fix_vi_year("tháng ba hai mươi người", 2026), ("tháng ba hai mươi người", 0))
        self.assertEqual(fix_vi_decimals("từ mười ba triệu ba đến mười ba triệu bảy triệu một chỉ")[0],
                         "từ mười ba phẩy ba đến mười ba phẩy bảy triệu một chỉ")
        self.assertEqual(fix_vi_decimals("khoảng mười ba triệu ba triệu")[0], "khoảng mười ba phẩy ba triệu")
        for keep in ("một trăm ba mươi ba triệu đến một trăm ba mươi bảy triệu", "mười ba triệu ba một chỉ",
                     "từ hai triệu ba đến hai triệu năm mươi nghìn"):
            self.assertEqual(fix_vi_decimals(keep), (keep, 0))
        self.assertIn("một phẩy năm triệu", languages.get("vi").numbers_rule)

    def test_glued_sentences_and_sites_are_spoken_apart(self):
        from voice_service.clauses import ClauseSplitter
        from voice_service.session import speak_sites
        split = ClauseSplitter(4)
        out = []
        for w in ["I'll ", "look ", "that ", "up ", "for ", "you.", "According ", "to ", "CafeF, ", "3.5 ", "a ", "chỉ."]:
            out += split.push(w)
        self.assertEqual(out + split.flush(), ["I'll look that up for you.", "According to CafeF, 3.5 a chỉ."])
        self.assertEqual(speak_sites("Theocafef hôm nay", "vi"), "Theo cafef hôm nay")
        self.assertEqual(speak_sites("TheoCafeF says", "en"), "Theo CafeF says")
        for keep in ("Theory of mind", "Theodore came"):
            self.assertEqual(speak_sites(keep, "en"), keep)

    def test_a_pin_says_the_day_it_was_written_and_its_tomorrow_from_then(self):
        import datetime
        import os
        import tempfile
        from voice_service.dates import mark_relative
        from voice_service.short_term import ShortTerm
        today, written = datetime.date(2026, 12, 8), datetime.date(2026, 12, 7)
        self.assertEqual(mark_relative("Team meeting tomorrow at ten", written, today),
                         "Team meeting tomorrow (Tue 8 Dec, today) at ten")
        self.assertEqual(mark_relative("Họp nhóm hôm nay lúc mười giờ", written, today, "vi"),
                         "Họp nhóm hôm nay (thứ hai 7/12, hôm qua, không phải hôm nay) lúc mười giờ")
        self.assertEqual(mark_relative("tomorrow", today, today), "tomorrow")
        # A date in the text is what its "today" means; a mark already there is not marked again.
        self.assertEqual(mark_relative("2026-12-08 1:19 AM: meeting 10 AM today", written, today),
                         "2026-12-08 1:19 AM: meeting 10 AM today")
        from voice_service.dates import mark_days, mark_pin_days
        # eb3c dump: ISO dates had no mark, and stored marks nested ("Dec 8 (today (Mon 7 Dec, yesterday, ...))").
        self.assertEqual(mark_pin_days("Team meeting 2026-12-07 at 10 AM", today),
                         "Team meeting 2026-12-07 (Mon 7 Dec, yesterday, not today) at 10 AM")
        self.assertEqual(mark_days("meeting (Dec 8 (today (Mon 7 Dec, yesterday, not today)), 10 AM)", today),
                         "meeting (Dec 8 (today), 10 AM)")
        self.assertEqual(mark_days("launch on 2026-12-04 (today)", today), "launch on 2026-12-04 (4 days ago)")
        st = ShortTerm(os.path.join(tempfile.mkdtemp(), "st.sqlite"))
        st.pin("bench-u", "Team meeting today at ten")
        st.db.execute("UPDATE items SET created=?", (written.isoformat(),))
        told = st.told("bench-u", today, "en")
        self.assertIn("- (written Mon 7 Dec, yesterday, not today) Team meeting today "
                      "(Mon 7 Dec, yesterday, not today) at ten", told)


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
