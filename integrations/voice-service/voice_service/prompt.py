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


def user_message(words: str, facts) -> dict:
    if facts:
        known = "\n".join(f"- {f.text}" for f in facts)
        return {"role": "user", "content": f"(known facts about me:\n{known})\n{words}"}
    return {"role": "user", "content": words}
