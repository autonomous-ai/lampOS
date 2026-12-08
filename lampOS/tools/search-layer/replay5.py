"""5 current-facts questions through a layer instance, voice-like request shape.

    python replay5.py URL
"""

import asyncio
import json
import sys

import voicecheck

QUESTIONS = [
    "what's the weather in Hanoi right now?",
    "what's the US dollar to Vietnamese dong exchange rate today?",
    "what's the price of bitcoin right now?",
    "what time is sunset in Ho Chi Minh City today?",
    "thời tiết ở Sài Gòn hôm nay thế nào?",
]


async def main(url: str) -> None:
    for q in QUESTIONS:
        r = await voicecheck.run(url, q)
        print(json.dumps({"q": q, "text": r["text"], "ms": r["ms"], "citations": r["citations"]}, ensure_ascii=False))


asyncio.run(main(sys.argv[1]))
