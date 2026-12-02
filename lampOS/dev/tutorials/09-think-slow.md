<!-- checked: fake -->
# 9. Think slow

**Goal:** Hand a task to the lamp's agent, follow its steps, and get its answer, like a ROS action.

**Time:** 10 minutes

## Background

Thinking slow is the lamp's agent, OpenClaw or Hermes, whichever your lamp runs: it searches,
reads and uses its tools, for seconds to minutes. `lamp.think_slow` hands it the task, calls your
function with each step the agent takes (the lamp's own `tasks/step` topic), and returns the answer
once the task is done (`tasks/status`).

## Prerequisites

[8. Think fast](08-think-fast.md).

## Tasks

### 1 Hand it a task

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> def show(step):
...     print("step", step["n"], step["kind"], step["tool"])
...
>>> answer = lamp.think_slow("Check tomorrow's weather where I am.", on_step=show)
step 1 call web_search
step 2 reply
>>> answer
'Sunny tomorrow, 24 C.'
```

Each step is the agent's own: a `call` of a tool, its `reply`, or an `error`. The steps say what it
does; the answer, in the agent's words, comes once it is done.

### 2 Then say it

```pycon
>>> lamp.call("voice/say", {"text": answer})
{'outcome': 'spoken'}
```

### 3 How long it may take

`lamp.think_slow` waits up to 10 minutes; `timeout=` gives it less. When the time runs out, or on
`Ctrl+C`, it stops waiting and raises `lamp.Timeout`, while the agent goes on with the task on the
lamp. A task that fails or is stopped raises `lamp.ServiceError`, with why.

## Summary

`lamp.think_slow(task, on_step=None, timeout=600)` gives the agent a task and returns its answer,
reporting each step on the way.

## Next steps

Recording topics and playing them back comes later. Meanwhile, the
[examples](../python/examples) put these pieces together.
