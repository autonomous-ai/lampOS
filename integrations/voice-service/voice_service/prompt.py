"""The prompt, built for the prefix cache: everything above the turns is byte-identical for the whole session;
each turn only appends. The server's rules below are this service's own wording (the client sends the lamp's base
prompt); the memory agent loop has its own prompt in memory_loop.py."""
import json
import re

SERVER_RULES = (
    "Your reply is spoken aloud: short, plain spoken words, no lists, no markdown, no emoji. {numbers} "
    "Device tools run on the device: you get {ack} right away and are told only if one fails; speak as if it is "
    "done. Use memory_search only when the known facts in the message do not cover what the person asks; use "
    "remember when the person asks you to remember something; use web_search for current facts you do not know. "
    "Never say a year unless asked; for today's date and weekday use only the date given with the turn; a date in a fact or note is another day (it says how far from today), never today's. The "
    "date and time given with a turn are the current time: when asked the time, day or date, answer from them "
    "directly, with no tool call; a time question gets the time in the very words given, nothing worked out and nothing added. Otherwise do not bring up the hour unless it matters (a reminder, a timer), "
    "and never correct the time of day in a greeting. When "
    "the person says not yet or ask me first, do not act: ask, and wait for their yes. If the person gives you a new name, take it kindly and use it; never argue. "
    "If they say they are your owner, agree warmly in a few words (for example: yes, you are, and I'm here for "
    "you), without calling them your owner. Never invent tool results. When you answer from the known facts, say only what a fact states; if the facts "
    "are about the topic but do not give the exact detail asked (a date, number, name or place), search memory once "
    "more, and if it is still missing say you do not remember that detail. {rule}."
)

SERVER_TOOLS = [
    {"type": "function", "function": {
        "name": "memory_search",
        "description": "Search what you remember about the person: names, preferences, plans, past events.",
        "parameters": {"type": "object", "properties": {"query": {"type": "string", "description": "a few words"}},
                       "required": ["query"]}}},
    {"type": "function", "function": {
        "name": "remember",
        "description": "Store facts about the person for later conversations, each one short and self-contained.",
        "parameters": {"type": "object", "properties": {"facts": {"type": "array", "items": {"type": "string"}}},
                       "required": ["facts"]}}},
    {"type": "function", "function": {
        "name": "web_search",
        "description": "Search the web for current information (news, weather, opening hours).",
        "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}}},
]

REMEMBER_NOTE = (
    "The conversation has ended. Call `remember` with new facts about the person worth keeping for later "
    "conversations (preferences, plans, people, corrections); call it with an empty list if nothing is new. "
    "Write the facts in {language}. Do not repeat these known facts: {known}"
)

LANG_NAMES = {"en": "English", "vi": "Vietnamese", "ja": "Japanese", "zh": "Chinese", "ko": "Korean", "fr": "French"}


def system_message(base_prompt: str, lang, ack: dict) -> dict:
    rules = SERVER_RULES.format(numbers=lang.numbers_rule, ack=json.dumps(ack), rule=lang.rule)
    return {"role": "system", "content": base_prompt.rstrip() + "\n\n" + rules}


# Greetings, thanks, acks and goodbyes: a line made only of these words gets no pre-searched facts.
SMALL_TALK = {
    "en": set("hi hello hey hiya lamp good morning afternoon evening night how are you doing thanks thank ok okay "
              "bye goodbye see later whats what's up yeah yes yep no nope sure cool great nice alright all right "
              "cheers hmm mm u uh um ah oh".split()),
    "vi": set("chào xin em anh chị bạn cảm ơn nhiều ừ ờ vâng dạ ok oke tạm biệt bye nhé nha à hi hello "
              "khỏe không".split()),
}


def is_small_talk(words: str, lang: str) -> bool:
    toks = "".join(c if c.isalnum() or c in " '" else " " for c in words.lower()).split()
    vocab = SMALL_TALK.get(lang, set()) | SMALL_TALK["en"]
    return 0 < len(toks) <= 4 and all(t in vocab for t in toks)


# Short and social turns get no prose note in the turn (a note there was read back as the answer, "Short and
# plain."): a structured system message after the turn, for this turn only (turn_note).
SOCIAL_TURN = ("turn_kind: social; reply_length: short; use_memory: false; use_short_term_list: false; "
               "mention_time: only_if_asked; remark_on_late_or_early_hour: never; continue_topic: only_if_you_just_spoke")

# The person naming the lamp ("now you are Rachel", "I'll call you Bob") or calling themselves its owner: a social
# line, answered without memory (a stored person with that name would pull the answer away from them).
_RENAME = re.compile(
    r"\b(now you(?:'re| are)|you(?:'re| are) now|i(?:'ll| will) call you|can i call you|let me call you|"
    r"your (?:new )?name is|be called|call yourself)\b"
    r"|\b(gọi (?:em|bạn|mày|cậu) là|tên (?:của )?(?:em|bạn|mày|cậu) (?:bây giờ )?là|(?:em|bạn|mày|cậu) tên là"
    r"|giờ (?:em|bạn|mày) là)",
    re.IGNORECASE)
_OWNER = re.compile(r"\bi(?:'m| am) your (owner|master|boss)\b|\b(tôi|anh|chị|mình) là chủ (?:của )?(em|bạn|mày)",
                    re.IGNORECASE)


def social_note(words: str) -> bool:
    """A line about the lamp's own name or who owns it (the system rules answer it; memory is skipped)."""
    return bool(_RENAME.search(words or "") or _OWNER.search(words or ""))


def turn_note(words: str, small_talk: bool, today: str = "") -> dict | None:
    """The system message that follows a short or social turn (not kept in the history), with today's date: without
    it a greeting guessed the weekday ("Today is Sunday" on a Monday)."""
    if small_talk or social_note(words):
        day = f"; now: {today}" if today else ""
        return {"role": "system", "content": SOCIAL_TURN + day}
    return None


def user_message(words: str, facts, small_talk: bool = False, today: str = "") -> dict:
    """The turn as the model sees it: the facts, the words, then today's date and time at the END of the turn."""
    if small_talk or social_note(words):
        return {"role": "user", "content": words}      # the words only: see turn_note
    day = f"\n({today}.)" if today else ""
    if facts:
        known = "\n".join(f"- {f.text}" for f in facts)
        return {"role": "user", "content": f"(known facts about me:\n{known})\n{words}{day}"}
    return {"role": "user", "content": f"{words}{day}"}
