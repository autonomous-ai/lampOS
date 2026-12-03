# Ask the fast model

## Background

Think fast asks the lamp’s chat model for one text answer; it does not run tools or speak it.
It uses the lamp’s character plus your system instructions; use `persona=False` for a plain model request.

## Before you start

Finish [Services](03-services.md). Ask the organizer to confirm the fast model is ready.
A listed service or installed laptop library does not establish a working lamp-side endpoint.
Keep slow network/model calls out of per-sample topic loops.

## Ask for one word

Save as `08-think-fast.py`; run `.venv/bin/python 08-think-fast.py`.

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

`Hello` is requested, not guaranteed: a real model may differ, and `lm sim` always
answers `Time for a short walk.` `ServiceError` can mean an unavailable socket/provider; `Timeout` means the
host deadline expired. This program sends no speech.

[Recorded runs](VERIFICATION.md) include RC2 without the endpoint and one RC3 answer in
1.18 seconds. Neither that observation nor the roughly one-second design target is a latency guarantee.

Next → [Follow a slow task](09-think-slow.md)
