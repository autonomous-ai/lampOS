answer (after 31 tool calls):
Completed **122 HOST cells: 113 PASS, 8 NR, 1 expected failure**.

Kit head: `23da13a12e4baa745a865d1fc99e08967f12f90b`; installed `lampos-kit 0.1.21`. G1a records the fresh environment before installation.

[Complete per-cell receipts](/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/combined-host-receipts.json) and [readable details](/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/complete-cell-details.txt) contain every exact module/class/call, command, exit, timing, deviation, evidence path and version. [Validation](/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/combined-host-validation.json) confirms all 122 assigned IDs, with no duplicates or missing evidence.

All rows below are **HOST**. **P** = PASS; **E** = expected RF. Nonzero passing exits represent deliberate negative cases or Ctrl-C. Times are seconds; individual subprocess exits remain in the receipts.

| Row ID | Result | Exit | Seconds |
|---|---|---:|---:|
| C-doctor | P | 0 | 1.142 |
| C-echo | P | 1 | 1.648 |
| C-hz | P | 0 | 5.198 |
| C-ls | P | 0 | 0.945 |
| G1a | P | 0 | 1.364 |
| G1b | NR | 0 | 0.615 |
| G2a | P | 0 | 0.073 |
| G2b | P | 0 | 0.071 |
| G2d | P | 0 | 0.197 |
| G3a | P | 0 | 5.481 |
| G3c | P | 0 | 4.036 |
| G3d | P | 0 | 0.070 |
| G3e | P | 0 | 0.070 |
| G3f | P | 0 | 3.084 |
| G5a | P | 0 | 0.075 |
| G5b | P | 0 | 2.212 |
| G5c | NR | 0 | 2.512 |
| G7a | P | 0 | 0.975 |
| G7b | P | 0 | 2.514 |
| G7c | P | 0 | 1.210 |
| G7d | P | 0 | 18.738 |
| G7e | P | 0 | 1.074 |
| G8a | P | 0 | 0.093 |
| G8b | NR | — | — |
| G8c | P | 0 | 0.147 |
| G8e | P | 1 | 6.030 |
| G8f | E | 1 | 0.348 |
| H-D3 | P | 0 | 2.319 |
| H-D4 | P | 0 | 5.159 |
| H-D5 | P | 0 | 1.378 |
| H-T3 | P | 0 | 0.080 |
| I-bus-json | P | 0 | 5.105 |
| I-mic1 | P | 0 | 1.747 |
| I-mic2 | P | 0 | 1.955 |
| L-Lamp.__init__ | P | 0 | 0.248 |
| L-Lamp.call | P | 0 | 0.238 |
| L-Lamp.close | P | 0 | 0.243 |
| L-Lamp.closed | P | 0 | 0.255 |
| L-Lamp.latest | P | 0 | 0.241 |
| L-Lamp.listen | P | 0 | 0.237 |
| L-Lamp.move | P | 0 | 0.350 |
| L-Lamp.protocol | P | 0 | 0.243 |
| L-Lamp.publish | P | 0 | 0.244 |
| L-Lamp.server_info | P | 0 | 0.237 |
| L-Lamp.services | P | 0 | 0.241 |
| L-Lamp.subscribe | P | 0 | 0.253 |
| L-Lamp.think_fast | P | 0 | 0.236 |
| L-Lamp.think_slow | P | 0 | 0.252 |
| L-Lamp.topics | P | 0 | 0.238 |
| L-Listener.__init__ | P | 0 | 0.244 |
| L-Listener.close | P | 0 | 0.342 |
| L-Listener.dropped | P | 0 | 0.260 |
| L-Subscription.__enter__ | P | 0 | 0.364 |
| L-Subscription.__exit__ | P | 0 | 0.357 |
| L-Subscription.__init__ | P | 0 | 0.357 |
| L-Subscription.close | P | 0 | 0.353 |
| L-Subscription.dropped | P | 0 | 0.274 |
| L-lamp.client.app_files | P | 0 | 0.243 |
| L-lamp.client.app_name | P | 0 | 0.247 |
| L-lamp.client.connect | P | 0 | 0.248 |
| L-lamp.client.topic_problem | P | 0 | 0.279 |
| L-lamp.close | P | 0 | 0.244 |
| L-lamp.logs | P | 0 | 0.263 |
| L-lamp.move_counts | P | 0 | 0.222 |
| L-lamp.publish | P | 0 | 0.268 |
| L-lamp.remove_app | P | 0 | 0.239 |
| L-lamp.start_app | P | 0 | 0.281 |
| L-lamp.stop_app | P | 0 | 0.248 |
| L-lamp.subscribe | P | 0 | 0.516 |
| L-lamp.wire.client_message_data | P | 0 | 0.249 |
| L-lamp.wire.message_data | P | 0 | 0.247 |
| L-lamp.wire.server_time | P | 0 | 0.246 |
| L-lamp.wire.service_call_request | P | 0 | 0.239 |
| L-lamp.wire.service_call_response | P | 0 | 0.251 |
| R1 | P | 0 | 4.789 |
| R2 | P | -2 | 4.381 |
| R3 | P | -2 | 2.050 |
| R4 | P | 0 | 3.580 |
| R5 | P | -2 | 2.146 |
| R6 | P | 0 | 7.335 |
| R7 | P | 0 | 2.161 |
| R8 | P | 0 | 120.810 |
| RG1 | P | 0 | 2.454 |
| RG2 | P | 0 | 2.403 |
| RG3 | P | 0 | 0.676 |
| RG4 | P | 0 | 0.955 |
| RG5 | P | 0 | 0.615 |
| RG6 | NR | — | — |
| RG7 | P | 0 | 12.446 |
| RG8 | P | 0 | 0.424 |
| RG9 | P | 0 | 2.187 |
| RG10 | P | 0 | 21.290 |
| RG11 | P | 0 | 1.589 |
| RG12 | P | 0 | 13.044 |
| RG13 | P | 0 | 1.328 |
| RG14 | P | 0 | 9.673 |
| S-actions/call | P | 0 | 0.533 |
| S-actions/tools | P | 0 | 0.840 |
| S-body/gaze | P | 0 | 0.839 |
| S-body/mood | P | 0 | 3.787 |
| S-eyes/who | P | 0 | 0.932 |
| S-lamp/socket | P | 0 | 0.847 |
| S-schedule/call | P | 0 | 0.839 |
| S-skills/call | P | 0 | 0.829 |
| S-skills/tools | P | 0 | 0.825 |
| S-tasks/call | P | 0 | 0.831 |
| S-think/fast | P | 0 | 0.842 |
| S-voice/say | P | 0 | 0.839 |
| T01.1 | P | 0 | 0.424 |
| T02.1 | P | 0 | 3.296 |
| T02.3 | P | 0 | 0.428 |
| T03.1 | P | 0 | 0.450 |
| T03.3 | NR | 0 | 0.538 |
| T04.1 | P | 0 | 0.967 |
| T04.3 | P | 0 | 0.480 |
| T05.1 | NR | 0 | 1.272 |
| T06.1 | NR | — | — |
| T06.3 | NR | 0 | 0.723 |
| T07.1 | P | 0 | 0.349 |
| T07.3 | P | 0 | 0.689 |
| T08.1 | P | 0 | 0.496 |
| T09.1 | P | 0 | 5.880 |

**G8f — FAIL (RF expected).** The controlled fixture reproduced all three documented negative conditions:

```text
lm call body/mood '{"gesture":"nod"}'       # exit 1
sent: true
lm: the body dropped nod: the lamp is asleep

lm call voice/say '{"text":"fixture only"}' # exit 0
outcome: dropped
why: the lamp is busy

lm fast 'fixture only'                     # exit 1
lm: think/fast failed: no such socket
```

Cause: deliberately configured asleep/busy responses and a removed synthetic `think.sock`. These establish diagnostic behaviour, not successful motion, speech or model execution. [Output](/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/guide-host/G8f.txt).

The eight NR cells retain these limits:

- **G1b:** localhost wheel installation and `pip check` succeeded; the literal GitHub ZIP download was not run.
- **G8b:** no Linux environment was available to reproduce `externally-managed-environment`.
- **G5c, T03.3, T05.1, T06.1, T06.3:** physical movement, speech, clearance or leave/return observations remain unavailable.
- **RG6:** simulator-specific execution is outside HOST scope.

R6 exercised the documented six-second demonstration, not the default 50 minutes. R8 completed full 60-second recording and replay; independent replay observation covered room/presence. H-D5 passed controlled blank-page recovery; the OS permission-prompt branch remains untested.

No unresolved unexpected execution failures remain. Earlier harness failures and corrected attempts are preserved. The tutorial suite passed **29 tests**. All outcomes used local synthetic fixtures; no lamp or external posting was used. Owned fixtures stopped and the worktree remains clean: [cleanup evidence](/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/final-cleanup.json).
