# Follow a slow task

## Goal

Follow progress and wait for the agent’s final text.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

A slow task is like an action: admission, progress, then completion. `think_slow` owns task correlation. An accepted task ID alone is not an answer.

## Before you start

Finish [Think fast](08-think-fast.md). **For now, verify this lesson with the automated tests below.** A real task can return an answer, but progress messages are not yet verified on every lamp; seeing the service listed does not prove this complete lesson works. An actual task may use tools and leave a task record.

## Tasks

### 1. Prepare

Use the fake verification command from the [tutorial map](README.md) for now. Run the automated test first. A live walkthrough still needs both progress messages and a final answer.

### 2. Run the program

Save this as `09-think-slow.py` in your working folder, then run `.venv/bin/python 09-think-slow.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import lamp


def progress(step):
    print("Step:", step.get("kind", "unknown"))


with lamp.connect(timeout=5):
    answer = lamp.think_slow(
        "Reply with one sentence about a short desk break. Do not use tools, change files or contact anyone.",
        on_step=progress,
        timeout=30,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("No final answer; do not treat admission as completion")
    print("Final:", answer.strip())
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Step: call
Step: reply
Final: Take a short stretch break.
```

The output above comes from the Python fake-agent fixture with a fixed desk-break answer; it is not a recorded real-agent response. Real steps and wording vary. The current Python helper follows `think/slow/events`, matching both task ID and store; the fake verifies that contract. A production walkthrough still needs the matching bridge and a real agent. Timeout/Ctrl-C/closing the client does not cancel a remote task. Do not automatically resubmit it; check the existing task’s state before starting another. This tutorial deliberately does not speak an agent’s answer.

## Summary

You distinguished progress from final completion and kept long work separate from a reflex.

## Next steps

Return to the [tutorial map](README.md). Recording/replay is an optional later exercise: use the bounded recorder in [the starter examples](../examples/README.md), on a separately authorized recording window. Never replay room sensor data onto live sensor or actuator topics.
