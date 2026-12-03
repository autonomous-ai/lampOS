# Think fast

## Background

`lamp.think_fast` asks the lamp's chat model for one quick answer, in the lamp's character.
You get text back: nothing is spoken, and no tools are used.

## Before you start

Finish [Services](03-services.md). `lm doctor` says whether think fast is on.

## Ask for one word

Save as `08-think-fast.py`; run `python 08-think-fast.py`.

```python
import lamp

with lamp.connect(timeout=5):
    answer = lamp.think_fast(
        "Reply with the single word Hello.",
        system="Answer in plain text. Do not request tools or actions.",
        timeout=10,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("The model returned no text")
    print("Answer:", answer.strip())
```

## Check

```text
Answer: Hello
```

A real model may word it differently; `lm sim` always answers `Time for a short walk.`
Add `persona=False` for a plain model answer, and `say=True` to have the lamp say it too. With think fast off, the call raises `ServiceError`.
An answer takes about a second: keep it out of a loop that handles every message.

Next → [Think slow](09-think-slow.md)
