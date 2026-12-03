# Think slow

## Background

Think slow hands a task to the lamp's agent, a brain that can use tools. It works for
seconds to minutes: you see its states as it goes, then its answer.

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

**The agents.** A lamp can bring in different brains:

- **On the lamp: OpenClaw or Hermes.** The lamp's own agent runs on the lamp, and lamp-tasks
  hands each task straight to it. `lm slow` always goes here.
- **On your computers, through Harness: Claude Code, Codex, OpenCode or Devin.** Each
  computer on your Harness account is a target in the lamp's `targets.json`, with its
  `engine`. The lamp hands work there when you ask by voice; `lm slow` doesn't.

One agent per lamp: the owner picks it in the app, otherwise it is Hermes (OpenClaw where
Hermes isn't installed). A task can't name another.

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
Sunny tomorrow, 24 C.
note: a lamp from before the 3 Dec evening build also says the answer aloud, --say or not
```

Expected, from `lm sim`: its states, its steps, then its answer. A lamp as shipped sends no
steps: you see its states, then its answer. The agent can use tools. Add `--say` to have
the lamp say the finished answer, at a quiet moment with someone there; a lamp from before the
3 Dec evening build says it anyway, as the last line notes. Ctrl-C or the
timeout (`--timeout`, 600 s) ends your wait, not the task: don't send it again.

**Which agent is yours?** On a lamp, `lm call tasks/call '{"op":"targets"}' --json` lists the
targets: `lamp`'s `engine` is the agent `lm slow` uses, and `engines` all the lamp has; the
others are your computers. `lm sim` has no `tasks/call`.

**No agent yet?** `lm slow` stops at once and says why, for example:

```text
lm: think/slow failed: tasks refused or did not answer: target
```

`target`: the lamp has no agent yet. `no_harness`: Harness isn't installed. `unavailable`:
lamp-tasks didn't answer. Nothing was started; check the lamp's agents in the app, then try again.

Next → [Explore in Mirror](08-mirror.md)
