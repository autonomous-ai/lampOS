# Bring your own agent

Start with a short task you can repeat. Ask your agent to put three words
in order. Can the robot tell when the agent has accepted the task, report
the answer once and stop the work if you interrupt?

Use [Codex](../codex/) as a starting point for a command that exits after
each turn. Use [Hermes](../hermes/) for a server that keeps a conversation.
Adding a folder here documents the agent. The programs below make it run.

## 1. Give it a name

Pick one stable engine ID. Use it in the [task targets](../../os/crates/tasks/src/harness.rs)
(`EngineKind`), the [gateway](../../os/crates/agent-gateway/src/lib.rs)
(`Engine`) and the installer. Decide whether it can also run on a paired
computer. Only advertise it where it can run.

Give the session a slot in [direct.rs](../../os/crates/tasks/src/direct.rs).
Wire it into [startup](../../os/crates/tasks/src/main.rs) and check
[lamp_order](../../os/crates/tasks/src/runtime.rs). If a robot
can name it as its default, add it to [AgentKind](../../os/crates/robot-file/src/lib.rs)
and test the preference with the owner's choice present and absent.

## 2. Take one turn

The [task engine](../../os/crates/tasks/src/engine.rs) owns confirmation,
the saved launch request and the task's final state. Implement
[AgentSession](../../os/crates/agent-gateway/src/lib.rs) for your agent.
For a CLI, reuse the [process session](../../os/crates/agent-gateway/src/process.rs)
and translate the program's output into run events. Handle each kind of turn
you support, whether it comes from speech, a skill's `do.task` or a request
to make a skill. Decline unsupported requests before starting work.

| Call | What the caller needs |
| --- | --- |
| `engine` | The engine ID for this session. |
| `ready` | Answer within the deadline. For a server, authenticate and check that it can take work. For a CLI, check the executable and work folder and enforce the wrapper check before each run. |
| `send` | Take the task ID, message, kind and optional folder in `Turn`. Return a run ID when the agent accepts the work. |
| `progress`, `running`, `known` | Match a task to the right run, even when a reply was lost. Check for existing work before retrying. |
| `wait` | Return the whole answer, failure or cancellation. A wait timeout leaves the run open. |
| `abort`, `reset` | Stop the requested run. Report whether the stop was confirmed. Reset starts a fresh conversation. |

Keep the task ID through the handover so [voice](../../os/crates/voice/src/task_news.rs)
can report a question, failure or answer once. Test a cold start and a lost
reply. A second attempt must never perform the same action twice.
[Computer readiness](../../os/crates/tasks/src/readiness.rs) tracks remote
machines separately from a local session's `ready` check.

## 3. Install it on the robot

- Pin the package and verify its contents. For an app install, follow
  [tap_install](../../os/crates/update/src/tap_install.rs) and register
  the engine in [update](../../os/crates/update/src/engines.rs) and
  [cloud](../../os/crates/cloud/src/update.rs). Test a failed install and
  a retry. Leave an unfamiliar wrapper alone.
- For a local server, describe how it starts, authenticates on loopback
  and stops when the owner switches agents. See the
  [gateway keeper](../../os/crates/update/src/gateway_keeper.rs).
- Give the agent the robot's instructions from `ROBOT.md` and point it to
  `/etc/pai/robot.toml` for parts and limits. Keep the robot file read-only.
  For example, the CLI wrappers provide these instructions as `CLAUDE.md`
  or `AGENTS.md` in the fresh home when both robot files are present.
- List what the agent can read and write. Keep its home and work separate
  from other agents. Use the assigned folder and [skill launcher](../../os/crates/tasks/src/skill_start.rs)
  for a skill. Keep credentials out of examples, logs and fixtures.
  Check what [factory reset](../../os/crates/setup/src/reset.rs) removes.

## 4. Check the handover

Run these existing checks from the repository root. They cover a malformed
launch reply, a person stopping a task and an installer finding
a wrapper it does not own. Add cases for your engine alongside the
[direct session tests](../../os/crates/tasks/src/direct/tests.rs). Include
a server that answers but cannot take work, or a CLI with a missing work
folder. Both should report that the agent is unavailable.

```sh
cd os
cargo test --locked -p pai-tasks --lib engine::tests::malformed_launch_reply_is_uncertain_without_leaking_private_text -- --exact
cargo test --locked -p pai-tasks --lib direct::tests::a_person_stops_a_running_codex_or_claude_task -- --exact
cargo test --locked -p pai-update --lib tap_install::tests::a_tap_never_writes_over_a_foreign_wrapper -- --exact
```

On a test robot, install the agent and choose it in the app. Try the
three-word task, cancel a longer one and ask again. Check that you hear
one answer to the new task and no late answer from the cancelled one.
Switch to another agent and back. Confirm that each keeps its own files.

Add `agents/<name>/README.md` with install steps, the task path, access
limits and a repeatable check. Link it from [the agent table](../).
