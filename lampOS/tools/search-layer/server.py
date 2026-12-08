"""Search layer: an OpenAI chat-completions proxy in front of SGLang that adds web search.

A request that asks for search (``"web_search": true`` or a tool named ``web_search``) gets the
layer's own web_search tool. When the model calls it mid-answer, the layer holds the call back,
asks Serper and/or SearXNG, feeds the top results back as the tool result and lets the model
continue. The caller sees one stream (one id) with the answer, and a last chunk that carries
``citations``. Any other request is relayed as bytes, unparsed.

Settings come from the environment (see ``Settings`` and README.md). The timing log holds timings
and a short question hash, never message text; the debug log (SL_DEBUG_LOG, for test copies only)
holds queries, sources and answers.
"""

from __future__ import annotations

import asyncio
import datetime as dt
import ipaddress
import json
import logging
import os
import re
import time
from collections.abc import AsyncIterator
from dataclasses import dataclass, field
from typing import Any

import httpx
from starlette.applications import Starlette

from places import matches as place_matches
from places import places
from starlette.requests import Request
from starlette.responses import JSONResponse, Response, StreamingResponse
from starlette.routing import Route

try:
    import orjson

    def loads(data: bytes | str) -> Any:
        return orjson.loads(data)

    def dumps(obj: Any) -> bytes:
        return orjson.dumps(obj)
except ImportError:  # pragma: no cover - orjson is in requirements.txt

    def loads(data: bytes | str) -> Any:
        return json.loads(data)

    def dumps(obj: Any) -> bytes:
        return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode()


log = logging.getLogger("search-layer")
logging.getLogger("httpx").setLevel(logging.WARNING)  # its INFO lines name every request

TOOL_NAME = "web_search"
# Hop-by-hop headers and the ones httpx sets itself are not copied either way.
SKIP_HEADERS = {"host", "content-length", "connection", "keep-alive", "transfer-encoding", "accept-encoding"}
SKIP_RESPONSE_HEADERS = {"content-length", "connection", "keep-alive", "transfer-encoding", "content-encoding"}


@dataclass(frozen=True)
class Settings:
    # Addresses come from the environment only (see layer.env.example): the model server the layer
    # fronts, and an optional SearXNG ("" = none, Serper only).
    upstream: str = os.environ.get("SL_UPSTREAM", "")
    searxng: str = os.environ.get("SL_SEARXNG", "")
    serper_url: str = os.environ.get("SL_SERPER_URL", "https://google.serper.dev/search")
    key_file: str = os.environ.get("SL_KEY_FILE", os.path.expanduser("~/.config/search-layer/env"))
    results: int = int(os.environ.get("SL_RESULTS", "5"))
    snippet_chars: int = int(os.environ.get("SL_SNIPPET_CHARS", "300"))
    max_rounds: int = int(os.environ.get("SL_MAX_ROUNDS", "2"))
    search_timeout: float = float(os.environ.get("SL_SEARCH_TIMEOUT", "4.0"))
    timezone: str = os.environ.get("SL_TZ", "Asia/Ho_Chi_Minh")
    allow: tuple[str, ...] = tuple(
        a.strip() for a in os.environ.get("SL_ALLOW", "127.0.0.1/32,::1/128").split(",") if a.strip()
    )
    timing_log: str = os.environ.get("SL_TIMING_LOG", "")
    # "serper" (default: Serper, SearXNG only when Serper fails) or "race" (both at once, first
    # non-empty answer wins). Read once at start; run.sh passes SL_MODE.
    mode: str = os.environ.get("SL_MODE", "serper")
    # Split mode: the first search of a round goes to Serper,
    # the others to SearXNG; a SearXNG search that errors, times out or is empty is re-run on
    # Serper; after a run of SearXNG failures everything goes to Serper for a while.
    searxng_timeout: float = float(os.environ.get("SL_SEARXNG_TIMEOUT", "1.5"))
    breaker_failures: int = int(os.environ.get("SL_BREAKER_FAILURES", "3"))
    breaker_seconds: float = float(os.environ.get("SL_BREAKER_SECONDS", "300"))
    cache_seconds: float = float(os.environ.get("SL_CACHE_SECONDS", "180"))
    # A Serper search with no answer after this many seconds gets a second, identical request; the
    # first to answer wins (Serper's p95 is ~2.6 s, and one in ~50 reads timed out at 4 s). 0 = off.
    # "Now" questions drop results that name only another city or country than the one asked.
    place_filter: bool = os.environ.get("SL_PLACE_FILTER", "1") != "0"
    # Vietnam gold: after the local query answers, how long the asked query may still take to join.
    pair_grace: float = float(os.environ.get("SL_PAIR_GRACE", "0.3"))
    serper_hedge: float = float(os.environ.get("SL_SERPER_HEDGE", "2.5"))
    # "Now" questions (weather, prices, "today"): results dated more than this many days back
    # are dropped, so an old article cannot be read out as today's figure.
    now_days: int = int(os.environ.get("SL_NOW_DAYS", "2"))
    # For an undated result of a "now" question, read the page itself for its date (meta tags,
    # JSON-LD), all pages at once, within this time limit. Off by default (SL_PAGE_DATES=1 turns
    # it on): measured, it took the full 0.8 s on most "now" searches and found no date on
    # weather pages, so it bought nothing for its time.
    page_dates: bool = os.environ.get("SL_PAGE_DATES", "0") == "1"
    page_date_timeout: float = float(os.environ.get("SL_PAGE_DATE_TIMEOUT", "0.8"))
    # Dev instances only: queries, sources and answers, for checking what search returned.
    debug_log: str = os.environ.get("SL_DEBUG_LOG", "")
    # Serper out (quota, billing or key refused): one cheap probe search this often (seconds).
    serper_probe_seconds: float = float(os.environ.get("SL_SERPER_PROBE_SECONDS", "600"))
    # Keep one connection to Serper open: a GET to Serper's base URL (a 404, not a search, not
    # billed, no key sent) this often (seconds). A warm connection saved 0.25-0.35 s per search
    # (a bench of 162 calls). 0 = off.
    serper_ping_seconds: float = float(os.environ.get("SL_SERPER_PING_SECONDS", "60"))
    # News-type queries ("... news", "tin tức ...") go to Serper's /news: fresh results 3.9 of 5
    # against 0.4 on /search (same bench). 0 = off.
    serper_news: bool = os.environ.get("SL_SERPER_NEWS", "1") != "0"
    # Whole-layer switch, SL_SEARCH=off: every request passes straight through and no web_search
    # tool is offered. Read from the environment at start and from the switch file on every
    # request (changes need no restart).
    switch_file: str = os.environ.get("SL_SWITCH_FILE", "")
    # Recorded Serper, so tests cost no Serper credits:
    #   real   - Serper itself (live).
    #   replay - saved Serper answers from SL_SERPER_FILE, keyed by endpoint, query and num; nothing is
    #            sent to Serper, 0 credits. A query with no recording is "no web search right now".
    #   record - Serper itself, each answer appended to SL_SERPER_FILE, within SL_SERPER_BUDGET.
    serper_mode: str = os.environ.get("SL_SERPER", "real").strip().lower()
    serper_file: str = os.environ.get("SL_SERPER_FILE", "/data/serper-recorded.jsonl")
    # Billed Serper calls this process may make (real or record); over it, Serper counts as out.
    # 0 = no cap in real mode; record mode with 0 makes no calls at all.
    serper_budget: int = int(os.environ.get("SL_SERPER_BUDGET", "0"))
    replay_match: float = float(os.environ.get("SL_REPLAY_MATCH", "0.6"))


SETTINGS = Settings()
ALLOWED = [ipaddress.ip_network(a, strict=False) for a in SETTINGS.allow]

def tool_schema() -> dict[str, Any]:
    """The layer's own web_search tool (only when the caller brings none). Its description says the
    model's knowledge is out of date, so it searches for recent results instead of guessing (two 2026 questions were answered from memory, one wrongly)."""
    tool = json.loads(json.dumps(TOOL_SCHEMA))
    tool["function"]["description"] = (
        f"Search the web for current information. Your knowledge ends before {local_today().year}; for any "
        "event, result, winner or number that could have changed since, search first. Returns numbered "
        "results with title, URL and a snippet.")
    return tool


TOOL_SCHEMA = {
    "type": "function",
    "function": {
        "name": TOOL_NAME,
        "description": "Search the web for current information. Returns numbered results with title, URL and a snippet.",
        "parameters": {
            "type": "object",
            "properties": {"query": {"type": "string", "description": "a short web search query"}},
            "required": ["query"],
        },
    },
}


def today() -> str:
    try:
        from zoneinfo import ZoneInfo

        return dt.datetime.now(ZoneInfo(SETTINGS.timezone)).date().isoformat()
    except Exception:  # unknown zone: the server's own date
        return dt.date.today().isoformat()


def search_note(inline: bool) -> str:
    """The layer's own system message, used only when the caller sends none (or asks for it with
    "web_search": {"note": true}). ``inline`` asks for [1]-style markers in the text."""
    cite = "cite them inline as [1], [2]" if inline else "do not read out sources, URLs or numbers in brackets"
    return (
        f"Current date: {today()}. Your own knowledge stops well before this date. You can call "
        f"{TOOL_NAME}. For any question about recent or current facts (news, results, prices, office "
        "holders, releases, schedules, weather, anything that may have changed), call "
        f"{TOOL_NAME} first, then answer from the results; {cite}. Never "
        "mention the search itself or the tool."
    )


def flag_options(body: dict[str, Any]) -> dict[str, Any]:
    """The "web_search" flag as options: true means {}, a dict is taken as it is."""
    flag = body.get("web_search")
    return flag if isinstance(flag, dict) else {}


def inline_citations(body: dict[str, Any]) -> bool:
    """Markers only when the flag asks for search ("web_search": true, or {"inline_citations": true});
    a caller that turned search on with its own web_search tool gets none."""
    if isinstance(body.get("web_search"), dict):
        return bool(body["web_search"].get("inline_citations", True))
    return bool(body.get("web_search"))


def wants_search(body: dict[str, Any]) -> bool:
    flag = body.get("web_search")
    if flag:
        return True
    return any((t.get("function") or {}).get("name") == TOOL_NAME for t in body.get("tools") or [])


# Force a search on round 1, kept tight: the caller allows search, the last user
# message names this year or last year (or says now, today, hôm nay, bây giờ, mới nhất), and it asks
# who won, a winner, a champion, a result, a score, a price, who topped or leads, medals,
# standings, or the latest/newest. Qwen once answered such a question from memory, wrongly.
ASKS_RESULT = re.compile(
    r"\bwho won\b|\bwinners?\b|\bwon\b|\bchampions?\b|\bresults?\b|\bscores?\b|\bprices?\b|"
    r"\btopped\b|\bmedals?\b|\bleads?\b|\bleaders?\b|\bleading\b|\bstandings?\b|\bthe latest\b|\bnewest\b|"
    r"ai thắng|người thắng|vô địch|kết quả|tỷ số|\bgiá\b|dẫn đầu|bảng xếp hạng|huy chương", re.I)


def last_user_text(body: dict[str, Any]) -> str:
    for msg in reversed(body.get("messages") or []):
        if msg.get("role") == "user":
            content = msg.get("content")
            if isinstance(content, list):
                return " ".join(p.get("text") or "" for p in content if isinstance(p, dict))
            return str(content or "")
    return ""


def should_force(body: dict[str, Any]) -> bool:
    choice = body.get("tool_choice")
    if choice == "none" or choice == "required" or isinstance(choice, dict):
        return False  # the caller decided
    text = last_user_text(body)
    if ABOUT_USER.search(text):
        return False
    year = local_today().year
    recent = re.search(rf"\b(?:{year}|{year - 1})\b", text) or re.search(
        r"hôm nay|mới nhất|bây giờ|\bnow\b|\btoday\b", text, re.I)
    return bool(recent and ASKS_RESULT.search(text))


# Questions about the user themselves are never forced: "I, my, me, we, remind me, mình, anh,
# em, nhắc".
ABOUT_USER = re.compile(r"\b(?:i|my|me|we|our|us)\b|remind me|\bmình\b|\banh\b|\bem\b|nhắc", re.I)
# About the user's own past: what they told, planned or asked to remember. Web search is left out.
MEMORY_QUESTION = re.compile(
    r"remind me|what did i\b|did i (?:tell|say|mention|plan)|i (?:told|said|planned|mentioned)|"
    r"my plans?\b|what (?:i|we) (?:planned|said|told|talked)|do you remember|you remember what|"
    r"nhắc (?:lại|mình|anh|em|tôi)|(?:mình|anh|em|tôi) (?:đã )?(?:kể|nói|dặn|hẹn|lên kế hoạch)|"
    r"(?:em|anh) có nhớ|còn nhớ", re.I)


def asked_years(text: str) -> set[int]:
    return {int(y) for y in re.findall(r"\b(20\d\d)\b", text or "")}


def fix_year(query: str, asked: set[int]) -> str:
    """The question names a year (2026) and Qwen's query names another one instead (2025, its
    knowledge's last year): search the year asked ('2025 Nobel Prize in Chemistry winner'
    for a 2026 question). A query that already names an asked year is left alone."""
    in_query = asked_years(query)
    if not asked:
        # Nobody named a year and the query is about now, yet Qwen wrote a past one ("giá vàng SJC
        # hôm nay 2025"): drop it.
        if in_query and is_now_question(query) and max(in_query) < local_today().year:
            return " ".join(re.sub(r"\b20\d\d\b", " ", query).split())
        return query
    if not in_query or in_query & asked:
        return query
    target = max(asked)
    return re.sub(r"\b20\d\d\b", str(target), query)


def is_memory_question(text: str) -> bool:
    return bool(MEMORY_QUESTION.search(text or ""))


# A citation marker the model writes before any search ran is made up: "[1]", "[2][3]".
MARKER = re.compile(r" ?\[\d{1,2}\]")


class MarkerStrip:
    """Removes [n] markers from streamed text, holding back only a possible partial marker."""

    def __init__(self) -> None:
        self.buf = ""

    def feed(self, text: str) -> str:
        self.buf = MARKER.sub("", self.buf + text)
        m = re.search(r" ?\[\d{0,2}$| $", self.buf)
        if m:
            out, self.buf = self.buf[: m.start()], self.buf[m.start():]
            return out
        out, self.buf = self.buf, ""
        return out

    def flush(self) -> str:
        rest, self.buf = MARKER.sub("", self.buf), ""
        return rest


def client_allowed(request: Request) -> bool:
    host = request.client.host if request.client else ""
    try:
        addr = ipaddress.ip_address(host)
    except ValueError:
        return False
    return any(addr in net for net in ALLOWED)


# ---------------------------------------------------------------------------------------------
# Search


@dataclass
class Source:
    n: int
    title: str
    url: str
    snippet: str
    site: str = ""
    date: dt.date | None = None
    live: bool = False  # a live current-conditions weather page: no date of its own, it is today's
    disagrees: bool = False  # a live page whose temperature is far from the other live pages'
    note: str = ""  # a label added to the date part ("not live", "today's price change")


@dataclass
class Turn:
    """What one search turn learned: sources (numbered across rounds) and timings in ms."""

    sources: list[Source] = field(default_factory=list)
    rounds: int = 0
    search_ms: list[float] = field(default_factory=list)
    providers: list[str] = field(default_factory=list)
    duplicates: int = 0
    too_old: int = 0  # results dropped from "now" questions for their date
    wrong_place: int = 0  # results dropped from "now" questions for naming another place
    cut: list[dict[str, Any]] = field(default_factory=list)  # dropped results, for the debug log
    text_tool_calls: int = 0  # last rounds that only wrote a tool call (then retried once)
    empty_retries: int = 0  # searched turns whose answer came back with no words (retried once)
    round_log: list[dict[str, Any]] = field(default_factory=list)
    queries_asked: list[str] = field(default_factory=list)  # non-stream turns, for the debug log  # per model round, for the debug log
    change_hour: int | None = None  # the hour today's petrol change starts, once an announcement is seen
    empty_answers: int = 0  # still no words after the retry: the fixed sentence was sent
    user_text: str = ""  # the user's question (Qwen's search query may say "today" for "now")
    page_ms: list[float] = field(default_factory=list)  # page-date lookups (part of search_ms)
    sub_ms: list[Any] = field(default_factory=list)  # per search: [local, asked] ms when both ran
    first_call_done_ms: list[float] = field(default_factory=list)  # per search round, from turn start
    reprefill_ms: list[float] = field(default_factory=list)  # next round's request sent, from turn start
    model_ms: list[float] = field(default_factory=list)  # per round: request sent to round end
    first_token_ms: list[float] = field(default_factory=list)  # per round: request sent to first token


def trim(text: str, limit: int) -> str:
    text = re.sub(r"\s+", " ", text or "").strip()
    return text if len(text) <= limit else text[: limit - 1].rsplit(" ", 1)[0] + "…"


KEY_LINE = re.compile(r"^(?:export\s+)?SERPER_API_KEY\s*=\s*(.*)$")


class KeyFile:
    """SERPER_API_KEY from one file, re-read whenever the file changes. The key is never logged."""

    def __init__(self, path: str) -> None:
        self.path = path
        self._stamp: tuple[float, int] | None = None
        self._key = ""
        self.mode_ok = False

    def get(self) -> str:
        try:
            st = os.stat(self.path)
        except OSError:
            self._stamp, self._key, self.mode_ok = None, "", False
            return ""
        stamp = (st.st_mtime, st.st_size)
        if stamp != self._stamp:
            self._stamp = stamp
            self.mode_ok = (st.st_mode & 0o077) == 0
            key = ""
            try:
                with open(self.path, encoding="utf-8-sig") as fh:  # -sig: a BOM from an editor
                    for line in fh:  # CRLF, spaces around '=', quotes and 'export ' all accepted
                        m = KEY_LINE.match(line.strip())
                        if m:
                            key = m.group(1).strip().strip("'\"").strip()
            except OSError:
                key = ""
            self._key = key
        return self._key if self.mode_ok else ""  # a key others can read is not used


KEYS = KeyFile(SETTINGS.key_file)


def serper_key() -> str:
    """The key for Serper calls; in replay mode a stand-in (nothing is sent to Serper)."""
    return "replay" if SETTINGS.serper_mode == "replay" else KEYS.get()

SWITCH_LINE = re.compile(r"^(?:export\s+)?SL_SEARCH\s*=\s*['\"]?(\w+)", re.I)


class SwitchFile:
    """SL_SEARCH=on|off from a small file next to the key file, re-read whenever it changes, so the
    whole layer can be turned off (pure pass-through) without a restart. No file, or no SL_SEARCH
    line: the environment's SL_SEARCH (default on)."""

    def __init__(self, path: str) -> None:
        self.path = path
        self._stamp: tuple[float, int] | None = None
        self._value: str | None = None

    def search_on(self) -> bool:
        try:
            st = os.stat(self.path)
        except OSError:
            self._stamp, self._value = None, None
        else:
            stamp = (st.st_mtime, st.st_size)
            if stamp != self._stamp:
                self._stamp, self._value = stamp, None
                try:
                    with open(self.path, encoding="utf-8-sig") as fh:
                        for line in fh:
                            m = SWITCH_LINE.match(line.strip())
                            if m:
                                self._value = m.group(1).lower()
                except OSError:
                    pass
                log.warning("[search-layer] switch file read: SL_SEARCH=%s", self._value or "(none)")
        value = self._value or os.environ.get("SL_SEARCH", "on").strip().lower()
        return value not in ("off", "0", "false", "no")


SWITCH = SwitchFile(SETTINGS.switch_file or os.path.join(os.path.dirname(SETTINGS.key_file), "switch"))


def without_search(body: dict[str, Any]) -> dict[str, Any]:
    """The request as the model would get it with no layer: the web_search flag and any web_search
    tool removed (SL_SEARCH=off)."""
    out = {k: v for k, v in body.items() if k != "web_search"}
    tools = [t for t in body.get("tools") or [] if (t.get("function") or {}).get("name") != TOOL_NAME]
    choice = out.get("tool_choice")
    if isinstance(choice, dict) and (choice.get("function") or {}).get("name") == TOOL_NAME:
        out.pop("tool_choice")
    if "tools" in out:
        if tools:
            out["tools"] = tools
        else:
            out.pop("tools")
            out.pop("tool_choice", None)
    return out


class SerperOut(ValueError):
    """Serper refused for quota, billing or the key itself: no point asking again soon."""

    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


class SearchUnavailable(ValueError):
    """Serper is out (quota, billing or key) and SearXNG failed or is behind its breaker."""


class NoRecording(SearchUnavailable):
    """Replay mode: no saved Serper answer for this query. Never sent to Serper."""


def record_key(endpoint: str, query: str, num: int) -> str:
    return f"{endpoint}|{num}|{' '.join((query or '').lower().split())}"


class Recorded:
    """Saved Serper answers (one JSON line each: ep, q, num, status, body), re-read when the file
    changes. Also counts billed calls against SL_SERPER_BUDGET."""

    def __init__(self, path: str) -> None:
        self.path = path
        self._stamp: tuple[float, int] | None = None
        self._map: dict[str, tuple[int, str]] = {}
        self.hits = 0
        self.misses = 0
        self.billed = 0  # Serper searches sent by this process (real or record mode)
        self.recorded = 0
        self.near = 0  # hits on a close, not exact, query

    def _load(self) -> None:
        try:
            st = os.stat(self.path)
        except OSError:
            self._stamp, self._map = None, {}
            return
        stamp = (st.st_mtime, st.st_size)
        if stamp == self._stamp:
            return
        self._stamp, out = stamp, {}
        try:
            with open(self.path, encoding="utf-8") as fh:
                for line in fh:
                    try:
                        row = json.loads(line)
                        out[record_key(row["ep"], row["q"], int(row["num"]))] = (
                            int(row.get("status", 200)), json.dumps(row["body"], ensure_ascii=False))
                    except (ValueError, KeyError, TypeError):
                        continue
        except OSError:
            pass
        self._map = out

    def size(self) -> int:
        self._load()
        return len(self._map)

    def get(self, endpoint: str, query: str, num: int) -> tuple[int, str] | None:
        self._load()
        hit = self._map.get(record_key(endpoint, query, num))
        if hit is None:
            # The model words its queries a little differently each run: the closest recording of
            # the same endpoint wins if most words are shared (Jaccard >= SL_REPLAY_MATCH).
            want = set(record_key("", query, 0).split("|", 2)[2].split())
            best, score = None, 0.0
            for k, v in self._map.items():
                ep, n, q = k.split("|", 2)
                if ep != endpoint or not want:
                    continue
                words = set(q.split())
                j = len(want & words) / len(want | words)
                if j > score or (j == score and best is not None and n == str(num)):
                    best, score = v, j
            if best is not None and score >= SETTINGS.replay_match:
                self.near += 1
                hit = best
        if hit is None:
            self.misses += 1
        else:
            self.hits += 1
        return hit

    def save(self, endpoint: str, query: str, num: int, status: int, content: bytes) -> None:
        try:
            body = json.loads(content)
        except ValueError:
            return
        row = {"ep": endpoint, "q": query, "num": num, "status": status, "body": body,
               "at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")}
        with open(self.path, "a", encoding="utf-8") as fh:
            fh.write(json.dumps(row, ensure_ascii=False) + "\n")
        self.recorded += 1

    def budget_left(self) -> int | None:
        if SETTINGS.serper_mode == "record" or SETTINGS.serper_budget > 0:
            return max(0, SETTINGS.serper_budget - self.billed)
        return None

    def state(self) -> dict[str, Any]:
        out: dict[str, Any] = {"mode": SETTINGS.serper_mode, "billed_calls": self.billed,
                               "budget": SETTINGS.serper_budget or None, "budget_left": self.budget_left()}
        if SETTINGS.serper_mode in ("replay", "record"):
            out.update(file=SETTINGS.serper_file, recordings=self.size(), hits=self.hits,
                       misses=self.misses, near_hits=self.near, recorded=self.recorded)
        return out


RECORDED = Recorded(SETTINGS.serper_file)


# Words in Serper's refusal that mean credits, quota, billing or the key (never a short rate spike).
OUT_WORDS = re.compile(r"credit|quota|billing|payment|insufficient|not enough|exceeded|exhausted|"
                       r"unauthori[sz]ed|invalid api key|api key", re.I)


def serper_out_reason(status: int, body: bytes) -> str | None:
    """'http 402' etc. when this answer means Serper is out for now; None for an ordinary failure.
    Only the status and a fixed label are returned; the body is never logged (it could echo the key)."""
    text = body[:2000].decode("utf-8", "replace")
    if status == 402:
        return "http 402 (payment)"
    if status in (401, 403):
        return f"http {status} (key or billing)"
    if status == 429 and OUT_WORDS.search(text):
        return "http 429 (quota)"
    if status in (200, 400) and OUT_WORDS.search(text):
        try:
            data = json.loads(text)
        except ValueError:
            data = None
        if isinstance(data, dict) and not data.get("organic") and (data.get("message") or data.get("error")):
            return f"http {status} (credits message)"
    return None


# News-type queries, kept narrow: the query asks for news or headlines. Facts such as
# weather, prices, rates, scores, sunrise or sunset stay on /search even when "news" is in them.
NEWS_QUERY = re.compile(r"\bnews\b|\bheadlines?\b|\bbreaking\b|tin tức|tin mới|tin nóng|thời sự|bản tin", re.I)
NOT_NEWS = re.compile(
    r"weather|forecast|temperature|\bprices?\b|\brates?\b|exchange|\bscores?\b|sunset|sunrise|"
    r"thời tiết|nhiệt độ|\bgiá\b|tỷ giá|tỷ số|hoàng hôn|bình minh|mặt trời", re.I)


def is_news_query(query: str) -> bool:
    return bool(NEWS_QUERY.search(query or "")) and not NOT_NEWS.search(query or "")


def serper_endpoint(name: str) -> str:
    """Serper's /search URL with its last part changed: 'news', or '' for the base URL."""
    base = SETTINGS.serper_url.rsplit("/", 1)[0]
    return f"{base}/{name}"


# One client for Serper, kept warm by serper_keepwarm(); set at startup.
SERPER_HTTP: httpx.AsyncClient | None = None


async def serper_post(http: httpx.AsyncClient, url: str, body: dict[str, Any], key: str) -> httpx.Response:
    endpoint = url.rstrip("/").rsplit("/", 1)[-1]
    query, num = str(body.get("q") or ""), int(body.get("num") or 10)
    if SETTINGS.serper_mode == "replay":
        hit = RECORDED.get(endpoint, query, num)
        if hit is None:
            raise NoRecording(f"no recording: {endpoint}")
        status, text = hit
        return httpx.Response(status, content=text.encode(), request=httpx.Request("POST", url))
    left = RECORDED.budget_left()
    if left is not None and left <= 0:
        raise SerperOut("budget used (SL_SERPER_BUDGET)")
    RECORDED.billed += 1
    r = await (SERPER_HTTP or http).post(
        url, json=body, headers={"X-API-KEY": key, "Content-Type": "application/json"},
        timeout=SETTINGS.search_timeout,
    )
    if r.status_code != 200 or (b'"organic"' not in r.content and b'"answerBox"' not in r.content
                                and b'"news"' not in r.content):
        reason = serper_out_reason(r.status_code, r.content)
        if reason:
            raise SerperOut(reason)
    r.raise_for_status()
    if SETTINGS.serper_mode == "record":
        RECORDED.save(endpoint, query, num, r.status_code, r.content)
    return r


async def search_serper(http: httpx.AsyncClient, query: str, key: str, num: int = 10) -> list[dict[str, str]]:
    if SETTINGS.serper_news and is_news_query(query):
        try:
            r = await serper_post(http, serper_endpoint("news"), {"q": query, "num": num}, key)
        except NoRecording:  # replay: no /news recording, the /search one below may answer
            RECORDED.misses -= 1  # counted once, by the /search lookup, if that misses too
            r = httpx.Response(200, json={})
        news = [{"title": it.get("title") or "", "url": it.get("link") or "",
                 "snippet": it.get("snippet") or "", "date": it.get("date") or ""}
                for it in r.json().get("news") or [] if it.get("link")]
        if news:
            return news
    r = await serper_post(http, SETTINGS.serper_url, {"q": query, "num": num}, key)
    data = r.json()
    items: list[dict[str, str]] = []
    box = data.get("answerBox") or {}
    if box.get("link") and (box.get("answer") or box.get("snippet")):
        items.append({"title": box.get("title") or box["link"], "url": box["link"],
                      "snippet": box.get("answer") or box.get("snippet") or ""})
    for item in data.get("organic") or []:
        items.append({"title": item.get("title") or "", "url": item.get("link") or "",
                      "snippet": item.get("snippet") or "", "date": item.get("date") or ""})
    return items


async def search_searxng(http: httpx.AsyncClient, query: str, timeout: float | None = None) -> list[dict[str, str]]:
    if not SETTINGS.searxng:  # none configured: a failure, as if it were down
        raise httpx.ConnectError("no SearXNG configured (SL_SEARXNG)")
    r = await http.get(
        f"{SETTINGS.searxng}/search", params={"q": query, "format": "json"},
        timeout=timeout if timeout is not None else SETTINGS.search_timeout,
    )
    r.raise_for_status()
    return [
        {"title": i.get("title") or "", "url": i.get("url") or "", "snippet": i.get("content") or "",
         "date": (i.get("publishedDate") or "")[:10]}
        for i in r.json().get("results") or []
    ]


async def find_serper_first(http: httpx.AsyncClient, query: str) -> tuple[str, list[dict[str, str]]]:
    """Serper first; SearXNG when there is no usable key or Serper fails."""
    key = serper_key()
    if key:
        try:
            return "serper", await search_serper(http, query, key)
        except (httpx.HTTPError, ValueError) as err:
            status = getattr(getattr(err, "response", None), "status_code", None)
            log.warning("[search-layer] serper failed (%s %s); SearXNG instead", type(err).__name__, status)
    return "searxng", await search_searxng(http, query)


async def find_race(http: httpx.AsyncClient, query: str) -> tuple[str, list[dict[str, str]]]:
    """Serper and SearXNG at once; the first non-empty answer wins and the other is cancelled.
    An empty or failed answer waits for the other one."""
    key = serper_key()
    if not key:
        return "searxng", await search_searxng(http, query)
    tasks = {
        asyncio.create_task(search_serper(http, query, key)): "serper",
        asyncio.create_task(search_searxng(http, query)): "searxng",
    }
    pending = set(tasks)
    last_err: BaseException | None = None
    try:
        while pending:
            done, pending = await asyncio.wait(pending, return_when=asyncio.FIRST_COMPLETED)
            for task in done:
                if task.exception() is not None:
                    last_err = task.exception()
                    continue
                if task.result():
                    return tasks[task], task.result()
        if last_err is not None:
            raise last_err
        return "none", []
    finally:
        for task in pending:
            task.cancel()


async def find(http: httpx.AsyncClient, query: str, mode: str | None = None) -> tuple[str, list[dict[str, str]]]:
    if (mode or SETTINGS.mode) == "race":
        return await find_race(http, query)
    return await find_serper_first(http, query)


@dataclass
class Fetched:
    """One search's raw answer, before it is merged into the turn's numbered sources."""

    query: str
    provider: str = ""
    items: list[dict[str, str]] = field(default_factory=list)
    ms: float = 0.0
    failed: bool = False
    unavailable: bool = False  # Serper out and SearXNG down: no web search right now
    page_ms: float | None = None  # page-date lookup, "now" questions only
    sub_ms: list[float | None] | None = None  # [local query, asked query] when both ran


def key_mark(key: str) -> str:
    """A short fingerprint, kept in memory only, to see that the key file now holds another key."""
    import hashlib

    return hashlib.sha256(key.encode()).hexdigest()[:12]


class Router:
    """Split routing with a SearXNG breaker, a Serper 'out' state (quota, billing, key) and a short
    cache of answers by query."""

    def __init__(self) -> None:
        self.failures = 0  # SearXNG failures in a row
        self.last_bad = -1e9  # when SearXNG last failed or came back empty
        self.open_until = 0.0  # breaker: until then, all searches go to Serper
        self.cache: dict[str, tuple[float, str, list[dict[str, str]]]] = {}
        self.counts = {"serper": 0, "searxng": 0, "cache": 0, "fallback": 0, "breaker_trips": 0, "hedged": 0,
                       "serper_out_trips": 0, "serper_probes": 0, "unavailable": 0}
        # Serper out: every search goes to SearXNG until a probe succeeds or the key file changes.
        self.out_reason: str | None = None
        self.out_since = 0.0
        self.out_key = ""  # key_mark of the key Serper refused
        self.next_probe = 0.0
        self.last_probe: str | None = None

    def breaker_open(self) -> bool:
        return time.monotonic() < self.open_until

    def serper_out(self, key: str) -> bool:
        if self.out_reason is None:
            return False
        if key_mark(key) != self.out_key:  # a new key was placed: try Serper again at once
            log.warning("[search-layer] Serper key changed: Serper back in")
            self.out_reason = None
            return False
        return True

    def mark_out(self, key: str, reason: str) -> None:
        if self.out_reason is None:
            self.counts["serper_out_trips"] += 1
            self.out_since = time.monotonic()
            log.warning("[search-layer] Serper refused (%s): all searches to SearXNG; probe every %ds",
                        reason, SETTINGS.serper_probe_seconds)
        self.out_reason, self.out_key = reason, key_mark(key)
        self.next_probe = time.monotonic() + SETTINGS.serper_probe_seconds

    async def probe(self, http: httpx.AsyncClient) -> None:
        """One cheap Serper search (1 result) when Serper is out and the probe is due."""
        key = serper_key()
        if not key or not self.serper_out(key) or time.monotonic() < self.next_probe:
            return
        self.counts["serper_probes"] += 1
        self.next_probe = time.monotonic() + SETTINGS.serper_probe_seconds
        try:
            await search_serper(http, "weather", key, num=1)
        except SerperOut as err:
            self.mark_out(key, err.reason)
            self.last_probe = f"still out: {err.reason}"
            return
        except (httpx.HTTPError, ValueError) as err:
            self.last_probe = f"failed: {type(err).__name__}"  # not a refusal; stay out, probe again later
            return
        self.out_reason = None
        self.last_probe = "ok: Serper back in"
        log.warning("[search-layer] Serper probe answered: Serper back in")

    def state(self) -> dict[str, Any]:
        now = time.monotonic()
        left = max(0.0, self.open_until - now)
        serper: dict[str, Any] = {"out": self.out_reason is not None, "last_probe": self.last_probe}
        if self.out_reason is not None:
            serper.update(reason=self.out_reason, out_for_seconds=round(now - self.out_since),
                          next_probe_seconds=round(max(0.0, self.next_probe - now)))
        return {"serper": serper, "breaker_open": left > 0, "breaker_seconds_left": round(left),
                "searxng_failures_in_a_row": self.failures, "cache_entries": len(self.cache), "calls": dict(self.counts)}

    def searxng_recently_bad(self) -> bool:
        """SearXNG failed or came back empty in the last 5 minutes (it is CAPTCHA-blocked often)."""
        return time.monotonic() - self.last_bad < 300

    def _searxng_result(self, ok: bool) -> None:
        if ok:
            self.failures = 0
            return
        self.last_bad = time.monotonic()
        self.failures += 1
        if self.failures >= SETTINGS.breaker_failures and not self.breaker_open():
            self.open_until = time.monotonic() + SETTINGS.breaker_seconds
            self.counts["breaker_trips"] += 1
            log.warning("[search-layer] SearXNG failed %d times in a row: Serper only for %ds",
                        self.failures, SETTINGS.breaker_seconds)

    async def serper(self, http: httpx.AsyncClient, query: str, key: str) -> list[dict[str, str]]:
        """Serper, hedged: if the first request is slow or fails, a second one is sent and the
        first good answer wins; the other is cancelled."""
        self.counts["serper"] += 1
        if SETTINGS.serper_hedge <= 0 or SETTINGS.serper_mode != "real":  # a hedge is a 2nd billed call
            return await search_serper(http, query, key)
        tasks = {asyncio.create_task(search_serper(http, query, key))}
        try:
            done, _ = await asyncio.wait(tasks, timeout=SETTINGS.serper_hedge)
            for t in done:
                if t.exception() is None:
                    return t.result()
                if isinstance(t.exception(), SerperOut):
                    raise t.exception()  # a quota or key refusal: asking again would be refused too
                tasks.discard(t)
            self.counts["hedged"] += 1
            tasks.add(asyncio.create_task(search_serper(http, query, key)))
            error: BaseException | None = None
            while tasks:
                done, tasks = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
                for t in done:
                    if t.exception() is None:
                        return t.result()
                    error = t.exception()
                    if isinstance(error, SerperOut):
                        raise error
            raise error if error else httpx.ReadTimeout("serper")
        finally:
            for t in tasks:
                t.cancel()

    async def searxng(self, http: httpx.AsyncClient, query: str) -> list[dict[str, str]]:
        """SearXNG with the short timeout; raises on error, timeout or no results."""
        self.counts["searxng"] += 1
        try:
            items = await search_searxng(http, query, SETTINGS.searxng_timeout)
        except (httpx.HTTPError, ValueError):
            self._searxng_result(False)
            raise
        if not items:
            self._searxng_result(False)
            raise ValueError("empty")
        self._searxng_result(True)
        return items

    async def searxng_then_serper(self, http: httpx.AsyncClient, query: str, key: str) -> tuple[str, list[dict[str, str]]]:
        try:
            return "searxng", await self.searxng(http, query)
        except (httpx.HTTPError, ValueError):
            if not key:
                raise
            self.counts["fallback"] += 1
            try:
                return "searxng>serper", await self.serper(http, query, key)
            except SerperOut as err:
                self.mark_out(key, err.reason)
                self.counts["unavailable"] += 1
                raise SearchUnavailable("serper out, searxng failed") from err

    async def searxng_only(self, http: httpx.AsyncClient, query: str) -> tuple[str, list[dict[str, str]]]:
        """Serper is out: SearXNG alone, behind its own breaker. If it fails too, no search now."""
        if self.breaker_open():
            self.counts["unavailable"] += 1
            raise SearchUnavailable("serper out, searxng breaker open")
        try:
            return "searxng(serper out)", await self.searxng(http, query)
        except (httpx.HTTPError, ValueError) as err:
            self.counts["unavailable"] += 1
            raise SearchUnavailable("serper out, searxng failed") from err

    async def find(self, http: httpx.AsyncClient, query: str, first: bool) -> tuple[str, list[dict[str, str]]]:
        ckey = " ".join(query.lower().split())
        hit = self.cache.get(ckey)
        now = time.monotonic()
        if hit and now - hit[0] < SETTINGS.cache_seconds:
            self.counts["cache"] += 1
            return f"cache:{hit[1]}", hit[2]
        key = serper_key()
        if not key:
            provider, items = "searxng", await search_searxng(http, query)
        elif self.serper_out(key):
            provider, items = await self.searxng_only(http, query)
        elif self.breaker_open() or first or self.searxng_recently_bad():
            # 2nd+ searches skip SearXNG while its breaker is open or it failed in the last 5 min:
            # a blocked SearXNG try only added time before the Serper re-run.
            try:
                provider = ("serper" if first else "serper(breaker)" if self.breaker_open()
                            else "serper(searxng bad)")
                items = await self.serper(http, query, key)
            except SerperOut as err:
                self.mark_out(key, err.reason)
                provider, items = await self.searxng_only(http, query)
        else:
            provider, items = await self.searxng_then_serper(http, query, key)
        if items:
            self.cache[ckey] = (now, provider, items)
            if len(self.cache) > 512:  # drop the oldest
                for k in sorted(self.cache, key=lambda k: self.cache[k][0])[:128]:
                    del self.cache[k]
        return provider, items


ROUTER = Router()


async def fetch(http: httpx.AsyncClient, query: str, first: bool = True) -> Fetched:
    t0 = time.perf_counter()
    try:
        async def one(q: str, first_call: bool) -> tuple[str, list[dict[str, str]]]:
            if SETTINGS.mode == "split":
                return await ROUTER.find(http, q, first_call)
            return await find(http, q)

        sub_ms: list[float | None] | None = None
        topic = local_topic(query)
        extra = LOCAL_QUERIES.get(topic or "")
        hit = TOPIC_CACHE.get(topic or "")
        wkey = weather_key(query)
        whit = TOPIC_CACHE.get(wkey or "")
        if wkey and whit and time.monotonic() - whit[0] < SETTINGS.cache_seconds:
            # A second weather search for the same city (Qwen re-phrases "thời tiết Hà Nội hôm nay"
            # and searches again; 1-2 s more each time): the first pages again.
            provider, items = "cache:weather", whit[1]
        elif extra and hit and time.monotonic() - hit[0] < SETTINGS.cache_seconds:
            # A second Vietnam-gold search (Qwen often searches again in Vietnamese after the first
            # results): the local pages are already in hand, no new search (the second
            # round cost 1-2.7 s more).
            provider, items = "cache:local", hit[1]
        elif extra and " ".join(query.lower().split()) != extra:
            # The local query beside the asked one, at the same time: local pages first.
            # The wait is the local query's (it carries the local pages); the asked query's results
            # join if they are in by then or within SL_PAIR_GRACE (waiting for the slower
            # of two Serper calls made this a 2.2 s search).
            async def timed(q: str, first_call: bool) -> tuple[str, list[dict[str, str]], float]:
                t = time.perf_counter()
                p, its = await one(q, first_call)
                return p, its, (time.perf_counter() - t) * 1000

            main = asyncio.create_task(timed(query, first))
            local = asyncio.create_task(timed(extra, True))
            try:
                # Whichever query first brings at least two local pages decides the wait; the other
                # may join within SL_PAIR_GRACE (the local query took 2.5 s while the
                # asked one, with local pages of its own, was in at 1.6 s).
                got: dict[str, tuple[str, list[dict[str, str]], float]] = {}
                errors: list[BaseException] = []
                pending = {main, local}
                while pending:
                    done, pending = await asyncio.wait(pending, return_when=asyncio.FIRST_COMPLETED)
                    for t in done:
                        if t.exception() is None:
                            got["local" if t is local else "main"] = t.result()
                        else:
                            errors.append(t.exception())
                    local_pages = sum(1 for _, its, _ in got.values() for it in its if usable_local(topic or "", it))
                    if pending and local_pages >= 2:
                        await asyncio.wait(pending, timeout=SETTINGS.pair_grace)
                        for t in pending:
                            if t.done() and not t.cancelled() and t.exception() is None:
                                got["local" if t is local else "main"] = t.result()
                        break
                if not got:
                    raise errors[0]
                lp, litems, lms = got.get("local", ("", [], None))
                mp, mitems, mms = got.get("main", ("", [], None))
                provider = "+".join(p for p in (mp or "late", lp or "late") if p)
                items = litems + mitems
                if sum(1 for it in items if usable_local(topic or "", it)) >= 2:
                    TOPIC_CACHE[topic or ""] = (time.monotonic(), items)
                sub_ms = [round(lms, 1) if lms is not None else None, round(mms, 1) if mms is not None else None]
            finally:
                for t in (main, local):
                    if not t.done():
                        t.cancel()
        else:
            provider, items = await one(query, first)
        if wkey and items and not provider.startswith("cache:weather"):
            TOPIC_CACHE[wkey] = (time.monotonic(), items)
        page_ms = None
        if is_now_question(query) and items and all_too_old(items):
            # "giá vàng SJC hôm nay 8/12/2026" finds 8 December pages of earlier years: once more
            # without the date.
            bare = strip_dates(query)
            if bare and bare != query:
                try:
                    p2, i2 = await one(bare, True)
                    provider, items = f"{provider}>undated:{p2}", i2 + items
                except (httpx.HTTPError, ValueError):
                    pass
        if SETTINGS.page_dates and is_now_question(query):
            t1 = time.perf_counter()
            await add_page_dates(http, items)
            page_ms = (time.perf_counter() - t1) * 1000
        return Fetched(query, provider, items, (time.perf_counter() - t0) * 1000, page_ms=page_ms, sub_ms=sub_ms)
    except (httpx.HTTPError, ValueError) as err:
        log.warning("[search-layer] search failed: %s", type(err).__name__)
        return Fetched(query, "", [], (time.perf_counter() - t0) * 1000, failed=True,
                       unavailable=isinstance(err, SearchUnavailable))


TRACKING = re.compile(r"^(utm_|fbclid$|gclid$|ref$|ref_src$)")


def url_key(url: str) -> str:
    """Same page, written differently: scheme, www., trailing slash, fragment, tracking params."""
    from urllib.parse import parse_qsl, urlencode, urlsplit

    try:
        u = urlsplit(url.strip())
    except ValueError:
        return url.strip().lower()
    host = u.netloc.lower().removeprefix("www.").removeprefix("m.")
    query = urlencode([(k, v) for k, v in parse_qsl(u.query) if not TRACKING.match(k)])
    return f"{host}{u.path.rstrip('/')}" + (f"?{query}" if query else "")


def snippet_key(text: str) -> str:
    return " ".join(re.findall(r"[0-9a-z\u00c0-\uffff]+", (text or "").lower()))


def near_same(a: str, b: str) -> bool:
    if not a or not b:
        return False
    if a == b:
        return True
    from difflib import SequenceMatcher

    m = SequenceMatcher(None, a, b, autojunk=False)
    return m.real_quick_ratio() >= 0.9 and m.quick_ratio() >= 0.9 and m.ratio() >= 0.9


MONTHS = {m: i + 1 for i, m in enumerate(
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"])}
FRESH_DAYS = 7
DATE_PATTERNS = [
    # 2026-12-07
    (re.compile(r"\b(20\d\d)-(\d\d)-(\d\d)\b"), lambda m: (int(m[1]), int(m[2]), int(m[3]))),
    # Dec 7, 2026 / December 7 2026
    (re.compile(r"\b([A-Za-z]{3})[a-z]*\.? (\d{1,2}),? (20\d\d)\b"), lambda m: (int(m[3]), MONTHS.get(m[1].lower()), int(m[2]))),
    # 7 Dec 2026 / 7th December 2026
    (re.compile(r"\b(\d{1,2})(?:st|nd|rd|th)? ([A-Za-z]{3})[a-z]* (20\d\d)\b"), lambda m: (int(m[3]), MONTHS.get(m[2].lower()), int(m[1]))),
    # 23/9/2026 or 23-9-2026 (day first, as in Vietnam)
    (re.compile(r"\b(\d{1,2})[/-](\d{1,2})[/-](20\d\d)\b"), lambda m: (int(m[3]), int(m[2]), int(m[1]))),
]
# Vietnamese day-month with no year ("Hôm nay 23-9", "ngày 7/12"): this year, or last year if
# that date is still ahead.
VI_DAY_MONTH = re.compile(r"(?:ngày|hôm nay|hôm qua|sáng|chiều|tối)\s*(\d{1,2})[/-](\d{1,2})\b", re.I)
# US-style "Today 12/8" on weather pages: month/day, this year.
US_TODAY = re.compile(r"\b(?:today|tonight)\s+(\d{1,2})/(\d{1,2})\b", re.I)
# Multi-day forecast pages: not an answer to "now", so ranked after the others of their kind.
MULTI_DAY = re.compile(r"\b(?:10|14|15)[- ]day\b|\bextended forecast\b|\b2 week\b|\bday by day\b", re.I)
RELATIVE = re.compile(r"(\d+)\s*(minute|min|hour|day|week|month|year)s?\s*ago", re.I)
# Vietnamese "3 ngày trước", "6 tháng trước".
VI_RELATIVE = re.compile(r"(\d+)\s*(phút|giờ|ngày|tuần|tháng|năm)\s*trước", re.I)
VI_UNITS = {"phút": "minute", "giờ": "hour", "ngày": "day", "tuần": "week", "tháng": "month", "năm": "year"}
UNIT_DAYS = {"minute": 0, "min": 0, "hour": 0, "day": 1, "week": 7, "month": 30, "year": 365}
# Dates in a URL: /2026/12/07/, /2026-12-07, -20261207, /202612/ (year and month only).
URL_YMD = re.compile(r"(?<!\d)(20\d\d)[/-](\d{1,2})[/-](\d{1,2})(?!\d)")
URL_YMD8 = re.compile(r"(?<!\d)(20\d\d)(\d\d)(\d\d)(?!\d)")
URL_YM = re.compile(r"/(20\d\d)[/-]?(\d\d)/")
# A question about right now: today's weather, a price today, "currently". Not "latest" or
# "current" alone ("the current prime minister" is not a two-day question).
NOW_QUESTION = re.compile(
    r"\b(?:now|right now|today|tonight|currently|at the moment|this (?:morning|afternoon|evening)|"
    r"current (?:weather|temperature|price|rate|exchange rate|conditions|traffic|time))\b|"
    r"hôm nay|bây giờ|hiện giờ|hiện tại|lúc này|tối nay|sáng nay|chiều nay|trưa nay", re.I)
# A page's own date: the first modified date in its meta tags or JSON-LD, else the first published
# one. Not <time> tags: a listing page has many, for the other articles it lists.
PAGE_MODIFIED = re.compile(
    r"(?:article:modified_time|og:updated_time|dateModified)[^>]{0,80}?(20\d\d-\d\d-\d\d)", re.I)
PAGE_PUBLISHED = re.compile(
    r"(?:article:published_time|datePublished|pubdate|publish[-_]?date)[^>]{0,80}?(20\d\d-\d\d-\d\d)", re.I)


# Questions people mean locally: gold in Vietnam is the SJC/PNJ/DOJI price per tael (lượng, chỉ),
# not the world spot price converted per ounce. (query test, preferred, avoided)
LOCAL_TOPICS = {
    "vn-gold": (
        lambda q: bool(re.search(r"\bgold\b|vàng", q, re.I))
        and bool(re.search(r"vietnam|việt nam|\bvn\b|sjc|pnj|doji|vàng", q, re.I)),
        # world-spot sites: dropped whatever their text says (goldprice.dev names lượng and SJC)
        re.compile(r"goldbroker|goldprice\.(?:org|dev)|egcurrency|bullion-rates|goldpricez|livepriceofgold|"
                   r"spot-based|marketscreener", re.I),
        re.compile(r"\bSJC\b|\bPNJ\b|DOJI|Bảo Tín|Phú Quý|lượng|\btaels?\b|\bchỉ\b|triệu đồng|"
                   r"sjc\.com\.vn|pnj\.com\.vn|doji\.vn|giavang|webgia", re.I),
        re.compile(r"\bounces?\b|\boz\b|troy|/oz|per ounce|per gram|/gram|\bgrams?\b|spot price", re.I),
    ),
    # Vietnam petrol: local pump prices in dong per litre (Petrolimex, PVOIL, Lao Động)
    # win; USD-per-litre aggregators and converted prices are dropped, as for gold.
    "vn-petrol": (
        lambda q: bool(re.search(r"petrol|gasoline|\bfuel\b|\bgas price|diesel|xăng|\bRON ?9[25]\b|\bE5\b|\bE10\b", q, re.I))
        and bool(re.search(r"vietnam|việt nam|\bvn\b|hanoi|hà nội|saigon|sài gòn|hcm|xăng|dầu|petrolimex|pvoil", q, re.I)),
        re.compile(r"globalpetrolprices|dailyfuels|tradingeconomics|benzinpreis|numbeo|fuelo\.net|instagram\.com|"
                   r"biggo|notedri|thitruonghanghoa|\bUSD\s*(?:/|per)\s*lit|\$\s?\d\.\d+\s*(?:/|per)\s*lit|"
                   r"cents? per lit|per gallon", re.I),
        re.compile(r"petrolimex|pvoil|lao ?động|laodong|vnexpress|thanhnien|tuoitre|vietnamnet|dantri|vov\.vn|vtv|"
                   r"baomoi|đồng\s*/\s*lít|đồng một lít|VND\s*/\s*lít|VND\s*/\s*lit(?:er|re)|VND per lit|dong per lit", re.I),
        re.compile(r"\bUSD\b|\$\s?\d", re.I),
    ),
}




def weather_key(query: str) -> str | None:
    """'weather:hanoi' (or 'weather:hanoi:tomorrow') for a weather search naming one city; None
    otherwise. Same city, same day: the same pages answer it."""
    if not WEATHER_QUERY.search(query or ""):
        return None
    cities, _ = places(query)
    if len(cities) != 1:
        return None
    day = ":tomorrow" if re.search(r"tomorrow|ngày mai", query, re.I) else ""
    return f"weather:{next(iter(cities))}{day}"


# Vietnam gold units: the model once read a per-chỉ ring price as per tael.
VN_GOLD_UNITS = ("1 lượng (tael) = 10 chỉ; SJC bars are quoted per lượng, ring/jewellery often per chỉ; "
                 "say which unit.")
# Local-topic results by topic, for repeat searches on the same topic within SL_CACHE_SECONDS.
TOPIC_CACHE: dict[str, tuple[float, list[dict[str, str]]]] = {}
# A second query sent beside the asked one for a local topic, so local pages are in the results.
LOCAL_QUERIES = {"vn-gold": "giá vàng SJC PNJ DOJI hôm nay", "vn-petrol": "giá xăng dầu hôm nay Petrolimex"}
# Petrol price zones (vùng 1/2): only when the question asks about zones.
ZONE = re.compile(r"\bzones?\s*[12]\b|\bvùng\s*[12]\b", re.I)
ZONE_ASKED = re.compile(r"\bzones?\b|\bvùng\b|\bregion", re.I)


# Sanity range for Vietnam gold: an SJC bar is 100-200 million dong per lượng; a page
# giving a per-lượng figure outside it has the unit wrong (a per-chỉ price called per lượng).
LUONG_FIGURE = re.compile(
    r"(\d{1,3}(?:[.,]\d{1,3})?)\s*(?:triệu|million)\s*(?:đồng|dong|vnd|vnđ)?\s*(?:/|một|mỗi|per|a|an)?\s*"
    r"(?:lượng|luong|tael)", re.I)
VN_GOLD_RANGE = (100.0, 200.0)


# A bare 10-20 million figure on a Vietnam gold page is per chỉ (an SJC bar is 100-200 million per
# lượng); webgia lists "DOJI, 13.300.000, 13.700.000" with no unit and the model read it per lượng.
NUM_START = r"(?<!\d)(?<!\d[.,])"
NUM_END = r"(?!\d|[.,]\d)"
NOT_LUONG = r"(?!\s*(?:đ|đồng|vnd|vnđ)?\s*/?\s*(?:một\s*|mỗi\s*)?lượng)"
CHI_FULL = re.compile(NUM_START + r"(1\d)[.,](\d)\d{2}[.,]\d{3}" + NUM_END + NOT_LUONG, re.I)
CHI_TRIEU = re.compile(
    NUM_START + r"(1\d)(?:[.,](\d{1,2}))?(?:\s*[-–]\s*(1\d)(?:[.,](\d{1,2}))?)?\s*triệu(?:\s*đồng)?"
    + NOT_LUONG + r"(?:\s*/\s*chỉ|\s+(?:một|mỗi)\s+chỉ)?", re.I)


def per_chi(text: str) -> str:
    """'13.300.000' -> '13.3M per chỉ (= 133M per lượng)'; '13,3 - 13,7 triệu' likewise as a range."""
    def num(whole: str, frac: str | None) -> float:
        return float(f"{whole}.{frac or 0}")

    def full(m: re.Match) -> str:
        v = num(m[1], m[2])
        return f"{v:g}M per chỉ (= {v * 10:g}M per lượng)"

    def trieu(m: re.Match) -> str:
        a = num(m[1], m[2])
        if m[3]:
            b = num(m[3], m[4])
            return f"{a:g}-{b:g}M per chỉ (= {a * 10:g}-{b * 10:g}M per lượng)"
        return f"{a:g}M per chỉ (= {a * 10:g}M per lượng)"

    return CHI_TRIEU.sub(trieu, CHI_FULL.sub(full, text or ""))


def luong_out_of_range(text: str) -> bool:
    for m in LUONG_FIGURE.finditer(text or ""):
        raw = m[1]
        # "132,5" / "132.5" is a decimal; "132.500" (thousands) does not occur before "triệu".
        value = float(raw.replace(",", "."))
        if not VN_GOLD_RANGE[0] <= value <= VN_GOLD_RANGE[1]:
            return True
    return False


def usable_local(topic: str, item: dict[str, Any]) -> bool:
    """A local page the merge will keep for a "now" question: local, and undated or fresh."""
    if local_score(topic, item.get("title") or "", item.get("snippet") or "", item.get("url") or "") != -1.0:
        return False
    base = local_today()
    when = item_date(item, base)
    return when is None or (base - when).days <= SETTINGS.now_days


def local_topic(query: str) -> str | None:
    for name, (test, _, _, _) in LOCAL_TOPICS.items():
        if test(query or ""):
            return name
    return None


def local_score(topic: str, title: str, snippet: str, url: str) -> float | None:
    """-1 for a local source (ahead of a fresher world one), None (drop) for a page that only gives
    the world price converted (per ounce or gram, about 10x off a tael), 0 otherwise."""
    _, world_site, prefer, avoid = LOCAL_TOPICS[topic]
    text = f"{title} {snippet} {url}"
    if world_site.search(text):
        return None
    if topic == "vn-gold" and luong_out_of_range(text):
        return None  # a per-lượng figure outside 100-200 million: the unit is wrong
    if prefer.search(text):
        return -1.0
    return None if avoid.search(text) else 0.0


# Known live-weather sites whose current-conditions pages carry no date because they are today's.
# Not their 10-day, monthly, history or "yesterday" pages.
LIVE_WEATHER_SITE = re.compile(
    r"(?:^|\.)(?:accuweather\.com|weather\.com|theweathernetwork\.com|msn\.com|wunderground\.com|"
    r"timeanddate\.com)$", re.I)
LIVE_WEATHER_PATH = re.compile(r"weather|current|today|hourly|forecast", re.I)
NOT_LIVE = re.compile(
    r"10-day|tenday|14-day|15-day|ten-day|month|history|historic|yesterday|tomorrow|past|climate|average|"
    r"annual|daily|/ext\b|/date/|weekend", re.I)


# Weather snapshot pages (Yandex): one reading at some hour, often hours old ("twenty C
# at seven PM"). Never live; dropped when two other weather results remain.
SNAPSHOT_WEATHER_SITE = re.compile(r"(?:^|\.)yandex\.[a-z.]+$", re.I)
WEATHER_QUERY = re.compile(r"weather|temperature|forecast|\brain|\bsnow|umbrella|\bhumid|\bstorm|thời tiết|nhiệt độ|dự báo|\bmưa\b|\bnắng\b|\bbão\b|độ ẩm", re.I)


def is_weather_snapshot(url: str) -> bool:
    from urllib.parse import urlsplit

    u = urlsplit(url or "")
    return bool(SNAPSHOT_WEATHER_SITE.search(u.netloc.lower().split(":")[0])) and bool(
        re.search(r"weather|pogoda|hava", u.path, re.I))


# Petrol prices change at a set hour ("giảm từ 15h hôm nay"): an article announcing
# today's change wins over price tables and earlier figures, which are dropped.
PETROL_QUERY = re.compile(r"xăng|giá dầu|dầu diesel|petrol|gasoline|fuel price|\bE5\b|RON ?95", re.I)
CHANGE_FROM = re.compile(
    r"(?:từ|kể từ|áp dụng từ)\s*(\d{1,2})\s*(?:h|giờ|:)\s*(?:\d{2})?\s*(?:chiều|sáng|tối|trưa)?\s*"
    r"(?:(nay|hôm nay)|ngày\s*(\d{1,2})[/-](\d{1,2}))|"
    r"(?:from|effective|as of)\s*(\d{1,2})(?::\d{2})?\s*(?:pm|am|p\.m\.|a\.m\.)\s*(today|on\s+\w+\s+(\d{1,2}))",
    re.I)
PRICE_FIGURE = re.compile(r"\b\d{2}[.,]\d{3}\b")


def announces_change_today(text: str, when: dt.date | None, base: dt.date) -> bool:
    """A page dated today that says prices change from an hour today. Undated pages do not count:
    price-table sites keep an old "từ 15h chiều nay" line for days (luatvietnam)."""
    if when != base:
        return False
    for m in CHANGE_FROM.finditer(text or ""):
        if m.group(2) or (m.group(6) or "").lower() == "today":
            return True
        if m.group(3) and m.group(4):
            return int(m.group(3)) == base.day and int(m.group(4)) == base.month
        if m.group(7):
            return int(m.group(7)) == base.day
    return False


def change_hour(text: str) -> int | None:
    """The hour (0-23) a petrol change starts at: "từ 15h", "từ 3 giờ chiều", "from 3 PM"."""
    m = re.search(r"(?:từ|kể từ|áp dụng từ)\s*(\d{1,2})\s*(?:h|giờ|:)\s*(?:\d{2})?\s*(chiều|sáng|tối|trưa)?|"
                  r"(?:from|effective|as of)\s*(\d{1,2})(?::\d{2})?\s*(pm|am|p\.m\.|a\.m\.)", text or "", re.I)
    if not m:
        return None
    hour = int(m.group(1) or m.group(3))
    part = (m.group(2) or m.group(4) or "").lower()
    if hour < 12 and part in ("chiều", "tối", "pm", "p.m."):
        hour += 12
    return hour if 0 <= hour <= 23 else None


def local_now() -> dt.datetime:
    try:
        from zoneinfo import ZoneInfo

        return dt.datetime.now(ZoneInfo(SETTINGS.timezone))
    except Exception:  # unknown zone: the server's own clock
        return dt.datetime.now()


def change_notes(hour: int | None, now: dt.datetime) -> tuple[str, str]:
    """Labels for (the announcement, the price tables), by whether the change has started yet
    (before 15:00 the model said 'from 3 PM prices have dropped' as if already done)."""
    if hour is not None and now.hour < hour:
        at = f"{hour}:00"
        return (f"announces today's price change from {at}; it is now {now:%H:%M}, so the change has NOT "
                f"happened yet: today's price until {at} is the one before it; say the new price applies "
                f"from {at}, in the future tense",
                f"the price now, until today's change at {at}")
    if hour is not None:
        return (f"announces today's price change, in force since {hour}:00 today: the new price is the "
                "current price", "the price BEFORE today's change (no longer current)")
    return ("announces today's price change: say the change and from what time; it is not in force before then",
            "the price BEFORE today's change")


# Climate, monthly and averages pages are not today's weather ("will it rain today" got
# AccuWeather's December page). Dropped for "now" questions.
MONTHS_RE = r"january|february|march|april|may|june|july|august|september|october|november|december"
CLIMATE_URL = re.compile(
    rf"climate|averages?\b|average-weather|weather-averages|monthly|month-weather|(?:{MONTHS_RE})-weather|"
    rf"/(?:{MONTHS_RE})(?:[/?#-]|$)|(?:weather|climate|temperature)-in-(?:{MONTHS_RE})|"
    rf"weatherspark|weather-atlas|holiday-weather|weather2visit|best-time", re.I)
CLIMATE_TITLE = re.compile(r"\bclimate\b|average weather|weather averages|monthly weather|khí hậu|trung bình tháng", re.I)
# "Now" weather questions (right now, currently, bây giờ): a page with current conditions ranks
# ahead of a day-forecast page (Wunderground "high 30, low 22" answered "right now").
CURRENT_ASK = re.compile(r"right now|\bnow\b|currently|current|at the moment|bây giờ|hiện tại|lúc này", re.I)
CURRENT_PAGE = re.compile(r"\bnow\b|current(?:ly)?|realfeel|feels like|hiện tại|bây giờ|\bas of\b|\d{1,2}:\d{2}\s*(?:am|pm)?\b.*°", re.I)
DAY_FORECAST = re.compile(r"\bhigh\s*(?:of\s*)?\d|\blow\s*(?:of\s*)?\d|\bhighs?\b|\blows?\b|tonight|daily forecast|"
                          r"daily-forecast|cao nhất|thấp nhất|ngày mai", re.I)
# MSN weather cards that are snapshots or about something else: "activity" pages (0°~18° ranges),
# "rain starting in about an hour" cards, pages showing another "recent location" (18 C).
MSN_CARD = re.compile(r"in about an hour|starting in about|recent locations|next ideal time", re.I)


def is_climate_page(url: str, title: str) -> bool:
    from urllib.parse import urlsplit

    u = urlsplit(url or "")
    return bool(CLIMATE_URL.search(u.path + "?" + u.query) or CLIMATE_URL.search(u.netloc)
                or CLIMATE_TITLE.search(title or ""))


def is_live_weather(url: str) -> bool:
    from urllib.parse import urlsplit

    u = urlsplit(url or "")
    host = u.netloc.lower().split(":")[0]
    path = f"{u.path}?{u.query}"
    if not LIVE_WEATHER_SITE.search(host) or not LIVE_WEATHER_PATH.search(path) or NOT_LIVE.search(path):
        return False
    return "msn.com" not in host or ("/weather/forecast" in u.path and "/activity" not in u.path)


# The first temperature in a snippet: "25°C", "25 °C", "Now 82°" (a bare value over 50 is Fahrenheit).
TEMPERATURE = re.compile(r"(-?\d{1,3}(?:[.,]\d)?)\s*°\s*([CF])?", re.I)
DISAGREE_C = 4.0


def snippet_celsius(text: str) -> float | None:
    m = TEMPERATURE.search(text or "")
    if not m:
        return None
    value = float(m[1].replace(",", "."))
    unit = (m[2] or "").upper()
    if unit == "F" or (not unit and value > 50):
        value = (value - 32) * 5 / 9
    return value


def mark_disagreeing(sources: list["Source"]) -> None:
    """Live weather pages whose temperature is more than DISAGREE_C from the others' median get a
    mark, so the model leans on the majority (an old crawl of a live page reads as today's)."""
    temps = [(src, snippet_celsius(src.snippet)) for src in sources if src.live]
    temps = [(src, t) for src, t in temps if t is not None]
    if len(temps) < 3:
        return
    for src, t in temps:
        others = sorted(x for other, x in temps if other is not src)
        mid = len(others) // 2
        median = others[mid] if len(others) % 2 else (others[mid - 1] + others[mid]) / 2
        src.disagrees = abs(t - median) > DISAGREE_C


QUERY_DATES = re.compile(
    r"\bngày\s+\d{1,2}(?:[/.-]\d{1,2}(?:[/.-]20\d\d)?|\s+tháng\s+\d{1,2}(?:\s+năm\s+20\d\d)?)?|\b\d{1,2}\s+tháng\s+\d{1,2}(?:\s+(?:năm\s+)?20\d\d)?|"
    r"\b\d{1,2}[/.-]\d{1,2}(?:[/.-]20\d\d)?\b|"
    r"\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+\d{1,2}(?:st|nd|rd|th)?,?(?:\s+20\d\d)?\b|"
    r"\b\d{1,2}(?:st|nd|rd|th)?\s+(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*(?:\s+20\d\d)?\b|\b20\d\d\b",
    re.I)


def strip_dates(query: str) -> str:
    return " ".join(QUERY_DATES.sub(" ", query or "").split())


def all_too_old(items: list[dict[str, Any]]) -> bool:
    """Every result is dated older than SL_NOW_DAYS: none is undated or fresh."""
    base = local_today()
    dates = [item_date(it, base) for it in items[: SETTINGS.results + 5]]
    return bool(dates) and all(d is not None and (base - d).days > SETTINGS.now_days for d in dates)


def is_now_question(query: str) -> bool:
    return bool(NOW_QUESTION.search(query or ""))


def url_date(url: str, base: dt.date) -> dt.date | None:
    for pattern in (URL_YMD, URL_YMD8):
        for m in pattern.finditer(url or ""):
            try:
                found = dt.date(int(m[1]), int(m[2]), int(m[3]))
            except ValueError:
                continue
            if found <= base + dt.timedelta(days=1):
                return found
    m = URL_YM.search(url or "")
    if m:
        try:
            first = dt.date(int(m[1]), int(m[2]), 1)
        except ValueError:
            return None
        nxt = (first + dt.timedelta(days=32)).replace(day=1)
        # Year and month only: the month's last day, or today, whichever is earlier (generous).
        return min(nxt - dt.timedelta(days=1), base) if first <= base else None
    return None


async def page_date(http: httpx.AsyncClient, url: str) -> str | None:
    """The page's own date from its meta tags or JSON-LD, read from its first 96 KB."""
    buf = b""
    async with http.stream("GET", url, headers={"User-Agent": "Mozilla/5.0", "Accept": "text/html"},
                           follow_redirects=True) as resp:
        if resp.status_code != 200 or "html" not in resp.headers.get("content-type", ""):
            return None
        async for chunk in resp.aiter_bytes():
            buf += chunk
            if len(buf) > 96_000:
                break
    html = buf.decode("utf-8", "replace")
    m = PAGE_MODIFIED.search(html) or PAGE_PUBLISHED.search(html)
    return m[1] if m else None


async def add_page_dates(http: httpx.AsyncClient, items: list[dict[str, Any]]) -> None:
    """For the undated results a "now" question will show, the page's own date, all at once,
    within SL_PAGE_DATE_TIMEOUT; a page that is slow or gives nothing stays undated."""
    base = local_today()
    todo = [it for it in items[: SETTINGS.results + 3]
            if it.get("url") and "page_date" not in it and item_date(it, base) is None]
    if not todo:
        return
    tasks = [asyncio.create_task(page_date(http, it["url"])) for it in todo]
    done, pending = await asyncio.wait(tasks, timeout=SETTINGS.page_date_timeout)
    for t in pending:
        t.cancel()
    for it, t in zip(todo, tasks):
        got = None
        if t in done and not t.cancelled() and t.exception() is None:
            got = t.result()
        it["page_date"] = got or ""  # "" = looked, nothing found; not looked up again from cache


def item_date(item: dict[str, Any], base: dt.date) -> dt.date | None:
    """A result's date: Serper's date field, the snippet, the title, the URL, then the page."""
    for text in (item.get("date"), item.get("snippet"), item.get("title")):
        found = parse_date(text or "", base)
        if found:
            return found
    return url_date(item.get("url") or "", base) or parse_date(item.get("page_date") or "", base)


def local_today() -> dt.date:
    return dt.date.fromisoformat(today())


def parse_date(text: str, base: dt.date) -> dt.date | None:
    """A result's date from Serper's date field or the snippet: absolute dates, or 'N days ago'."""
    if not text:
        return None
    m = RELATIVE.search(text)
    if m:
        return base - dt.timedelta(days=int(m[1]) * UNIT_DAYS[m[2].lower()])
    m = VI_RELATIVE.search(text)
    if m:
        return base - dt.timedelta(days=int(m[1]) * UNIT_DAYS[VI_UNITS[m[2].lower()]])
    for pattern, parts in DATE_PATTERNS:
        m = pattern.search(text)
        if m:
            try:
                y, mo, d = parts(m)
                found = dt.date(y, mo, d) if mo else None
            except (TypeError, ValueError):
                found = None
            if found and found <= base + dt.timedelta(days=1):
                return found
    m = US_TODAY.search(text)
    if m:
        try:
            return dt.date(base.year, int(m[1]), int(m[2]))
        except ValueError:
            pass
    m = VI_DAY_MONTH.search(text)
    if m:
        try:
            found = dt.date(base.year, int(m[2]), int(m[1]))
            return found if found <= base + dt.timedelta(days=1) else found.replace(year=base.year - 1)
        except ValueError:
            return None
    return None


def site_name(title: str, url: str) -> tuple[str, str]:
    """A speakable site name and the bare domain: the title's trailing ' - Site' or ' | Site'
    when it names the domain, else the domain."""
    from urllib.parse import urlsplit

    domain = urlsplit(url).netloc.lower().removeprefix("www.")
    for sep in (" | ", " - ", " – ", " — "):
        if sep in title:
            tail = title.rsplit(sep, 1)[1].strip()
            brand = re.sub(r"[^a-z0-9]", "", tail.lower())
            # Only a tail that names the site itself ("AccuWeather" on accuweather.com), not a
            # place or a section ("Hanoi, Hanoi, VN").
            if 2 <= len(tail) <= 30 and len(brand) >= 3 and brand in domain.replace(".", "").replace("-", ""):
                return tail, domain
    return domain, domain


def fmt_date(d: dt.date) -> str:
    return f"{d.day} {d.strftime('%b')} {d.year}"


def is_vietnamese(text: str) -> bool:
    return bool(re.search(r"[ăâđêôơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ]", text.lower()))


COVERED_TOPIC = re.compile(r"\bprices?\b|\bgiá\b|tỷ giá|exchange rate", re.I)


def closing_line(query: str) -> str:
    # Weather and price results usually answer the question, yet Qwen often searched a second time
    # (3 rounds, first words 3.4-5.6 s): the results say so.
    covered = bool(WEATHER_QUERY.search(query or "") or COVERED_TOPIC.search(query or "") or local_topic(query or ""))
    if is_vietnamese(query):
        line = "Dùng kết quả mới nhất; kết quả ghi 'older' là tin cũ, đừng dùng cho hôm nay. Nói tên trang một lần, ngắn gọn."
        if covered:
            line += " Các kết quả này đã đủ cho câu hỏi; trả lời ngay, trừ khi còn thiếu điều được hỏi."
        return line
    line = "Use the newest results; results marked 'older' are old news, not today's. Say the site name once, briefly."
    if covered:
        line += " These results cover the question; answer now unless something asked is missing."
    return line


# Gold purity "9999" in a Vietnamese answer came out as Chinese numerals ("nhẫn tr九千九百九十九").
# The spoken Vietnamese form is put beside it, so the model has words to say.
PURITY = re.compile(r"(?<![\d.,])(9999|999\.9)(?![\d.,]*\d)")


def spoken_purity(text: str) -> str:
    return PURITY.sub(lambda m: f"{m[1]} (bốn số chín)", text or "")


def merge(turn: Turn, fetched: list[Fetched]) -> list[str]:
    """Number the new results after the turn's earlier ones, drop repeats (same page, or a
    near-same snippet) across all the searches of the turn, and give each call its tool result."""
    seen_urls = {url_key(s.url) for s in turn.sources}
    seen_snippets = [snippet_key(s.snippet) for s in turn.sources]
    texts: list[str] = []
    for f in fetched:
        turn.search_ms.append(f.ms)
        if f.unavailable:
            texts.append("Web search is unavailable right now. Say in one short sentence that you can't "
                         "search the web right now; do not give a current figure, result or news from "
                         "memory as if it were today's.")
            continue
        if f.failed:
            texts.append("The search failed. Answer from your own knowledge and say it may be out of date.")
            continue
        turn.providers.append(f.provider)
        base = local_today()
        candidates: list[tuple[float, int, Source, str, str]] = []
        dropped = 0
        now_q = is_now_question(f.query)
        too_old: list[dt.date] = []
        wrong_place = 0
        world_price = 0
        # Places only matter for "now" questions (today's weather in Hanoi); a general question
        # about a country often has results that name other countries.
        asked = places(f.query) if now_q and SETTINGS.place_filter else (set(), set())
        local = local_topic(f.query)
        vi_query = is_vietnamese(f.query)
        cand_urls: set[str] = set()
        cand_snippets: list[str] = []
        for pos, item in enumerate(f.items):
            url = item.get("url") or ""
            if not url:
                continue
            snippet = trim(item.get("snippet") or "", SETTINGS.snippet_chars)
            key, skey = url_key(url), snippet_key(snippet)
            if key in seen_urls or key in cand_urls or any(
                    near_same(skey, other) for other in [*seen_snippets, *cand_snippets]):
                dropped += 1
                continue
            when = item_date(item, base)
            if now_q and when is not None and (base - when).days > SETTINGS.now_days:
                too_old.append(when)  # an old page is not an answer to "now"
                turn.cut.append({"why": "too_old", "date": when.isoformat(), "url": url,
                                 "raw_date": item.get("date") or "", "title": (item.get("title") or "")[:100]})
                continue
            title = trim(item.get("title") or url, 120)
            score = 0.0
            if asked[0] or asked[1]:
                hit = place_matches(asked, places(f"{title} {snippet}", url))
                if hit is False:
                    wrong_place += 1  # names another city or country only
                    found = places(f"{title} {snippet}", url)
                    turn.cut.append({"why": "wrong_place", "asked": sorted(asked[0] | asked[1]),
                                     "found": sorted(found[0] | found[1]), "url": url, "title": title[:100]})
                    continue
                score -= 0.25 if hit else 0.0
            if local:
                ls = local_score(local, title, snippet, url)
                if ls is None:
                    world_price += 1  # a converted world price is not the local price asked
                    turn.cut.append({"why": "world_price", "url": url, "title": title[:100]})
                    continue
                score += ls
            # Fresh first (known date within FRESH_DAYS, or a live weather page), then undated,
            # then older ones.
            live = when is None and is_live_weather(url)
            if when is None and not live:
                score += 1.0
            elif when is not None and (base - when).days > FRESH_DAYS:
                score += 2.0
            if MULTI_DAY.search(f"{title} {url} {snippet}"):
                score += 0.5
            site, _ = site_name(title, url)
            cand_urls.add(key)
            cand_snippets.append(skey)
            candidates.append((score, pos, Source(n=0, title=title, url=url, snippet=snippet, site=site, date=when,
                                                  live=live),
                               key, skey))
        if now_q and WEATHER_QUERY.search(f.query):
            kept, msn_kept = [], False
            for c in candidates:
                src = c[2]
                host = src.url.split("/")[2].lower() if src.url.count("/") >= 2 else ""
                why = None
                if is_climate_page(src.url, src.title):
                    why = "climate"
                elif host.endswith("msn.com") and ("/activity" in src.url or MSN_CARD.search(src.snippet)):
                    why = "msn_card"
                elif host.endswith("msn.com") and msn_kept:
                    why = "msn_repeat"  # one MSN page at most; it once filled every slot
                if why:
                    turn.cut.append({"why": why, "url": src.url, "title": src.title[:100]})
                    continue
                if host.endswith("msn.com"):
                    msn_kept = True
                    c = (c[0] + 0.5, *c[1:])  # behind AccuWeather / weather.com / timeanddate
                if CURRENT_ASK.search(f.query) or CURRENT_ASK.search(turn.user_text):
                    page = f"{src.url} {src.title} {src.snippet}"
                    if DAY_FORECAST.search(page) and not CURRENT_PAGE.search(f"{src.url} {src.snippet}"):
                        c = (c[0] + 1.0, *c[1:])  # a day forecast answers "today", not "now"
                kept.append(c)
            candidates = kept
            snaps = [c for c in candidates if is_weather_snapshot(c[2].url)]
            if snaps and len(candidates) - len(snaps) >= 2:
                for c in snaps:
                    turn.cut.append({"why": "snapshot", "url": c[2].url, "title": c[2].title[:100]})
                candidates = [c for c in candidates if c not in snaps]
            else:
                for c in snaps:
                    c[2].note = "a snapshot from some earlier hour, not live"
                candidates = [(c[0] + 3.0, *c[1:]) if c in snaps else c for c in candidates]
        if PETROL_QUERY.search(f.query) and not ZONE_ASKED.search(f.query):
            zoned = [c for c in candidates if ZONE.search(f"{c[2].title} {c[2].snippet}")]
            for c in zoned:
                turn.cut.append({"why": "zone", "url": c[2].url, "title": c[2].title[:100]})
            candidates = [c for c in candidates if c not in zoned]
        if PETROL_QUERY.search(f.query):
            news = [c for c in candidates if announces_change_today(f"{c[2].title} {c[2].snippet}", c[2].date, base)]
            # Turn-wide: an announcement found by an earlier search of this turn also rules out the
            # figures a later search brings (the second search re-added 18,580).
            earlier = any(src.note.startswith("announces today's price change") for src in turn.sources)
            if news or earlier:
                # The announcement wins: first, labelled. Price tables are kept (at most two),
                # labelled as the price before the change, so the model can say both without
                # blending them (cutting every table left vague or old figures).
                kept, before = [], 0
                if turn.change_hour is None:
                    turn.change_hour = next((h for c in news for h in [change_hour(f"{c[2].title} {c[2].snippet}")]
                                             if h is not None), None)
                news_note, table_note = change_notes(turn.change_hour, local_now())
                for c in candidates:
                    if c in news:
                        c[2].note = news_note
                        kept.append((c[0] - 5.0, *c[1:]))
                    elif PRICE_FIGURE.search(f"{c[2].title} {c[2].snippet}"):
                        if before >= 2:
                            turn.cut.append({"why": "before_change", "url": c[2].url, "title": c[2].title[:100]})
                            continue
                        before += 1
                        c[2].note = table_note
                        kept.append(c)
                    else:
                        kept.append(c)
                candidates = kept
        # All candidates ranked, then the best SL_RESULTS (Serper's order breaks ties).
        candidates.sort(key=lambda c: (c[0], c[1]))
        picked: list[Source] = []
        for _, _, src, key, skey in candidates[: SETTINGS.results]:
            seen_urls.add(key)
            seen_snippets.append(skey)
            picked.append(src)
        mark_disagreeing(picked)
        lines: list[str] = []
        for src in picked:
            src.n = len(turn.sources) + 1
            turn.sources.append(src)
            if src.live:
                when = "live: today" + (", disagrees with the other sources" if src.disagrees else "")
            elif src.date is None:
                when = "date unknown"
            elif (base - src.date).days <= FRESH_DAYS:
                when = fmt_date(src.date)
            else:
                when = f"older: {fmt_date(src.date)}"
            if src.note:
                when += f", {src.note}"
            text = per_chi(src.snippet) if local == "vn-gold" else src.snippet
            title = src.title
            if vi_query:
                title, text = spoken_purity(title), spoken_purity(text)
            lines.append(f"[{src.n}] {src.site}, {when}: {title}. {text}")
        if lines and local == "vn-gold":
            lines.append(VN_GOLD_UNITS)
        if lines:
            lines.append(closing_line(f.query))
        turn.duplicates += dropped
        turn.too_old += len(too_old)
        turn.wrong_place += wrong_place + world_price
        if f.page_ms is not None:
            turn.page_ms.append(f.page_ms)
        if f.sub_ms is not None:
            turn.sub_ms.append(f.sub_ms)
        if lines:
            texts.append("\n".join(lines))
        elif world_price and not too_old and not wrong_place:
            if local == "vn-petrol":
                texts.append("The search found only world or converted fuel prices, not Vietnam's pump price in "
                             "dong per litre. Say you could not find today's local price; do not convert one.")
            else:
                texts.append("The search found only world gold prices, not Vietnam's SJC/PNJ/DOJI price per lượng. "
                             "Say you could not find today's local price; do not convert the world price.")
        elif wrong_place and not too_old:
            texts.append("The search found only pages about other places. Say you could not find it for "
                         "the place asked; do not give another place's figures.")
        elif too_old:
            texts.append(f"The search found only older pages (newest {fmt_date(max(too_old))}), nothing from "
                         "today. Say you could not find today's figure; do not give an old one as today's.")
        elif dropped:
            texts.append("The same pages as the other search results above; nothing new.")
        else:
            texts.append("The search found nothing. Answer from your own knowledge and say it may be out of date.")
    return texts


def call_query(args: str) -> str | None:
    """The query of a finished web_search call, or None while its arguments are still streaming."""
    try:
        parsed = loads(args or "")
    except ValueError:
        return None
    if not isinstance(parsed, dict):
        return None
    return str(parsed.get("query") or "").strip() or "latest news"


class Searches:
    """The web_search calls of one round. Streamed start: each search starts
    as a task the moment its call's arguments are complete, while the model is still writing the
    next call. Sequential start (for measuring only) waits for the message and runs them one by one."""

    def __init__(self, http: httpx.AsyncClient, streamed: bool, t0: float, asked: set[int] | None = None) -> None:
        self.http, self.streamed, self.t0 = http, streamed, t0
        self.asked = asked or set()
        self.calls: dict[int, dict[str, Any]] = {}
        self.first_done_ms: float | None = None

    def update(self, idx: int, call_id: str | None, args: str) -> None:
        entry = self.calls.setdefault(idx, {"id": None, "args": "", "query": None, "task": None})
        entry["id"] = entry["id"] or call_id
        entry["args"] += args
        if entry["query"] is None:
            q = call_query(entry["args"])
            if q is not None:
                self._done(entry, q)

    def _done(self, entry: dict[str, Any], query: str) -> None:
        query = fix_year(query, self.asked)
        entry["query"] = query
        if self.first_done_ms is None:
            self.first_done_ms = (time.perf_counter() - self.t0) * 1000
        if self.streamed:
            first = not any(e["task"] is not None for e in self.calls.values())
            entry["task"] = asyncio.create_task(fetch(self.http, query, first))

    async def results(self, rnd: int) -> list[tuple[str, Fetched]]:
        for entry in self.calls.values():  # a call whose arguments never parsed: search anyway
            if entry["query"] is None:
                self._done(entry, "latest news")
        out = []
        if self.streamed:
            fetched = await asyncio.gather(*(e["task"] for e in self.calls.values()))
        else:
            fetched = [await fetch(self.http, e["query"], i == 0) for i, e in enumerate(self.calls.values())]
        for (idx, entry), f in zip(self.calls.items(), fetched):
            out.append((entry["id"] or f"call_{rnd}_{idx}", f))
        return out

    def cancel(self) -> None:
        for entry in self.calls.values():
            if entry["task"] is not None and not entry["task"].done():
                entry["task"].cancel()


def citations(turn: Turn, text: str) -> list[dict[str, Any]]:
    cited = {int(n) for n in re.findall(r"\[(\d+)\]", text)}
    return [{"index": s.n, "title": s.title, "url": s.url, "cited": s.n in cited} for s in turn.sources]


def prepare(body: dict[str, Any]) -> dict[str, Any]:
    """The upstream request for a search turn. The caller's messages are never changed: the layer
    adds its own system message only when there is none, or when the flag asks with "note": true
    (then as a second system message after the caller's). A caller's own web_search tool is kept
    as it is; the layer's is added only when the caller has none."""
    out = {k: v for k, v in body.items() if k != "web_search"}
    tools = list(body.get("tools") or [])
    choice = body.get("tool_choice")
    forced_web = isinstance(choice, dict) and (choice.get("function") or {}).get("name") == TOOL_NAME
    if is_memory_question(last_user_text(body)) and not forced_web:
        # About the user's own past ("remind me what I planned"): the web cannot answer it, and
        # Qwen sometimes searched it anyway. Web search is left out of this request.
        tools = [t for t in tools if (t.get("function") or {}).get("name") != TOOL_NAME]
        if tools:
            out["tools"] = tools
        else:
            out.pop("tools", None)
            out.pop("tool_choice", None)
        return out
    if not any((t.get("function") or {}).get("name") == TOOL_NAME for t in tools):
        tools.append(tool_schema())
    out["tools"] = tools
    messages = list(body.get("messages") or [])
    has_system = any(m.get("role") == "system" for m in messages)
    if not has_system:
        messages.insert(0, {"role": "system", "content": search_note(inline_citations(body))})
    elif flag_options(body).get("note"):
        at = next((i for i, m in enumerate(messages) if m.get("role") != "system"), len(messages))
        messages.insert(at, {"role": "system", "content": search_note(inline_citations(body))})
    out["messages"] = messages
    return out


class ToolText:
    """Removes a tool call Qwen writes as text ("<tool_call>...</tool_call>", seen when tools are
    off for the last round) from streamed content, holding back only a possible partial tag."""

    OPEN, CLOSE = "<tool_call>", "</tool_call>"

    def __init__(self) -> None:
        self.buf = ""
        self.inside = False
        self.dropped = False

    def feed(self, text: str) -> str:
        self.buf += text
        out = ""
        while True:
            if self.inside:
                i = self.buf.find(self.CLOSE)
                if i < 0:
                    self.buf = self.buf[-(len(self.CLOSE) - 1):]
                    return out
                self.buf, self.inside = self.buf[i + len(self.CLOSE):], False
                continue
            i = self.buf.find(self.OPEN)
            if i >= 0:
                out += self.buf[:i]
                self.buf, self.inside, self.dropped = self.buf[i + len(self.OPEN):], True, True
                continue
            stray = self.buf.find(self.CLOSE)
            if stray >= 0:
                out += self.buf[:stray]
                self.buf, self.dropped = self.buf[stray + len(self.CLOSE):], True
                continue
            keep = next((k for k in range(min(len(self.CLOSE) - 1, len(self.buf)), 0, -1)
                         if self.OPEN.startswith(self.buf[-k:]) or self.CLOSE.startswith(self.buf[-k:])), 0)
            out += self.buf[: len(self.buf) - keep]
            self.buf = self.buf[len(self.buf) - keep:]
            return out

    def flush(self) -> str:
        rest, self.buf = ("" if self.inside else self.buf), ""
        return rest


# The no-tools retry after a round that only wrote a tool call as text. Seen on a petrol question
# with thinking off and max_tokens 400: 4 short rounds, the last two wrote a search call as text, no
# words, so the turn ended in the no-answer line. A user turn, not a system one: Qwen's template wants
# system messages first.
ANSWER_NOW = {"role": "user", "content": "Answer my question now from the search results above, in plain "
                                         "words. No more searches."}


def no_thinking(req: dict[str, Any]) -> None:
    """The empty-turn retry asks for no thinking: at a low max_tokens the model spent the
    whole cap on hidden reasoning and wrote no words, twice (caps 200 and 450)."""
    req["chat_template_kwargs"] = {**(req.get("chat_template_kwargs") or {}), "enable_thinking": False}


def strip_tool_text(text: str | None) -> tuple[str, bool]:
    f = ToolText()
    out = f.feed(text or "") + f.flush()
    return out, f.dropped


def after_search(choice: Any) -> Any:
    """The caller's tool_choice for the round after a search: a choice that forces a tool call
    ('required', or web_search by name) would force another search, so it becomes 'auto'."""
    if choice == "required" or (isinstance(choice, dict) and (choice.get("function") or {}).get("name") == TOOL_NAME):
        return "auto"
    return choice


def add_usage(total: dict[str, int] | None, usage: dict[str, Any] | None) -> dict[str, int] | None:
    if not usage:
        return total
    total = dict(total or {})
    for key in ("prompt_tokens", "completion_tokens", "total_tokens"):
        total[key] = total.get(key, 0) + int(usage.get(key) or 0)
    return total


def write_debug(turn: Turn, queries: list[str], answer: str) -> None:
    if not SETTINGS.debug_log:
        return
    record = {"at": time.strftime("%Y-%m-%dT%H:%M:%S"), "queries": queries, "answer": answer,
              "sources": [{"n": x.n, "site": x.site, "date": x.date.isoformat() if x.date else None, "url": x.url, "snippet": x.snippet} for x in turn.sources],
              "cut": turn.cut, "rounds": turn.round_log}
    with open(SETTINGS.debug_log, "ab") as fh:
        fh.write(dumps(record) + b"\n")


def question_mark(body: dict[str, Any]) -> str:
    """A short hash of the last user message: matches a turn to a caller's log without storing speech."""
    import hashlib

    return hashlib.sha256(last_user_text(body).strip().lower().encode()).hexdigest()[:10]


def write_timing(record: dict[str, Any], body: dict[str, Any] | None = None) -> None:
    if not SETTINGS.timing_log:
        return
    record = {"at": dt.datetime.now().astimezone().isoformat(timespec="seconds"), **record}
    if body is not None:
        record["q"] = question_mark(body)
    with open(SETTINGS.timing_log, "ab") as fh:
        fh.write(dumps(record) + b"\n")


# ---------------------------------------------------------------------------------------------
# Streaming search turn


async def sse_lines(resp: httpx.Response) -> AsyncIterator[bytes]:
    async for line in resp.aiter_lines():
        if line.startswith("data:"):
            yield line[5:].strip().encode()


def no_answer_text(body: dict[str, Any]) -> str:
    """Said when the model ends a searched turn with no words even after a retry: never silence."""
    if is_vietnamese(last_user_text(body)):
        return "Xin lỗi, mình chưa tổng hợp được câu trả lời từ kết quả tìm kiếm. Bạn hỏi lại giúp mình nhé."
    return "Sorry, I couldn't put an answer together from the search just now. Could you ask again?"


def sse(obj: Any) -> bytes:
    return b"data: " + dumps(obj) + b"\n\n"


async def stream_search(app_http: httpx.AsyncClient, body: dict[str, Any], headers: dict[str, str]) -> AsyncIterator[bytes]:
    t_start = time.perf_counter()
    turn = Turn(user_text=last_user_text(body))
    req = prepare(body)
    want_usage = bool((body.get("stream_options") or {}).get("include_usage"))
    stream_id: str | None = None
    created: int | None = None
    model = body.get("model")
    usage_total: dict[str, int] | None = None
    answer_text: list[str] = []
    finish = "stop"
    sent_role = False
    first_out_ms: float | None = None
    streamed = flag_options(body).get("start", "streamed") != "sequential"
    all_queries: list[str] = []

    retry = False
    empty_retry = False
    caller_index: dict[int, int] = {}
    forced = should_force(body)
    caller_choice = req.get("tool_choice")
    if forced:
        req["tool_choice"] = {"type": "function", "function": {"name": TOOL_NAME}}
    for rnd in range(SETTINGS.max_rounds + 2):
        if rnd == SETTINGS.max_rounds + 1:
            if not retry and not empty_retry:
                break
            # The last round wrote only a tool call: once more, with the results so far and no
            # tools in the request at all, so nothing invites another call.
            req.pop("tools", None)
            req.pop("tool_choice", None)
            req["messages"] = req["messages"] + [ANSWER_NOW]
        elif rnd == SETTINGS.max_rounds and "tools" in req:
            req["tool_choice"] = "none"  # out of search rounds: answer with what we have
        turn.rounds = rnd + 1
        tool_text = ToolText()
        markers = MarkerStrip() if not turn.search_ms else None  # no search yet: markers are made up
        searches = Searches(app_http, streamed, t_start, asked_years(last_user_text(body)))
        caller_index: dict[int, int] = {}  # caller tool calls: upstream index -> index sent out
        round_text: list[str] = []
        round_finish: str | None = None
        round_reasoning = 0
        t_round = time.perf_counter()
        if rnd:
            turn.reprefill_ms.append((t_round - t_start) * 1000)
        got_first = False
        async with app_http.stream("POST", "/v1/chat/completions", json=req, headers=headers) as resp:
            if resp.status_code != 200:
                data = await resp.aread()
                yield sse({"error": {"message": "upstream error", "status": resp.status_code, "body": data.decode(errors="replace")[:500]}})
                yield b"data: [DONE]\n\n"
                return
            async for data in sse_lines(resp):
                if data == b"[DONE]":
                    break
                chunk = loads(data)
                stream_id = stream_id or chunk.get("id")
                created = created or chunk.get("created")
                model = chunk.get("model") or model
                usage_total = add_usage(usage_total, chunk.get("usage"))
                choices = chunk.get("choices") or []
                if not choices:
                    continue  # usage-only chunk: summed, sent once at the end
                choice = choices[0]
                delta = dict(choice.get("delta") or {})
                if not got_first and (delta.get("content") or delta.get("reasoning_content") or delta.get("tool_calls")):
                    got_first = True
                    turn.first_token_ms.append((time.perf_counter() - t_round) * 1000)
                fwd_calls = []
                for tc in delta.pop("tool_calls", None) or []:
                    idx = tc.get("index", 0)
                    name = (tc.get("function") or {}).get("name")
                    if idx in searches.calls or (idx not in caller_index and name == TOOL_NAME):
                        searches.update(idx, tc.get("id"), (tc.get("function") or {}).get("arguments") or "")
                    else:
                        caller_index.setdefault(idx, len(caller_index))
                        fwd_calls.append({**tc, "index": caller_index[idx]})
                if fwd_calls:
                    delta["tool_calls"] = fwd_calls
                if choice.get("finish_reason"):
                    round_finish = choice["finish_reason"]
                if delta.get("reasoning_content"):
                    round_reasoning += len(delta["reasoning_content"])
                if delta.get("content"):
                    delta["content"] = tool_text.feed(delta["content"])  # never stream a text tool call
                    if markers is not None:
                        delta["content"] = markers.feed(delta["content"])
                    if delta["content"] and not round_text and answer_text:
                        # A later round's words after an earlier round's ("Để tôi tìm... cho bạn.Hôm
                        # nay"): one space between them.
                        prev = "".join(answer_text)
                        if prev and not prev[-1].isspace() and not delta["content"][0].isspace():
                            delta["content"] = " " + delta["content"]
                    if delta["content"]:
                        round_text.append(delta["content"])
                    else:
                        delta.pop("content")
                if delta.get("role") and sent_role:
                    delta.pop("role")
                has_payload = bool(delta.get("content") or delta.get("reasoning_content") or delta.get("tool_calls") or delta.get("role"))
                if not has_payload:
                    continue
                if delta.get("role"):
                    sent_role = True
                if first_out_ms is None and (delta.get("content") or delta.get("tool_calls")):
                    first_out_ms = (time.perf_counter() - t_start) * 1000
                out = {**chunk, "id": stream_id, "created": created, "model": model, "usage": None,
                       "choices": [{**choice, "delta": delta, "finish_reason": None}]}
                yield sse(out)
            rest = tool_text.flush()
            if markers is not None:
                rest = markers.feed(rest) + markers.flush()
            if rest:
                round_text.append(rest)
                yield sse({"id": stream_id, "object": "chat.completion.chunk", "created": created, "model": model,
                           "choices": [{"index": 0, "delta": {"content": rest}, "finish_reason": None}]})
        turn.model_ms.append((time.perf_counter() - t_round) * 1000)
        answer_text.extend(round_text)
        turn.round_log.append({"finish": round_finish, "chars": len("".join(round_text)), "reasoning": round_reasoning,
                               "text_call_dropped": tool_text.dropped, "searches": len(searches.calls)})

        if rnd >= SETTINGS.max_rounds and not caller_index and (
                searches.calls or (tool_text.dropped and not "".join(round_text).strip())):
            # Out of rounds and the model still only called (or wrote a call): retry once.
            searches.cancel()
            turn.text_tool_calls += 1
            if rnd == SETTINGS.max_rounds:
                retry = True
                continue
            finish = "stop"
            break
        if not searches.calls or caller_index:
            # A plain answer, or the caller's own tools were called: the turn ends here.
            searches.cancel()
            if (not caller_index and turn.search_ms and not "".join(answer_text).strip()
                    and not empty_retry and rnd <= SETTINGS.max_rounds):
                # Searched, then no words at all (3.0 s, 5 citations, empty): once more
                # with the results and no tools, so the model can only answer.
                empty_retry = True
                turn.empty_retries += 1
                req.pop("tools", None)
                req.pop("tool_choice", None)
                no_thinking(req)
                continue
            finish = round_finish or "stop"
            if caller_index:
                finish = "tool_calls"
            break
        # Only web_search was called: gather the searches (already running), feed all results back
        # in one round, go round again.
        if searches.first_done_ms is not None:
            turn.first_call_done_ms.append(searches.first_done_ms)
        got = await searches.results(rnd)
        all_queries.extend(f.query for _, f in got)
        texts = merge(turn, [f for _, f in got])
        if forced:
            forced = False  # round 1 only: back to what the caller asked
            if caller_choice is None:
                req.pop("tool_choice", None)
            else:
                req["tool_choice"] = caller_choice
        if "tool_choice" in req:
            req["tool_choice"] = after_search(req["tool_choice"])
        req["messages"] = req["messages"] + [
            {
                "role": "assistant",
                "content": "".join(round_text) or None,
                "tool_calls": [
                    {"id": cid, "type": "function", "function": {"name": TOOL_NAME, "arguments": json.dumps({"query": f.query})}}
                    for cid, f in got
                ],
            }
        ] + [{"role": "tool", "tool_call_id": cid, "content": text} for (cid, _), text in zip(got, texts)]

    if turn.search_ms and not caller_index and not "".join(answer_text).strip():
        # Still no words after the retry: one plain sentence, never an empty answer.
        msg = no_answer_text(body)
        answer_text.append(msg)
        turn.empty_answers += 1
        yield sse({"id": stream_id, "object": "chat.completion.chunk", "created": created, "model": model,
                   "choices": [{"index": 0, "delta": {"role": "assistant", "content": msg} if not sent_role
                                else {"content": msg}, "finish_reason": None}]})
        finish = "stop"
    tail = {
        "id": stream_id, "object": "chat.completion.chunk", "created": created, "model": model,
        "choices": [{"index": 0, "delta": {}, "finish_reason": finish}],
    }
    if turn.sources:
        tail["citations"] = citations(turn, "".join(answer_text))
    yield sse(tail)
    if want_usage and usage_total:
        yield sse({"id": stream_id, "object": "chat.completion.chunk", "created": created, "model": model,
                   "choices": [], "usage": usage_total})
    yield b"data: [DONE]\n\n"
    write_debug(turn, all_queries, "".join(answer_text))
    write_timing({
        "kind": "search-stream", "rounds": turn.rounds, "searches": len(turn.search_ms),
        "search_ms": [round(x, 1) for x in turn.search_ms], "model_ms": [round(x, 1) for x in turn.model_ms],
        "first_token_ms": [round(x, 1) for x in turn.first_token_ms],
        "first_out_ms": round(first_out_ms, 1) if first_out_ms is not None else None,
        "total_ms": round((time.perf_counter() - t_start) * 1000, 1), "sources": len(turn.sources),
        "providers": turn.providers, "duplicates": turn.duplicates, "too_old": turn.too_old, "wrong_place": turn.wrong_place, "text_tool_calls": turn.text_tool_calls, "empty_retries": turn.empty_retries, "empty_answers": turn.empty_answers, "forced": should_force(body), "sub_ms": turn.sub_ms, "page_ms": [round(x, 1) for x in turn.page_ms], "start": "streamed" if streamed else "sequential",
        "first_call_done_ms": [round(x, 1) for x in turn.first_call_done_ms],
        "reprefill_ms": [round(x, 1) for x in turn.reprefill_ms],
    }, body)


async def complete_search(app_http: httpx.AsyncClient, body: dict[str, Any], headers: dict[str, str]) -> Response:
    t_start = time.perf_counter()
    turn = Turn(user_text=last_user_text(body))
    req = prepare(body)
    req["stream"] = False
    usage_total: dict[str, int] | None = None
    final: dict[str, Any] | None = None
    empty_retry = False
    forced = should_force(body)
    caller_choice = req.get("tool_choice")
    if forced:
        req["tool_choice"] = {"type": "function", "function": {"name": TOOL_NAME}}
    for rnd in range(SETTINGS.max_rounds + 2):
        if rnd == SETTINGS.max_rounds + 1:
            req.pop("tools", None)  # the last round wrote only a tool call: once more, no tools
            req.pop("tool_choice", None)
            req["messages"] = req["messages"] + [ANSWER_NOW]
        elif rnd == SETTINGS.max_rounds and "tools" in req:
            req["tool_choice"] = "none"
        turn.rounds = rnd + 1
        t_round = time.perf_counter()
        r = await app_http.post("/v1/chat/completions", json=req, headers=headers)
        turn.model_ms.append((time.perf_counter() - t_round) * 1000)
        if r.status_code != 200:
            return Response(r.content, status_code=r.status_code, media_type="application/json")
        final = r.json()
        usage_total = add_usage(usage_total, final.get("usage"))
        msg = final["choices"][0]["message"]
        text, dropped = strip_tool_text(msg.get("content"))
        if dropped:
            msg["content"] = text
        tcs = msg.get("tool_calls") or []
        turn.round_log.append({"finish": final["choices"][0].get("finish_reason"), "chars": len(text or ""),
                               "reasoning": len(msg.get("reasoning_content") or ""), "text_call_dropped": dropped,
                               "tool_calls": len(tcs)})
        if rnd >= SETTINGS.max_rounds:
            if any((tc.get("function") or {}).get("name") == TOOL_NAME for tc in tcs) or (dropped and not text.strip()):
                msg["tool_calls"] = [tc for tc in tcs if (tc.get("function") or {}).get("name") != TOOL_NAME] or None
                if rnd == SETTINGS.max_rounds and not msg["tool_calls"]:
                    continue  # retry once without tools
            break
        mine = [tc for tc in tcs if (tc.get("function") or {}).get("name") == TOOL_NAME]
        theirs = [tc for tc in tcs if tc not in mine]
        if not mine and not theirs and turn.search_ms and not (msg.get("content") or "").strip() and not empty_retry:
            empty_retry = True  # searched, then no words: once more with the results and no tools
            turn.empty_retries += 1
            req.pop("tools", None)
            req.pop("tool_choice", None)
            no_thinking(req)
            continue
        if not mine or theirs:
            if mine:  # the caller's tools win; drop ours from what they see
                msg["tool_calls"] = theirs
            break
        asked = asked_years(last_user_text(body))
        queries = [(tc.get("id") or f"call_{rnd}_{i}",
                    fix_year(call_query((tc.get("function") or {}).get("arguments") or "") or "latest news", asked))
                   for i, tc in enumerate(mine)]
        turn.queries_asked.extend(q for _, q in queries)
        fetched = await asyncio.gather(*(fetch(app_http, q, i == 0) for i, (_, q) in enumerate(queries)))
        texts = merge(turn, list(fetched))
        if forced:
            forced = False
            if caller_choice is None:
                req.pop("tool_choice", None)
            else:
                req["tool_choice"] = caller_choice
        if "tool_choice" in req:
            req["tool_choice"] = after_search(req["tool_choice"])
        req["messages"] = req["messages"] + [
            {"role": "assistant", "content": msg.get("content"), "tool_calls": mine}
        ] + [{"role": "tool", "tool_call_id": cid, "content": text} for (cid, _), text in zip(queries, texts)]
    assert final is not None
    last = final["choices"][0]["message"]
    if turn.search_ms and not (last.get("content") or "").strip() and not last.get("tool_calls"):
        last["content"] = no_answer_text(body)  # never an empty answer
        turn.empty_answers += 1
    if not turn.search_ms:  # no search ran: any [n] marker is made up
        msg = final["choices"][0]["message"]
        if msg.get("content"):
            msg["content"] = MARKER.sub("", msg["content"])
    if usage_total:
        final["usage"] = usage_total
    if turn.sources:
        final["citations"] = citations(turn, final["choices"][0]["message"].get("content") or "")
    write_debug(turn, turn.queries_asked, final["choices"][0]["message"].get("content") or "")
    write_timing({
        "kind": "search-complete", "rounds": turn.rounds, "searches": len(turn.search_ms),
        "search_ms": [round(x, 1) for x in turn.search_ms], "model_ms": [round(x, 1) for x in turn.model_ms],
        "total_ms": round((time.perf_counter() - t_start) * 1000, 1), "sources": len(turn.sources),
        "providers": turn.providers,
    }, body)
    return Response(dumps(final), media_type="application/json")


# ---------------------------------------------------------------------------------------------
# Routes


def forward_headers(request: Request) -> dict[str, str]:
    return {k: v for k, v in request.headers.items() if k.lower() not in SKIP_HEADERS}


async def relay(request: Request, body: bytes) -> Response:
    """Pass a request through untouched and stream the answer back as it comes."""
    http: httpx.AsyncClient = request.app.state.http
    up = http.build_request(
        request.method, request.url.path, params=request.url.query or None,
        content=body, headers=forward_headers(request),
    )
    resp = await http.send(up, stream=True)
    headers = {k: v for k, v in resp.headers.items() if k.lower() not in SKIP_RESPONSE_HEADERS}

    async def body_iter() -> AsyncIterator[bytes]:
        try:
            async for part in resp.aiter_raw():
                yield part
        finally:
            await resp.aclose()

    return StreamingResponse(body_iter(), status_code=resp.status_code, headers=headers)


async def chat(request: Request) -> Response:
    if not client_allowed(request):
        return JSONResponse({"error": {"message": "forbidden"}}, status_code=403)
    raw = await request.body()
    # Cheap test first: a body without the tool's name cannot ask for search, so it is not parsed.
    if TOOL_NAME.encode() not in raw:
        return await relay(request, raw)
    try:
        body = loads(raw)
    except ValueError:
        return await relay(request, raw)
    if not isinstance(body, dict) or not wants_search(body):
        return await relay(request, raw)
    if not SWITCH.search_on():
        # The whole layer is off: straight through, with no web_search flag or tool left in it.
        return await relay(request, dumps(without_search(body)))
    headers = {k: v for k, v in forward_headers(request).items() if k.lower() != "content-type"}
    http: httpx.AsyncClient = request.app.state.http
    if body.get("stream"):
        return StreamingResponse(
            stream_search(http, body, headers), media_type="text/event-stream",
            headers={"cache-control": "no-cache", "x-accel-buffering": "no"},
        )
    return await complete_search(http, body, headers)


async def passthrough(request: Request) -> Response:
    if not client_allowed(request):
        return JSONResponse({"error": {"message": "forbidden"}}, status_code=403)
    return await relay(request, await request.body())


async def layer_health(request: Request) -> Response:
    out = {"ok": True, "upstream": SETTINGS.upstream, "searxng": SETTINGS.searxng, "mode": SETTINGS.mode,
           "search": "on" if SWITCH.search_on() else "off", "serper_mode": RECORDED.state()}
    if SETTINGS.mode == "split":
        out["router"] = ROUTER.state()
    return JSONResponse(out)


async def layer_searchtest(request: Request) -> Response:
    """One search, for measuring: ?q=...&mode=serper|searxng|race. Timing and provider only."""
    if not client_allowed(request):
        return JSONResponse({"error": {"message": "forbidden"}}, status_code=403)
    http: httpx.AsyncClient = request.app.state.http
    q = request.query_params.get("q", "weather today")
    mode = request.query_params.get("mode", SETTINGS.mode)
    t0 = time.perf_counter()
    try:
        if mode == "searxng":
            provider, items = "searxng", await search_searxng(http, q)
        elif mode == "serper-only":
            provider, items = "serper", await search_serper(http, q, serper_key())
        else:
            provider, items = await find(http, q, mode)
        ok = True
    except (httpx.HTTPError, ValueError) as err:
        provider, items, ok = type(err).__name__, [], False
    return JSONResponse({"mode": mode, "ok": ok, "provider": provider, "results": len(items),
                         "ms": round((time.perf_counter() - t0) * 1000, 1)})


async def layer_selftest(request: Request) -> Response:
    """Is the Serper key in place and working? Shows status only, never the key."""
    if not client_allowed(request):
        return JSONResponse({"error": {"message": "forbidden"}}, status_code=403)
    http: httpx.AsyncClient = request.app.state.http
    key = KEYS.get()
    present = os.path.exists(KEYS.path)
    out: dict[str, Any] = {
        "key_file": os.environ.get("SL_KEY_FILE_HOST", KEYS.path), "file_present": present, "mode_600": KEYS.mode_ok if present else None,
        "key_present": bool(key),
    }
    out["search"] = "on" if SWITCH.search_on() else "off (SL_SEARCH=off: everything passes straight through)"
    out["serper_mode"] = RECORDED.state()
    if SETTINGS.mode == "split":
        out["serper_state"] = ROUTER.state()["serper"]
    if SETTINGS.serper_mode != "real" or request.query_params.get("serper") != "1":
        # The Serper check is a billed search: only on ?serper=1 and only in real mode.
        out["serper"] = {"skipped": "replay mode: nothing sent to Serper" if SETTINGS.serper_mode == "replay"
                         else "a billed search: add ?serper=1 to run it"}
    elif key:
        t0 = time.perf_counter()
        try:
            items = await search_serper(http, "weather today", key)
            out["serper"] = {"ok": True, "http": 200, "results": len(items)}
        except SerperOut as err:
            ROUTER.mark_out(key, err.reason)
            out["serper"] = {"ok": False, "out": err.reason}
            out["serper_state"] = ROUTER.state()["serper"]
        except httpx.HTTPStatusError as err:
            out["serper"] = {"ok": False, "http": err.response.status_code}
        except (httpx.HTTPError, ValueError) as err:
            out["serper"] = {"ok": False, "error": type(err).__name__}
        out["serper"]["ms"] = round((time.perf_counter() - t0) * 1000, 1)
    elif present and not KEYS.mode_ok:
        out["hint"] = "the file is readable by others: chmod 600 it"
    t0 = time.perf_counter()
    try:
        items = await search_searxng(http, "weather today")
        out["searxng"] = {"ok": True, "results": len(items)}
    except (httpx.HTTPError, ValueError) as err:
        out["searxng"] = {"ok": False, "error": type(err).__name__}
    out["searxng"]["ms"] = round((time.perf_counter() - t0) * 1000, 1)
    return JSONResponse(out)


async def serper_keepwarm() -> None:
    """Every 15 s: the Serper probe when Serper is out and it is due; every SL_SERPER_PING_SECONDS a
    GET to Serper's base URL, which answers 404, is not a search, is not billed and carries no key:
    it only keeps the connection open so a search skips the TLS handshake."""
    last_ping = 0.0
    while True:
        try:
            if SETTINGS.mode == "split" and SETTINGS.serper_mode != "replay":
                await ROUTER.probe(SERPER_HTTP)
            if SETTINGS.serper_mode == "real" and SETTINGS.serper_ping_seconds > 0 and time.monotonic() - last_ping >= SETTINGS.serper_ping_seconds:
                last_ping = time.monotonic()
                await SERPER_HTTP.get(serper_endpoint(""), timeout=5.0)
        except asyncio.CancelledError:
            raise
        except Exception as err:  # noqa: BLE001 - the loop must keep running
            log.warning("[search-layer] keep-warm: %s", type(err).__name__)
        await asyncio.sleep(15)


async def startup() -> None:
    global SERPER_HTTP
    if not SETTINGS.upstream:
        raise RuntimeError("SL_UPSTREAM is not set: the model server's URL, e.g. from layer.env")
    app.state.http = httpx.AsyncClient(
        base_url=SETTINGS.upstream,
        timeout=httpx.Timeout(connect=5.0, read=600.0, write=30.0, pool=10.0),
        limits=httpx.Limits(max_connections=256, max_keepalive_connections=64, keepalive_expiry=120),
    )
    SERPER_HTTP = httpx.AsyncClient(
        timeout=httpx.Timeout(SETTINGS.search_timeout),
        limits=httpx.Limits(max_connections=64, max_keepalive_connections=16,
                            keepalive_expiry=max(120.0, SETTINGS.serper_ping_seconds + 60)),
    )
    app.state.keepwarm = asyncio.create_task(serper_keepwarm())


async def shutdown() -> None:
    app.state.keepwarm.cancel()
    await app.state.http.aclose()
    if SERPER_HTTP is not None:
        await SERPER_HTTP.aclose()


app = Starlette(
    routes=[
        Route("/v1/chat/completions", chat, methods=["POST"]),
        Route("/layer/health", layer_health, methods=["GET"]),
        Route("/layer/selftest", layer_selftest, methods=["GET"]),
        Route("/layer/searchtest", layer_searchtest, methods=["GET"]),
        Route("/{path:path}", passthrough, methods=["GET", "POST"]),
    ],
    on_startup=[startup],
    on_shutdown=[shutdown],
)
