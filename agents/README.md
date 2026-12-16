# Agents

The robot's quick mind keeps talking with you while an agent handles a
longer task. The [task engine](../os/crates/tasks/src/engine.rs) tracks the
work so the robot can [report back](../os/crates/voice/src/task_news.rs)
with a question, an answer or a failure.

## Agents that run on the robot

The [local model forwarder](../os/crates/cloud/src/hermes_llm.rs) keeps
the provider key. Each agent uses a local token without a separate provider login.

| Agent | Installation | Sign-in |
| --- | --- | --- |
| [Claude Code](../os/crates/update/src/claude_install.rs) | Tap Install in the app | Claude Code uses the launcher’s token for the Messages API. |
| [Codex](../os/crates/update/src/codex_install.rs) | Tap Install in the app | Codex reads the token from its environment for the Responses API. |
| [OpenClaw](../os/crates/update/src/openclaw_install.rs) | Automatic with Harness enabled | The [gateway](../os/crates/tasks/src/openclaw_config.rs) reads the token from its environment. |
| [Hermes](../os/crates/update/src/hermes_install.rs) | Automatic with Harness enabled | The [chat provider](../os/crates/tasks/src/hermes_config.rs) reads the token from its environment. |

## Bring your own agent

Implement [`AgentSession`](../os/crates/agent-gateway/src/lib.rs) and
connect it to [`pai-tasks`](../os/crates/tasks/src/direct.rs). Check
readiness, return a run ID on acceptance, report progress and the outcome,
and support cancellation and reset. If a wait times out, follow the same
run to avoid starting the task twice.

- **One command per task.** Reuse the [process session](../os/crates/agent-gateway/src/process.rs).
  See how [Claude Code](../os/crates/agent-gateway/src/claude.rs) and
  [Codex](../os/crates/agent-gateway/src/codex.rs) parse events and test
  success and failure with [recorded output](../os/crates/agent-gateway/tests/fixtures/).
- **A server of its own.** Follow [OpenClaw](../os/crates/agent-gateway/src/openclaw.rs)
  for WebSocket or [Hermes](../os/crates/agent-gateway/src/hermes.rs) for HTTP.
  Test [reconnection](../os/crates/agent-gateway/src/openclaw/tests.rs)
  and [cancellation](../os/crates/agent-gateway/src/hermes/tests.rs).

Add the installer to [`os/crates/update/src`](../os/crates/update/src/).
Define sign-in and restrict access to the files and tools the agent needs.
Ship the adapter and installer in the signed robot build.
