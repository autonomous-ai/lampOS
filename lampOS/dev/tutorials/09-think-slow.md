# Think slow

## Background

`lamp.think_slow` gives a task to the lamp's agent, OpenClaw or Hermes, which can use tools.
It answers in seconds to minutes. `on_step` gets each step the agent sends.

## Before you start

Finish [Think fast](08-think-fast.md). The lamp needs an agent, picked in the app.

## Follow the answer

Save as `09-think-slow.py`; run `python 09-think-slow.py`.

```python
import lamp


def progress(step):
    print("Step:", step.get("about") or step.get("kind", "unknown"))


with lamp.connect(timeout=5):
    answer = lamp.think_slow(
        "Reply with one sentence about a short desk break. Do not use tools, change files or contact anyone.",
        on_step=progress,
        timeout=90,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("No final answer; do not treat admission as completion")
    print("Final:", answer.strip())
```

## Check

```text
Step: <agent progress text>
Step: <agent progress text>
Final: <final answer>
```

`lm sim` prints three steps, then `Final: Sunny tomorrow, 24 C.`
A shipped lamp sends no steps: you see only `Final:`.
Add `say=True` to have the lamp say it, at a quiet moment with someone there.
A lamp from before the 3 Dec evening build says it anyway; the library warns first (`lamp.LampWarning`).
Ctrl-C or the timeout ends your wait, not the agent's task.

Next → [Part 4: Build full programs](../README.md#part-4-build-full-programs)
