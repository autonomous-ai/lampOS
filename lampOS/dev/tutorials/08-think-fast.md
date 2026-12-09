# Think fast

## Background

`lamp.think_fast` asks the lamp's chat model for one quick answer, in the lamp's character.
It returns text. With `say=True`, the lamp says it too.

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

On `lm sim` it prints `Answer: This is a stand-in answer: no model runs on the simulated lamp.`
Add `persona=False` for a plain model answer.
`lm sim` answers at once. A lamp needs time for the model. Ask for light first with
`lamp.light("purple", 3, seconds=5, wait=False)`. Don't call think fast for every message.

Next → [Think slow](09-think-slow.md)
