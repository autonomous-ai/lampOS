# Agents

Ask a robot to compare two train routes. Its quick mind can ask when you
want to travel and keep talking with you. An agent does the longer work
in the background. The [task engine](../os/crates/tasks/src/engine.rs)
follows the work so the robot can [report back](../os/crates/voice/src/task_news.rs)
with a question, an answer or a failure.

## Agents that run on the robot

These agents use the robot's [local model forwarder](../os/crates/cloud/src/hermes_llm.rs).
It keeps the upstream key and gives each agent a local token. You don't
need a separate model-provider login for these installs. Linking a computer
uses [Harness sign-in](../os/crates/tasks/src/sign_in.rs) separately.

| Agent | How it gets onto the robot | How it signs in |
| --- | --- | --- |
| [Claude Code](../os/crates/update/src/claude_install.rs) | Tap Install in the app. | The launcher passes the token to Claude Code for the Messages API. |
| [Codex](../os/crates/update/src/codex_install.rs) | Tap Install in the app. | Codex reads the token from its environment for the Responses API. |
| OpenClaw | The [updater](../os/crates/update/src/openclaw_install.rs) installs it when Harness is enabled. | The [gateway](../os/crates/tasks/src/openclaw_config.rs) reads the token from its environment for chat requests. |
| Hermes | The [updater](../os/crates/update/src/hermes_install.rs) installs it when Harness is enabled. | The [Hermes provider](../os/crates/tasks/src/hermes_config.rs) uses the token for chat requests. |

## Bring your own agent

An agent ships in the signed robot build. Implement [`AgentSession`](../os/crates/agent-gateway/src/lib.rs)
and connect it to [`pai-tasks`](../os/crates/tasks/src/direct.rs). Check
readiness before accepting work. Return a run ID when the agent accepts a
task, follow its progress, and report how it ended. A wait can time out
while the agent is still working. Keep track of that run so a retry
doesn't start the task twice. Support stopping a run and starting a fresh
conversation.

- **One command per task.** Reuse the [process session](../os/crates/agent-gateway/src/process.rs).
  Follow [Codex](../os/crates/agent-gateway/src/codex.rs) or
  [Claude Code](../os/crates/agent-gateway/src/claude.rs) to turn the
  program's output into progress and a final result. Test the reader with
  [recorded output](../os/crates/agent-gateway/tests/fixtures/) from both
  a successful turn and a failed one.
- **An agent with its own server.** Follow [OpenClaw](../os/crates/agent-gateway/src/openclaw.rs)
  for a WebSocket connection or [Hermes](../os/crates/agent-gateway/src/hermes.rs)
  for an HTTP API. Test [reconnection](../os/crates/agent-gateway/src/openclaw/tests.rs)
  and [cancellation](../os/crates/agent-gateway/src/hermes/tests.rs).

Put the installer in [`os/crates/update/src`](../os/crates/update/src/).
Use the [app installer](../os/crates/update/src/tap_install.rs) for a command
or the [gateway keeper](../os/crates/update/src/gateway_keeper.rs) to manage
a server. Define how the agent signs in and which files and tools it can use.
