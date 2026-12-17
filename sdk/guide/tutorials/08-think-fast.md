# Think fast

## Background

`pai.think_fast` asks the robot's chat model for one quick answer, in the robot's character.
It returns text. With `say=True`, the robot says it too.

## Before you start

Finish [Ask and Do](03-services.md). `pai doctor` says whether think fast is on.

## Ask for one word

Save as `08-think-fast.py`; run `python 08-think-fast.py`.

```python
import pai

with pai.connect(timeout=5):
    answer = pai.think_fast(
        "Reply with the single word Hello.",
        system="Answer in plain text. Do not request tools or actions.",
        timeout=10,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("The model returned no text")
    print("Answer:", answer.strip())
```

## Check

With `pai sim`, expect `Answer: This is a stand-in answer: no model runs on the simulated robot.`
With a model, expect:

```text
Answer: Hello
```

Add `persona=False` for a plain model answer.
A real robot needs time for the model. Ask for light first with
`pai.light("purple", 3, seconds=5, wait=False)`. Don't call think fast for every message.

Next → [Think slow](09-think-slow.md)
