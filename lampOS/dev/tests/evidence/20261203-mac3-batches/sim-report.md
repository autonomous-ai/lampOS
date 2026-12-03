answer (after 222 tool calls):
**124 SIM receipts: 75 PASS, 41 RF-expected, 8 NR, 0 unexpected FAIL.**

- Kit: `23da13a12e4baa745a865d1fc99e08967f12f90b`; installed `lampos-kit 0.1.21`.
- Sim: `ac93cceb70470f34f8b4d6a8099735dfae7f3278`; installed `lamp-kit-sim 0.1.0`.
- Tests: **54 simulator tests passed in 18.01s**; **29 tutorial prerequisite tests passed in 5.63s**.
- Simulator launches used `--mirror-dir` pointing to the kit’s built Mirror.

Every cell’s **exact invocation, command, output, exit, elapsed time, deviations, evidence path and identities** is in the [complete table](/Users/macstudio/harnesses/cx-sim-read/coverage/row-table.tsv), [JSON receipts](/Users/macstudio/harnesses/cx-sim-read/coverage/results.json), and [readable report](/Users/macstudio/harnesses/cx-sim-read/coverage/report.txt).

Below, **RF means RF-expected**. PASS retains the scope recorded in each receipt.

| Row ID | SIM |
|---|---|
| `B-apps/<name>/log` | RF |
| `B-think/slow/events` | RF |
| `C-apps` | RF |
| `C-call` | PASS |
| `C-deploy` | RF |
| `C-doctor` | PASS |
| `C-echo` | PASS |
| `C-fast` | PASS |
| `C-find` | PASS |
| `C-hz` | PASS |
| `C-logs` | RF |
| `C-ls` | PASS |
| `C-mirror` | PASS |
| `C-move` | PASS |
| `C-pub` | PASS |
| `C-rm` | RF |
| `C-slow` | RF |
| `C-start` | RF |
| `C-stop` | RF |
| `G2c` | NR |
| `G7a` | PASS |
| `G7b` | PASS |
| `G7c` | PASS |
| `G7d` | PASS |
| `G7e` | PASS |
| `G8b` | NR |
| `G8c` | PASS |
| `G8f` | NR |
| `I-bus-json` | PASS |
| `I-mic1` | PASS |
| `I-mic2` | PASS |
| `L-Lamp.__enter__` | PASS |
| `L-Lamp.__exit__` | PASS |
| `L-Lamp.__init__` | PASS |
| `L-Lamp.apps` | RF |
| `L-Lamp.call` | PASS |
| `L-Lamp.close` | PASS |
| `L-Lamp.deploy` | RF |
| `L-Lamp.latest` | PASS |
| `L-Lamp.listen` | PASS |
| `L-Lamp.logs` | RF |
| `L-Lamp.move` | PASS |
| `L-Lamp.publish` | PASS |
| `L-Lamp.remove_app` | RF |
| `L-Lamp.services` | PASS |
| `L-Lamp.start_app` | RF |
| `L-Lamp.stop_app` | RF |
| `L-Lamp.subscribe` | PASS |
| `L-Lamp.think_fast` | PASS |
| `L-Lamp.think_slow` | RF |
| `L-Lamp.topics` | PASS |
| `L-Listener.__enter__` | PASS |
| `L-Listener.__exit__` | PASS |
| `L-Listener.__init__` | PASS |
| `L-Listener.__iter__` | PASS |
| `L-Listener.__next__` | PASS |
| `L-Subscription.__enter__` | PASS |
| `L-Subscription.__exit__` | PASS |
| `L-Subscription.__init__` | PASS |
| `L-lamp.apps` | RF |
| `L-lamp.call` | PASS |
| `L-lamp.client.app_files` | PASS |
| `L-lamp.client.app_name` | PASS |
| `L-lamp.client.connect` | PASS |
| `L-lamp.client.topic_problem` | PASS |
| `L-lamp.close` | PASS |
| `L-lamp.connect` | PASS |
| `L-lamp.deploy` | RF |
| `L-lamp.latest` | PASS |
| `L-lamp.listen` | PASS |
| `L-lamp.logs` | RF |
| `L-lamp.move` | PASS |
| `L-lamp.move_counts` | PASS |
| `L-lamp.publish` | PASS |
| `L-lamp.remove_app` | RF |
| `L-lamp.services` | PASS |
| `L-lamp.start_app` | RF |
| `L-lamp.stop_app` | RF |
| `L-lamp.subscribe` | PASS |
| `L-lamp.think_fast` | PASS |
| `L-lamp.think_slow` | RF |
| `L-lamp.topics` | PASS |
| `L-lamp.wire.client_message_data` | PASS |
| `L-lamp.wire.message_data` | PASS |
| `L-lamp.wire.server_time` | PASS |
| `L-lamp.wire.service_call_request` | PASS |
| `L-lamp.wire.service_call_response` | PASS |
| `R1` | PASS |
| `R2` | PASS |
| `R3` | PASS |
| `R4` | PASS |
| `R5` | PASS |
| `R6` | PASS |
| `R7` | RF |
| `R8` | PASS |
| `S-actions/call` | RF |
| `S-actions/tools` | RF |
| `S-apps/deploy` | RF |
| `S-apps/list` | RF |
| `S-apps/logs` | RF |
| `S-apps/remove` | RF |
| `S-apps/start` | RF |
| `S-apps/stop` | RF |
| `S-body/gaze` | PASS |
| `S-body/mood` | PASS |
| `S-eyes/who` | RF |
| `S-lamp/socket` | RF |
| `S-memory/call` | RF |
| `S-schedule/call` | RF |
| `S-skills/call` | RF |
| `S-skills/tools` | RF |
| `S-tasks/call` | RF |
| `S-think/fast` | PASS |
| `S-think/slow` | RF |
| `S-voice/say` | PASS |
| `T02.1` | NR |
| `T03.1` | NR |
| `T04.1` | PASS |
| `T05.1` | PASS |
| `T06.1` | NR |
| `T06.3` | NR |
| `T07.1` | NR |
| `T08.1` | PASS |
| `T09.1` | RF |

**No unexpected FAIL remains on the tested head.** The simulator advanced during testing, so I archived the first run and reran every runtime batch on `ac93cceb70`.

The earlier **R3 failure is fixed**. On `5145d080b9`, three completed nods left the head pitch at 1864 instead of 1696; face-follow then saw zero faces and produced zero yaw movement. The likely cause was the moving clamp bound preventing gestures from returning to their starting pose.

Current [R3 evidence](/Users/macstudio/harnesses/cx-sim-read/coverage/recipes/R3.json) reports:

```text
fresh: faces=250, yaw span=22.148deg
after3 nods: faces=273, yaw span=26.279deg
pitch after each completed nod: [1696,1696,1696,1696]
```

The [historical failing receipt](/Users/macstudio/harnesses/cx-sim-read/coverage-at-5145d080b9/recipes/R3.json) remains separate.

All expected refusals preserve the simulator’s exact `not in the sim` message, including `think/slow failed: not in the sim` and each named unsupported service. CLI refusals exit 1. Library/service runners catch exceptions, so their receipts distinguish runner exit 0 from operation `call_exit: 1`.

The eight NR cells remain explicit:

- `G2c`, `T02.1`, `T03.1`, `T06.1`, `T06.3`, `T07.1`: required visual/browser observations unavailable. Successful telemetry does not close those steps.
- `G8b`: no Linux runtime for the packaging-error reproduction.
- `G8f`: sleep, busy-speech and missing-socket prerequisites unavailable.

Other material limits: microphones are **simulator-produced silence**, speech used `--silent`, C-find covers explicit localhost, C-mirror covers URL/open behavior, G7d covers CLI plus reference introduction/index, and R6 uses the documented six-second threshold. `server_time` decoded a locally framed timestamp taken from an actual simulator message; the simulator emits no TIME stream.

R8 completed **60.141s recording and 60.175s replay**, both exit 0: **841 saved, 839 observed**, with no subscription errors; no lossless claim.

Probes: [library](/Users/macstudio/harnesses/cx-sim-read/coverage/run_library.py), [services/protocols](/Users/macstudio/harnesses/cx-sim-read/coverage/run_services.py), [CLI/recipes](/Users/macstudio/harnesses/cx-sim-read/coverage/cli/run_cli_recipes.py), [guide/tutorials](/Users/macstudio/harnesses/cx-sim-read/coverage/guide/run_guide.py).

Own simulators stopped; worktrees are clean. No posts, pushes, real-lamp access, H/RG or showcase cells.
