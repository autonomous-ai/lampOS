# Lamp voice service (server side)

One WebSocket per conversation. The client (a lamp, the demo page or the replay client) streams microphone audio up
and plays the audio that comes down; everything between runs on the server:

```
mic PCM16 16 kHz ─► /v1/voice ─► relay Deepgram nova-3 (streaming, Finalize at the verdict)
                       ├─► Silero VAD + Smart Turn v3.2 (end of turn, lamp parity timers)
                       ▼
                  turn manager ─► Qwen4-35B-A3B (SGLang, OpenAI API, thinking off, tools)
                       │             system prompt: rules + short-term memory (SQLite) + the recent thread
                       │             client tools ─► tool.call / tool.result   server tools ─► memory_search, remember, web_search (stub)
                       ▼ clauses (first at 4 words, then sentences)
                  relay ElevenLabs (per-clause HTTP stream, pcm_24000) ─► PCM16 24 kHz down
session end / 45 s idle / 45 s after a close ─► memory loop (<= 6 rounds: search, remember, update, forget,
                                                 note, pin/unpin short-term)
```

Python and server-side, so it lives here, not in `lampOS/` (lampOS/AGENTS.md:103 keeps Python out of lampOS).
The behaviour constants follow the lamp (origin/lamp-voice, lampOS/crates/voice) and sit in one place,
`voice_service/config.py` `Behaviour`. The protocol is described in `voice_service/protocol.py` and `session.py`.

## Run

```
# on a server, with RELAY_KEY in ~/.config/voice-bench/env (read by run.sh, never printed)
VOICE_LLM_URL=http://<llm-host>:9090/v1 PY=/path/to/venv/bin/python ./run.sh configs/demo.json
# serves / (demo page) and /v1/voice on :18440
```

Needs: `aiohttp`, `httpx`, `numpy`, `onnxruntime`, `transformers` (Smart Turn's feature extractor), `mem0ai`,
`qdrant-client`, `fastembed`, and a Qdrant at 127.0.0.1:6333. Smart Turn v3.2's ONNX is read from the
Hugging Face cache (`pipecat-ai/smart-turn-v3`). Silero VAD's ONNX (`silero_vad.onnx` from the `silero-vad`
wheel, MIT) goes in `models/` (not committed). mem0's PostHog telemetry is switched off.

## Demo page

`/` serves `web/index.html`: mic in (echo cancellation and noise suppression on, an AudioWorklet down to 16 kHz
PCM16), audio out through one AudioContext with a 60 ms jitter buffer, flushed on `reply.cancel`; a language picker
(en/vi); client tools `read_camera` (camera opened only on the call, one JPEG frame, long side <= 1024, a
"camera used" mark), `calculate` (a small parser, never eval), `get_time` and `set_timer`. The page opens its
WebSocket on its own host, so it works behind an HTTPS proxy (`getUserMedia` needs https or localhost).

## Web search

`web_search` is a stub unless the model upstream is a search layer that answers it itself (`VOICE_LLM_URL` pointing at
the layer). The layer's sources arrive on the last chunk as `citations`; the service passes up to five http(s) links
to the client in `reply.end.info.citations` (the demo page shows them under the answer, never spoken). The rules ask
for the site and freshness in a few spoken words, the number plainly when the results hold it, a price in the unit
its result gives (1 lượng = 10 chỉ), and Celsius. Questions about the person's own life, plans or past talks go to
`memory_search`, never `web_search`; memories are brought up only when they help answer, never as an unasked
comparison.

## Measure

The relay's TTS has a daily limit per key, shared with the demo. Text-only runs (gates, recall sets, summaries)
set `"relay": {"tts_mode": "off"}` in their config: no TTS request, 100 ms of silence per word, so replies flow as
usual and first-word times stay comparable; first-audio times are then not real.

A TTS failure (the relay's daily limit answers 429) never swallows a reply: its text is still sent, clause by clause,
with no audio, and the client gets a non-fatal `error` with code `tts_failed` once per reply.

```
python -m client.seed --config configs/demo.json --tasks tasks50.jsonl --lang en     # synthetic facts per task
python -m client.replay --inputs inputs --lang en --n 50 --memory-users --out results/replay-en.jsonl
python -m client.tts_compare --n 10            # relay TTS first audio: HTTP stream vs socket
python -m client.seed --config configs/demo.json --tasks tasks50.jsonl --lang en --delete
```

Memory search rule (50 en replay turns, 38 needing a stored fact, answers judged against the reference):
the rule in `prompt.py` got 28/38 fact turns right at 0.72 searches a turn (first audio sent p50 1409 ms).
Telling the model that its memory is already in context cut it to 17/38 (0.30 searches a turn), and adding
"search before saying you do not know" still got 16/38, with no latency gain, so the rule stays.
The line on answering from known facts ("say only what a fact states ... say you do not remember that detail")
scored best of three on 1,000 typed recall questions by correct - 2 x wrong: 65.6% correct, 13.8% wrong, 38.0
(no line 34.7, an earlier wording 36.4).

Questions about a time ("last night", "last week", "on Monday", "hôm qua", "tối qua") read memory by date as well
as by meaning (`voice_service/dates.py`): the items stored in that span come first, oldest first, and every fact the
model sees carries the day it was stored. `session.start` may send `timezone` (IANA name; the demo page sends the
browser's); otherwise `memory.timezone` applies.

Every turn ends with today's date and time in the person's zone (Vietnamese sessions: `(Hôm nay: thứ Ba, 8/12/2026; hôm qua: thứ Hai, 7/12.)`
then `(Bây giờ là 12 giờ 39 phút đêm.)`); a time question gets the time already in words, to be said as it is
("một giờ lẻ một phút đêm"), and a Vietnamese time answer is held to the hours, minutes and part of the day given.
A spoken Vietnamese year that ends in this, last or next year but is misread ("hai nghìn hai mươi hai mươi sáu") is
put back as "hai nghìn không trăm hai mươi sáu"; a number with hundreds of its own is left alone. A year read digit
by digit after a month ("tháng mười hai hai hai sáu") and a decimal amount read as two ("mười ba triệu ba đến mười
ba triệu bảy triệu") are put back too ("tháng mười hai năm hai nghìn ...", "mười ba phẩy ba đến mười ba phẩy bảy
triệu").
Markdown marks and HTML tags in the model's text (`<strong>`, a `<details>` box, whose `<summary>` label is
dropped) are never spoken nor sent as reply text; a `<` not followed by a letter or `/` stays text.
A markdown table is said as its rows' cells with commas (the `|---|` rule line dropped); the search rule asks for
one or two figures, never a table or a list of prices.
Chinese, Japanese or Korean characters in a reply in another language are taken out before speech and reply text
(`info.cjk_dropped`): CJK numerals become digits ("九九九九", "九千九百九十九" -> 9999; a Vietnamese 9999 is said
"bốn số chín"), CJK punctuation its ASCII mark; the en and vi rules say never to write them.
A timer or reminder asked for, or claimed, on a turn whose client sent no timer or reminder tool is never claimed:
the answer is one line saying it cannot be done here, with nothing after it ("I've noted it down.", a made-up
"it's been ten minutes") (`info.no_tool_ask`, `info.no_tool_claim`). "Remind me what I planned" is a memory
question, not a reminder.
A span from now in the person's words ("in ten minutes", "mười phút nữa") adds a line with that time in words
(`(Mười phút nữa là một giờ mười ba phút chiều.)`), so the model never adds it up itself (`info.later_line`).
A site said by its domain is spoken by its name ("cafef.vn" -> "cafef"), and a "Theo" or "from" glued to it gets
its space back (in Vietnamese any glued "Theocafef"); emails and paths are left as written. A sentence end glued
to the next sentence ("for you.According to") gets its space in the clause splitter.
A short-term pin is told with the day it was written and how far that is ("written Mon 7 Dec, yesterday, not
today"), and its "today" or "tomorrow" are read from that day; facts get the same from the time they were stored
(a bare stored date is the server's day, so it is not used). A text with a date of its own keeps its "today" as
it is. ISO dates ("2026-12-07") are marked like any other date, except a "2026-12-07:" stored-day prefix; a day
mark already in stored text ("(today)" from the day it was written, nested ones too) is taken out before today's
marks go in. A reminder asked as a span from now beside a remind word ("mười phút nữa nhắc mình ...") counts
as a reminder ask too.
A time today that has already gone by is marked past on the fact or pin itself ("Team meeting 2026-12-08
(Tue 8 Dec, today, already past) at 10 AM", "10 AM today (already past)", vi "đã qua"); pins are marked when
the session starts. A question about a past year ("năm 2025 mình đã kể gì?", "last year") reads what was told
that year; when nothing was, the notes and the `memory_search` result say what span the notes cover. Examples in
brackets in the rules are never counted as a read-back of the rules (a rightly read year was dropped as one).
The facts found for a turn go in a system block of their own before it, headed "Notes from earlier talks. Not
today.", never in the person's message beside the date line. A date inside a fact, a pin or a `memory_search` result
is followed only by how far it is from today ("launches on December 10th (in 2 days)", "Tối 20/11 (18 ngày
trước)"). A first turn that asks about today (or has no words) gets only the notes dated today or tomorrow.

The replay client streams each WAV at real-time pace in 20 ms frames, answers tool calls, and reports end of speech
-> first audio from its own clock and from the server's marks (`reply.end.marks`, ms from the server's speech end).

## Tests

```
python -m unittest discover -s tests      # the loop in one process with stand-ins (no network)
```
