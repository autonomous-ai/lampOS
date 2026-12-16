# Think slow

## Background

Think slow hands a task to the robot's agent, which can use tools.
It takes seconds to minutes. You see its states, then its answer.

```text
  YOUR LAPTOP                YOUR ROBOT
 ┌─────────────┐   TASK    ┌──────────────────────────────────────┐
 │ pai slow "…" │──────────▶│ bridge ──▶ lamp-tasks ──▶ ITS AGENT  │
 │             │◀──────────│                │          OpenClaw   │
 └─────────────┘  STATES,  │                │          or Hermes  │
                  ANSWER   └────────────────┼─────────────────────┘
                                            │ BY VOICE, THROUGH HARNESS
                                            ▼
                         YOUR COMPUTER: Claude Code, Codex, OpenCode
```

`pai slow` always uses the agent on the robot: the one picked in the app.

```sh
pai slow "Check tomorrow's weather."
```

It prints:

```text
queued
starting
working
Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes with the lamp dimmed warm, and go to bed early.
```

The example omits three progress updates that `pai sim` prints after `working`.
Its answer is a fixed example, not a weather forecast. A real robot’s agent writes its own answer.
`--say` has the robot say the answer when it's quiet and someone is there.
Ctrl-C or `--timeout` (600 s) ends your wait, not the task. Don't send it again.

**Which agent is yours?** On a robot, run `pai call tasks/call '{"op":"targets"}' --json`.
The `lamp` target's `engine` is the agent `pai slow` uses.

**No agent yet?** `pai slow` stops at once and says why, for example:

```text
pai: think/slow failed: tasks refused or did not answer: target
```

`target`: the robot has no agent yet. `no_harness`: Harness isn't installed. `unavailable`:
lamp-tasks didn't answer. Nothing started. Check the robot's agents in the app, then try again.

Next → [Explore in Mirror](08-mirror.md)
