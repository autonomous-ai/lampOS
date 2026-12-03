# Follow a slow task

## Background

A slow task has admission, optional progress and a final answer.
`think_slow` matches the task and store; an accepted task ID alone is not completion.

## Before you start

Read [Think fast](08-think-fast.md); a successful fast call is not required.
Check `think/slow` in Mirror and ask the organizer to confirm its agent is ready.
A real task may use tools and leave a task record, even though this prompt asks it not to.

`think_slow` hands the task to the lamp's own agent, OpenClaw or Hermes, which runs on the
lamp: the one the owner picked in the app, otherwise Hermes. Claude Code, Codex and OpenCode
on your computer take work through Harness only when the lamp is asked by voice; see
[Think slow](cli/07-think-slow.md).

## Follow the answer

Save as `09-think-slow.py`; run `.venv/bin/python 09-think-slow.py`.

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

The 90-second timeout allows variable agent latency: [#9495](https://github.com/autonomous-ai/lampOS/issues/9495)
reported a 35-second task exceeding the old 30-second limit, then a 10.8-second success.

## Check

Illustrative output; text and number of progress lines vary:

```text
Step: <agent progress text>
Step: <agent progress text>
Final: <final answer>
```

`on_step` receives progress when the agent reports it; a quick task may print only `Final`.
The callback falls back to the event kind when there is no progress text. Optional
`on_state` reports lifecycle states such as queued/working; these do not prove progress text was emitted.
Local fixtures check correlation and fallback, not real-agent readiness.

Timeout, Ctrl-C and closing Python do not cancel a remote task. Check its state before
starting another; never automatically resubmit. The program requests no speech, but
until [#9461](https://github.com/autonomous-ai/lampOS/pull/9461) lands, task news may speak the answer.

Next → [Choose a cookbook program](../examples/README.md)
