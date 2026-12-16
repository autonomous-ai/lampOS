# Think slow

## Background

`pai.think_slow` gives the robot's agent (OpenClaw or Hermes, with tools) a task.
Seconds to minutes; `on_step` gets its steps.

## Before you start

Finish [Think fast](08-think-fast.md). A real robot needs an agent, picked in the app.

## Follow the answer

Save as `09-think-slow.py`; run `python 09-think-slow.py`.

```python
import pai


def progress(step):
    print("Step:", step.get("about") or step.get("kind", "unknown"))


with pai.connect(timeout=5):
    answer = pai.think_slow(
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

Progress depends on the agent. Some send only `Final:`. With `pai sim`, expect three progress steps and a fixed sample plan.
Add `say=True` to have the robot say it, at a quiet moment with someone there.
Ctrl-C or the timeout ends your wait, not the agent's task.

Next → [Part 3: Build full programs](../../README.md#part-3-build-full-programs)
