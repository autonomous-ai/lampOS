# Follow a slow task

## Goal

Follow progress and wait for the agent’s final text.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

A slow task is like an action: admission, progress, then completion. `think_slow` owns task correlation. An accepted task ID alone is not an answer.

## Before you start

Read [Think fast](08-think-fast.md) to understand the difference between a short model answer and an agent task; a successful fast-model call is not required here. The lamp must have its slow-task agent available. `on_step` receives the agent’s progress lines when it reports them, and a quick answer may have none; the optional `on_state` callback reports lifecycle states such as queued and working, while the returned answer marks completion. An actual task may use tools and leave a task record.

## Tasks

### 1. Prepare

Check that `think/slow` is listed in Mirror and that the organizer has made its agent available. The local fake-bridge check in the [tutorial map](README.md) is optional; it does not establish real-agent readiness. On the lamp, check for a final answer; do not require a progress line from a task that finishes without reporting one.

### 2. Run the program

Save this as `09-think-slow.py` in your working folder, then run `.venv/bin/python 09-think-slow.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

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

The 90-second timeout allows for variable agent latency: Sixth reported a 35-second task that exceeded the old 30-second limit, followed by a 10.8-second success (#9495).

### 3. Check the result

Illustrative output when the agent reports progress (angle brackets stand for text that varies):

```text
Step: <agent progress text>
Step: <agent progress text>
Final: <final answer>
```

The lines above illustrate the format, not a recorded response or a required number of steps. The callback prints the agent’s reported progress text, falling back to its event kind when no text is supplied. The Python fake-agent fixture checks that fallback and a fixed desk-break answer; a separate check supplies progress text. Real steps and wording vary, and a quick answer may print only the final line. The current Python helper follows `think/slow/events`, matching both task ID and store; the fake verifies that contract. A production walkthrough needs the matching bridge and a real agent. State updates and final completion do not prove that agent progress lines were emitted. Timeout/Ctrl-C/closing the client does not cancel a remote task. Do not automatically resubmit it; check the existing task’s state before starting another. The program does not request speech, but until [#9461](https://github.com/autonomous-ai/lampOS/pull/9461) lands, the lamp may speak the agent’s answer as task news.

## Summary

You distinguished progress from final completion and kept long work separate from a reflex.

## Next steps

Return to the [tutorial map](README.md). You can combine these first-release calls in a standalone laptop program. Deployment onto the lamp and the generated reference are in the first release. Only the skills framework and simulator are **COMING LATER**. None is required to use think fast or think slow.
