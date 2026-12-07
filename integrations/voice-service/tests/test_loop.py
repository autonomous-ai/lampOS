"""The whole loop in one process with stand-ins: scripted model, tone TTS, a fake STT, dict memory, fixed Smart Turn.
Run: python -m unittest discover -s tests (from integrations/voice-service)."""
import asyncio
import json
import time
import unittest

import aiohttp
import numpy as np
from aiohttp.test_utils import TestServer

from voice_service import config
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


class BargeTest(unittest.IsolatedAsyncioTestCase):
    """Speech over the reply: yield (pause), then commit the cut-in or resume from the played point."""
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
