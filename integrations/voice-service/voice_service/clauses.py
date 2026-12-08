"""Clause splitter, as the lamp cuts (lampOS/crates/voice/src/second_provider/net/sentences.rs): only at
punctuation followed by whitespace. The first clause at the first . ! ? … : ; or , once it has >= 4 words
(CLAUSE_WORDS: the least a first clause is said on its own with, not a cut point); later pieces at sentence ends
(. ! ? …). A "." after an abbreviation (Dr., Mr.) does not end a sentence; "3.5" is not cut (no whitespace)."""
import re

_FIRST = re.compile(r"[.!?…:;,，。！？、；：](?=\s)")
_GLUED_END = re.compile(r"(?<=[a-zà-ỹđ]{2})([.!?])(?=[A-ZÀ-ỸĐ][a-zà-ỹđ])")
_SENT_END = re.compile(r"[.!?…。！？](?=\s)")
ABBREVIATIONS = ("mr", "mrs", "ms", "dr", "st", "jr", "sr", "vs", "etc", "prof")


def _abbrev(text: str, at: int) -> bool:
    if text[at] != ".":
        return False
    m = re.search(r"(\w+)$", text[:at])
    return bool(m) and m.group(1).lower() in ABBREVIATIONS


class ClauseSplitter:
    def __init__(self, first_words: int = 4):
        self.buf = ""
        self.first = True
        self.first_words = first_words

    def push(self, text: str) -> list[str]:
        # A sentence end glued to the next one ("I'll look that up for you.According to CafeF") gets its space, so
        # it is cut and joined as two sentences; "3.5", "e.g." and "cafef.vn" are untouched (a capital follows a
        # word of 2+ small letters).
        self.buf = _GLUED_END.sub(r"\1 ", self.buf + text)
        out = []
        while True:
            cut = self._cut()
            if cut is None:
                return out
            clause, self.buf = self.buf[:cut].strip(), self.buf[cut:]
            if clause:
                out.append(clause)
                self.first = False

    def flush(self) -> list[str]:
        clause, self.buf = self.buf.strip(), ""
        return [clause] if clause else []

    def _cut(self):
        pat = _FIRST if self.first else _SENT_END
        for m in pat.finditer(self.buf):
            if _abbrev(self.buf, m.start()):
                continue
            if self.first and len(self.buf[:m.end()].split()) < self.first_words:
                continue
            return m.end()
        return None


TAG = re.compile(r"\[[^\]]{0,40}\]")
V4_TAGS = ("[laughs]", "[sighs]", "[whispers]", "[excited]")


def speech_text(clause: str, v4: bool, tag_used: list) -> str:
    """What TTS gets: on eleven_v4_turbo at most one of V4_TAGS per reply (tag_used is the reply's flag), every
    other [...] dropped; on other models every tag dropped."""
    def keep(m):
        t = m.group(0).lower()
        if v4 and t in V4_TAGS and not tag_used:
            tag_used.append(t)
            return t
        return ""
    return re.sub(r"\s{2,}", " ", TAG.sub(keep, clause)).strip()


def caption(clause: str) -> str:
    return re.sub(r"\s{2,}", " ", TAG.sub("", clause)).strip()
