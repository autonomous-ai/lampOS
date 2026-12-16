# Claude Code

## Install

On a supported robot, choose Claude Code in the app and tap Install. The
[installer](../../os/crates/update/src/claude_install.rs) needs OpenClaw's
Node installation and `LAMP_CLAUDE_ON_LAMP=tap`. It installs a pinned ARM64
build of `@anthropic-ai/claude-code` and writes `/usr/local/bin/claude`.
Choose Claude Code as the default once it shows as installed.

## Follow a task

For each direct turn, `pai-tasks` starts Claude through the installed wrapper
with `-p --output-format stream-json --verbose`. The [reader](../../os/crates/agent-gateway/src/claude.rs)
follows tool calls and their results. The final `result` gives the answer
for the robot to report. An error result fails the task.

## What it can touch

The wrapper runs Claude inside its own Linux namespaces. A spoken task gets
a fresh folder under `/var/lib/pai-claude/work` that goes away when it ends.
The run folder is writable. Installed skills and the pinned configuration
are read-only. A skill run gets permission to call the launcher. When
creating a skill, Claude can also edit files and use Bash in that environment.
The robot's forwarder handles model requests through the Messages API.

## Check it

Ask Claude Code through the robot to sort “pear, apple, plum” alphabetically.
Expect “apple, pear, plum” and a completed task. If it never starts, check
that the [direct session](../../os/crates/tasks/src/direct.rs) accepts the
installed wrapper. A separate CLI on the search path will not pass that check.

Run the recorded turn test from the repository root without a robot.

```sh
cd os
cargo test --locked -p pai-agent-gateway --lib claude::tests::a_recorded_tool_and_answer_read_as_run_events -- --exact
```

[All agents](../)
