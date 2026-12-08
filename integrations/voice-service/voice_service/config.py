"""Service config: one JSON file (configs/*.json). Keys are never in it: the relay key is read from the environment
(RELAY_KEY, set from ~/.config/voice-bench/env by the start script) and never printed or logged.

`behaviour` holds every voice-behaviour constant in one place. They match what the lamp does today
(lamp parity: origin/lamp-voice code and its product switch values).
"""
import json
import os
from dataclasses import dataclass, field, fields, is_dataclass


@dataclass
class Behaviour:
    """Lamp parity constants (origin/lamp-voice: lampOS/crates/voice, product unit values)."""
    parity_checked: bool = True
    vad: str = "silero"               # "silero" (real rooms: noise, AGC, echo) | "energy" (tests only)
    vad_model: str = "models/silero_vad.onnx"
    vad_on: float = 0.7               # stricter than Silero's 0.5: office chatter stays below it
    vad_off: float = 0.35
    vad_energy: float = 300.0         # the "energy" VAD: RMS of a 20 ms frame (PCM16); misses pauses in a real room
    # End of turn, all languages.
    likely_end_ms: int = 200          # pause -> ask Smart Turn v3.2
    verdict_late_ms: int = 500        # a verdict later than this after the ask is ignored
    p_high: float = 0.9
    p_low: float = 0.5
    commit_high_ms: int = 400         # p >= p_high and the line has >= high_min_speech_ms of speech
    high_min_speech_ms: int = 500
    commit_high_short_ms: int = 600   # p >= p_high on a shorter line
    mid_end_ms: int = 1200            # p_low <= p < p_high
    low_end_ms: int = 1500            # p < p_low
    no_verdict_ms: int = 600
    unfinished_extra_ms: int = 1300   # a line ending on a joining word or um/uh waits this much more
    restart_overlap: float = 0.8      # final text vs started text: below this token overlap, restart once
    # "final": the model starts on Deepgram's Finalize answer (asked at the 200 ms pause); "interim": it starts
    # speculatively at the verdict on the interim text (measured: about half the turns then restarted from the
    # final text, each a wasted model + relay TTS call, for no gain).
    start_on: str = "final"
    # Barge-in: speech over the reply confirmed (70 ms, then 60 ms clear); no resume.
    # Speech over an audible reply (lamp duplex.rs, with a stricter commit): YIELD (pause the audio, keep its place)
    # at yield_ms of speech (yield_early_ms in the reply's first yield_early_s). COMMIT the cut-in on cut_in_words
    # STT word(s) that are neither backchannels nor our own echo, or a stop word, once cut_in_min_speech_ms of
    # speech was heard. Never resume while the person talks: when they stop (likely_end_ms), the STT is asked to
    # finalize, and the reply RESUMES from the played position only when that answer has no real word, or when
    # none comes within resume_max_ms.
    yield_ms: int = 70
    yield_early_ms: int = 100
    yield_early_s: float = 1.2
    # barge_final_words OFF (default): the earlier rules: COMMIT at cut_in_speech_ms of speech since the yield AND
    # cut_in_words interim words (not backchannels, not echo), or at once on a stop word; RESUME after
    # resume_still_ms of stillness, or at the latest resume_max_ms after the speech ended. ON: the final-words
    # rules above, with the final_* values.
    barge_final_words: bool = False
    cut_in_speech_ms: int = 500
    cut_in_words: int = 2
    resume_still_ms: int = 400
    final_cut_in_words: int = 1
    cut_in_min_speech_ms: int = 250
    resume_max_ms: int = 1500
    # Self-echo gate (echo.py): Silero speech counts over a playing reply only above the reply's own expected echo.
    echo_gate: bool = True
    echo_margin_db: float = 6.0
    final_echo_margin_db: float = 4.0
    # Pausing the reply is cheap (it resumes when no word comes): the pause counts speech above the expected echo
    # with this smaller margin, so a short quiet word still pauses it; the cut-in itself still needs a real word.
    echo_yield_margin_db: float = 0.0
    # An empty STT final after this much speech heard in the pause asks for one more final before resuming.
    resume_refinal_ms: int = 300
    echo_lag_ms: int = 300
    # A turn opens only after this much speech (a short burst of chatter opens none).
    turn_min_speech_ms: int = 250
    stop_max_words: int = 6           # a spoken stop this short, over the reply or within stop_after_s after it
    stop_after_s: float = 3.0
    wait_cue_s: float = 1.5           # "Hmm." when no model text this long after the commit
    wait_cue_gain: float = 0.5
    tool_ack: dict = field(default_factory=lambda: {"status": "sent"})   # fire-and-forget tools (set_timer)
    tool_error: str = "That part of me is not running right now, so I could not do it."
    tool_timeout_s: float = 30.0      # fire-and-forget tools: after this, the result is logged as unknown
    wait_tool_timeout_s: float = 5.0  # awaited tools (x-wait_result): read_camera, calculate, get_time
    tool_failed_speak: str = "now"
    max_rounds: int = 4
    first_clause_words: int = 4
    session_idle_s: float = 45.0      # then the remember job
    socket_close_grace_s: float = 45.0


@dataclass
class LLM:
    # The OpenAI-compatible base URL (e.g. http://<llm-host>:9090/v1): from VOICE_LLM_URL, no default host.
    url: str = field(default_factory=lambda: os.environ.get("VOICE_LLM_URL", ""))
    model: str = "qwen/qwen4-35b-a3b"
    key_env: str = ""                 # empty: no Authorization header
    extra_body: dict = field(default_factory=lambda: {"chat_template_kwargs": {"enable_thinking": False}})
    remember_extra_body: dict = field(default_factory=lambda: {"chat_template_kwargs": {"enable_thinking": False}})
    # A cap per round. With none (the lamp sends none) a model stuck repeating itself ran on for 19 and 40 minutes
    # (a 1M-token context), every repeat dropped by the repeat gate, so the turn hung silent. 400 tokens is about a
    # minute of speech.
    max_tokens: int | None = 400
    remember_max_tokens: int = 2000  # the end-of-session memory loop's rounds
    temperature: float = 0.3
    timeout_s: float = 30.0


@dataclass
class Relay:
    base: str = "https://campaign-api.autonomous.ai/api/v1/ai/v1"
    key_env: str = "RELAY_KEY"
    stt_model: str = "nova-3-general"
    stt_endpointing_ms: int = 300     # as the lamp sends it (net/stt.rs)
    finalize_timeout_s: float = 1.5
    key_terms: list = field(default_factory=lambda: ["Lamp", "Stop", "Wait", "Hold on", "Hang on", "Enough", "Pause"])
    tts_mode: str = "ws"              # "ws": ElevenLabs socket via the relay (default); "http": per-clause stream;
                                      # "off": no TTS request, silent audio (text-only gate runs)
    tts_speed: float = 1.0
    # Load tests without the relay: no STT (typed turns only) and a tone for TTS; the model and memory stay real.
    stand_in: bool = False


@dataclass
class Memory:
    kind: str = "mem0"                # "mem0" | "dict" (tests) | "off"
    qdrant_host: str = "127.0.0.1"
    qdrant_port: int = 6333
    # One collection for all languages; VOICE_MEM_COLLECTION overrides the name on a server.
    collection: str = field(default_factory=lambda: os.environ.get("VOICE_MEM_COLLECTION", "voice_service"))
    embedder: str = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2"
    dims: int = 384
    top_k: int = 5
    search_deadline_s: float = 0.3
    prefetch_debounce_s: float = 0.15
    duplicate_score: float = 0.9
    # Per-turn prefetch on STT partials: off; long-term memory is reached only through memory_search.
    prefetch: bool = False
    # The person's timezone when session.start sends none (for "yesterday", "last week": see dates.py).
    timezone: str = "UTC"
    # Items read by date for a question about a time ("what did we talk about last night"), oldest first.
    date_k: int = 20


@dataclass
class Config:
    host: str = "0.0.0.0"
    port: int = 18440
    client_tokens_env: str = ""       # comma-separated tokens in this env var; empty: no auth (LAN bench only)
    metrics_path: str = "metrics.jsonl"
    data_dir: str = "data"            # short-term memory (SQLite, 0600)
    web_search: str = "stub"          # no provider yet (open question 4)
    web_search_stub_delay_s: float = 1.0
    behaviour: Behaviour = field(default_factory=Behaviour)
    llm: LLM = field(default_factory=LLM)
    relay: Relay = field(default_factory=Relay)
    memory: Memory = field(default_factory=Memory)


def _fill(cls, data: dict):
    obj = cls()
    known = {f.name: f for f in fields(cls)}
    for k, v in (data or {}).items():
        if k.startswith("_"):
            continue
        if k not in known:
            raise ValueError(f"unknown config key {cls.__name__}.{k}")
        cur = getattr(obj, k)
        setattr(obj, k, _fill(type(cur), v) if is_dataclass(cur) else v)
    return obj


def load(path: str | None) -> Config:
    if not path:
        return Config()
    with open(path) as f:
        return _fill(Config, json.load(f))
