# Runner-death recovery drill — files-only read

13 December 2026; issue #10173. Owner: Core Loop. Requested readers: Core Loop
and a non-author reviewer. This card is a proposal, not permission to run.
The helper performs no lamp, device, audio or SSH action.

The host-client slice is based on `6547eb0721` on
`core-loop/kit-deadman-follows`. `run.py`, `timer_client.py` and
`test_timer_client.py` add retained host intent and numeric creation replies.
The candidate row now integrates protected artifact preparation, dispatcher,
restoration, complete saved-state comparison, fresh readiness and manager-job
observation. The executable drill remains blocked until the integrated head,
exact generated commands and inputs have their own reviewed seal and the
separately required Linux/native validation is complete.
No existing operational runner pin changes with this card.

## Acceptance and measurement

Prove autonomous recovery **within 900 seconds after the runner is killed**.
Use the normal 600-second stale threshold, 30-second watcher interval,
one-second timer accuracy and zero random delay. Do not replace these with
`AB_DRILL=1`'s shortened threshold. That existing no-block drill does not kill
an active runner and cannot establish this result.

An independent observer must survive the runner and its session. It records
the monotonic timestamp immediately before sending the runner's SIGKILL and
confirms that exact process exited. Starting before the signal conservatively
includes signal-delivery delay. It records completion on the same monotonic
clock after all final evidence below is collected. Each observation has a
deadline; observation/transport time counts toward the 900 seconds. Retain
raw numeric timestamps, clock identity, observed durations and measurement
uncertainty privately. A missing clock boundary or incomplete observation is
INCOMPLETE, never PASS. No subtraction of polling, transport or restart time.

The integrated candidate now uses a 200-second whole-attempt bound and an
explicit oneshot watcher with a five-second control-group stop bound. Its
conditional first-success arithmetic is `600 + 30 + 1 + 200 + 5 = 836 seconds`,
leaving 64 seconds. The attempt includes lock wait 70, timer reconciliation 40,
manager observation 9, state capture 9, comparison 4 and readiness 8 seconds,
leaving 60 seconds for unit work, filesystem operations and overhead. The earlier
756-second arithmetic belongs to the legacy 120-second attempt. Neither figure
is measured evidence. The operator must verify actual systemd lifetime and the
complete death-to-final-evidence duration, including delays and uncertainty.

## Required sealed inputs before a run

- Exact integrated kit commit and kit digest, runner commit/digest, generated
  staging/watchdog/put-back scripts and unit definitions. Recheck frozen files
  before staging; an old planning read is insufficient.
- Timer source `b253b431b53145ef865be2141a5f6c2ba698c3dc`, binary SHA-256
  `fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0`,
  wrapper SHA-256 `67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb`
  and dispatcher SHA-256 `3cbe15357c2faa0d7a7c7f4a30b2f510873a71cc070804306c333e3a5810a140`.
  Verify the artifact manifest, source and hash against the separately reviewed
  timer artifact contract; the host client records pins but stages nothing.
- Readiness source `716a12a634` and binary SHA-256
  `f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991`,
  plus the full wrapper hash in the eventual seal. This is an existing candidate,
  not a claim of execution or an independently reproduced artifact.
- Exact A/B manifests and units, unchanged microphone privacy and motor inhibit,
  the speaker owner's sealed implementation and selected route. Current speaker
  integration supports the local owner; remote transport remains outside this card.
- A complete private baseline of installed build, relevant running executable
  hashes and allowed settings, runtime unit/drop-in inventory, updater state,
  lamp speaker controls, host output device/volume/mute, and microphone mute.
  Validate every required field before changes. Do not dump environments or keys.
- Root-owned fixed staging paths, checked parent components and artifact hashes;
  prepared generation and durable ledger under the shared recovery lock; baseline
  voice observation tied to the current service invocation; watcher armed and
  verified before any changed unit or fixture. A partial stage must retain enough
  state for bounded recovery. No replacement or deletion of old evidence.
- Core Loop's read, a non-author READ-OK on the exact integration, the team's
  reviewed run card and booked lamp lock/slot. The helper supplies files only.

## Future operator sequence

1. Verify all sealed inputs and baseline observations. Refuse an existing or
   incomplete stage, unknown saved state, privacy closure or missing readiness.
   Do not undo a person's mute to make the test possible. The runner and observer
   must not be children of an agent session that can end them together.
2. Stage through the reviewed path, verify the manager-owned watchdog and normal
   heartbeat settings, then select B and confirm its actual running binaries and
   allowed settings. Keep the shared recovery lock semantics and saved baseline.
3. Use the exact fixed scene-D fixture through the retained host request and
   manager dispatch. Confirm intent was durable before dispatch. Record generation
   and operation correlation privately; no repeated creation on missing reply.
4. At the reviewed kill point, the observer kills only the identified runner.
   Cover a fresh successful renewal, death during an in-flight renewal/sample,
   and death while manager creation is pending or its reply is lost/refused
   (including successful creation with stderr) as separately
   sealed rounds. The integration must expose reproducible, non-mutating evidence
   of each kill point; do not invent an extra timer or substitute fixture.
5. Observe without renewing the dead runner's lease or triggering put-back.
   Confirm no post-death sample extends the lease, including delayed/reordered
   requests. Observe the systemd-owned creation job's outcome under its own
   60-second runtime, five-second stop and control-group bounds. Client exit or
   timeout alone proves none of those outcomes. Check the actual Linux version's
   `--pipe`, `Type=exec` and `--wait` behavior in the separately sealed lifetime
   control; a synthetic host manager is insufficient.
6. Let the watcher restore under the shared lock. Closure must prevent delayed
   creation or arm application; reconciliation uses retained guards and verifies
   the exact fixture absent without touching unrelated timers. The caller keeps
   its lock description through bounded timer restoration and final readback.
   Failed/unknown work keeps recovery state and the watcher obligation available.
7. Collect the complete final evidence below. Mark PASS only when all evidence is
   complete and the conservative elapsed time is at most 900 seconds. If the bound
   expires or an observation is unknown, record FAIL/INCOMPLETE and retain evidence.
   Any operator-assisted recovery is separately reported and cannot turn this
   autonomous round into PASS. Assistance needs its own reviewed recovery card.

## Final evidence, all required

| Evidence | What establishes completion |
| --- | --- |
| Runner and renewal | Identified runner exited; no renewal timestamp earned after its death |
| Manager work | Exact generation's creation job has ended, with no live child left; late work is refused after closure |
| Timer | Valid state-2 restoration receipt and retained reconciliation evidence; exact fixture absent; unrelated timers preserved |
| Units and updater | Found executable hashes, allowed settings and supported updater state match baseline; no outstanding restart changes them later |
| Saved state | Complete installed build, runtime files, lamp speaker and mute comparison matches baseline; unknown fields fail |
| Voice input | Fresh numeric success from the pinned collector, tied to the current restored service invocation, with progressing reports; unit-active alone fails |
| Host speaker | Owner reports generation closed, no active clip or player, saved output device/volume/mute match and exact owner job absent |
| Recovery bookkeeping | Successful restoration evidence retained, stage moved aside only after all checks; watcher stopped only after its obligation is complete |
| Time | Same observer clock from before SIGKILL through the last required observation, including polling/transport and uncertainty, at most 900 seconds |

The voice collector establishes fresh input processing, not acoustic response
latency or permission to speak. Native audio validation remains a separate,
reviewed activity. This recovery drill establishes no bad-moments goal score.
The goal comparison still needs all registered scenes, two randomized pairs and
current-stable A; the historical comparison is labeled separately.

## Remaining implementation and checks

| File or component | Candidate implementation and remaining validation | Evidence |
| --- | --- | --- |
| `row-9784.sh` staging | Implemented with both pinned artifact inputs and local speaker owner; actual Linux staging remains unverified | Host partial-stage/admission controls and generated-order read; exact-head review still required |
| `row-9784.sh` watchdog and put-back | Implemented with early closure, retained attempts, bounded reconciliation, state equality and fresh readiness | Host pending/refused reply, delayed-work, failed-restore and readiness controls; no measured device round |
| Manager dispatch | Candidate has request correlation, read-only job/cgroup checks and an explicitly bounded watcher service; actual Linux lifetime remains unverified | Synthetic manager controls; separately reviewed real-systemd lifetime controls still required |
| Runner/observer | Exact independently surviving launch, kill identity, timestamps and observation deadlines | Host kill-point controls followed by measured device round |
| Speaker owner | Verify native output state, player exit and owner-job removal in the sealed route | Native checks and measured recovery, separate from synthetic host tests |
| This card | Replace proposal status with exact command/file pins and recomputed integrated budget | Core Loop read plus non-author READ-OK at the resulting head |

No SSH, lamp change, playback, key-value read, deletion, reboot, journald restart,
mute reversal or automatic launch is authorized for the helper by this document.
Public receipts contain roles, repository links, commit/digest identifiers and
numeric results only: no local absolute paths, addresses, people's words or logs.
