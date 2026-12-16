# Hermes

## Install

With Harness enabled, the [installer](../../os/crates/update/src/hermes_install.rs)
puts Hermes under `/var/lib/pai-hermes`. On builds with the
[Hermes gateway](../../os/crates/update/src/hermes_gateway.rs) enabled,
choosing Hermes as the default brings up `pai-hermes-gateway.service`.
The gateway can be stopped while another agent is selected.

## Follow a task

The [Hermes session](../../os/crates/agent-gateway/src/hermes.rs) checks
health and the Runs API on `127.0.0.1:8642`, then opens or resumes its
conversation. It posts the turn to `/v1/runs` with a key that identifies
the request. The reply names the run. `pai-tasks` follows its events for
the answer and checks the run's status if the stream breaks.

## What it can touch

Hermes sees its own home, the task work folder and read-only skills inside
its namespace. For a skill, the gateway can approve the skill launcher
once. Other approval requests are denied. Give the robot a skill for a
specific action instead of giving the gateway access to devices.

## Check it

With Hermes selected, check `systemctl is-active pai-hermes-gateway.service`
on the robot. Ask Hermes for a two-step packing list and listen for both
steps. If the service is active but tasks cannot start, check the readiness
test below. A healthy HTTP server can still lack the Runs API.

Run the gateway readiness test from the repository root without a robot.

```sh
cd os
cargo test --locked -p pai-agent-gateway --lib hermes::tests::ready_checks_health_capabilities_and_makes_the_kept_session -- --exact
```

[All agents](../)
