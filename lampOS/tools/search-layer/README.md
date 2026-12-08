# Search layer

An OpenAI chat-completions proxy that sits in front of a model server (SGLang with Qwen in our
runs) and adds web search to the turns that ask for it.

- **Search turns:** a request with `"web_search": true`, or with a tool named `web_search`, gets
  the layer's web_search tool. When the model calls it, the layer runs the search, hands the
  results back as the tool result and lets the model go on.
  - The caller sees one stream with one id.
  - The last chunk carries `citations`.
- **Every other request** is relayed byte for byte, unparsed.

## Files

| File | What it is |
|---|---|
| `server.py` | The layer (Starlette + httpx). All behaviour and settings. |
| `places.py` | Place names used to drop "now" results about another city or country. |
| `launch.py` | Starts uvicorn on `SL_HOST:SL_PORT` plus any `SL_EXTRA_BINDS`, in one process. |
| `run.sh` | Builds the image and (re)starts one container. Reads `layer.env`. |
| `layer.env.example` | Every address and port the layer needs. Copy it and fill it in. |
| `Dockerfile`, `requirements.txt` | The image. |
| `test_server.py` | Unit tests. No network: Serper, SearXNG and the model are stubbed. |
| `bench.py`, `threesearchbench.py`, `splitbench.py`, `racebench.py`, `breakertest.py`, `replay5.py`, `voicecheck.py` | Measuring scripts. They send real traffic: see "Serper credits". |
| `facts.jsonl`, `facts6.jsonl` | Fixed "who won 2026" questions with reference answers, for the benches. |

## Run

1. Copy `layer.env.example` to `~/.config/search-layer/layer.env` (or set `SL_ENV_FILE`) and fill
   in the addresses. No address or port is built into the code.
2. Put the Serper key in `~/.config/search-layer/env` as `SERPER_API_KEY=...`, mode 600.
   - The layer re-reads it when the file changes, so no restart is needed.
   - A key file that others can read is not used.
   - The key is never logged.
3. Run `./run.sh`. `SL_NAME`, `SL_IMAGE`, `SL_HOME` (the data folder) and `SL_LIVE_NAME` pick the
   container, image, data folder and which container counts as live.

Tests: `SL_KEY_FILE=/nonexistent python3 -m pytest -q test_server.py`

## Endpoints

| Path | What it does |
|---|---|
| `POST /v1/chat/completions` | Search turns are handled; all else is relayed. |
| `GET /layer/health` | Mode, switch, router state, call counts, Serper mode and billed calls. No Serper call. |
| `GET /layer/selftest` | Key file present and mode 600, Serper mode, SearXNG check. The billed Serper check runs only with `?serper=1` and only in real mode. |
| `GET /layer/searchtest?q=...&mode=...` | One search, timing and provider only (a billed call in real mode). |
| anything else | Relayed to the model server. |

Only callers in `SL_ALLOW` are served.

## Routing (`SL_MODE`)

- **`serper`:** Serper first; SearXNG when Serper fails.
- **`race`:** both at once; the first answer with results wins.
- **`split`:** the mode used live.
  - The first search of a round goes to Serper; the others go to SearXNG.
  - A SearXNG search that fails, times out or comes back empty is run again on Serper.
  - After `SL_BREAKER_FAILURES` SearXNG failures in a row, everything goes to Serper for
    `SL_BREAKER_SECONDS`. Later searches also skip a SearXNG that failed in the last 5 minutes.
  - Answers are cached by query for `SL_CACHE_SECONDS`.
  - Gold and petrol questions also run a fixed local query. A second weather search for the same
    city reuses the first one's pages.

**Serper out.** HTTP 402, 401 or 403, or a quota or credits message, marks Serper out:
- Every search goes to SearXNG. If SearXNG fails too, the model is told web search is unavailable.
- One probe search runs every `SL_SERPER_PROBE_SECONDS`.
- A new key clears the state at once.

**Switch.** `SL_SEARCH=off` in the switch file (`SL_SWITCH_FILE`, default `switch` next to the key
file) turns the layer into a pure pass-through. The `web_search` flag and tool are stripped. The
file is re-read on change, with no restart.

## Serper credits: real, replay, record (`SL_SERPER`)

| Mode | What it does |
|---|---|
| `real` | Serper itself. `run.sh` defaults only the live copy to this. |
| `replay` | Answers from saved Serper responses in `SL_SERPER_FILE`. Nothing is sent to Serper: 0 credits. `run.sh` defaults every other copy to this. |
| `record` | Calls Serper and appends each answer to the file. Needs `SL_SERPER_BUDGET`. |

**How replay matches:**
- It looks up endpoint, query and `num`.
- Failing that, it takes the closest recorded query that shares most of its words (Jaccard ≥
  `SL_REPLAY_MATCH`, default 0.6).
- A `/news` miss falls back to the `/search` recording.
- A query with no match is answered as "web search unavailable". It is never sent to Serper and
  never marks Serper out.

**Off in replay:** hedges, the keep-warm ping and probes.

**Budget (`SL_SERPER_BUDGET`):** caps the billed calls one process may make in real or record mode.
- Over the cap, Serper counts as out.
- In record mode, 0 means no calls at all.
- `/layer/health` shows billed calls, budget left, recordings, hits and misses.

Other Serper settings:
- **`SL_SERPER_HEDGE`:** after this many seconds without an answer, a second identical request is
  sent. That is a second billed call; `0` turns it off.
- **`SL_SERPER_PING_SECONDS`:** a keyless GET to Serper's base URL keeps the connection warm. It is
  not billed.
- **`SL_SERPER_NEWS=1`:** sends news-type queries to `/news`.

## Answers

- **No answer:** a searched turn that ends with no words gets one fixed sentence in the caller's
  language. It is never empty.
- **Retries before that:**
  - If a round writes no words, the layer retries once without tools and with
    `chat_template_kwargs.enable_thinking=false`.
  - If the last search round writes its tool call as text, the layer retries once without tools.
    That retry adds a short user turn: "Answer my question now from the search results above, in
    plain words. No more searches."
- **Cut off by `max_tokens`:** words already written are kept and streamed as written, with
  `finish_reason: length`.
- **Caller settings:** the caller's own settings (`chat_template_kwargs`, `max_tokens`, ...) are
  carried into every round the layer makes.

## Results the layer reshapes

- **"Now" questions:** weather, prices and "today" questions drop results older than `SL_NOW_DAYS`
  and pages about another place. Climate or monthly pages, weather snapshots and repeated MSN cards
  are cut. Pages showing current conditions rank ahead of day forecasts.
- **Petrol:**
  - An article dated today that announces a price change "from 15h" wins.
  - Before that hour, it is labelled "not happened yet" and the price tables are labelled as the
    price now.
  - After that hour, the tables are labelled as no longer current.
- **Vietnamese:** "9999" gold is written so it is read out right.

## Logs

- **`SL_TIMING_LOG`:** one JSON line per search turn: timings, providers, a UTC timestamp and a
  10-character question hash. No message text.
- **`SL_DEBUG_LOG`:** for test copies only. Queries, sources, answers and a per-round log (finish
  reason, answer length, reasoning length).
  - It holds what people asked, so it is never turned on for a live copy.
  - Never commit it.

## Known open items

- **A live petrol miss.** A live petrol turn (the caller sends thinking off and `max_tokens`
  400) ended in the no-answer sentence.
  - Its timing row shows 4 short rounds and 2 text-written tool calls.
  - So it was the model writing its search call as text past the round cap, not thinking eating
    the cap. The layer does carry the caller's `chat_template_kwargs` into every round; a test
    covers it.
  - The fix is the "answer now" user turn on the last no-tools retry. It has unit tests but has
    not yet been run against the model.
- **Replay recordings.** The starter recordings were built from test-copy debug logs: each query
  maps to its turn's filtered sources, not to Serper's full answer. Real recordings need a budget.
  Dated results go stale after `SL_NOW_DAYS`.
