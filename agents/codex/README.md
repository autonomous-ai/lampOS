# Codex

## Install

On a supported robot, tap Install for Codex in the app. With OpenClaw's Node
installation and `LAMP_CODEX_ON_LAMP=tap`, the [installer](../../os/crates/update/src/codex_install.rs)
puts the pinned `@openai/codex` package and its Linux ARM64 binary under
`/var/lib/pai-codex`. Select Codex as the default when the app shows it is installed.

## Follow a task

For each direct turn, `pai-tasks` runs `codex exec --json --skip-git-repo-check`
through `/usr/local/bin/codex`. The [reader](../../os/crates/agent-gateway/src/codex.rs)
tracks tool activity and keeps the last agent message. On `turn.completed`
that message becomes the answer the robot reports. A failed turn stays failed.

## What it can touch

The [wrapper](../../os/crates/update/src/tap_install.rs) starts Codex inside
its own Linux namespaces. Spoken turns use fresh folders under
`/var/lib/pai-codex/work`, removed at the end. Only the assigned work
folder is writable in the shared tree. Installed skills and the pinned
configuration are read-only. Codex sends model requests through the robot's
forwarder using the Responses API.

When running or creating a skill, Codex relies on the robot's isolation
instead of its own approval prompts and sandbox. Keep the installed wrapper
in place when testing these turns.

## Check it

Ask the robot to have Codex count the minutes in two hours and fifteen
minutes. Expect one answer, 135 minutes. Check that the turn's work folder
is gone afterwards. If the installed wrapper has been replaced, the direct
session refuses the run.

Run the recorded turn test from the repository root without a robot.

```sh
cd os
cargo test --locked -p pai-agent-gateway --lib codex::tests::a_recorded_tool_and_answer_read_as_run_events -- --exact
```

[All agents](../)
