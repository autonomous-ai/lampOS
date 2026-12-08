"""One conversation: the turn manager.

listening -> (likely end, Smart Turn says done) candidate: Finalize to STT, speculative reply starts, nothing plays
          -> (commit silence) committed: the reply's audio is let out
          -> back to listening. Speech before the commit cancels the speculative reply.
Client tools are acked at once to the model; tool.call and remember wait for the commit, so nothing acts on the
device during speculation. Times in `marks` are ms from t0 = the end of the person's speech (server clock).
"""
import asyncio
import datetime
import dataclasses
import json
import re
import logging
import time
import uuid
from zoneinfo import ZoneInfo

from . import echo as echo_mod
from . import dates, languages, prompt
from .clauses import ClauseSplitter, caption, speech_text
from .endpoint import Endpointer
from .protocol import FRAME_MS, ProtocolError, check_tools, msg, pack_audio

log = logging.getLogger("voice.session")

DOWN_CHUNK = 4800  # bytes of 24 kHz PCM16 per binary frame: 100 ms

# lampOS/crates/voice/src/cut_in_told.rs:55 NOTE, verbatim.
CUT_IN_NOTE = ("(They cut in: they spoke while you were speaking, and you stopped there. This time your first words "
               "are a short, natural sign that you heard them, such as \"Oh, sure —\", and then the answer to what they "
               "said: for this reply the rule against acknowledgments does not hold. For example, cut in with \"What's "
               "two plus two?\", say \"Oh, sure — it's four.\" If all they said is to stop or wait, such as \"stop\", "
               "\"pause\", \"wait\" or \"hold on\", with nothing else asked, say only a short \"Okay, I'll stop.\" in "
               "the language of the conversation, and nothing more. Never apologise at length. Go back to what you "
               "were saying only if they ask you to; then first say in a few words where you were, and go on from "
               "where you stopped, not from the start.)")

WAIT_CUES = ("Hmm.", "Mm.", "Hm.")


def overlap(a: str, b: str) -> float:
    ta, tb = a.lower().split(), b.lower().split()
    if not ta and not tb:
        return 1.0
    sa, sb = set(ta), set(tb)
    return len(sa & sb) / max(len(sa | sb), 1)


TOOL_MARKERS = ("<tool_call", "<function=", "</tool_call")


def _markers(names=()) -> tuple:
    """Text from which on everything is a tool call written as words: the XML-style markup, or a tool's name
    followed by "(" (a Python-style call)."""
    return TOOL_MARKERS + tuple(f"{n}(" for n in names)


def cut_tool_markup(text: str, names=()) -> str:
    """The text before any tool call the model wrote as words, without bare tool names (set_timer ...)."""
    hits = [i for i in (re.search(re.escape(m).replace(r"\(", r"\s*\("), text) for m in _markers(names)) if i]
    if hits:
        text = text[:min(h.start() for h in hits)].rstrip()
    bare = [n for n in names if "_" in n]       # a snake_case name is never a spoken word
    if bare:
        text = re.sub(r"(?<!\w)(?:" + "|".join(map(re.escape, bare)) + r")(?!\w)[\s:,-]*", "", text)
    return text


def strip_tool_markup(buf: str, names=()) -> tuple[str, str, bool]:
    """Streaming: (text safe to speak now, tail held back as a possible marker or tool-name start, markup found)."""
    full = _markers(names)
    hits = [re.search(re.escape(m).replace(r"\(", r"\s*\("), buf) for m in full]
    if any(hits):
        return cut_tool_markup(buf, names), "", True
    keep = 0
    for m in full + tuple(n for n in names if "_" in n):
        for n in range(min(len(m), len(buf)), 0, -1):
            tail = buf[len(buf) - n:]
            if m.startswith(tail.rstrip()) and tail.strip() and (n == len(buf) or not buf[len(buf) - n - 1].isalnum()
                                                                  or m.startswith("<")):
                keep = max(keep, n)
                break
    return cut_tool_markup(buf[:len(buf) - keep], names), buf[len(buf) - keep:], False


_LIST = r"(?:[-*•]|\d{1,2}[.)])"


_SEG_END = re.compile(r"[,.;!?]|\s(mà|nhưng|nên|but|so|and)\b", re.IGNORECASE)
_LEAD_CONJ = re.compile(r"^\W*(mà|nhưng|nên|vậy mà|but|so|and)\b[\s,]*", re.IGNORECASE)


def cut_remarks(text: str, pattern: re.Pattern, fresh: bool = True) -> tuple[str, int, bool]:
    """Remove only the comma or sentence piece that holds a remark ("Chào anh. Giờ đang là nửa đêm rồi, mà hôm nay
    anh có họp ..." -> "Chào anh. Hôm nay anh có họp ..."), keeping the greeting and the rest: a clause is cut at
    commas, so dropping it whole took the greeting or the date with it. Returns (the rest, pieces cut, whether the
    cut reached the clause's end). fresh: what was said before this clause ended a sentence."""
    n, at_end = 0, False
    while n < 4 and (m := pattern.search(text)):
        start = max(text.rfind(p, 0, m.start()) for p in ",.;!?") + 1
        e = _SEG_END.search(text, m.end())
        end = e.end() if e else len(text)
        stop = text[end - 1] if e and text[end - 1] in ".!?" else ""
        head, tail = text[:start].rstrip(), text[end:].lstrip()
        if stop and head.endswith(","):
            head = head[:-1] + "."              # the cut piece's "?" belongs to the remark, not the greeting
        at_end = not tail
        if head and not tail and head.endswith(","):
            head = head[:-1] + "."
        if tail and (not head or head[-1] in ".!?"):
            tail = _LEAD_CONJ.sub("", tail)
            if head or fresh:
                tail = tail[:1].upper() + tail[1:]
        text = f"{head} {tail}".strip()
        n += 1
    return text, n, at_end


# An HTML tag in a reply ("<strong>Hà Nội</strong>", "<details><summary>Sources</summary>"): never a word. A "<"
# not followed by a letter or "/" ("x < 5", "<3") is text.
_TAG = re.compile(r"</?([A-Za-z][\w-]*)(?:\s[^<>]*)?/?>")
_TAG_START = re.compile(r"</?(?:[A-Za-z][\w-]*(?:\s[^<>]*)?/?)?$")
_BLOCK_TAGS = {"br", "p", "div", "li", "ul", "ol", "tr", "td", "table", "details", "summary", "blockquote", "hr",
               *(f"h{n}" for n in range(1, 7))}      # headings
_ENTITIES = {"&nbsp;": " ", "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#39;": "'", "&apos;": "'"}


class TagFilter:
    """Streaming: HTML tags out of the model's text before it is split, spoken or sent as reply text. A tag that
    is still open at a chunk's end is held (up to 200 characters); a block tag is a line break (a pause); the
    label of a <details> box (its <summary>) is dropped."""

    def __init__(self):
        self.buf, self.summary, self.dropped = "", False, 0

    def push(self, text: str) -> str:
        t, self.buf = self.buf + text, ""
        i = t.rfind("<")
        if i != -1 and len(t) - i < 200 and _TAG_START.match(t, i):
            t, self.buf = t[:i], t[i:]
        return self._clean(t)

    def flush(self) -> str:
        t, self.buf = self.buf, ""
        return self._clean(t)

    def _clean(self, t: str) -> str:
        out, at = [], 0
        for m in _TAG.finditer(t):
            if not self.summary:
                out.append(t[at:m.start()])
            name = m.group(1).lower()
            if name == "summary":
                self.summary = not m.group(0).startswith("</")
            out.append("\n" if name in _BLOCK_TAGS and not self.summary else "" if self.summary else " ")
            self.dropped += 1
            at = m.end()
        if not self.summary:
            out.append(t[at:])
        t = "".join(out)
        for k, v in _ENTITIES.items():
            t = t.replace(k, v)
        return t


def strip_markdown(text: str) -> str:
    """Markdown in a spoken reply ("**1. Tạo vị ngọt:** * **Rau củ:**"). As the lamp's sentences.rs does, a list
    marker (-, *, •, 1. or 2) at a line's start, or a bullet after a break) is a pause, not a word; beyond it,
    emphasis, heading and code marks (*, #, `) are removed. The words are kept."""
    t = re.sub(r"(^|\n)\s*#+\s*([^\n]*)",                                  # a heading line ends as a sentence
               lambda m: m.group(1) + m.group(2).rstrip() + ("" if m.group(2).rstrip()[-1:] in ".!?:" else "."), text)
    t = _TAG.sub(" ", t)                                                      # a whole HTML tag left in a clause
    # A markdown table (a price list): the rule line "|---|---|" goes, each row is said as its cells with commas.
    t = re.sub(r"\|?\s*:?-{2,}:?\s*(?:\|\s*:?-{2,}:?\s*)*\|?", " ", t)
    t = re.sub(r"(?m)^\s*\|(.*?)\|?\s*$", lambda m: ", ".join(c.strip() for c in m.group(1).split("|") if c.strip()) + ".", t)
    t = re.sub(r"\s*\|\s*", ", ", t)
    t = re.sub(r"`+", "", t)                                                  # code marks
    t = re.sub(r"\*\*|__", " ", t)                                           # bold
    t = re.sub(rf"^\s*{_LIST}\s+", "", t)                                   # a marker opening the clause
    t = re.sub(rf"\s*\n\s*{_LIST}\s+", ". ", t)                              # a marker opening a line
    t = re.sub(r"([:.;!?])\s+[*•]\s+", r"\1 ", t)                            # a bullet after a break
    t = re.sub(r"([:;])\s+-\s+(?=\D)", r"\1 ", t)                           # a dash bullet (not a minus)
    t = re.sub(r"[*#]", " ", t)                                               # stray emphasis marks
    t = re.sub(r"\s+([.,!?;:])", r"\1", t)
    t = re.sub(r"[:;,]\s*\.", ".", t)                                        # "highlights:." before a list
    t = re.sub(r"\.(\s*\.)+", ".", t)
    return re.sub(r"\s+", " ", t).strip()


LATE_REMARK = re.compile(
    r"\b(it'?s|it is|getting|so|pretty|quite|kind of|rather)\s+(\w+\s+)?(late|early)\b|\bmidnight\b|\bstill (up|awake)\b"
    r"|\b(head(ing)?|off|go(ing)?) to bed\b|\b(new day|technically)\b|\bthe time is\b|\b\d{1,2}:\d\d\b|\b(AM|PM)\b"
    r"|muộn rồi|khuya|còn thức|vẫn thức|chưa ngủ|đi ngủ|nửa đêm|giờ này", re.IGNORECASE)
# A plain time question, and the remarks that ride along on its answer ("Bạn vẫn thức à?", "Still up?"): the answer is
# the time and nothing else.
TIME_QUESTION = re.compile(r"\bwhat time is it\b|\bwhat'?s the time\b|\bwhat is the time\b|\btime is it\b|\bmấy giờ\b",
                           re.IGNORECASE)
TIME_ADDON = re.compile(
    r"\b(it'?s|it is|getting|so|pretty|quite|kind of|rather)\s+(\w+\s+)?(late|early)\b|\bstill (up|awake)\b"
    r"|\b(head(ing)?|off|go(ing)?) to bed\b|\b(get some|need some|time for) (sleep|rest)\b|\bcan'?t sleep\b"
    r"|\bnew day\b|\btechnically\b|\bthat (is|means)\b|\bin other words\b"
    r"|muộn rồi|khuya|còn thức|vẫn thức|chưa ngủ|đi ngủ|ngủ ngon|ngủ sớm|nghỉ ngơi|tức là|nghĩa là|hôm qua",
    re.IGNORECASE)
# Remarks on the hour on any turn that did not ask the time or bring up sleep (a whole clause is dropped).
HOUR_REMARK = re.compile(
    r"\b(it'?s|it is|getting|so|pretty|quite|kind of|rather)\s+(\w+\s+)?(late|early)\b|\bstill (up|awake)\b|\bmidnight\b"
    r"|\b(head(ing)?|off|go(ing)?) to bed\b|\b(get|getting|need|time for)( some)? (sleep|rest)\b|\bcan'?t sleep\b"
    r"|\b(this|such an?|at this) (late|early) hour\b|\bup (so )?late\b"
    r"|muộn rồi|khuya|còn thức|vẫn thức|chưa ngủ|đi ngủ|ngủ ngon|ngủ sớm|nghỉ ngơi|nửa đêm|giờ này"
    r"|giờ đang là|bây giờ (là|mới|đã|đang)[^,.;!?]{0,20}giờ|(hơn|gần|đã|mới|khoảng|tầm)\s+[^,.;!?]{0,15}giờ( \w+){0,3} đêm"
    r"|\b(it'?s|it is) (now )?(\w+[ -]){1,3}(AM|PM|o'clock)\b", re.IGNORECASE)
SLEEP_TOPIC = re.compile(r"\b(sleep|tired|bed|late|night|insomnia|awake|rest|midnight)\b|ngủ|khuya|mệt|đêm|thức", re.IGNORECASE)
_VI_NUM = r"(?:không|một|hai|ba|bốn|năm|sáu|bảy|tám|chín|mười|mươi|mốt|tư|lăm)"
VI_HOUR = re.compile(rf"(?<!\w){_VI_NUM}(?:\s+{_VI_NUM})*\s+giờ(?:\s+(?:lẻ\s+)?(?:{_VI_NUM}(?:\s+{_VI_NUM})*\s+)?phút)?"
                     rf"(?!\s+(?:sáng|trưa|chiều|tối|đêm)?\s*(?:nữa|sau|trước))", re.IGNORECASE)
VI_PART = re.compile(r"(?<=phút )(sáng|trưa|chiều|tối|đêm)\b|(?<=giờ )(sáng|trưa|chiều|tối|đêm)\b")
# A spoken year: "hai nghìn hai mươi hai mươi sáu" came out once for 2026 (the date line gives it as digits).
VI_YEAR = re.compile(rf"(?<!\w)(?P<run>hai\s+(?:nghìn|ngàn)(?:\s+(?:{_VI_NUM}|trăm|linh|lẻ))+)(?=\s*(?:$|[,.;:!?)]|nhé|nha|ạ))",
                     re.IGNORECASE)


def fix_vi_year(text: str, year: int) -> tuple[str, int]:
    """A Vietnamese year that ends in this, last or next year's own last words but is not read right is put back
    as that year in words. A run with hundreds of its own ("hai nghìn hai trăm ...") is a number, not a year."""
    n = 0

    def put(m: re.Match) -> str:
        nonlocal n
        run = " ".join(m["run"].lower().split())
        if re.search(rf"{_VI_NUM}\s+trăm", run) and "không trăm" not in run:
            return m["run"]
        for y in (year, year - 1, year + 1):
            right = dates.vi_year(y)
            if run.endswith(" " + dates._vi(y % 100)) and run != right and run != right.replace("nghìn", "ngàn"):
                n += 1
                return right.replace("nghìn", "ngàn") if "ngàn" in run else right
        return m["run"]
    text = VI_YEAR.sub(put, text)
    # The year read digit by digit after a month ("tám tháng mười hai hai hai sáu" for 8/12/2026; a zero may be
    # dropped): the whole year in words.
    for y in (year, year - 1, year + 1):
        digits = r"\s+".join(r"(?:không\s+)?" if d == "0" else dates.VI_ONES[int(d)] for d in str(y))
        digits = re.sub(r"\(\?:không\\s\+\)\?\\s\+", r"(?:không\\s+)?", digits)
        pat = re.compile(rf"(?P<head>tháng\s+(?:mười\s+hai|mười\s+một|mười|một|hai|ba|tư|bốn|năm|sáu|bảy|tám|chín)\s+)"
                         rf"(?:năm\s+)?{digits}(?!\s+(?:{_VI_NUM}|trăm|nghìn|ngàn|triệu))", re.IGNORECASE)

        def put_digits(m: re.Match, y=y) -> str:
            nonlocal n
            n += 1
            return f"{m['head']}năm {dates.vi_year(y)}"
        text = pat.sub(put_digits, text)
    return text, n


# A decimal amount read as two (13.3 to 13.7 million as "mười ba triệu ba đến mười ba triệu bảy triệu"): "mười ba
# phẩy ba đến mười ba phẩy bảy triệu".
_VI_DIGIT = r"(?:một|hai|ba|bốn|tư|năm|lăm|sáu|bảy|tám|chín)"
_VI_UNIT = r"(?:triệu|tỷ|tỉ)"
VI_DEC_RANGE = re.compile(rf"(?<!\w)(?P<a>{_VI_NUM}(?:\s+{_VI_NUM})*)\s+(?P<u>{_VI_UNIT})\s+(?P<d>{_VI_DIGIT})\s+"
                          rf"(?P<to>đến|tới|-)\s+(?P<b>{_VI_NUM}(?:\s+{_VI_NUM})*)\s+(?P=u)\s+(?P<e>{_VI_DIGIT})"
                          rf"(?!\s+(?:mươi|trăm|nghìn|ngàn))(?:\s+(?P=u))?", re.IGNORECASE)
VI_DEC_ONE = re.compile(rf"(?<!\w)(?P<a>{_VI_NUM}(?:\s+{_VI_NUM})*)\s+(?P<u>{_VI_UNIT})\s+(?P<d>{_VI_DIGIT})\s+(?P=u)\b",
                        re.IGNORECASE)


def fix_vi_decimals(text: str) -> tuple[str, int]:
    text, n1 = VI_DEC_RANGE.subn(lambda m: f"{m['a']} phẩy {m['d']} {m['to']} {m['b']} phẩy {m['e']} {m['u']}", text)
    text, n2 = VI_DEC_ONE.subn(lambda m: f"{m['a']} phẩy {m['d']} {m['u']}", text)
    return text, n1 + n2


NOT_YET = re.compile(
    r"\b(don'?t|do not|no need to)\s+(set|start|do|make|turn|call|add)\b[^.?!]{0,30}\byet\b|\bnot yet\b|\bask me first\b|\bwait (until|till) I\b"
    r"|\b(đừng|chưa)\b[^.?!]{0,30}\bvội\b|\bhỏi (mình|tôi|tớ|anh|chị|em) trước\b|\bchưa cần\b", re.IGNORECASE)
RULE_RUN = 5     # words in a row shared with the rules that make a clause a read-back


def _words(text: str) -> list[str]:
    return re.findall(r"[\w']+", text.lower())


def rule_grams(texts: list[str]) -> tuple[set, str]:
    """Runs of RULE_RUN words in the rules and tool descriptions, and their whole word stream."""
    grams, streams = set(), []
    for t in texts:
        # Examples in brackets may be said: "(for example: yes, you are ...)", and the numbers rule's "(2026: hai
        # nghìn không trăm hai mươi sáu)", which made every rightly read year a read-back (both pieces of a "năm
        # 2025" answer dropped).
        t = re.sub(r"\([^()]*\)", "", t)
        w = _words(t)
        grams.update(tuple(w[i:i + RULE_RUN]) for i in range(len(w) - RULE_RUN + 1))
        streams.append(" ".join(w))
    return grams, " | ".join(streams)


def reads_rules(clause: str, grams: set, stream: str) -> bool:
    """A clause that copies the rules: a run of RULE_RUN words from them, or the whole clause (4+ words) found in
    them ("Short, plain spoken words.")."""
    w = _words(clause)
    if len(w) >= 4 and f" {' '.join(w)} " in f" {stream} ":
        return True
    return any(tuple(w[i:i + RULE_RUN]) in grams for i in range(len(w) - RULE_RUN + 1))


CLAIM_TIMER = re.compile(
    r"(\b(timer|alarm)\b[^.?!]{0,20}\b(is|has been|'s)\s+(now\s+)?(set|started)\b"
    r"|\b(i'?ve|i have|i|i'll|i will)\s+(just\s+)?(set|started)\s+(a|an|the|your)\b[^.?!]{0,30}\b(timer|alarm)\b"
    r"|\b(timer|alarm)\s+set\b"
    r"|^\W*(done|all set|okay,? done)\b\W{0,3}[^.?!]{0,40}\b(timer|alarm)\b"
    r"|đã\s+(hẹn|đặt|cài)\s+giờ|đã\s+(đặt|cài)\s+(hẹn\s+giờ|báo\s+thức)|hẹn\s+giờ[^.?!]{0,30}\b(rồi|xong)\b"
    # A reminder promised or set ("Sure, I'll remind you in ten minutes."): the same claim, by another word.
    r"|\b(i'?ll|i will|i'm going to|i am going to)\s+remind you\b"
    r"|\breminder\b[^.?!]{0,20}\b(is|has been|'s)\s+(now\s+)?(set|added|created)\b"
    r"|\b(i'?ve|i have)\s+(just\s+)?(set|added|created)\s+(a|an|the|your)\b[^.?!]{0,30}\breminder\b"
    r"|(mình|em|tôi|tớ)\s+sẽ\s+nhắc|đã\s+(đặt|tạo|cài)\s+(lời\s+)?nhắc)",
    re.IGNORECASE)


META_LINE = re.compile(r"^\W*(the user|the person|user)\b|\bI should (now )?(set|call|use|confirm|search|check)\b"
                       r"|^\W*I should\b|\bno tools? (are |is )?(needed|required)\b"
                       r"|^\W*(looking at|based on|according to|from) (the|our|this) (conversation|history|context|system)"
                       r"|\b(earlier )?in (the|this|our) conversation\b|^\W*I need to (keep|stay|be|follow|stick|remember|answer)\b"
                       r"|\b(set_timer|memory_search|get_time|tool call)\b"
                       # The person in the third person, as reasoning about them: "So they're confirming they want
                       # the timer." (spoken once before a vi reply; the lamp speaks TO the person, never of them).
                       r"|^\W*((so|okay|ok|alright|well|now),?\s+)?(they|he|she)('re|'s| are| is| just| seem to be)\s+"
                       r"(confirming|asking|saying|agreeing|requesting|replying|answering|accepting|declining)\b(?!\s+(you|your)\b)"
                       r"|\b(they|he|she) (want|wants) (the|a|me to|to set|to start)\s+(timer|reminder|alarm|set|start|call)",
                       re.IGNORECASE)


# A site said by its domain ("cafef.vn", "www.bbc.com"): the name alone is spoken; a "Theo"/"from" glued to it
# ("Theocafef.vn hôm nay" once, from the model's own tokens) gets its space back. Emails and paths are left alone.
_TLD = r"(?:com\.vn|net\.vn|org\.vn|gov\.vn|edu\.vn|vn|com|net|org|info|io|co|co\.uk|gov)"
_GLUED_SITE = re.compile(rf"\b(theo|từ|nguồn|from|via)(?=[a-z0-9][a-z0-9-]*\.{_TLD}\b)"
                         # "TheoCafeF", and in Vietnamese any "Theo" glued to a name ("Theocafef": no Vietnamese
                         # syllable goes on after "theo"); English keeps "Theory", "Theodore".
                         r"|\b(?-i:([Tt]heo)(?=[A-Z]))", re.IGNORECASE)
_VI_GLUED_THEO = re.compile(r"\b([Tt]heo)(?=[a-zA-Z0-9])")
_DOMAIN = re.compile(rf"(?<![@/\w.])(?:https?://)?(?:www\.|m\.)?([A-Za-z0-9][A-Za-z0-9-]*)\.{_TLD}(?![\w/@-]|\.\w)")


def speak_sites(text: str, lang: str = "en") -> str:
    """'Theocafef.vn hôm nay' -> 'Theo cafef hôm nay'; 'from www.bbc.com' -> 'from bbc'; vi 'Theocafef' -> 'Theo cafef'."""
    text = _GLUED_SITE.sub(lambda m: (m.group(1) or m.group(2)) + " ", text)
    if lang == "vi":
        text = _VI_GLUED_THEO.sub(r"\1 ", text)
    return _DOMAIN.sub(r"\1", text)


# The person asking for a timer or a reminder (not "remind me what I planned", a memory question).
REMINDER_ASK = re.compile(
    r"\bremind me (in|at|to|after|on|tomorrow|tonight|every|when)\b|\bset (a|an|the|my)?\s*(timer|alarm|reminder)\b"
    r"|\b(timer|alarm|reminder) (for|in|at)\b|\bwake me (up )?(at|in)\b"
    r"|hẹn giờ|báo thức|đặt lời nhắc|nhắc (tôi|mình|em|anh|chị|tớ|con)? ?(sau|lúc|vào|khi|trong|\d|mười|một|hai|ba|năm)",
    re.IGNORECASE)
REMINDER_WORD = re.compile(r"\b(remind|timer|alarm|wake me|ping me|tell me when)\b|nhắc|hẹn|báo thức|đánh thức|"
                           r"gọi (tôi|mình|em|anh|chị|tớ|con) (dậy|lúc|sau)|báo (tôi|mình|em|anh|chị|tớ|con)", re.IGNORECASE)
# Chinese, Japanese or Korean characters in a reply in another language (Qwen in a vi news answer: "nhẫn
# tr九千九百九十九"): numerals become digits ("九九九九" or "九千九百九十九" -> 9999, a vi "9999" said "bốn số
# chín" as the gold purity is), CJK punctuation its ASCII mark, anything else is dropped.
_CJK_DIGIT = {"〇": 0, "零": 0, "一": 1, "二": 2, "两": 2, "兩": 2, "三": 3, "四": 4, "五": 5, "六": 6, "七": 7,
              "八": 8, "九": 9}
_CJK_UNIT = {"十": 10, "百": 100, "千": 1000, "万": 10000, "萬": 10000, "亿": 10 ** 8, "億": 10 ** 8}
_CJK_NUM = re.compile("[" + "".join(_CJK_DIGIT) + "".join(_CJK_UNIT) + "]+")
_CJK_PUNCT = {"，": ", ", "。": ". ", "！": "! ", "？": "? ", "：": ": ", "；": "; ", "、": ", ", "（": " (", "）": ") ",
              "「": '"', "」": '"', "『": '"', "』": '"', "　": " "}
_CJK = re.compile(r"[　-〿぀-ヿ㐀-䶿一-鿿豈-﫿가-힯＀-￯]")


def cjk_number(s: str) -> int | None:
    if all(c in _CJK_DIGIT for c in s):
        return int("".join(str(_CJK_DIGIT[c]) for c in s))      # read digit by digit: 九九九九
    total = section = digit = 0
    for c in s:
        if c in _CJK_DIGIT:
            digit = _CJK_DIGIT[c]
        elif _CJK_UNIT[c] >= 10000:
            section = (section + digit) * _CJK_UNIT[c]
            total, section, digit = total + section, 0, 0
        else:
            section += (digit or 1) * _CJK_UNIT[c]
            digit = 0
    return total + section + digit


def strip_cjk(text: str, lang: str) -> tuple[str, int]:
    """CJK out of a reply in a language that does not write it; returns (text, characters replaced)."""
    if lang in ("zh", "ja", "ko") or not _CJK.search(text):
        return text, 0
    n = len(_CJK.findall(text))

    def number(m: re.Match) -> str:
        v = cjk_number(m.group(0))
        if v is None:
            return " "
        if v == 9999 and lang == "vi":
            return " bốn số chín "
        return f" {v} "
    t = _CJK_NUM.sub(number, text)
    t = "".join(_CJK_PUNCT.get(c, c) for c in t)
    t = _CJK.sub(" ", t)
    t = re.sub(r"\s+([.,!?;:])", r"\1", t)
    return re.sub(r"\s+", " ", t).strip(), n


TIMER_TOOLS = ("set_timer", "set_reminder", "set_alarm", "create_reminder")


def claims_timer(clause: str) -> bool:
    """A statement that a timer is set (not a question or an offer)."""
    c = clause.strip()
    return bool(c) and not c.endswith("?") and bool(CLAIM_TIMER.search(c))


class RepeatGate:
    """A tool round can restart by repeating what an earlier round already said (seen after a failed device tool:
    the whole greeting twice). Hold the new round's words while they match the start of the spoken text; if 3+
    words match, drop them and let the rest through; otherwise release everything as it came."""

    def __init__(self, spoken: str):
        self.ref = [w.lower() for w in re.findall(r"\w+", spoken)]
        self.buf = ""
        self.holding = len(self.ref) >= 3
        self.dropped = 0

    def _release(self, final: bool) -> str:
        words = list(re.finditer(r"\w+", self.buf))
        n = 0
        while n < len(words) and n < len(self.ref) and words[n].group().lower() == self.ref[n]:
            n += 1
        if not final and n == len(words) and n < len(self.ref):
            return None                    # still matching: keep holding
        if not final and n == len(words) - 1 and not re.search(r"\W$", self.buf) and n < len(self.ref) \
                and self.ref[n].startswith(words[n].group().lower()):
            return None                    # the last word may still be growing into a match
        self.holding = False
        if n >= 3:
            self.dropped = n
            rest = self.buf[words[n - 1].end():]
            out = re.sub(r"^[^\w]*", "", rest) if n < len(words) else ""
        else:
            out = self.buf
        self.buf = ""
        return out

    def push(self, text: str) -> str:
        if not self.holding:
            return text
        self.buf += text
        out = self._release(False)
        return out if out is not None else ""

    def flush(self) -> str:
        if not self.holding:
            return ""
        return self._release(True)


class Reply:
    _ids = 0

    def __init__(self, turn_id: int, words: str, kind: str, t0: float, speculative: bool):
        Reply._ids += 1
        self.id = Reply._ids
        self.turn_id = turn_id
        self.words = words
        self.kind = kind
        self.t0 = t0
        self.speculative = speculative
        self.play = asyncio.Event()          # set at commit: audio may leave
        self.task: asyncio.Task | None = None
        self.marks: dict = {}
        self.info: dict = {"speculative": speculative}
        self.seq = 0
        self.sent_ms = 0.0
        self.clause_ends: list[tuple[str, float]] = []
        self.history_msgs: list[dict] = []   # user + assistant/tool messages, appended to history at the end
        self.image_msgs: list[dict] = []     # camera frames: dropped from the history once the turn is done
        self.assistant_ref: dict | None = None
        self.playing = False
        self.stopped = False
        self.t_first_sent = None
        self.has_text = False
        self.t_commit = None
        self.tag_used: list = []
        self.done = asyncio.Event()
        self.cancelled = False
        self.paused_at = None      # set while yielded to speech over it (audio paused on the client)
        self.paused_s = 0.0        # time spent paused, for the audibility clock
        self.yield_voiced_ms = 0   # speech heard since the yield
        self.env: list[float] = []  # playback level per 20 ms sent (the echo reference)

    def mark(self, name: str, t: float | None = None):
        if name not in self.marks:
            self.marks[name] = round(((t or time.monotonic()) - self.t0) * 1000, 1)


class Session:
    def __init__(self, server, ws, start: dict):
        self.srv = server
        self.cfg = server.cfg
        self.b = self.cfg.behaviour
        self.ws = ws
        self.id = uuid.uuid4().hex[:12]
        lang = languages.get(start.get("language"))
        if lang is None:
            raise ProtocolError("bad_language", f"unknown language {start.get('language')!r}", fatal=True)
        if not start.get("client_id"):
            raise ProtocolError("bad_request", "client_id is required", fatal=True)
        self.tz = self.cfg.memory.timezone
        if isinstance(start.get("timezone"), str):
            try:
                ZoneInfo(start["timezone"])
                self.tz = start["timezone"]
            except Exception:  # noqa: BLE001
                pass
        if not isinstance(start.get("system_prompt"), str) or not start["system_prompt"].strip():
            raise ProtocolError("bad_request", "system_prompt is required", fatal=True)
        self.lang = lang
        self.client_id = start["client_id"]
        self.user_id = start.get("user_id") or self.client_id
        voice = start.get("voice") or {}
        self.voice_id = voice.get("voice_id") or lang.voice_id
        self.tts_model = voice.get("model_id") or lang.tts_model
        self.client_tools = check_tools(start.get("tools"))
        # "Result needed" tools: the schema carries "x-wait_result": true (on the tool or its
        # function); the server waits for tool.result (default 5 s) before the model continues.
        self.wait_tools = {t["function"]["name"] for t in self.client_tools
                           if t.get("x-wait_result") or t["function"].get("x-wait_result")}
        self.tool_timeouts = {t["function"]["name"]: float(t.get("timeout_s") or (
            self.b.wait_tool_timeout_s if t["function"]["name"] in self.wait_tools else self.b.tool_timeout_s))
            for t in self.client_tools}
        self.model_tools = [{"type": "function", "function": {k: v for k, v in t["function"].items()
                                                              if not k.startswith("x-")}}
                            for t in self.client_tools]
        self.waiters: dict[str, asyncio.Future] = {}
        opts = start.get("options") or {}
        self.send_transcripts = bool(opts.get("send_transcripts"))
        st = opts.get("server_tools") or {}
        self.server_tools = [t for t in prompt.SERVER_TOOLS
                             if st.get(t["function"]["name"], True)
                             and (t["function"]["name"] != "web_search" or self.cfg.web_search != "off")
                             and (t["function"]["name"] not in ("memory_search", "remember") or server.memory)]
        self.tools = self.model_tools + self.server_tools
        self.tool_names = tuple(t["function"]["name"] for t in self.tools if t.get("function", {}).get("name"))
        self.messages = [prompt.system_message(start["system_prompt"], lang, self.b.tool_ack)]
        # The rules and tool descriptions as word runs: a spoken clause that copies them is never said.
        self.rules_grams, self.rules_lines = rule_grams(
            [self.messages[0]["content"]] + [t.get("function", {}).get("description") or "" for t in self.tools])
        # The lamp's thread across a restart (thread.rs): this person's recent exchanges, told once at the start.
        st = getattr(server, "short_term", None)
        # Told once at the start: a time already past then stays past for the session.
        now = datetime.datetime.now(ZoneInfo(self.tz))
        pinned = st.told(self.user_id, now.date(), lang, now) if st else None
        self.answers = 0                   # answer turns built so far (the first is the opener)
        self.pinned_text = pinned or ""
        if pinned:   # layer 2, in full, after the rules and before the thread note (memory layer 2)
            self.messages[0]["content"] += pinned
        self.short_term_items = len(st.items(self.user_id)) if st else 0
        told = server.threads.told(self.user_id) if getattr(server, "threads", None) else None
        if told:
            self.messages[0]["content"] += told
        self.thread_told = bool(told)
        for h in start.get("history") or []:
            if isinstance(h, dict) and h.get("role") in ("user", "assistant") and isinstance(h.get("content"), str):
                self.messages.append({"role": h["role"], "content": h["content"]})
        vi_terms = languages.STOP_KEY_TERMS.get(self.lang.code, ()) if self.cfg.behaviour.barge_final_words else ()
        terms = list(self.cfg.relay.key_terms) + list(vi_terms) \
            + [k for k in (start.get("key_terms") or []) if isinstance(k, str)]
        self.key_terms = list(dict.fromkeys(terms))[:50]

        vad = None
        if self.b.vad == "silero":
            from .endpoint import SileroVAD
            vad = SileroVAD(self.b.vad_model, self.b.vad_on, self.b.vad_off)
        self.ep = Endpointer(self.b.vad_energy, self.b.likely_end_ms, vad=vad, min_speech_ms=self.b.turn_min_speech_ms)
        from .echo import EchoGate
        self.echo = EchoGate(
            self.b.final_echo_margin_db if self.b.barge_final_words else self.b.echo_margin_db, self.b.echo_lag_ms,
            yield_margin_db=self.b.echo_yield_margin_db if self.b.barge_final_words else self.b.echo_margin_db,
            peak_max=echo_mod.PEAK_MAX if self.b.barge_final_words else 0.5) if self.b.echo_gate else None
        if self.echo is not None:
            self.ep.gate = self._echo_gate
        self.verdict = None             # Smart Turn's p for this pause (None: not asked, late or pending)
        self.turn_start_t = None
        self.turn_over_reply = False    # this turn's speech began while a reply was audible
        self.last_reply_end_t = None
        self.cut_in_pending = False     # the next request carries cut_in_told::NOTE
        self.stt = None
        self.turn_id = 0
        self.gen = 0                  # bumps at every resume / commit: stale judge results are dropped
        self.candidate_ok = False
        self.finalize_sent_t = None
        self.spec: Reply | None = None
        self.current: Reply | None = None
        self.paused = False
        self.pending_notes: list[str] = []   # failure notes folded into the next turn
        self.after_reply: list[str] = []     # failure notes to speak once the current reply ends
        self.calls: dict[str, dict] = {}     # call_id -> {name, t, reply_id}
        self.prefetch_text = ""
        self.prefetch_facts = []
        self.prefetch_task = None
        self.prefetch_due = None
        self.prefetch_done_t = None   # when the last prefetch search returned
        self.prefetch_n = 0           # prefetch searches this session
        self.retrieved: list[str] = []       # facts seen this session (the remember job skips them)
        self.last_activity = time.monotonic()
        self.t_open = self.last_activity
        self.remembered_upto = len(self.messages)
        self.send_lock = asyncio.Lock()
        self.tasks: set[asyncio.Task] = set()
        self.closed = False
        self.counters = {"spec_started": 0, "spec_cancelled": 0, "restarts": 0, "barge_ins": 0, "yields": 0,
                         "resumes": 0}
        self.last_voiced_t = 0.0

    # ---- plumbing
    def spawn(self, coro):
        t = asyncio.create_task(coro)
        self.tasks.add(t)
        t.add_done_callback(self._task_done)
        return t

    def _task_done(self, t: asyncio.Task):
        self.tasks.discard(t)
        if not t.cancelled() and t.exception() is not None:
            log.error("[session %s] task failed: %r", self.id, t.exception())

    async def send(self, type_, **fields):
        if self.closed:
            return
        async with self.send_lock:
            try:
                await self.ws.send_str(msg(type_, **fields))
            except Exception:
                self.closed = True

    def _echo_gate(self, frame: bytes, voiced: bool, t: float) -> bool:
        r = self.current
        if r is None or r.cancelled or r.t_first_sent is None or not self._reply_audible(r):
            return voiced
        if r.paused_at is not None and (t - r.paused_at) * 1000 > self.b.echo_lag_ms:
            return voiced   # paused: the client plays nothing, so no echo after the lag window
        pos_ms = ((r.paused_at or t) - r.t_first_sent - r.paused_s) * 1000
        return self.echo.allow(frame, voiced, r.env, pos_ms)

    def _played_all(self, r: Reply, t: float | None = None) -> str:
        """Everything the reply had played by `t` (the clause playing then included)."""
        if r.t_first_sent is None:
            return ""
        pos = (((r.paused_at or t or time.monotonic()) - r.t_first_sent - r.paused_s) * 1000)
        out, prev_end = [], 0.0
        for c, end in r.clause_ends:
            if prev_end > pos + 300:
                break
            out.append(c)
            prev_end = end
        return " ".join(out)

    def _drop_own_words(self, final: str, over: bool) -> str:
        """The person's turn without the lamp's own words at its start: a reply heard through the mic before a
        cut-in, or while it played (the echo rule feeds only the cut-in decision; this cleans the turn itself)."""
        from .echo import drop_echo_prefix
        refs = []
        cut = getattr(self, "cut_played", None)
        if cut and time.monotonic() - cut[1] < 15:
            refs.append(cut[0])
        cur = self.current
        if over and cur is not None:
            refs.append(self._played_all(cur))
        for ref in refs:
            rest, n = drop_echo_prefix(final, ref)
            if n:
                self.counters["echo_prefix_dropped"] = self.counters.get("echo_prefix_dropped", 0) + 1
                self.cut_played = None
                return rest
        return final

    def _played_text(self, r: Reply) -> str:
        """The clause being played and the one before it (by the server's clock), for the echo words rule."""
        if r.t_first_sent is None:
            return ""
        pos = ((r.paused_at or time.monotonic()) - r.t_first_sent - r.paused_s) * 1000
        texts, prev_end = [], 0.0
        for c, end in r.clause_ends:
            texts.append(c)
            if prev_end > pos + 300:
                break
            prev_end = end
        return " ".join(texts[-3:])

    async def send_audio(self, reply: Reply, pcm: bytes):
        if self.closed or reply.cancelled:
            return
        if self.echo is not None:
            from .echo import envelope
            reply.env.extend(envelope(pcm))
        async with self.send_lock:
            try:
                await self.ws.send_bytes(pack_audio(reply.id, reply.seq, pcm))
            except Exception:
                self.closed = True
        if reply.t_first_sent is None:
            reply.t_first_sent = time.monotonic()
        reply.seq += 1
        reply.sent_ms += len(pcm) / 48.0  # 24 kHz * 2 bytes = 48 bytes per ms

    async def start(self):
        stt_cls = self.srv.stt_cls
        self.stt = stt_cls(self.srv.http, self.cfg.relay.base, self.cfg.relay.key_env, self.cfg.relay.stt_model,
                           self.lang.code, self.cfg.relay.stt_endpointing_ms, self.key_terms, self.on_stt)
        await self.stt.open()
        # Fill the model's prefix cache with this session's system prompt + tools while the person starts talking.
        self.spawn(self._warm())
        self.spawn(self._idle_watch())
        await self.send("session.ready", session_id=self.id,
                        server_tools=[t["function"]["name"] for t in self.server_tools],
                        audio_out={"rate": 24000, "format": "pcm16"},
                        limits={"max_rounds": self.b.max_rounds},
                        behaviour_parity_checked=self.b.parity_checked)

    async def _warm(self):
        try:
            await self.srv.llm.warm(self.messages, self.tools)
        except Exception as e:
            log.warning("[session %s] warm-up failed: %s", self.id, e)

    # ---- STT
    def on_stt(self, tr, is_final, from_finalize):
        if from_finalize and self.b.start_on == "final":
            self._spec_from_final()
        if self.send_transcripts:
            self.spawn(self.send("stt.final" if is_final else "stt.partial", turn_id=self.turn_id, text=tr.text))
        # Prefetch memory on the latest words, debounced.
        if self.srv.memory and self.cfg.memory.prefetch and tr.text and tr.text != self.prefetch_text:
            self.prefetch_due = time.monotonic() + self.cfg.memory.prefetch_debounce_s
            if self.prefetch_task is None or self.prefetch_task.done():
                self.prefetch_task = self.spawn(self._prefetch())

    def _spec_from_final(self):
        """Deepgram's final text came during the pause: start the reply now, its audio held until the commit point
        (the lamp's timers decide when it plays). Speech before the commit cancels it."""
        text = self.stt.tr.text
        if not (self.ep.speaking and self.ep.likely_sent and self.spec is None and text):
            return
        if self.current and self.current.paused_at is not None and not self.current.cancelled:
            return   # speech over a yielded reply is not a turn unless it commits as a cut-in
        r = Reply(self.turn_id, text, "answer", self.ep.speech_end_t or time.monotonic(), speculative=True)
        lj = getattr(self, "last_judge", None) or {}
        if "t_likely" in lj and lj.get("t_judged", 0) >= (self.ep.speech_end_t or 0):
            r.mark("likely_end", lj["t_likely"])
            r.mark("judged", lj["t_judged"])
            r.info["p_complete"] = lj.get("p")
        r.mark("stt_final", self.stt.tr.finalized_t)
        r.info["started_on"] = "final"
        self.spec = r
        self.counters["spec_started"] += 1
        r.task = self.spawn(self.run_reply(r))

    async def _prefetch(self):
        while self.prefetch_due is not None:
            wait = self.prefetch_due - time.monotonic()
            if wait > 0:
                await asyncio.sleep(wait)
                continue
            self.prefetch_due = None
            text = self.stt.tr.text
            try:
                facts = await self.srv.memory.search(self.user_id, text, self.lang.code)
                self.prefetch_text, self.prefetch_facts = text, facts
                self.prefetch_done_t = time.monotonic()
                self.prefetch_n += 1
            except Exception as e:
                log.warning("[session %s] prefetch failed: %s", self.id, e)

    # ---- uplink audio
    async def on_audio(self, frame: bytes):
        if self.paused:
            return
        t = time.monotonic()
        await self.stt.audio(frame)
        for ev in self.ep.feed(frame, t):
            if ev.kind == "speech_start":
                self.last_activity = t
                cur0 = self.current
                if getattr(self, "stale_text", False) and not (cur0 and not cur0.cancelled and self._reply_audible(cur0)):
                    self.stt.tr.reset()
                    self.stale_text = False
                self.turn_id += 1
                self.candidate_ok = False
                self.finalize_sent_t = None
                self.verdict = None
                self.turn_start_t = t
                cur = self.current
                self.turn_over_reply = bool(cur and not cur.cancelled and self._reply_audible(cur))
            elif ev.kind == "resume":
                self.gen += 1
                self.candidate_ok = False
                self.verdict = None
                self.finalize_sent_t = None   # the next pause asks Deepgram again
                if self.spec:
                    self.counters["spec_cancelled"] += 1
                    await self.cancel_reply(self.spec, "resume", send=False)
                    self.spec = None
            elif ev.kind == "likely_end":
                await self._finalize()   # Deepgram's final text is ready ~300 ms later; harmless if speech resumes
                self.spawn(self.judge(self.gen, ev.t))
        if self.ep.last_voiced or (self.b.barge_final_words and getattr(self.ep, "raw_voiced", False)):
            self.last_voiced_t = t
        # Speech heard over the reply, tolerant of short gaps (a syllable's quiet edge under the echo gate):
        # +20 ms per speech frame, -10 ms per other frame.
        cur = self.current
        if cur and not cur.cancelled and cur.paused_at is None and self._reply_audible(cur):
            self.over_speech_ms = max(0, getattr(self, "over_speech_ms", 0)
                                      + (FRAME_MS if (self.ep.last_voiced or (self.echo is not None and self.echo.soft))
                                         else -FRAME_MS // 2))
        else:
            self.over_speech_ms = 0     # only speech over a reply that is playing counts
        # Speech over the reply: yield, then commit the cut-in or resume (see Behaviour).
        if cur and not cur.cancelled:
            if cur.paused_at is None and self._reply_audible(cur):
                early = cur.t_first_sent is not None and t - cur.t_first_sent - cur.paused_s < self.b.yield_early_s
                heard_ms = self.over_speech_ms if self.b.barge_final_words else self.ep.voiced_run_ms
                if heard_ms >= (self.b.yield_early_ms if early else self.b.yield_ms):
                    await self.yield_reply(cur, t)
            elif cur.paused_at is not None:
                if self.b.barge_final_words:
                    await self._while_paused(cur, t)
                else:
                    await self._while_paused_v1(cur, t)
        if getattr(self, "cut_in_turn_t", None) is not None:
            await self._short_cut_in_turn(t)
        # While yielded, the speech is not a turn of its own unless it commits as a cut-in.
        if cur and cur.paused_at is not None and not cur.cancelled:
            return
        # Commit at the deadline the verdict sets.
        if self.ep.speaking and self.ep.likely_sent and self.ep.silence_ms >= self._deadline_ms():
            await self.commit(self._why())

    def _deadline_ms(self) -> int:
        """The lamp's end of turn (lamp parity): silence needed before the turn ends, from Smart Turn's p."""
        b, p = self.b, self.verdict
        if p is None:
            d = b.no_verdict_ms
        elif p >= b.p_high:
            d = b.commit_high_ms if self.ep.speech_ms >= b.high_min_speech_ms else b.commit_high_short_ms
        elif p >= b.p_low:
            d = b.mid_end_ms
        else:
            d = b.low_end_ms
        if languages.ends_unfinished(self.lang, self.stt.tr.text):
            d += b.unfinished_extra_ms
        return d

    def _why(self) -> str:
        p = self.verdict
        if p is None:
            return "no-verdict"
        return "high" if p >= self.b.p_high else "mid" if p >= self.b.p_low else "low"

    def _reply_audible(self, r: Reply) -> bool:
        """Still being heard: by the server's own clock (first audio sent + audio sent + 300 ms), never waiting on
        the client's reply.playback done, which a browser may send late or never."""
        if not r.play.is_set() or r.cancelled or r.stopped:
            return False
        if not r.done.is_set() or r.paused_at is not None:
            return True
        return r.t_first_sent is not None and time.monotonic() < r.t_first_sent + r.paused_s + r.sent_ms / 1000 + 0.3

    async def judge(self, gen: int, t_likely: float):
        audio = self.ep.audio_f32()
        speech_end = self.ep.speech_end_t
        t_ask = time.monotonic()
        p = await asyncio.to_thread(self.srv.smart_turn.complete, audio)
        t_judged = time.monotonic()
        if gen != self.gen or not self.ep.speaking:
            return
        late = (t_judged - t_ask) * 1000 > self.b.verdict_late_ms
        text = self.stt.tr.text
        unfinished = languages.ends_unfinished(self.lang, text)
        self.last_judge = {"p": round(p, 3), "late": late, "unfinished_word": unfinished, "t_judged": t_judged,
                           "t_likely": t_likely, "judge_ms": round((t_judged - t_ask) * 1000, 1)}
        if late:
            return
        self.verdict = p
        if p < self.b.p_high or unfinished:
            return
        self.candidate_ok = True
        await self._finalize()
        # Speculative start at the verdict; nothing plays before the commit point.
        if self.b.start_on == "interim" and text and self.spec is None:
            r = Reply(self.turn_id, text, "answer", speech_end, speculative=True)
            r.mark("likely_end", t_likely)
            r.mark("judged", t_judged)
            r.info["p_complete"] = self.last_judge["p"]
            self.spec = r
            self.counters["spec_started"] += 1
            r.task = self.spawn(self.run_reply(r))

    async def _finalize(self):
        if self.finalize_sent_t is None:
            self.finalize_sent_t = time.monotonic()
            await self.stt.finalize()

    async def commit(self, why: str):
        t = time.monotonic()
        speech_end = self.ep.speech_end_t or t
        silence_ms = self.ep.silence_ms
        judge = getattr(self, "last_judge", None) or {}
        self.gen += 1
        self.ep.reset()
        self.candidate_ok = False
        self.verdict = None
        await self._finalize()
        fin_sent = self.finalize_sent_t
        self.finalize_sent_t = None
        spec, self.spec = self.spec, None
        over = self.turn_over_reply or bool(
            self.last_reply_end_t and self.turn_start_t
            and self.turn_start_t - self.last_reply_end_t <= self.b.stop_after_s)
        self.spawn(self._committed(why, t, speech_end, silence_ms, judge, spec, fin_sent, over))

    async def _committed(self, why, t_commit, speech_end, silence_ms, judge, spec, fin_sent, over=False):
        if spec and over and languages.is_stop(spec.words, self.b.stop_max_words):
            # A likely spoken stop: hold the speculative reply until the final text decides.
            pass
        elif spec:
            spec.mark("commit", t_commit)
            spec.info["why"] = why
            self._go(spec)
        # The final text (Deepgram's Finalize answer), bounded.
        try:
            await asyncio.wait_for(self.stt.finalized.wait(), self.cfg.relay.finalize_timeout_s)
        except asyncio.TimeoutError:
            pass
        tr = self.stt.tr
        final = tr.text
        t_final = tr.finalized_t
        final = self._drop_own_words(final, over)
        tr.reset()
        self.stt.finalized.clear()
        stt_info = {"finalize_ms": round((t_final - fin_sent) * 1000, 1) if t_final and fin_sent else None,
                    "final_timeout": t_final is None}
        await self.send("turn.end", turn_id=self.turn_id, text=final, silence_ms=silence_ms,
                        p_complete=judge.get("p"))
        if over and languages.is_stop(final or (spec.words if spec else ""), self.b.stop_max_words):
            # A spoken stop over the reply or just after it: the fixed line, no model call.
            if spec:
                await self.cancel_reply(spec, "stop", send=False)
            self.cut_in_pending = False
            r = Reply(self.turn_id, final, "stop", speech_end, speculative=False)
            r.info.update(stt_info, why="spoken_stop")
            r.mark("commit", t_commit)
            r.task = self.spawn(self.run_reply(r))
            self._go(r)
            return
        if spec and not spec.play.is_set():
            spec.mark("commit", t_commit)
            spec.info["why"] = why
            self._go(spec)
        if spec:
            spec.info.update(stt_info)
            if t_final:
                spec.mark("stt_final", t_final)
            if final and overlap(final, spec.words) < self.b.restart_overlap:
                self.counters["restarts"] += 1
                await self.cancel_reply(spec, "restart", send=True)
                r = Reply(spec.turn_id, final, "answer", speech_end, speculative=False)
                r.marks.update({k: v for k, v in spec.marks.items() if k in ("likely_end", "judged", "commit", "stt_final")})
                r.info.update(stt_info, why=why, restarted=True, p_complete=judge.get("p"), started_on=spec.words)
                r.task = self.spawn(self.run_reply(r))
                self._go(r)
            return
        if not final.strip():
            return  # noise: no words, no reply
        r = Reply(self.turn_id, final, "answer", speech_end, speculative=False)
        r.info.update(stt_info, why=why, p_complete=judge.get("p"))
        if "t_likely" in judge:
            r.mark("likely_end", judge["t_likely"])
            r.mark("judged", judge["t_judged"])
        r.mark("commit", t_commit)
        if t_final:
            r.mark("stt_final", t_final)
        r.task = self.spawn(self.run_reply(r))
        self._go(r)

    def _go(self, r: Reply):
        """Let a reply's audio out: it becomes the current reply (an older one is cut)."""
        old = self.current
        if old and old is not r and not old.done.is_set():
            self.spawn(self.cancel_reply(old, "superseded", send=True))
        self.current = r
        r.t_commit = time.monotonic()
        r.play.set()

    # ---- control messages
    async def on_text(self, text: str):
        """input.text: a typed turn (no STT, no end of turn)."""
        t = time.monotonic()
        self.last_activity = t
        self.turn_id += 1
        r = Reply(self.turn_id, text, "answer", t, speculative=False)
        r.info["why"] = "text"
        r.task = self.spawn(self.run_reply(r))
        self._go(r)

    async def on_tool_result(self, m: dict):
        w = self.waiters.pop(m.get("call_id"), None)
        if w is not None:
            self.calls.pop(m.get("call_id"), None)
            if not w.done():
                w.set_result(m)
            return
        call = self.calls.pop(m.get("call_id"), None)
        if call is None:
            return
        if m.get("ok"):
            self.log_event({"event": "tool_result", "name": call["name"], "ok": True,
                            "ms": round((time.monotonic() - call["t"]) * 1000, 1)})
            return
        err = str(m.get("error") or "failed")[:200]
        self.log_event({"event": "tool_result", "name": call["name"], "ok": False, "error": err})
        note = f"(device) {call['name']} failed: {err}. Tell the person in one short sentence."
        if self.ep.speaking or self.b.tool_failed_speak == "next_turn":
            self.pending_notes.append(note)
        elif self.current and not self.current.done.is_set():
            self.after_reply.append(note)
        else:
            self._speak_note(note)

    def _speak_note(self, note: str):
        t = time.monotonic()
        r = Reply(self.turn_id, note, "tool_failed", t, speculative=False)
        r.info["why"] = "tool_failed"
        r.task = self.spawn(self.run_reply(r))
        self._go(r)

    async def on_playback(self, m: dict):
        r = self.current if self.current and self.current.id == m.get("reply_id") else None
        if r is None:
            return
        ev = m.get("event")
        if ev == "started":
            r.playing = True
        elif ev in ("done", "stopped"):
            r.playing = False
            r.stopped = True
            if ev == "stopped" and r.assistant_ref is not None:
                self._truncate(r, float(m.get("played_ms") or 0))

    def _thread_add(self, r: Reply):
        """Only exchanges the lamp answered; a cut reply is kept as heard (updated by _truncate)."""
        threads = getattr(self.srv, "threads", None)
        if threads is None or r.kind not in ("answer", "stop") or r.info.get("thread_added"):
            return
        lamp = r.assistant_ref["content"] if r.assistant_ref else " ".join(c for c, _ in r.clause_ends)
        if not any(ch.isalnum() for ch in lamp or ""):
            return
        r.info["thread_added"] = True
        r.exchange = threads.add(self.user_id, r.words, lamp)

    def _truncate(self, r: Reply, played_ms: float):
        """Keep only the played words; the cut piece ends in an em dash (the lamp's said-as-heard)."""
        kept, prev, cut = [], 0.0, False
        for c, end in r.clause_ends:
            if end <= played_ms + 1:
                kept.append(c)
            else:
                words = c.split()
                n = int(len(words) * max(0.0, played_ms - prev) / max(end - prev, 1.0))
                if n:
                    kept.append(" ".join(words[:n]))
                cut = True
                break
            prev = end
        if r.cancelled:
            cut = True
        text = " ".join(kept)
        if cut and text:
            text = text.rstrip(" ,.;:!?") + " —"
        r.assistant_ref["content"] = text
        r.info["heard_clauses"] = len(kept)
        if getattr(r, "exchange", None) is not None:
            self.srv.threads.set_lamp(r.exchange, text)

    async def _while_paused_v1(self, r: Reply, t: float):
        """barge_final_words off: commit at cut_in_speech_ms of speech AND cut_in_words interim words, or a stop
        word; otherwise resume after resume_still_ms of quiet (see Behaviour)."""
        from .echo import strip_echo_runs
        if self.ep.last_voiced:
            r.yield_voiced_ms += FRAME_MS
        heard = self.stt.tr.text
        text = strip_echo_runs(heard, self._played_text(r))
        if len(text.split()) < len(heard.split()):
            self.counters["echo_words_dropped"] = self.counters.get("echo_words_dropped", 0) + 1
        words = languages.cut_in_words(self.lang.code, text)
        if r.yield_voiced_ms >= self.b.cut_in_speech_ms and "speech_ok_ms" not in r.info:
            r.info["speech_ok_ms"] = round((t - r.paused_at) * 1000)
        if words >= self.b.cut_in_words and "words_ok_ms" not in r.info:
            r.info["words_ok_ms"] = round((t - r.paused_at) * 1000)
        if languages.has_stop_word(text, vi_stops=False):
            await self.barge_in(r, "stop_word", t)
        elif r.yield_voiced_ms >= self.b.cut_in_speech_ms and words >= self.b.cut_in_words:
            await self.barge_in(r, "speech", t)
        elif self._resume_due(r, t):
            k = "resume_long" if r.yield_voiced_ms >= self.b.cut_in_speech_ms else "resume_short"
            self.counters[k] = self.counters.get(k, 0) + 1
            r.info.pop("speech_ok_ms", None)
            r.info.pop("words_ok_ms", None)
            await self.resume_reply(r, t)

    def _resume_due(self, r: Reply, t: float) -> bool:
        """Never while the person is still talking. A short burst resumes after resume_still_ms of quiet; speech
        long enough for a cut-in waits for its STT words up to resume_max_ms after it ended."""
        quiet_ms = (t - self.last_voiced_t) * 1000
        if self.ep.last_voiced or quiet_ms < self.b.resume_still_ms:
            return False
        return r.yield_voiced_ms < self.b.cut_in_speech_ms or quiet_ms >= self.b.resume_max_ms

    async def _while_paused(self, r: Reply, t: float):
        """Commit the cut-in on one real word (not a backchannel, not our own echo; a stop word at once). Never
        resume while the person talks: when they stop, ask the STT to finalize at once, and resume only when that
        answer has no real word (or none comes within resume_max_ms)."""
        from .echo import strip_echo_words
        # Once paused, the client plays nothing: count the speech detector's own result (the echo gate's 300 ms
        # alignment window would otherwise swallow a short "wait" said right after the pause).
        talking = self.ep.last_voiced or getattr(self.ep, "raw_voiced", False)
        if talking:
            r.yield_voiced_ms += FRAME_MS
            r.pause_fin_t = None                # still talking: a new Finalize at the next stop
            self.last_voiced_t = t
        heard = self.stt.tr.text
        text = strip_echo_words(heard, self._played_text(r))
        if len(text.split()) < len(heard.split()):
            self.counters["echo_words_dropped"] = self.counters.get("echo_words_dropped", 0) + 1
        words = languages.cut_in_words(self.lang.code, text)
        if languages.has_stop_word(text):                        # a stop word: at once, no floor
            return await self._cut_in(r, "stop_word", t)
        if r.yield_voiced_ms >= self.b.cut_in_min_speech_ms:   # a click or cough read as one word does not cut
            if words >= self.b.final_cut_in_words:
                return await self._cut_in(r, "speech", t)
        if talking:
            return
        quiet_ms = (t - self.last_voiced_t) * 1000
        if r.pause_fin_t is None:
            if quiet_ms >= self.b.likely_end_ms:
                r.pause_fin_t = t
                self.stt.finalized.clear()
                await self.stt.finalize()
            return
        answered = self.stt.finalized.is_set() and (self.stt.tr.finalized_t or 0) >= r.pause_fin_t
        if answered and not getattr(r, "refinal", False) and r.yield_voiced_ms >= self.b.resume_refinal_ms:
            # Real speech but an empty final (a lone short word can come back empty): ask once more.
            r.refinal = True
            self.counters["refinal"] = self.counters.get("refinal", 0) + 1
            r.pause_fin_t = t
            self.stt.finalized.clear()
            await self.stt.finalize()
            return
        if answered or (t - r.pause_fin_t) * 1000 >= self.b.resume_max_ms:
            k = "resume_final_empty" if answered else "resume_no_final"
            self.counters[k] = self.counters.get(k, 0) + 1
            self.log_event({"event": "pause", "reply_id": r.id, "outcome": k,
                            "speech_ms": r.yield_voiced_ms, "pause_ms": round((t - r.paused_at) * 1000),
                            "words_heard": len(heard.split()), "words_echo": len(heard.split()) - len(text.split())})
            await self.resume_reply(r, t)

    async def _cut_in(self, r: Reply, by: str, t: float):
        self.log_event({"event": "pause", "reply_id": r.id, "outcome": "cut_in_" + by,
                        "speech_ms": r.yield_voiced_ms, "pause_ms": round((t - r.paused_at) * 1000)})
        await self.barge_in(r, by, t)
        if not self.ep.speaking:
            # The words may come before a turn of their own opens (250 ms): if none opens by the time they stop,
            # the cut-in itself is the turn (see _short_cut_in_turn).
            self.cut_in_turn_t = r.paused_at

    async def _short_cut_in_turn(self, t: float):
        if self.ep.speaking:
            self.cut_in_turn_t = None           # it opened as a normal turn
            return
        if self.ep.last_voiced or getattr(self.ep, "raw_voiced", False) \
                or (t - self.last_voiced_t) * 1000 < self.b.likely_end_ms:
            return
        start, self.cut_in_turn_t = self.cut_in_turn_t, None
        self.turn_id += 1
        self.turn_start_t = start
        self.turn_over_reply = True
        self.ep.speech_end_t = self.last_voiced_t
        await self.commit("cut_in")

    async def yield_reply(self, r: Reply, t: float):
        """Speech over the reply: pause its audio on the client, keep its place."""
        r.paused_at = t
        r.pause_fin_t = None
        heard_ms = self.over_speech_ms if self.b.barge_final_words else self.ep.voiced_run_ms
        r.yield_voiced_ms = heard_ms
        r.info["quiet_ms"] = heard_ms   # the speech heard before it went quiet
        self.counters["yields"] += 1
        r.info["yields"] = r.info.get("yields", 0) + 1
        r.mark("yield")
        await self.send("reply.pause", reply_id=r.id)

    async def resume_reply(self, r: Reply, t: float):
        """No cut-in: play on from where it paused; the speech heard meanwhile opens no turn."""
        r.paused_s += t - r.paused_at
        r.paused_at = None
        self.over_speech_ms = 0
        self.counters["resumes"] += 1
        r.info["resumes"] = r.info.get("resumes", 0) + 1
        await self.send("reply.resume", reply_id=r.id)
        self.gen += 1
        self.ep.reset()
        if self.b.barge_final_words:
            # The finalized text was empty of real words; drop it so it does not start the next turn.
            self.stt.tr.reset()
            self.stt.finalized.clear()
        else:
            # Words still on their way from the STT may yet make a cut-in at the next yield; the text is dropped
            # when the next turn of its own opens.
            self.stale_text = True
        self.candidate_ok = False
        self.verdict = None
        self.finalize_sent_t = None
        if self.spec:
            await self.cancel_reply(self.spec, "resume", send=False)
            self.spec = None

    async def barge_in(self, r: Reply, by: str, t: float | None = None):
        if r.cancelled:
            return
        self.counters["barge_ins"] += 1
        self.over_speech_ms = 0
        self.cut_in_pending = True
        r.info["barge_in"] = by
        if r.paused_at is not None and t is not None:
            r.info["cut_in_ms"] = round((t - r.paused_at) * 1000 + self.b.yield_ms)   # from the speech's start
        r.mark("barge_in")
        # What it had played when cut: the next turn's transcript may begin with it (see commit).
        self.cut_played = (self._played_all(r, t), time.monotonic())
        await self.cancel_reply(r, "barge_in", send=True)

    async def cancel_reply(self, r: Reply, reason: str, send: bool):
        if r.cancelled:
            return
        r.cancelled = True
        r.info["cancel"] = reason
        if r.info.get("cut_in_note") and not r.play.is_set():
            self.cut_in_pending = True   # a dropped speculative start must not use up the note
        if r.task and not r.task.done():
            r.task.cancel()
        if send and r.play.is_set():
            extra = {k: r.info[k] for k in ("barge_in", "cut_in_ms", "speech_ok_ms", "words_ok_ms") if k in r.info}
            await self.send("reply.cancel", reply_id=r.id, reason=reason, **extra)
        if r.play.is_set():
            # A committed reply keeps what was said in the history; reply.playback stopped trims it later.
            self._commit_history(r, cut=True)
            await self._end_reply(r, "cancelled")
        r.done.set()

    # ---- the reply
    async def _facts(self, r: Reply):
        if not self.srv.memory or r.kind != "answer" or not self.cfg.memory.prefetch:
            return []
        # Prefetch timing, ms from the speech end (compare with marks.commit): negative = before it.
        r.info["prefetch_searches"] = self.prefetch_n
        r.info["prefetch_running"] = bool(self.prefetch_task and not self.prefetch_task.done())
        if self.prefetch_done_t is not None and r.t0:
            r.info["prefetch_done_ms"] = round((self.prefetch_done_t - r.t0) * 1000, 1)
        if prompt.is_small_talk(r.words, self.lang.code):
            r.info["memory"] = "small_talk"
            return []
        if prompt.social_note(r.words):
            r.info["memory"] = "social"
            return []
        if self.prefetch_facts and overlap(self.prefetch_text, r.words) >= self.b.restart_overlap:
            r.info["memory"] = "prefetched"
            facts = self.prefetch_facts
        else:
            t = time.monotonic()
            try:
                facts = await asyncio.wait_for(self.srv.memory.search(self.user_id, r.words, self.lang.code),
                                               self.cfg.memory.search_deadline_s)
                r.info["memory"] = "searched"
            except Exception:
                facts = []
                r.info["memory"] = "timeout"
            r.info["memory_ms"] = round((time.monotonic() - t) * 1000, 1)
        return await self._by_date(r, r.words, facts)

    async def _by_date(self, r: Reply, words: str, facts: list) -> list:
        """A question about a time ("last night", "hôm qua"): what was stored in that time first, oldest first, then
        the facts found by meaning."""
        span = dates.resolve(words, datetime.datetime.now(datetime.timezone.utc), self.tz)
        if not span or not hasattr(self.srv.memory, "by_date"):
            return facts
        start, end, phrase = span
        t = time.monotonic()
        try:
            dated = await asyncio.wait_for(
                self.srv.memory.by_date(self.user_id, start.isoformat(), end.isoformat(), self.cfg.memory.date_k),
                self.cfg.memory.search_deadline_s)
        except Exception:  # noqa: BLE001
            dated = []
        r.info["date_items"] = len(dated)
        r.info["date_ms"] = round((time.monotonic() - t) * 1000, 1)
        if not dated:
            # Nothing stored in that time ("năm 2025 mình đã kể gì?" got a flat "không tìm thấy"): the answer says
            # what span the notes do cover, from the oldest one.
            try:
                oldest = await asyncio.wait_for(self.srv.memory.by_date(
                    self.user_id, "1970-01-01T00:00:00+00:00", datetime.datetime.now(datetime.timezone.utc).isoformat(), 1),
                    self.cfg.memory.search_deadline_s)
            except Exception:  # noqa: BLE001
                oldest = []
            since = dates.label(oldest[0].created, self.tz) if oldest and oldest[0].created else ""
            r.info["date_empty"] = phrase
            r.span_note = (f"Nothing was told in {phrase}; the notes start {since} and go up to now." if since
                           else f"Nothing was told in {phrase}; there are no notes yet.")
        seen = {f.id for f in dated}
        # Only on this path does a fact show its day: the day it was TOLD, not when it happened (shown on every
        # fact, the stored day was read as the event's day).
        return self._dated(dated) + [f for f in facts if f.id not in seen]

    def _dated(self, facts: list) -> list:
        """Each fact with when it was stored, as the person would say it: '(Sun 6 Dec, evening) ...'."""
        out = []
        for f in facts:
            when = dates.label(f.created, self.tz) if f.created else ""
            out.append(dataclasses.replace(f, text=f"(said on {when}) {f.text}") if when else f)
        return out

    async def run_reply(self, r: Reply):
        audio_q: asyncio.Queue = asyncio.Queue()
        clause_q: asyncio.Queue = asyncio.Queue()
        sender = asyncio.create_task(self._sender(r, audio_q))
        speaker = asyncio.create_task(self._speaker(r, clause_q, audio_q))
        try:
            facts = await self._facts(r)
            for f in facts:
                if f.text not in self.retrieved:
                    self.retrieved.append(f.text)
            if r.kind == "stop":
                user = {"role": "user", "content": r.words}
                r.history_msgs.append(user)
                await clause_q.put(languages.STOP_LINE)
                r.history_msgs.append({"role": "assistant", "content": languages.STOP_LINE})
                spoke, acted = True, False
            elif r.kind == "answer":
                words = r.words
                if self.cut_in_pending:
                    words = CUT_IN_NOTE + "\n" + words
                    self.cut_in_pending = False
                    r.info["cut_in_note"] = True
                if self.pending_notes:
                    words = "\n".join(self.pending_notes) + "\n" + words
                    self.pending_notes = []
                now = datetime.datetime.now(ZoneInfo(self.tz))
                # The server clock in the person's zone, on every turn, social ones included: a time question is
                # answered from it with no tool. The rules say when not to say it ("It's getting late" on an "ok").
                # The day stated once, already resolved, and the 12-hour time: "00:11" was read as "eleven eleven"
                # in Vietnamese, and just after midnight the model argued it was "still Monday night".
                # Vietnamese sessions also get the date and time in Vietnamese ("12" of "12:26 AM" became the day).
                # Vietnamese: 24-hour with its part of the day ("12:34 AM" came out as "mười hai giờ sáng", heard as
                # noon), the whole line in Vietnamese with no year. A time question gets the time already in words, to
                # be copied (dates.spoken_time: "12:59 AM" was said "one fifty-nine"); other turns keep the digits
                # (with the time in words on every turn the vi opener named a wrong day 9 of 10, against 2 of 10).
                spoken = bool(TIME_QUESTION.search(r.words or ""))
                if self.lang.code == "vi":
                    thu = dates.WEEKDAYS["vi"][now.weekday()]
                    hour = dates.spoken_time(now, "vi") if spoken else \
                        f"{now.hour % 12 or 12} giờ {now.minute} phút {dates.vi_part(now.hour)}"
                    # The date and the time on lines of their own, the date first, written as one date: in one line the
                    # opener at 00:22 took "22" for the day ("ngày hai mươi") on 6 of 20.
                    thu = f"thứ {thu[4:].capitalize()}" if thu.startswith("thứ ") else thu.capitalize()
                    # Yesterday beside today: told "hôm qua anh làm gì?", it named a wrong date for yesterday on 2 of 5.
                    y = now - datetime.timedelta(days=1)
                    hq = dates.WEEKDAYS["vi"][y.weekday()]
                    hq = f"thứ {hq[4:].capitalize()}" if hq.startswith("thứ ") else hq.capitalize()
                    clock = (f"Hôm nay: {thu}, {now.day}/{now.month}/{now.year}; hôm qua: {hq}, {y.day}/{y.month}\n"
                             f"Bây giờ là {hour}")
                else:
                    hour = dates.spoken_time(now, "en") if spoken else \
                        f"{now.hour % 12 or 12}:{now:%M} {'AM' if now.hour < 12 else 'PM'}"
                    clock = f"Today is {now:%A} {now.day} {now:%B} {now.year}; the time is {hour} ({self.tz})"
                if later := dates.later_line(r.words or "", now, self.lang.code):
                    # A span from now, worked out here and in words: the model's own sum read 13:13 as "hai giờ".
                    clock += "\n" + later[:1].upper() + later[1:]
                    r.info["later_line"] = True
                span = dates.resolve(r.words or "", now, self.tz) if r.words else None
                if self.answers == 0 and (not (r.words or "").strip() or (span and span[0].date() == now.date())):
                    # The opener (the first turn, with no words or asking about today): only what is dated today or
                    # tomorrow (by a date in it, or stored today). The other notes' days were taken for today
                    # ("Tối 20/11", "the Dec 10 launch"). A first question about another time keeps its facts.
                    def today_or_tomorrow(f):
                        days = dates.days_in(f.text, now.date())
                        if days:
                            return bool(set(days) & {0, 1})
                        # No date written in it: kept when stored today.
                        return bool(f.created) and dates.label(f.created, self.tz).startswith(
                            f"{now:%a} {now.day} {now:%b}")
                    facts = [f for f in facts if today_or_tomorrow(f)]
                    r.info["opener_facts"] = len(facts)
                self.answers += 1
                # Dates inside the facts with how far they are from today ("December 10th (in 2 days)").
                facts = [dataclasses.replace(f, text=self._mark_fact(f, now.date())) for f in facts]
                small = r.info.get("memory") == "small_talk"
                user = prompt.user_message(words, facts, small, clock)
                notes = None if small or prompt.social_note(words) else prompt.notes_message(facts)
                if getattr(r, "span_note", None) and not small:
                    # Nothing stored in the time asked about: the block says what span the notes cover.
                    head = notes["content"] if notes else prompt.NOTES_HEAD
                    notes = {"role": "system", "content": head + "\n" + r.span_note}
                note = prompt.turn_note(words, small, clock)
            else:
                user = {"role": "user", "content": r.words}
                note = notes = None
            if r.kind != "stop":
                r.history_msgs.append(user)
                base = self.messages
                if note and self.pinned_text:
                    # A short or social turn does not see the short-term list (it brought pins up unasked); this
                    # turn's prompt misses the cache for the system message, a short prefill.
                    sys0 = dict(base[0], content=base[0]["content"].replace(self.pinned_text, "", 1))
                    base = [sys0] + base[1:]
                    r.info["pins_hidden"] = True
                spoke, acted = await self._rounds(r, base + ([notes] if notes else []) + [user] + ([note] if note else []),
                                                  clause_q)
            if not spoke and not acted:
                r.info["empty_answer"] = True   # lamp parity: say nothing
            await clause_q.put(None)
            await speaker
            await audio_q.put(None)
            await sender
            await r.play.wait()
            self._commit_history(r)
            await self._end_reply(r, "done")
        except asyncio.CancelledError:
            speaker.cancel()
            sender.cancel()
            raise
        except Exception as e:
            log.error("[session %s] reply %d failed: %r", self.id, r.id, e)
            r.info["error"] = repr(e)[:300]
            speaker.cancel()
            sender.cancel()
            if r.play.is_set():
                await self.send("error", code="reply_failed", message=str(e)[:200], fatal=False)
                self._commit_history(r)
                await self._end_reply(r, "error")
        finally:
            r.done.set()
            self.last_reply_end_t = time.monotonic()
            if self.current is r and self.after_reply and not r.cancelled:
                note = self.after_reply.pop(0)
                self._speak_note(note)

    def _mark_fact(self, f, today: datetime.date) -> str:
        """A fact's dates with how far they are from today, and its "tomorrow" or "hôm nay" read from the day it was
        stored ("tomorrow (Mon 7 Dec, yesterday, not today)")."""
        now = datetime.datetime.now(ZoneInfo(self.tz))
        text = dates.mark_days(f.text, today, self.lang.code, now if now.date() == today else None)
        # Only a stored time says which local day it was: a bare date is the server's (UTC) day, one off for a fact
        # stored after local midnight ("2026-12-07" on a fact from 1:19 AM on the 8th).
        try:
            stored = datetime.datetime.fromisoformat(f.created).astimezone(ZoneInfo(self.tz)).date() \
                if f.created and len(f.created) > 10 else None
        except (TypeError, ValueError):
            stored = None
        return dates.mark_relative(text, stored, today, self.lang.code) if stored else text

    async def _rounds(self, r: Reply, msgs: list, clause_q) -> tuple[bool, bool]:  # noqa: C901
        spoke = acted = False
        said = ""                         # text sent to TTS so far, all rounds
        # "Don't set it yet", "ask me first", "đừng hẹn vội": the timer tool is not offered this turn, so a told-not-yet
        # always wins (the model set it anyway on 3 of 25 first turns).
        tools = self.tools
        if TIME_QUESTION.search(r.words or ""):
            r.info["time_question"] = True
        asks = REMINDER_ASK.search(r.words or "") or (
            # A span from now beside a remind/timer word in any order ("mười phút nữa nhắc mình uống nước nhé").
            dates.later_line(r.words or "", datetime.datetime.now(ZoneInfo(self.tz)), self.lang.code)
            and REMINDER_WORD.search(r.words or ""))
        if asks and not any(n in TIMER_TOOLS for n in self.tool_names):
            # A timer or reminder asked for with no tool for it: the whole answer is one line saying so. With
            # tools: [] the model said it could not and then "I've noted it down." or "It's been ten minutes ...".
            r.info["no_tool_ask"] = True
        if NOT_YET.search(r.words or ""):
            tools = [t for t in self.tools if t.get("function", {}).get("name") != "set_timer"]
            if len(tools) != len(self.tools):
                r.info["not_yet"] = True
        split = ClauseSplitter(self.b.first_clause_words)
        hold: list[str] = []              # clauses held back: they claim a timer the model has not set

        cut_tail = [False]                # the last clause ended in a cut remark
        last_end = [""]                   # the last character spoken so far

        async def emit(c: str):
            nonlocal spoke
            c, n = strip_cjk(c, self.lang.code)
            if n:
                r.info["cjk_dropped"] = r.info.get("cjk_dropped", 0) + n
            c = speak_sites(strip_markdown(c), self.lang.code)
            if not c:
                return
            if reads_rules(c, self.rules_grams, self.rules_lines):
                # The system rules read back as the answer ("Short, plain spoken words. No lists, ..."): never spoken.
                r.info["rules_dropped"] = r.info.get("rules_dropped", 0) + 1
                return
            if META_LINE.search(c):
                # The model's own reasoning written as words ("The user said ok - I should set the timer"): never
                # spoken.
                r.info["meta_dropped"] = r.info.get("meta_dropped", 0) + 1
                return
            if r.info.get("memory") in ("small_talk", "social") and LATE_REMARK.search(c):
                # "It's just past midnight. Still up?" on an "ok": a remark on the hour nobody asked about.
                r.info["late_dropped"] = r.info.get("late_dropped", 0) + 1
                return
            if cut_tail[0]:
                # The piece before was a remark cut at its end: this clause starts mid-sentence ("mà hôm nay ...").
                # A capital only when what was said before ends a sentence ("Chào anh, Hôm nay ..." 5 of 20).
                cut_tail[0] = False
                c = _LEAD_CONJ.sub("", c)
                if last_end[0] in ("", ".", "!", "?"):
                    c = c[:1].upper() + c[1:]
                elif not re.match(r"I\b|I'", c):
                    c = c[:1].lower() + c[1:]       # "Hôm nay là thứ ba, Anh có họp ..." after a cut piece
            if not r.info.get("time_question") and not SLEEP_TOPIC.search(r.words or "") and HOUR_REMARK.search(c):
                # "It's pretty late, everything okay?" on "hey lamp, how's it going", "I hope you're getting some
                # rest" on "what's on my plate today": the hour is for knowing, never remarked on unasked. Only the
                # remark's own piece goes; the greeting and the date beside it stay.
                c, n, cut_tail[0] = cut_remarks(c, HOUR_REMARK, last_end[0] in ("", ".", "!", "?"))
                r.info["late_dropped"] = r.info.get("late_dropped", 0) + n
                if not re.search(r"\w", c):
                    return
            if r.info.get("time_question") and (m := TIME_ADDON.search(c)):
                # "Một giờ đêm rồi. Bạn vẫn thức à?" on "mấy giờ rồi?": the time is kept, the add-on is not spoken.
                cut = max(c.rfind(p, 0, m.start()) for p in ",.;!?")
                r.info["addon_dropped"] = r.info.get("addon_dropped", 0) + 1
                if cut <= 0:
                    return
                c = c[:cut].rstrip(" ,;") + "."
            if r.info.get("time_question") and self.lang.code == "vi" and "giờ" in c:
                # The part of the day as given: "một giờ tám phút đêm" came back as "... tối" on 5 of 10.
                now = datetime.datetime.now(ZoneInfo(self.tz))
                c = VI_PART.sub(dates.vi_part(now.hour), c)
                # The hours and minutes as given, too: at 00:13 "mười hai giờ" came back as "mười ba giờ" or "chín
                # giờ"; at 01:01 the minute was lost ("một giờ lẻ phút") or dropped.
                c = VI_HOUR.sub(dates.vi_clock(now), c, count=1)
            if self.lang.code == "vi":
                c, n = fix_vi_year(c, datetime.datetime.now(ZoneInfo(self.tz)).year)
                if n:
                    r.info["year_fixed"] = r.info.get("year_fixed", 0) + n
                c, n = fix_vi_decimals(c)
                if n:
                    r.info["decimal_fixed"] = r.info.get("decimal_fixed", 0) + n
            if r.info.get("not_yet") and claims_timer(c):
                # Told not yet, the timer is not offered, so a "timer is set" line would be false: never spoken.
                r.info["claim_dropped"] = True
                return
            if r.info.get("no_tool_ask") or (not any(n in TIMER_TOOLS for n in self.tool_names) and (
                    claims_timer(c) or r.info.get("no_tool_claim"))):
                # "Sure, I'll remind you in ten minutes. Done." on a turn whose client sent no timer or reminder
                # tool: nothing was set, so the claim is never spoken; one plain line says it cannot be done here,
                # and nothing after it ("I've noted it down.", "It's been ten minutes ...").
                first = not r.info.get("no_tool_claim")
                r.info["no_tool_claim"] = r.info.get("no_tool_claim", 0) + 1
                if not first:
                    return
                c = languages.NO_TOOL_LINE.get(self.lang.code, languages.NO_TOOL_LINE["en"])
            if not hold and "set_timer" in self.tool_names and not r.info.get("not_yet") \
                    and "set_timer" not in (r.info.get("tools") or []) \
                    and claims_timer(c):
                r.info["claim_held"] = True
            if r.info.get("claim_held") and "set_timer" not in (r.info.get("tools") or []):
                hold.append(c)
                return
            if not last_end[0] and c[:1].islower():
                # A reply never starts in lower case: a time answer copied the line's words ("mười hai giờ hai phút
                # đêm.") without "Bây giờ là" on 6 of 10.
                c = c[:1].upper() + c[1:]
            r.mark("first_clause")
            await clause_q.put(c)
            last_end[0] = c.rstrip()[-1:]
            spoke = True
        # max_rounds rounds may call tools; one more round after them must answer in words (tool_choice none,
        # the same tools in the request so the cached prefix holds), so a reply never ends silent after tools.
        for rnd in range(self.b.max_rounds + 1):
            final = rnd == self.b.max_rounds
            content, calls = [], {}
            held, leaked = "", False      # tool-call markup in the text is never spoken
            tags = TagFilter()            # nor HTML tags
            gate = RepeatGate(said)       # a later round that restarts with what was already said drops it
            passed = []
            finish = None
            r.mark("llm_request")
            async for kind, v in self.srv.llm.stream(msgs, tools=tools, max_tokens=self.cfg.llm.max_tokens,
                                                     temperature=self.cfg.llm.temperature,
                                                     tool_choice="none" if final else None):
                if kind == "content":
                    r.mark("llm_first_token")
                    r.has_text = True
                    content.append(v)
                    if leaked:
                        continue
                    say, held, leaked = strip_tool_markup(held + v, self.tool_names)
                    if leaked:
                        r.info["tool_markup_dropped"] = True
                    say = gate.push(tags.push(say))
                    passed.append(say)
                    for c in split.push(say):
                        await emit(c)
                elif kind == "tool_call":
                    r.mark("llm_first_token")
                    c = calls.setdefault(v["index"], {"id": v["id"], "name": "", "arguments": ""})
                    c["id"] = c["id"] or v["id"]
                    c["name"] += v["name"]
                    c["arguments"] += v["arguments"]
                elif kind == "finish":
                    finish = v
                elif kind == "usage":
                    r.info.setdefault("usage", []).append(
                        {k: v.get(k) for k in ("prompt_tokens", "completion_tokens")}
                        | {"cached": (v.get("prompt_tokens_details") or {}).get("cached_tokens")})
                elif kind == "citations":
                    # The search layer's sources, for the page to show (never spoken): http(s) links only.
                    r.info["citations"] = [{"title": str(c.get("title") or "")[:200], "url": c["url"]}
                                           for c in v[:5] if isinstance(c, dict)
                                           and str(c.get("url") or "").startswith(("https://", "http://"))]
            tail = gate.push(tags.push(held if not leaked else "") + tags.flush()) + gate.flush()
            if tags.dropped:
                r.info["html_dropped"] = r.info.get("html_dropped", 0) + tags.dropped
            passed.append(tail)
            if gate.dropped:
                r.info["repeat_dropped_words"] = r.info.get("repeat_dropped_words", 0) + gate.dropped
            said += "".join(passed)
            rest = split.push(tail) + split.flush()
            if finish == "length":
                # Cut by the token cap: end on the last whole sentence, never mid-word.
                r.info["capped"] = True
                rest = [c for c in rest if re.search(r"[.!?…。]\W*$", c.strip())]
            for c in rest:
                await emit(c)
            text = "".join(content).strip()
            text = "".join(passed).strip()       # what was spoken: no markup, tool names or repeats
            if final and calls:
                r.info["final_round_tool_calls"] = len(calls)   # refused: this round must answer
                calls = {}
            if not calls and hold and not final:
                # The words say a timer is set but no set_timer was called: call it now (one forced round, its
                # arguments from the conversation), then speak the held words.
                forced = {}
                async for kind, v in self.srv.llm.stream(msgs, tools=tools, max_tokens=self.cfg.llm.max_tokens,
                                                         temperature=self.cfg.llm.temperature,
                                                         tool_choice={"type": "function",
                                                                      "function": {"name": "set_timer"}}):
                    if kind == "tool_call":
                        c = forced.setdefault(v["index"], {"id": v["id"], "name": "", "arguments": ""})
                        c["id"] = c["id"] or v["id"]
                        c["name"] += v["name"]
                        c["arguments"] += v["arguments"]
                calls = {i: c for i, c in forced.items() if c["name"] == "set_timer"}
                r.info["claim_forced_tool"] = bool(calls)
                text = None if calls else text
            if not calls:
                for c in hold:
                    r.mark("first_clause")
                    await clause_q.put(c)
                    spoke = True
                hold.clear()
                if not spoke and (acted or leaked or r.info.get("late_dropped")):
                    # Tools ran, or the only words were a late-hour remark: one fixed line, never silence.
                    if r.info.get("late_dropped") and not acted:
                        text = languages.HERE_LINE.get(self.lang.code, languages.HERE_LINE["en"])
                    else:
                        text = languages.NO_ANSWER_LINE.get(self.lang.code, languages.NO_ANSWER_LINE["en"])
                    r.info["no_answer_line"] = True
                    for c in split.push(text) + split.flush():
                        r.mark("first_clause")
                        await clause_q.put(c)
                    spoke = True
                if text:
                    r.history_msgs.append({"role": "assistant", "content": text})
                return spoke, acted
            ordered = [calls[i] for i in sorted(calls)]
            for i, c in enumerate(ordered):
                c["id"] = c["id"] or f"call_{r.id}_{rnd}_{i}"
            am = {"role": "assistant", "content": text or None,
                  "tool_calls": [{"id": c["id"], "type": "function",
                                  "function": {"name": c["name"], "arguments": c["arguments"] or "{}"}}
                                 for c in ordered]}
            msgs = msgs + [am]
            r.history_msgs.append(am)
            results = await asyncio.gather(*(self._tool(r, c) for c in ordered))
            images = []
            for c, res in zip(ordered, results):
                if isinstance(res, dict) and isinstance(res.get("_image"), str):
                    images.append(res.pop("_image"))
                tm = {"role": "tool", "tool_call_id": c["id"], "content": json.dumps(res, ensure_ascii=False)}
                msgs.append(tm)
                r.history_msgs.append(tm)
            if hold and "set_timer" in [c["name"] for c in ordered]:
                r.info.setdefault("tools", []).append("set_timer")
                for c in hold:                     # the timer is set now: say what was held
                    r.mark("first_clause")
                    await clause_q.put(c)
                    spoke = True
                said_text = " ".join(hold)
                hold.clear()
                r.history_msgs.append({"role": "assistant", "content": said_text})
                acted = True
                return spoke, acted
            for img in images:
                # Tool messages do not carry images on every server: one user message with an image_url part.
                um = {"role": "user", "content": [{"type": "text", "text": "(the camera frame you asked for)"},
                                                  {"type": "image_url", "image_url": {"url": img}}]}
                msgs.append(um)
                r.history_msgs.append(um)
                r.image_msgs.append(um)
            acted = True
            r.info.setdefault("tools", []).extend(c["name"] for c in ordered)
        return spoke, acted

    async def _tool(self, r: Reply, c: dict):
        name = c["name"]
        try:
            args = json.loads(c["arguments"] or "{}")
        except json.JSONDecodeError:
            return {"error": "arguments are not valid JSON"}
        t = time.monotonic()
        try:
            if name == "memory_search" and self.srv.memory:
                facts = await asyncio.wait_for(
                    self.srv.memory.search(self.user_id, str(args.get("query", "")), self.lang.code),
                    self.cfg.memory.search_deadline_s)
                facts = await self._by_date(r, f"{args.get('query', '')} {r.words}", facts)
                for f in facts:
                    if f.text not in self.retrieved:
                        self.retrieved.append(f.text)
                today = datetime.datetime.now(ZoneInfo(self.tz)).date()
                out = {"facts": [self._mark_fact(f, today) for f in facts]}
                if getattr(r, "span_note", None):
                    out["note"] = r.span_note
                return out
            if name == "remember" and self.srv.memory:
                await r.play.wait()
                n = await self.srv.remember_facts(self, args.get("facts") or [], source="in_conversation")
                return {"stored": n}
            if name == "web_search":
                # Stub (no provider yet, open question 4): a fixed fake result after a fixed delay.
                await asyncio.sleep(self.cfg.web_search_stub_delay_s)
                return {"results": [{"title": "stub", "snippet": "Web search is not connected in this demo."}]}
            if name in self.wait_tools:
                await r.play.wait()   # nothing acts on the device during speculation
                fut = asyncio.get_running_loop().create_future()
                self.waiters[c["id"]] = fut
                self.calls[c["id"]] = {"name": name, "t": time.monotonic(), "reply_id": r.id}
                await self.send("tool.call", call_id=c["id"], reply_id=r.id, name=name, args=args)
                r.mark("tool_call_sent")
                try:
                    m = await asyncio.wait_for(fut, self.tool_timeouts[name])
                except asyncio.TimeoutError:
                    self.waiters.pop(c["id"], None)
                    self.calls.pop(c["id"], None)
                    self.log_event({"event": "tool_result", "name": name, "ok": None, "timeout_s": self.tool_timeouts[name]})
                    return {"error": self.b.tool_error}
                if not m.get("ok"):
                    err = str(m.get("error") or "failed")[:200]
                    self.log_event({"event": "tool_result", "name": name, "ok": False, "error": err})
                    return {"error": self.b.tool_error}
                res = m.get("result") if isinstance(m.get("result"), dict) else {"value": m.get("result")}
                img = res.get("image") if isinstance(res.get("image"), str) else None
                row = {"event": "tool_result", "name": name, "ok": True,
                       "ms": round((time.monotonic() - self.calls.get(c["id"], {}).get("t", t)) * 1000, 1)}
                if img is not None:
                    if not img.startswith("data:image/"):
                        return {"status": "failed", "error": "image must be a data:image/ URI"}
                    row["image_bytes"] = len(img)  # never the frame itself
                    self.log_event(row)
                    out = {k: v for k, v in res.items() if k != "image"}
                    return {"status": "ok", **out, "image": "attached", "_image": img}
                self.log_event(row)
                return {"status": "ok", **res}
            if name in self.tool_timeouts:
                await r.play.wait()   # nothing acts on the device during speculation
                self.calls[c["id"]] = {"name": name, "t": time.monotonic(), "reply_id": r.id}
                await self.send("tool.call", call_id=c["id"], reply_id=r.id, name=name, args=args)
                self.spawn(self._tool_timeout(c["id"], self.tool_timeouts[name]))
                r.mark("tool_call_sent")
                return dict(self.b.tool_ack)
            return {"error": f"unknown tool {name}"}
        except asyncio.TimeoutError:
            return {"error": "timed out"}
        finally:
            r.info.setdefault("tool_ms", []).append({name: round((time.monotonic() - t) * 1000, 1)})

    async def _tool_timeout(self, call_id: str, timeout_s: float):
        await asyncio.sleep(timeout_s)
        call = self.calls.pop(call_id, None)
        if call:
            self.log_event({"event": "tool_result", "name": call["name"], "ok": None, "timeout_s": timeout_s})

    async def _speaker(self, r: Reply, clause_q, audio_q):
        """Clauses to TTS in order; audio into audio_q in order."""
        while True:
            c = await clause_q.get()
            if c is None:
                return
            said = speech_text(c, self.tts_model == languages.V4, r.tag_used)
            shown = caption(c)
            if not shown:
                continue
            if not r.info.get("tts_error"):
                r.mark("tts_request")
                t = time.monotonic()
                first = True
                tm = {}
                try:
                    async for pcm in self.srv.tts.synth(said, self.voice_id, self.tts_model, tm):
                        if first:
                            if "tts_headers" in tm:
                                r.mark("tts_headers", tm["tts_headers"])
                            r.mark("tts_first_audio")
                            r.info.setdefault("tts_first_ms", []).append(round((time.monotonic() - t) * 1000, 1))
                            first = False
                        await audio_q.put(pcm)
                except asyncio.CancelledError:
                    raise
                except Exception as e:  # noqa: BLE001
                    # A TTS failure (the relay's 429 day limit, a dropped socket) never swallows the words: the
                    # text of this and every later clause of the reply is still sent, without audio.
                    r.info["tts_error"] = repr(e)[:160]
                    log.warning("[session %s] reply %d: TTS failed, text only: %s", self.id, r.id, repr(e)[:160])
                    await self.send("error", code="tts_failed", message=str(e)[:200], fatal=False)
            await audio_q.put(("clause_end", shown))

    async def _sender(self, r: Reply, audio_q):
        """Holds audio until the reply is committed, then sends it in DOWN_CHUNK frames."""
        await r.play.wait()
        await self.send("reply.start", reply_id=r.id, turn_id=r.turn_id, kind=r.kind)
        if r.t_commit is None:
            r.t_commit = time.monotonic()
        buf = b""
        cue_done = r.kind != "answer"
        while True:
            if not cue_done:
                left = r.t_commit + self.b.wait_cue_s - time.monotonic()
                try:
                    item = await asyncio.wait_for(audio_q.get(), max(left, 0.0))
                    cue_done = True
                except asyncio.TimeoutError:
                    cue_done = True
                    if not r.has_text:
                        await self._wait_cue(r)
                    continue
            else:
                item = await audio_q.get()
            if item is None:
                break
            if isinstance(item, tuple):
                if buf:
                    await self.send_audio(r, buf)
                    buf = b""
                r.clause_ends.append((item[1], r.sent_ms))
                await self.send("reply.text", reply_id=r.id, text=item[1])
                continue
            buf += item
            while len(buf) >= DOWN_CHUNK:
                r.mark("first_audio_sent")
                await self.send_audio(r, buf[:DOWN_CHUNK])
                buf = buf[DOWN_CHUNK:]
            if buf and "first_audio_sent" not in r.marks:
                r.mark("first_audio_sent")
                await self.send_audio(r, buf)
                buf = b""
        if buf:
            await self.send_audio(r, buf)

    async def _wait_cue(self, r: Reply):
        """"Hmm." at half level when the model has said nothing 1.5 s after the commit (the lamp's wait cue)."""
        import random
        import numpy as np
        r.mark("wait_cue")
        r.info["wait_cue"] = True
        try:
            async for pcm in self.srv.tts.synth(random.choice(WAIT_CUES), self.voice_id, self.tts_model):
                x = (np.frombuffer(pcm, dtype="<i2").astype(np.float32) * self.b.wait_cue_gain).astype("<i2")
                await self.send_audio(r, x.tobytes())
        except Exception as e:
            log.warning("[session %s] wait cue failed: %s", self.id, e)

    def _commit_history(self, r: Reply, cut: bool = False):
        if r.info.get("history_committed") or not r.history_msgs:
            return
        r.info["history_committed"] = True
        msgs = list(r.history_msgs)
        if cut:
            spoken = " ".join(c for c, _ in r.clause_ends)
            msgs = [m for m in msgs if m.get("role") != "assistant" or m.get("tool_calls")]
            if spoken:
                msgs.append({"role": "assistant", "content": spoken})
        # A dangling tool call (cancelled mid-round) would break the next request: keep only answered calls.
        answered = {m.get("tool_call_id") for m in msgs if m.get("role") == "tool"}
        clean = []
        for m in msgs:
            if m.get("tool_calls"):
                calls = [c for c in m["tool_calls"] if c["id"] in answered]
                if not calls:
                    if m.get("content"):
                        clean.append({"role": "assistant", "content": m["content"]})
                    continue
                m = dict(m, tool_calls=calls)
            clean.append(m)
        # The frame stays in neither the history, the prefix nor the memory loop.
        dropped = {id(m) for m in r.image_msgs}
        clean = [{"role": "user", "content": "(a camera frame was shown here; it is not kept)"}
                 if id(m) in dropped else m for m in clean]
        self.messages.extend(clean)
        last_assistant = [m for m in clean if m.get("role") == "assistant" and not m.get("tool_calls")]
        r.assistant_ref = last_assistant[-1] if last_assistant else None
        self.last_activity = time.monotonic()

    async def _end_reply(self, r: Reply, reason: str):
        if r.info.get("ended"):
            return
        r.info["ended"] = True
        r.info["audio_ms"] = round(r.sent_ms, 1)
        self._thread_add(r)
        info = {k: r.info[k] for k in ("speculative", "restarted", "why", "p_complete", "finalize_ms", "memory",
                                       "tools", "wait_cue", "barge_in", "empty_answer", "yields", "resumes",
                                       "cut_in_ms", "memory_ms", "prefetch_searches", "prefetch_running",
                                       "prefetch_done_ms", "tool_markup_dropped", "no_answer_line", "rules_dropped", "meta_dropped", "opener_facts", "capped", "not_yet", "claim_dropped", "late_dropped", "addon_dropped", "year_fixed", "decimal_fixed", "later_line", "html_dropped", "cjk_dropped", "no_tool_claim", "no_tool_ask", "tts_error", "citations") if k in r.info}
        await self.send("reply.end", reply_id=r.id, reason=reason, marks=r.marks, info=info)
        self.log_event({"event": "reply", "reply_id": r.id, "turn_id": r.turn_id, "kind": r.kind,
                        "reason": reason, "words": r.words[:300], "marks": r.marks, **r.info,
                        "spoken": " ".join(c for c, _ in r.clause_ends)[:500]})

    def log_event(self, row: dict):
        self.srv.metrics({"session": self.id, "client_id": self.client_id, "lang": self.lang.code,
                          "t": round(time.time(), 3), "parity_checked": self.b.parity_checked, **row})

    # ---- session end, remember job
    async def _idle_watch(self):
        while not self.closed:
            await asyncio.sleep(5)
            if time.monotonic() - self.last_activity >= self.b.session_idle_s and self._unremembered():
                self.spawn(self.srv.remember_job(self, "idle"))
                self.last_activity = time.monotonic()

    def _unremembered(self) -> bool:
        return any(m.get("role") == "user" for m in self.messages[self.remembered_upto:])

    async def end(self, reason: str):
        queued = bool(self.srv.memory) and self._unremembered()
        if queued:
            self.srv.background(self.srv.remember_job(self, reason))
        await self.send("session.ended", remember="queued" if queued else "off")

    async def close(self):
        self.closed = True
        for r in (self.spec, self.current):
            if r and r.task and not r.task.done():
                r.task.cancel()
        for t in list(self.tasks):
            t.cancel()
        if self.stt:
            await self.stt.close()
