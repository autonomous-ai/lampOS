# Think slow

## Background

`lamp.think_slow` hands a task to the lamp's agent, OpenClaw or Hermes, which can use tools.
It works for seconds to minutes, then answers; `on_step` gets its steps, where the lamp sends them.

## Before you start

Finish [Think fast](08-think-fast.md). The lamp needs an agent, picked in the app;
[Think slow](cli/07-think-slow.md) in Part 1 says which one yours has.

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

Those steps are `lm sim`'s: it prints three, then `Final: Sunny tomorrow, 24 C.` A lamp as shipped
sends no steps, so there you see only `Final:` and the answer. Add `say=True` to have the lamp
say it, at a quiet moment with someone there; a lamp from before the 3 Dec evening build says
it anyway, and the library warns first (`lamp.LampWarning`), before the task starts.

Ctrl-C or the timeout ends your wait, not the task: don't send it again.

Next → [Part 4: Build full programs](../README.md#part-4-build-full-programs)
