# OpenClaw

## Install

On builds with Harness enabled, the [updater](../../os/crates/update/src/openclaw_install.rs)
installs OpenClaw and its pinned Node runtime. It also installs
`pai-openclaw-gateway.service`. Select OpenClaw in the app. On builds that
run one gateway at a time, the [keeper](../../os/crates/update/src/gateway_keeper.rs)
stops the other gateway before starting this one.

## Follow a task

The [OpenClaw session](../../os/crates/agent-gateway/src/openclaw.rs)
connects to the local gateway at `ws://127.0.0.1:18789` and authenticates.
Once the gateway is ready, `pai-tasks` sends the turn into the kept session.
The gateway sends progress and the final answer back over that connection.
If the connection drops, the session checks the run against chat history
when it reconnects.

## What it can touch

The gateway runs the tools, so the installer isolates the gateway itself.
Its namespace shows OpenClaw its own files under `/var/lib/pai-openclaw`,
the task work folder and read-only skills. Other OpenClaw calls join that
namespace. It has no direct access to the camera, microphone or serial ports.

## Check it

With OpenClaw selected, check `systemctl is-active pai-openclaw-gateway.service`
on the robot. Ask OpenClaw to suggest three names for a desk robot. Check
that the robot reports all three. A running service alone does not prove
the session can accept a task.

Run the gateway handover test from the repository root without a robot.

```sh
cd os
cargo test --locked -p pai-agent-gateway --lib openclaw::tests::a_task_is_handed_over_and_answered_with_its_whole_text -- --exact
```

[All agents](../)
