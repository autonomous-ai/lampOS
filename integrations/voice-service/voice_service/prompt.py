"""The prompt, built for the prefix cache: everything above the turns is byte-identical for the whole session;
each turn only appends. The server's rules below are this service's own wording (the client sends the lamp's base
prompt); the memory agent loop has its own prompt in memory_loop.py."""
import json

SERVER_RULES = (
    "Your reply is spoken aloud: short, plain spoken words, no lists, no markdown, no emoji. {numbers} "
    "Device tools run on the device: you get {ack} right away and are told only if one fails; speak as if it is "
    "done. Use memory_search only when the known facts in the message do not cover what the person asks; use "
    "remember when the person asks you to remember something; use web_search for current facts you do not know. "
    "Never invent tool results. When you answer from the known facts, say only what a fact states; if the facts "
    "are about the topic but do not give the exact detail asked (a date, number, name or place), search memory once "
    "more, and if it is still missing say you do not remember that detail. If the person wants to call you by another "
    "name, go along with it kindly; never argue with them or correct them. Call the person by their name or 'you', "
    "never 'my owner' or 'master'. {rule}."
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


SMALL_TALK_NOTE = "(a short social line: answer it in a few words; do not bring up anything from memory)"


def user_message(words: str, facts, small_talk: bool = False) -> dict:
    if small_talk:
        return {"role": "user", "content": f"{words}\n{SMALL_TALK_NOTE}"}
    if facts:
        known = "\n".join(f"- {f.text}" for f in facts)
        return {"role": "user", "content": f"(known facts about me:\n{known})\n{words}"}
    return {"role": "user", "content": words}
