# Agents

Ask a robot to compare two train routes. Its quick mind can ask which day you
want to travel and keep talking while an agent does the longer work. When the
agent has a question or a result, the robot tells you.

These are the four agents the robot software can run locally. Which ones you
can choose depends on the build and what is installed.

| Agent | Name in `robot.toml` | How it gets there | How it works |
| --- | --- | --- | --- |
| [Claude Code](claude-code/) | `claude` | Install from the app | One Claude process per turn |
| [Codex](codex/) | `codex` | Install from the app | One Codex process per turn |
| [OpenClaw](openclaw/) | `openclaw` | Installed with Harness enabled | A kept session over WebSocket |
| [Hermes](hermes/) | `hermes` | Installed with Harness enabled | A kept session over the Runs API |

## Choose an agent

Choose the default in the app. If you build a [robot](../robots/), you can
give it a preference in its `robot.toml`.

```toml
[agent]
default = "hermes"
```

Among available agents, [pai-tasks](../os/crates/tasks/src/runtime.rs)
tries the owner's choice first, then the robot's preference, then the build's
order. This setting alone installs nothing. A task sent to a paired computer
uses that computer's own agents.

## Follow a task

The robot asks for confirmation when the task needs it. `pai-tasks` records
the task before sending it and follows the run by ID. The agent can accept
the work before it has an answer. [Voice](../os/crates/voice/src/task_news.rs)
reports what happened, including a failure, when there is a good moment
to speak. The agent pages describe the direct path on the robot.

[Bring your own agent](_template/) to add a different engine.
