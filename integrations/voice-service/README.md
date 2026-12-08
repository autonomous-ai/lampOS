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

Every turn ends with today's date and time in the person's zone (Vietnamese sessions: the whole line in Vietnamese,
24-hour with the part of the day, no year); a time question gets the time already in words, to be said as it is.
A date inside a fact, a pin or a `memory_search` result is followed by its weekday and how far it is from today
("launches on December 10th (Thu 10 Dec, in 2 days)"), so a stored event's day is never taken for today.

The replay client streams each WAV at real-time pace in 20 ms frames, answers tool calls, and reports end of speech
-> first audio from its own clock and from the server's marks (`reply.end.marks`, ms from the server's speech end).

## Tests

```
python -m unittest discover -s tests      # the loop in one process with stand-ins (no network)
```
