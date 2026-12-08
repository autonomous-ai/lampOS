# Think slow

## Background

Think slow hands a task to the lamp's agent, which can use tools.
It takes seconds to minutes. You see its states, then its answer.

```text
  YOUR LAPTOP                YOUR LAMP
 ┌─────────────┐   TASK    ┌──────────────────────────────────────┐
 │ lm slow "…" │──────────▶│ bridge ──▶ lamp-tasks ──▶ ITS AGENT  │
 │             │◀──────────│                │          OpenClaw   │
 └─────────────┘  STATES,  │                │          or Hermes  │
                  ANSWER   └────────────────┼─────────────────────┘
                                            │ BY VOICE, THROUGH HARNESS
                                            ▼
                         YOUR COMPUTER: Claude Code, Codex, OpenCode
```

`lm slow` always uses the agent on the lamp: the one picked in the app.

```sh
lm slow "Check tomorrow's weather."
```

It prints:

```text
queued
starting
working
step 0: Reading the request
step 1: Looking it up
step 2: Writing the answer
Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes with the lamp dimmed warm, and go to bed early.
```

A lamp as shipped sends no steps, only states and the answer.
`--say` has the lamp say the answer when it's quiet and someone is there.
Ctrl-C or `--timeout` (600 s) ends your wait, not the task. Don't send it again.

**Which agent is yours?** On a lamp, run `lm call tasks/call '{"op":"targets"}' --json`.
The `lamp` target's `engine` is the agent `lm slow` uses.

**No agent yet?** `lm slow` stops at once and says why, for example:

```text
lm: think/slow failed: tasks refused or did not answer: target
```

`target`: the lamp has no agent yet. `no_harness`: Harness isn't installed. `unavailable`:
lamp-tasks didn't answer. Nothing started. Check the lamp's agents in the app, then try again.

Next → [Explore in Mirror](08-mirror.md)
