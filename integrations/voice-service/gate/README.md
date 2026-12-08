# Gate tools for voice-service candidates

Text-only checks used to compare a candidate build with the live build before a
deploy. Every run is typed (no microphone, TTS off in the test copy); never
point a test copy at a real TTS relay or a billed web-search key.

| File | What it does |
|---|---|
| `run.py serve --config X` | Starts a test copy of the voice service with memory writes switched off (reads a copied store only). `RECALL_CODE` names the voice-service checkout to load; it defaults to the parent folder. |
| `run.py ask --url ws://.../v1/voice --questions Q --answers A` | Asks each question in its own session and writes the reply text, `reply.end` info (citations, tools, dropped pieces) and timing marks (`first_audio_sent`, `total_ms`). `--timezone` sets the session's zone, used to stand in for a night hour. |
| `judge.py grade` | Grades recall answers (correct / partly / dont_know / wrong) with an LLM judge plus a token match. |
| `gen.py`, `summ_q.py`, `conflicts.py` | Build recall and summary questions from synthetic conversations (`--src` with `convs.jsonl`, `plan.jsonl`, `bible.json`). |
| `vscore.py A.jsonl [B.jsonl]` | Scores Vietnamese session openers: PASS = no wrong date, no wrong "today is <event>", not broken, no remark about the hour. |
| `tt.py --url ...` | Reminder check: "remind me in 10 minutes ..." with no tools (must say it can't, in one line, with no claim) and with `set_timer` (must call it). |
| `yes_test.py --url ...` | Two turns: the lamp offers a timer, the person says a short "yes"; does `set_timer` follow? |
| `fake429.py PORT`, `tts429.py` | A local TTS stand-in that always answers 429, and typed turns against it: every reply's text must still arrive. |
| `facts_for.py` | Prints the facts memory prefetch would put in the prompt for each question (read-only). |

`questions/` holds the question sets: `norm10` (ordinary turns, for timing),
`vopen10` (openers), `vt5`/`vtime10` (time asks), `chat5`/`yr3` (personal-year
and other-year questions), `facts6` (who-won, with expected answers), `gold4`,
`b5`, `rp` (current facts that need web search).

Users: the tools default to `bench-gate`. A copy started by `run.py serve`
never writes memory, so the store it reads is unchanged after a run.
