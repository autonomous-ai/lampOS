"""What the session's language sets on the server from the lamp's own tables:
lampOS/crates/voice/src/language.rs (codes, voices, SPEECH_MODEL), lampOS/crates/msgs/src/persona.rs (language_rule)
and msgs/src/chosen_voice.rs (voice ids)."""
import re
from dataclasses import dataclass, field

V4 = "eleven_v4_turbo"
FLASH = "eleven_flash_v2_5"  # language.rs SPEECH_MODEL

RACHEL = "21m00Tcm4TlvDq8ikWAM"


@dataclass(frozen=True)
class Language:
    code: str
    rule: str                     # persona.rs language_rule
    voice_id: str
    tts_model: str
    max_silence_ms: int           # end of turn when Smart Turn stays unsure
    # A final text ending in one of these is not a finished turn (vi only; best-practice.md section 3).
    trailing_words: tuple = ()
    # Barge-in: these alone do not cut a reply; best-practice.md section 4.
    continuers: tuple = ()
    empty_answer_line: str = ""   # spoken when the model returns nothing (never silence)
    tool_failed_line: str = ""    # fallback when the failure note gets no answer
    numbers_rule: str = ""


LANGS = {
    "en": Language("en", "Always speak English and never write Chinese, Japanese or Korean characters", RACHEL, V4, 1000,
                   continuers=("mm-hm", "mhm", "uh-huh", "mm", "hmm", "yeah", "yep", "okay", "ok", "right"),
                   empty_answer_line="Sorry, I lost my words there. Could you say that again?",
                   tool_failed_line="Sorry, that didn't work on the lamp.",
                   numbers_rule="Write numbers in words."),
    "vi": Language("vi", "Always speak Vietnamese and never write Chinese, Japanese or Korean characters", "a3AkyqGG4v8Pg7SWQ0Y3", FLASH, 500,
                   trailing_words=("mà", "thì", "là", "nhưng"),
                   continuers=("ừ", "ừm", "dạ", "vâng", "ờ", "à"),
                   empty_answer_line="Xin lỗi, mình chưa nghe rõ. Bạn nói lại giúp mình nhé?",
                   tool_failed_line="Xin lỗi, việc đó chưa làm được trên đèn.",
                   numbers_rule="Viết số bằng chữ tiếng Việt; số lẻ đọc với 'phẩy' (1,5 triệu: một phẩy năm triệu); "
                                "năm đọc đủ (2026: hai nghìn không trăm hai mươi sáu)."),
    "ja": Language("ja", "Always speak Japanese", "WQz3clzUdMqvBf0jswZQ", FLASH, 1000,
                   empty_answer_line="すみません、もう一度言っていただけますか。",
                   tool_failed_line="すみません、ランプでうまくできませんでした。",
                   numbers_rule="数字は言葉で書いてください。"),
    "zh": Language("zh", "Always speak Mandarin Chinese, in simplified characters", "bhJUNIXWQQ94l8eI2VUf", FLASH, 1000,
                   empty_answer_line="抱歉，我没听清，你能再说一遍吗？",
                   tool_failed_line="抱歉，台灯上没有做成。",
                   numbers_rule="数字请用汉字写出。"),
    "ko": Language("ko", "Always speak Korean", "5I7B1di44aCL15NkP0jn", V4, 1000,
                   empty_answer_line="죄송해요, 다시 한 번 말씀해 주시겠어요?",
                   tool_failed_line="죄송해요, 램프에서 그게 안 됐어요.",
                   numbers_rule="숫자는 한글로 쓰세요."),
    "fr": Language("fr", "Always speak French", RACHEL, FLASH, 1000,
                   empty_answer_line="Pardon, je n'ai pas bien compris. Tu peux répéter ?",
                   tool_failed_line="Désolée, ça n'a pas marché sur la lampe.",
                   numbers_rule="Écris les nombres en lettres."),
}


def get(code) -> Language | None:
    """A missing or empty code is English; an unknown one is None (refused with bad_language)."""
    code = (code or "en").strip() or "en"
    return LANGS.get(code)


# lampOS/crates/voice/src/unfinished_words.rs UNFINISHED_WORDS (English and Vietnamese, joining words + fillers).
UNFINISHED_WORDS = ("about", "the", "a", "and", "to", "so", "like", "but", "or", "of", "for", "with", "my",
                    "um", "uh", "và", "của", "là", "thì", "mà", "để")

# The spoken stops, as the lamp's STT key terms name them.
STOP_PHRASES = ("stop", "wait", "hold on", "hang on", "enough", "pause")

# Words that never make a cut-in on their own (backchannels while the lamp speaks).
BACKCHANNELS = {
    "en": {"yeah", "yes", "uh-huh", "uh", "huh", "mm", "mhm", "mm-hm", "okay", "ok", "right", "sure", "oh", "ah",
           "hmm", "wow"},
    "vi": {"ừ", "ừm", "vâng", "dạ", "à", "ờ", "ok"},
}


def cut_in_words(code: str, text: str) -> int:
    """Interim words that count toward a cut-in: all but backchannels."""
    bc = BACKCHANNELS.get(code, set()) | BACKCHANNELS["en"]
    words = [w.strip(".,!?;:…").lower() for w in text.split()]
    return sum(1 for w in words if w and w not in bc)


# Extra STT key terms per language, so a lone stop word is transcribed (the lamp sends Stop/Wait/... in every
# language; these are the Vietnamese ones).
STOP_KEY_TERMS = {"vi": ("khoan", "thôi", "dừng", "đợi")}

# Stop words that end a reply at once when said over it (the lamp's key terms, and their Vietnamese).
CUT_IN_STOPS = STOP_PHRASES + ("khoan", "thôi", "dừng", "đợi", "đợi đã")


def has_stop_word(text: str, vi_stops: bool = True) -> bool:
    line = " ".join(w.strip(".,!?;:…").lower() for w in text.split())
    return any(re.search(rf"(?<!\w){re.escape(p)}(?!\w)", line) for p in (CUT_IN_STOPS if vi_stops else STOP_PHRASES))
STOP_LINE = "Okay, I'll stop there."
# Said only when tools ran and the model still gave no words (never silence after tools).
# A short reply whose only words were dropped (a remark on the hour nobody asked about): still answered.
HERE_LINE = {"en": "Mm-hm, I'm here.", "vi": "Ừ, mình đây."}
NO_ANSWER_LINE = {"en": "Sorry, I couldn't find that.", "vi": "Xin lỗi, mình không tìm thấy điều đó."}
# A timer or reminder claimed on a turn whose client sent no tool for it: said instead of the claim.
NO_TOOL_LINE = {"en": "I can't set reminders or timers here.", "vi": "Ở đây mình chưa đặt được lời nhắc hay hẹn giờ."}


def ends_unfinished(lang: Language, text: str) -> bool:
    """unfinished_words.rs trailing(): the last word, punctuation aside; "?" or "!" after it means it was an end."""
    import unicodedata
    words = text.split()
    if not words or words[-1].endswith(("?", "!")):
        return False
    w = unicodedata.normalize("NFC", words[-1]).strip(".,;:…\"'()-—").lower()
    return w in UNFINISHED_WORDS


def is_stop(text: str, max_words: int) -> bool:
    words = [w.strip(".,!?;:…").lower() for w in text.split()]
    words = [w for w in words if w]
    if not words or len(words) > max_words:
        return False
    line = " ".join(words)
    return any(re.search(rf"\b{re.escape(p)}\b", line) for p in STOP_PHRASES)


def only_continuers(lang: Language, text: str) -> bool:
    words = [w.strip(".,!?;:…").lower() for w in text.split()]
    words = [w for w in words if w]
    return bool(words) and all(w in lang.continuers for w in words)
