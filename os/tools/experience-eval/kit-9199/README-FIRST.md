# A read copy of the experience-eval kit (#9199), for #9784

> The arms and the lamp-side scripts use the new-OS names (`pai-*` programs and units, `PAI_*` switches,
> `/opt/pai`, `/var/lib/pai`, `/run/pai-*`); the updater keeps its own (`lamp-update`, `/var/lib/lampos-update`).
> The arms' pinned artifacts and builds are those they tested, from before the rename, and dated notes keep the
> names of their day. See [the installed names](../../../docs/renamed-build.md).

The first builder's working kit as it stood on its Mac on 8 Dec 2026: scenes, players, scorers, the interleaved A/B
drivers, the lamp-side scripts (`lamp/`) and their tests. It is here to be read and reviewed, on a branch, and is
not wired into CI. The six files one folder up are the part Tests landed on 1 Dec; this copy may differ from them.

What was changed for the copy, and nothing else:
- the lamp is picked by `LAMP=lamp-xxxx` from the team's lamp table `~/lamp-rows/v2/lamps.tsv` (`lamphost.sh`, used by
  `run.sh`, `collect.sh`, `row-9784.sh`; `run.py` reads the `LAMP_SSH_TARGET` they export); none is kept in the repo;
- home paths are written from `~`;
- left out: results, journals, recordings, the local speech model and its Python environment, and dated backups.

What is known to be wrong or unfinished (see #9784):
- it has never produced a full number: the 1 Dec night failed on clock sync, then on the build guard;
- (fixed on seventh/experience-eval, #9784) `bad_moments.py` counted one unit for each full second an answer was
  later than 1.5 s. Now a late answer is one whose first sound comes more than 5.0 s after the question ends, and it
  counts once; the seconds past 1.5 s are reported as `late_seconds_past_1_5`, outside the score;
- (fixed on seventh/experience-eval, #9784) `evaluation.py` read no `lamp-voice provider:` verdicts, and a request
  with none of the four conditional start lines was unknown; now the heard line starts it (see README.md);
- answer capture through the host's microphone needs a host whose microphone an agent may open.

`hillclimb.md` is the method; `README.md` is how a night is run.

## The team kit (#9784): `row-9784.sh`

**Speaker-Mac settings.** `speaker_state.py` reads output volume and mute together,
locally or over the existing speaker-Mac SSH path. Preflight requires a readable,
unmuted output. Setup compares the current pair with the saved pair before setting
volume 70, and reads back the result. It sets only output volume: Apple's
[command reference](https://developer.apple.com/library/archive/documentation/AppleScript/Conceptual/AppleScriptLangGuide/reference/ASLR_cmds.html)
states that an omitted output-mute parameter leaves mute unchanged.

Cleanup restores the saved volume only while the observed settings are still
volume 70 and unmuted. Otherwise it preserves the observed pair and voids the
comparison. A/B also checks the pair after each block and stops on a change.
An unread cleanup, or unknown completion of the setup command, retains the kit's
hold instead of reporting full put-back. The before state, setup intent/result and
cleanup result are retained as numeric/status text in `speaker-mac-*.txt` under the
run output directory. A setup that returns `KEPT` performed no write and needs no
volume restoration.

Each helper call has a 15-second wall deadline, including SSH. A timeout does not
prove that a remote command stopped. The conditional AppleScript read/write is
not an atomic operating-system compare-and-set; it cannot detect a setting changed
away and back between observations. It does not yet bind the output-device
identity, so a device switch with the same values is also unobserved. This
component is synchronous and does not own playback or recover after runner SIGKILL.
The opt-in local owner below has a separate runner path that still needs its
review and the full recovery drill. No actual speaker setting or playback was changed for
local validation. `python3.12 -B -m unittest -v test_speaker_state` compiles the
AppleScript without executing it; dry scenarios use only numeric files and stubs.

### Opt-in local speaker owner

`SPEAKER_OWNER=1` selects the supervised local-Mac path in `row-9784.sh` for
**A/B runs only**. Remote-speaker and baseline rows refuse this option. An approved
detached runner must select it explicitly; the existing scheduled runner pins
remain unchanged. Preflight reads only and requires a local speaker, no `PLAY_AT`,
and a run cap from 1 through 360 minutes. The owner lifetime is that run cap.
The default synchronous path above remains available. The owner preflight
requires output volume **70 and unmuted as found**. It never writes volume, mute
or output routing. `speaker_device.py` reads the default output ID and a SHA-256
of its opaque UID; names and the UID itself are not saved. Each snapshot brackets
the volume/mute read with two identity probes and requires agreement.

An explicit `start ROOT LIFETIME_SECONDS` makes a new private directory, copies
and hashes its three Python sources, and bootstraps a unique launchd job in
`user/<uid>` with `LimitLoadToSessionType=Background`. It returns the generation
only after the job reports active. The job owns its process group and every
`afplay` child. `AbandonProcessGroup=false` gives launchd the group's cleanup;
`KeepAlive.SuccessfulExit=false` restarts an unsuccessful owner. A restart closes
the generation and reports queued requests closed. It does not replay them.
A persisted old group is checked for existence but never signalled. An existing
run directory is never adopted. A startup validation failure writes an incomplete
receipt when state is readable, then exits successfully so launchd leaves the job
inactive. A competing owner keeps its existing state. The `start` failure path
requests closure, boots out its exact generation's job even when state is unread,
and verifies the service-not-found status. It retains `startup-failure.json` with
`phase=incomplete` and `job_unloaded`; an unknown removal stays false and fails.
This receipt establishes job removal, not restored audio state.

Explicit `unload ROOT GENERATION` accepts either a closed receipt with no active
clip, or an incomplete receipt whose stored process group is absent (or unset).
It removes only that job and verifies its absence; a live stored group remains
for inspection and is never signalled. Repeated removal accepts an already-absent
job only after the same absence check. Unloading leaves the phase incomplete
when it was incomplete.

The owner accepts PCM16 mono/stereo WAV clips, 8–96 kHz, at most 30 seconds and
12 MiB each; the run caps requests at 2,048 and stored clips at 1 GiB. Each clip
has a generation, unique request key, digest, validated duration and final
numeric/status receipt. Process start/end timestamps are not acoustic onset/end
measurements. A dedicated waiter timestamps the owned player's exit while the
main loop reads settings, so a slow settings snapshot does not move the recorded
exit boundary. One active player has one waiter; the waiter ends with the child.
A player has a duration-plus-five-second owner deadline and a
bounded terminate/kill wait. Pending clips close when intake closes.

The lease is 600 seconds, with a separate absolute lifetime of at most six hours.
`sample ROOT GENERATION` returns the Mac's continuous clock, including sleep.
The row renewer takes that sample **before** checking runner liveness, then
passes that same sample to `renew ROOT GENERATION SAMPLE` only if the runner
is still alive. A failed sample or renewal ends the row. The lamp heartbeat keeps
its separate sampled-clock protocol. An owner check after every block must still
report an active generation. Renewal cannot reopen a stale or closed generation. Native reads
count against the lease before intake. The loop polls at 100 ms; snapshots run
at most once per second, with each native identity probe isolated behind a
three-second process timeout and the volume read bounded by 15 seconds.
Caller lock waits allow 30 seconds: more than the 21-second snapshot bound plus
the five-second player-stop wait during closure. Renewal samples remain fixed;
the current lease age is checked again after acquiring the lock, so time spent
waiting counts against its deadline. A synthetic 5.5-second lock hold exercises
the caller path, with a 12-second completion target on this host. This is local
fixture timing; the native audio-state path remains unmeasured.
Scheduling delay, host sleep and storage stalls are not measured guarantees.

`close ROOT GENERATION` requests closure; its immediate reply is not a completion
receipt. Read `status ROOT GENERATION` until phase `closed` with `active=null`,
then inspect `result` and the final snapshot. `unchanged` means the observed
settings match preflight. `preserved` means settings changed and were left as
found; the comparison must be void. Unread settings or failed cleanup retain an
incomplete result. The component observes default routing; it does not bind
playback to a physical device atomically. Changes between polls, including a
change away and back, remain unobserved. These limits and remote transport,
full native audio-path validation, full lamp readiness and the exact frozen-kit recovery drill
remain open; this component does not establish a 15-minute end-to-end guarantee.

The row starts its owner after installing cleanup and before staging the lamp.
It exports only that run's root and generation to `run.py`; inherited owner
references are cleared first. It skips the synchronous volume write/restoration.
`speaker_client.py` writes each line as UTF-8 text in its private temporary
directory, renders it with `say -f` and `-o`, converts the audio to PCM16 WAV,
and submits it to the owner. Both rendering commands have 30-second
timeouts and produce files only. The owner alone plays sound. Each line rechecks
the lease after rendering and requires an `ok` receipt with finite ordered
process timestamps; play records label their `timing_source` as `local_owner_process`.
Partial owner configuration, a remote-path conflict, render
failure or a missing/failed receipt exits with PLAY-FAIL; there is no direct-speech
fallback. Diagnostic speech also uses the selected owner path when configured.

On exit, the row stops its children and renewer, requests owner closure, waits for
the closed receipt and removes the exact job before lamp restoration/handback.
`UNCHANGED` permits normal handback; `PRESERVED` voids the comparison and retains
the observed settings; `INCOMPLETE` keeps the hold and PUTBACK-STOP. Client receipt
waiting is 75 seconds and closure polling is 90 seconds; lock waits and final
job removal have their separately documented bounds. These are local control
limits, not an end-to-end recovery measurement. Setup failure also goes through
this closure path using the generation in its private root when needed.

The local fixture target is under two seconds for mocked rendering through a
one-second-WAV request played by a short sleep child; it measured 0.240 seconds.
Real first-use and repeated TTS/render/playback latency, acoustic boundaries and
host load remain unmeasured. Both A and B must use the same selected playback path;
older direct-speech timings cannot establish equivalence with this path.

Verification uses fixture settings, synthetic WAV data and Python sleep players.
`python3.12 -B -m unittest -v test_speaker_owner test_speaker_client test_speaker_device test_speaker_state`
also checks mocked CoreAudio ABI/ownership and AppleScript compilation without
execution. Opting in with `LAMP_TEST_NATIVE_LAUNCHD=1` exercises the same launchd
supervision keys with a sleep-only backend: kill its owner, check the player is
gone, observe restart/closure, then boot out its exact job and verify absence.
A second native fixture changes a frozen file after preparation and verifies that
`start` fails with an incomplete receipt and an absent job. Mocked failures cover
unread state and unsuccessful or indeterminate job-removal results.
The row dry suite uses a numeric owner-helper fixture and stub blocks; it checks
startup, renewal, block checks, closure, preserved settings and incomplete cleanup.
A separate real-process test kills the runner during the speaker clock sample and
checks that neither lease receives a later renewal. No real CoreAudio probe,
audio-setting command or playback runs in these tests.

One baseline night run on a team lamp: scenes A-E on the installed build, nothing overridden (`--no-day-zone`, no
`--judge-answers`: the Mac's microphone is never opened, answer correctness stays unknown), played with `say` from the
Mac beside the lamp at volume 70; with `EMPTY_ROOM=1` also `diagnostics.py`'s blocks (no microphone).

`row-build-arms.sh` (#10671) compares two whole builds instead of a switch, A below B, and refuses unless the stable
feed names B. Before each block it puts the lamp on the arm's build and pins its feed there (`feedhold.sh`): a drop to
A with Fifth's `restore-stable-lamp.sh` and `FIFTH_REFUSE_FROM=1` (B refused, so no climb back); a climb to B by the
lamp's own updater, after Fifth's `unrefuse.sh` under the lamp lock, waited for up to 15 min. Then one plain
`row-9784.sh` block of every scene with `RUN_CAP_MIN=60`. At the end the lamp goes back to the build it was found on,
unpinned. `NOT_AFTER=HH:MM` is required: no move or block starts if its cap (+10 min) would end after it or inside
12:30-13:30. It keeps -next line 1 as its own between blocks; a block that does not end DONE, a failed move or a stop
mid-block leaves line 1 `HELD: row-build-arms put-back STOP` with no put-back. A block whose scene B has fewer than 5 of
10 lines answered or late is VOID. Each pair's order is drawn at random into `order.txt`; `PREP=1` draws it and makes
only the first move, `ONLY_PAIR=N` runs one pair, `PUTBACK=1` only puts back. The blocks are scored by `ab_report.py`
with `AB_BUILD_ARMS=1`, which accepts one build per arm when the two differ. `dry-build-arms.sh` is its DRY.

`AB=1` (the night of 8 Dec on Finn, lamp-b028, installed stable 18533; the Lead 18:04) runs the interleaved A/B
instead: blocks A, B, A, B ... (`PAIRS`, default 2) of scenes A-E, one `run.py` run each, on one lamp in one session.
Arm A is the installed build as is; arm B adds the `AB_B` config at the top of `row-9784.sh` (pinned in the kit sha):
one line a unit, `<unit> <artifact binary sha256 or -> [KEY=value ...]`. Per First (#7570, 16:49):
- pai-body from #9820's ARM64 artifact (head 0a5ecb456d, the 6.5 s line window, on lamp-voice @5b1b06abb3: if the
  installed build's pai-body has another base, B differs from A by more than #9820; the report prints both arms'
  pai-body exe sha and the installed build so that shows) with `PAI_BODY_CALL_NEEDS_LINE=on`; `AB_RUN`, `AB_ART_ID`,
  zip digest `ART_PIN`, read with `gh api` and checked by sha. Nothing else (the Lead, 8 Dec 23:27): pairs 1-2 of that
  night also had the reminder waiting for the Policy (`LAMP_SKILLS_ASK=policy`, `LAMP_REMINDER_WAITS_FOR_POLICY=on`),
  reported as B-full and never pooled with B-9820;
- no `PAI_HEARD_CALL_TAKES_NEXT_LINE` (First: off until #9697's run).

`AB_ARM` picks arm B (9 Dec, the Lead): `9820` is the config above (8-9 Dec's B-9820 pairs); `9861` (the default) is
#9861 alone: pai-voice from its ARM64 artifact (head 0a3d0f91e7, run 48045781401, artifact 16161499441) with
`PAI_RECALL_CHECKING_LINE=on` and nothing else, and scene F added to every block (both arms): 4 invented facts told
after "Hey Lamp" before scene A (unscored), each asked back after scene E (scored like A, in the late and not-answered
rows, outside the A/C/E latency guard), so a turn whose first round only calls `recall` can happen. The report adds,
per arm, the recall lines said (#9861's "... said the line (PAI_RECALL_CHECKING_LINE)", its phrase not kept) and two
numbers for scene F's answered asks, never merged: the first sound (the line, when said) and the real answer (the
piece after the line). The told facts stay in the lamp's memory; `restore.sh` does not remove them.
Both arms' B binaries are built on stable 18533's source, so the `ab-base` guard refuses an AB run unless the
installed build is 18533 (Sixth's HOLD, 9 Dec): on any other build, arm B would also undo every change since 18533.
`AB_ARM=9941` (9 Dec, Leo's OK) is #9941 alone: pai-voice from its artifact with `PAI_NAME_ALONE_LOOKS=on` (the product
unit already sets `PAI_SECOND_NAME_CARRIES=on`), no scene F; its base is stable 18765, so ab-base needs build 18765.
Scene B was scored per call on its question play, with the bare name an unscored `call` play. Since #10671 (the 20631+
rule) B is one scored `question` play holding the call and the question in one voice, so its `early_call` is "unknown"
and its `call_moved_within_1s` is None (evaluation.py); the report still counts `name_alone_looked` per arm.

Staging (once): the dead-man (`systemd-run` timer running the put-back) first, lamp-update held at `--apply off`, the
binary in `/var/lib/ee9784-ab` (a `cp -as` of its current); each arm switch moves the kit's own `zzzz-ee9784-ab.conf`
drop-in in or out of every `AB_B` unit, restarts them all (both arms) and reads back `/proc/<pid>/exe` sha256 and the
environ values (a mismatch is STOPPED; `arms.txt` keeps each readback). `ab_report.py` scores the blocks per arm: bad
moments (the main score), scenes, Implicit, first audio; the perk-up = the call's start (an accepted wake's time less
its `began_ms_ago`, kept by `journal_counts.sanitize`) to pai-body's first `step N gesture called` (stable writes it:
bus_out.rs tell_told); body turns without a line (stray turns, B's not-turned); B's ms held for the line (#9820's
"taken as a call N ms after it"); self-started skill runs (pai-policy's `moment decision ... act= choice=` lines,
folded alike ones counted, and each pai-skills say's outcome: spoken, dropped, refused, ...); each arm's pai-body exe
sha and the installed build; then `bad_moments.compare`. The kit follows pai-skills too. A night slot needs no
`DAYTIME_OK`; `DAYTIME_OK=1` (by V2's YES) still allows a day slot.
Kai is refused for AB (its memory would keep the scenes).

**Legacy AB dead-man budget (12 December, Monday core10141 preparation).** After staging has
completed, normal AB runs sleep 60 seconds between renewals. The renewer reads the
lamp's current timestamp, checks that its runner still exists, then sends that
sample back as the heartbeat timestamp. Both SSH operations have a 30-second wall
limit. Renewal/transport work therefore does not accumulate apparent lease age.
A delayed write retains its sampled time, and older samples cannot move the lease
backwards. The renewer checks runner existence before and after shared-lock renewal
and again after sampling. Any sample it sends was read before a successful runner
existence check; delivery after death earns no later timestamp.
The shared team lock's try/renew/release protocol is unchanged. A separate device
`flock` serializes staging, arm switches, heartbeats and put-back. A delayed arm
refuses a stage already moved aside. Staging has a 120-second timeout; an arm switch
has 60 seconds, each with a 5-second kill grace. SSH has a 150-second client wall
limit (30 seconds for heartbeats), in addition to keepalives; a client timeout means
remote completion is unknown, not that the remote operation was cancelled. Likewise,
killing a timed-out `systemctl` client does not cancel systemd's queued restart job.
Such a job can complete later; a timeout remains failure, saved state/timer remain,
and the next attempt must read back the found state. The deadline does not bound
systemd's internal job lifetime or establish listening readiness.

The timer uses `OnActiveSec=30s`, `OnUnitInactiveSec=30s`, `AccuracySec=1s`, and zero
random delay. Scheduling from inactivity also retries after a long failed restore.
These settings follow [systemd.timer](https://www.freedesktop.org/software/systemd/man/254/systemd.timer.html); timer slack and scheduler delay still apply.
A heartbeat aged 600 seconds, or the existing hard deadline, triggers restoration.
One restore attempt has 120 seconds total plus 5 seconds to kill it, including up
to 70 seconds waiting for the device lock (an in-flight arm has at most 65 seconds),
reload, restart, found exe/environment readback and moves. The proposed budget from
runner death is **600 + 30 + 1 + 120 + 5 = 756 seconds (12m36s)**, leaving
144 seconds before the PM's 15-minute requirement. This is a healthy-device budget
for a successful first attempt, not a measured device guarantee. Timer dispatch,
short watcher execution, filesystem operations and stable lamp wall time remain
assumptions. `systemctl` returning is insufficient: each AB unit must be active on
its found exe hash/environment before success. This is service/process evidence,
not proof that the lamp can accept a spoken turn.

**Voice observation component (put-back integration added 13 December).** `lamp/voice-ready.sh`
reads an absolute, staged executable with a caller-supplied sealed SHA-256. It
checks a regular executable file and its hash, invokes the reviewed #10417
`recovery_voice` collector with a six-second KILL bound, and requires exit 0 plus
its numeric success object: age below 500000 us and span at most 2000000 us.
The complete wrapper, including hashing/parsing, must itself run under an
eight-second KILL bound. Its parent paths and files must be owned by the stage
owner with no untrusted writer. It changes no units/settings and releases no
lock. Nonzero exit, malformed output, or failed verification reports
`VOICE-INPUT-INCOMPLETE`. Protected staging requires a baseline observation, and
new-asset put-back requires a fresh recovery observation before moving the stage aside; this component alone
does not establish full recovery, acoustic readiness, or the 15-minute result.

**Timer generation component (put-back integration added 13 December).**
`lamp/timer-generation.sh OPERATION BINARY SEALED_SHA256 GENERATION [KEY]` checks the absolute
regular executable and its supplied full hash, then invokes its
`prepare-shared`, `restore-shared` or `create` mode with a 35-second KILL
timeout. For shared modes, standard input carries
the caller's held recovery-lock description; the wrapper never reads that
stream or unlocks it. The complete wrapper, including hashing and numeric
validation, must itself have a 40-second KILL bound:

```sh
/usr/bin/timeout --signal=KILL 40s /bin/sh /absolute/staged/timer-generation.sh restore-shared \
  /absolute/staged/recovery-timer FULL_SEALED_SHA256 GENERATION <&9
```

The caller must retain descriptor 9 through the command and final readback.
The wrapper checks the artifact and every parent, including `/`, for root
ownership and no group/other write bits. It rejects symbolic links at every
component and multiple hard links to the artifact. Staging paths must be
absolute canonical ASCII paths using letters, digits, `_`, `.`, `-` and `/`,
without empty, `.` or `..` components. Staging must supply the hash from the
sealed artifact contract and keep these paths unchanged while the wrapper
runs; concurrent changes by root are outside this check's guarantee.
The reviewed preparation/restoration source is #10432's `b253b431b5`, with artifact SHA
`fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0` in the separate
artifact notes on `core-loop/coreb-lines`; this example does not install or
select that artifact automatically.

Preparation uses the same command with `prepare-shared`; the caller must hold
the lock and provide the same frozen executable/hash. That operation requires
an exact state-3 receipt with version 1 and all other fields zero. A restored
receipt cannot establish preparation, or the reverse. Preparation must complete
before any creation job is launched. Existing/partial stages remain retained.

Creation additionally requires one 32-character lowercase hex operation key.
The manager runs `create` with null stdin; the Rust helper acquires its own
recovery lock. The wrapper accepts exit zero only with a state-1 receipt,
version 1, code zero, delivery 1, and positive canonical u64 ID, revision and
due timestamp. State 1 confirms durable timer ownership only. The manager must
retain its 60-second runtime, five-second stop bound and control-group cleanup;
the caller retains the operation key and treats every failed or missing reply
as incomplete. This wrapper does not launch that manager or retry creation.

Restoration success requires exit 0 and the pinned serializer's exact numeric state-2
receipt, with code/ID/delivery/due zero, version 1 and a canonical u64 revision.
State 1 is not completed restoration. Hash mismatch, helper error,
timeout, incomplete/malformed/extra output or invalid arguments report
`TIMER-RESTORE-INCOMPLETE` and nonzero; an outer timeout or utility failure is
also incomplete even without that marker. The marker is common to all three
operations; the caller records which operation it requested. Raw helper errors
are not printed.
The caller keeps the recovery obligation after any such result. Success
concerns that timer generation only, not units, voice readiness or speakers.

Twenty host tests use synthetic helpers and private stand-ins for Linux
hash/timeout/stat utilities. The stat stand-in models root ownership and the
trusted ancestors above a private host fixture; fixture modes, symbolic links
and hard links use real filesystem metadata. They exercise both timeout
argument lists and actual inherited file-lock identity, success/error/kill retention, invalid inputs,
numeric receipt bounds, malformed output and each path component’s ownership
and write permissions, operation-specific receipts, creation key/identity
bounds, preparation/creation timeouts and the creation helper’s own lock.
They do not execute GNU stat/timeout
on Linux or the ARM64 artifact. Actual manager dispatch/staging execution and
the exact frozen-kit device drill remain unverified. Existing run pins
continue to select the prior kit.

**Timer dispatch component (used by the protected recovery path).**
`lamp/timer-dispatch.sh WRAPPER WRAPPER_SHA BINARY BINARY_SHA GENERATION KEY`
checks the frozen wrapper's root-owned path and full hash, validates the
numeric keys and canonical binary path, then starts one named transient
service: `ee9784-timer-GENERATION-KEY`. The command uses `systemd-run --wait
--pipe --collect --service-type=exec`, User=root, RuntimeMaxSec=60s,
TimeoutStopSec=5s, KillMode=control-group, Restart=no and UMask=0077.
Password prompting is disabled. The service receives null stdin and stderr;
stdout carries only the wrapper's final numeric receipt. The manager runs
`timeout --signal=KILL 40s /bin/sh WRAPPER create BINARY BINARY_SHA GENERATION KEY`.
The child wrapper checks the binary path/hash before invoking Rust.

The dispatcher bounds its waiting client to 70 seconds; its caller must bound
the whole dispatcher, including path/hash work, to 75 seconds. It accepts
creation only when the waiting client exits zero and supplies exactly the
state-1 receipt, including the u64 bounds. Its public reply is two lines: a
`TIMER-CREATED GENERATION KEY` header, then that validated numeric receipt. Every other outcome reports
`TIMER-DISPATCH-INCOMPLETE`. There is no automatic retry or service cancellation
in this component. The caller must retain the operation key before dispatch
and keep the generation/ledger recovery obligation after a missing reply.
The Rust helper serializes creation with put-back and checks generation closure,
including a job that starts after put-back has begun.

A transient service is owned by the service manager; `--pipe` forwards standard
I/O without making it a scope or a session child ([systemd-run manual](https://www.freedesktop.org/software/systemd/man/latest/systemd-run.html)).
Client/SSH loss can close the reply pipe; this is incomplete communication,
not proof that the manager job ended or that no timer exists. The Rust helper
writes its result after its durable ledger work, and the wrapper writes its
public receipt after validating that result. Manager lifetime and client-loss
behavior still require the Linux drill.

Eight host controls inspect the exact command/properties and exercise the
real creation wrapper with manager/utility stand-ins and actual file locks:
success, malformed inputs/paths/pins, a busy creation lock, manager errors,
missing/wrong receipts and a client timeout after an early receipt. They
establish host command handling only, not real systemd ownership, Linux
process-group termination, or runner-death recovery. Rows without the recovery
artifact inputs retain the earlier path. The integrated candidate supplies
staging and saved-state/readiness admission; operational runner pins are unchanged.

**Watchdog timer restoration (13 December).** If the saved stage contains
`recovery-assets`, put-back validates the frozen timer wrapper and calls
`restore-shared` under 40 seconds with descriptor 9 inherited from the parent's
held lock. This happens before restoring units or moving the stage. Rust closes
the generation durably and reconciles retained creation, including refused or
lost host replies. The numeric completion is retained in `timer-restored.json`;
nonzero exit or timeout keeps the stage and watchdog obligation. A partial file
is never accepted after a failed command. A stage without these assets keeps
the legacy receipt path when no recovery artifact inputs were selected.

Arms and heartbeats refuse a generation marked closed even when a failed
put-back retains its stage. The watcher keeps running when a stage exists but
its recovery script is missing; a missing stage with remaining kit drop-ins
also refuses completion. The enclosing restoration bound still includes this
40-second step. The integrated budget and manager/readiness checks are described
below. Sixteen synthetic watchdog controls exercise the generated scripts,
alongside the legacy dead-man controls. These are host-only tests,
not Linux lifetime or measured recovery evidence.

An interrupted stage with no `receipts` path can finish put-back without invoking
partial recovery assets only when no kit drop-ins or unit-restoration obligation
exist. Preparation creates that ledger before timer creation; an existing ledger
with a missing generation still retains the obligation. Existing non-directory or
symbolic-link ledger paths also refuse this exception. The stage and any partial
assets are moved aside for inspection, never deleted.

**Early closure and retained attempts (review follow-up, 13 December).**
Put-back marks the stage closing and, when its receipt directory exists, closes
that generation under the shared lock before checking generation data or pins.
The stage-level marker also covers missing receipt metadata. Arms and heartbeats
refuse either closure marker, and an already-closing stage keeps triggering the
watcher regardless of a later lease timestamp. Rust subsequently validates and
syncs the existing empty generation closure; a failed wrapper cannot reopen it.
Each attempt gets a private, exclusive `recovery-attempt.*` directory for its
timer, state and readiness output, including partial/failed attempts. Retries
retain earlier evidence. Host staging's outer test observation allowance is
30 seconds; production wrapper/caller timeouts are unchanged.

**Saved-state admission (13 December).** A stage using the new recovery
assets now requires a saved `state-before.txt`, its frozen collector and
`state-compare.sh`. After unit/updater restoration, while still holding the
recovery lock, put-back captures state under eight seconds plus one second kill
grace and compares it under three seconds plus one second grace. Only complete,
validated, identical snapshots permit the stage to move aside. Missing files,
unknown mute, missing units/speaker cards, duplicate fields, malformed values
and differences keep the obligation. A person's changed mute or speaker setting
is observed and retained, never reverted to manufacture a pass.

The collector keeps all reported Speaker channels and distinguishes regular
runtime files from symbolic links (hashing the link target). Failed runtime
inventory does not emit the completion marker. The comparator requires six
active executable identities, one build, both speaker cards, known mute and a
bounded valid runtime-file inventory; output is numeric success only. Eight
saved-state/collector controls use private fixtures alongside the watchdog suite.
The protected baseline caller and current-invocation admission are described
below. None of these controls establishes device recovery.

**Recovery input readiness (13 December).** After saved-state equality,
new-asset put-back verifies the sealed `voice-ready.sh` wrapper, invokes its
pinned collector under an eight-second whole-command KILL bound, retains the
numeric observation and rechecks AB unit identities before moving the stage.
The collector establishes two progressing input reports tied to the current
service invocation. Failed/stale input, bad hashes and timeout keep the stage
and watcher; a retry observes readiness again rather than trusting an old file.
The generated-watchdog suite and eight standalone readiness-wrapper controls
cover this path with synthetic executables. This is not native acoustic or
Linux lifetime evidence. Baseline observation and manager quiescence are wired
into the candidate; their actual Linux behavior remains unverified.

**Recovery artifact staging (13 December).**
`lamp/recovery-stage.sh SOURCE GENERATION` accepts a protected incoming directory
and a 32-character generation. The caller already holds the recovery lock on
stdin, creates the protected stage directory and bounds this entire script to
60 seconds. The script checks root ownership, write permissions and links along
both paths and all five source files; their complete hashes are compiled into
the script. The inherited regular descriptor must match the protected fixed lock by device
and inode, and reassert its exclusive flock, before anything is created. Every
source is then checked before an exclusive `recovery-assets` directory is created. Files are copied at mode 0500 and checked again.

It then calls the pinned preparation wrapper under 40 seconds, inheriting the
same lock description. Only the exact state-3 receipt produces `RECOVERY-STAGED`
with the generation. Existing receipts/assets, partial copying, utility failure
and missing lock all refuse; partial evidence is retained, never adopted or
removed. It starts no units, manager job, readiness collector or fixture.
Eleven host controls execute the shell on private fixtures with the real wrapper,
synthetic artifacts and Linux-utility stand-ins. Linux execution remains unmeasured. The protected caller is described below.

**Manager quiescence and integrated budget (13 December).** Before
continuing restoration, new-asset put-back checks the generation's transient
creation services and queued jobs with `timer-idle.sh`. At most 64 service names
are accepted; each must be inactive/failed, have no main PID or job, and either
have no cgroup or an unpopulated expected system-slice cgroup. Queued creation or
AB/updater jobs, malformed/unread properties and populated groups keep recovery
incomplete. This reader sends no signal or cancellation and has an eight-second
caller deadline plus one-second kill grace. Its numeric receipt is retained.

The integrated path now allows 200 seconds for the entire restoration attempt,
including the 70-second lock wait, 40-second timer reconciliation, nine-second
manager read, nine-second state capture, four-second comparison and eight-second
input observation. This leaves 60 seconds inside the same bound for unit work,
file operations and overhead. The watcher is an explicit oneshot service with
`TimeoutStartSec` equal to the attempt bound, `TimeoutStopSec=5s` and
`KillMode=control-group`; its manager owns whole-group teardown even when an inner
client times out. These settings follow the [systemd-run property contract](https://www.freedesktop.org/software/systemd/man/254/systemd-run.html)
and [oneshot service timeout contract](https://www.freedesktop.org/software/systemd/man/254/systemd.service.html).
The proposed first-success budget is **600 + 30 + 1 + 200 + 5 = 836 seconds**,
leaving 64 seconds before 900. It is conditional and unmeasured; timer scheduling,
actual Linux lifetime and the complete device drill remain open. Earlier legacy
runs retain the 120-second attempt and their conditional 756-second estimate.
At most 64 private attempt directories are created per stage; exhaustion retains
all evidence and closure and refuses further work until reviewed intervention.

**Protected recovery caller (13 December).** Supplying both
`RECOVERY_TIMER_ARTIFACT` and `RECOVERY_VOICE_ARTIFACT` as host artifact files
selects the integrated path. It requires `AB=1` and `SPEAKER_OWNER=1`, whose
existing admission permits only the local speaker. Partial inputs refuse; no
inputs retain the earlier kit path. The executable drill must select both
reviewed artifacts and the local owner; existing operational runner pins remain
unchanged, and no run is authorized by this implementation.

`recovery_assets.py` reads single-link regular files with exact recorded lengths
and hashes, freezes their bytes plus the kit scripts and a strictly validated
baseline into a mode-0600 host upload, and invokes no artifact or transport.
Existing output/evidence is retained and refused. Artifact or baseline failure
fails the row's guard before staging. No host file path is embedded in the upload.
The root-side transaction validates fixed parent metadata, creates a private
incoming directory exclusively, decodes fixed file names and verifies each
payload hash. The saved state and collector are copied from that frozen input.

Staging retains the existing shared lock and overall 120-second transaction
bound. It arms and verifies the watcher, invokes preparation with a 60-second
caller bound, requires complete baseline state equality and fresh baseline input
readiness, then applies the updater hold. Only `STAGED-OK`, active watcher evidence
and one valid prepared generation permit exporting `EVAL_TIMER_GENERATION`.
The client uses the protected `recovery-assets` paths; stale inherited direct
or legacy generation settings cannot bypass this admission. Eight host controls
exercise input refusal, private payload transfer, generated shell ordering and
successful/failed generation export, alongside 19 client controls. These use
synthetic artifacts and commands. Linux staging, job lifetime and the measured
drill remain unverified; the drill card stays a proposal.

**Host timer client (13 December).** When
`EVAL_TIMER_GENERATION` is present, `run.py` routes only the fixed scene-D
450-second fixture through `timer_client.py`. An empty/invalid generation or
different fixture fails; it never falls back to Actions. Without this setting,
the existing Actions receipt route is unchanged. Other Actions calls are
unchanged in either mode. The row exports this variable only after its protected recovery staging succeeds.
Setting it manually does not establish a prepared stage.

The client exclusively creates a mode-0600 `LOG.timer-KEY.intent.json`, flushes
and syncs the file and its parent directory, and only then makes one transport
attempt. The record holds the generation, random operation key and full source,
binary, wrapper and dispatcher pins. These are correlation identifiers, not
credentials. It passes the fixed staged dispatcher a 75-second remote command
bound and gives the host transport 80 seconds. A client timeout is incomplete
communication; it does not cancel or prove termination of the manager job.

Exit zero, empty stderr and exactly two reply lines (at most 264 characters)
are required. The first must echo the retained generation and operation key; the
second must be the bounded numeric state-1 receipt. Missing/wrong correlation or
extra output fails before any owned receipt is persisted.
Duplicate fields, wrong operation/version, non-integers and out-of-range
identities fail. Before returning the existing numeric Actions-shaped envelope,
the client exclusively writes and syncs `LOG.timer-KEY.receipt.json` and its
directory. Any persistence failure fails the call and retains available files;
a partially written or unsynced receipt is not proof of completion. Nothing
retries creation, removes retained evidence or cancels a timer here. Restoration
still needs the lamp's retained generation ledger, even after a lost host reply.

Played result records include `timer_fixture` with the selected implementation
and pins when the setting is present. This is configuration provenance, not
evidence that creation, restoration or voice readiness succeeded. In particular,
a failed warmup may record the selection without ever creating a timer.
Nineteen host controls use injected transport and synthetic records; no SSH,
manager, lamp, playback or ARM64 executable is run by these controls. The
integrated candidate is host-tested; Linux lifetime, native audio and measured
runner-death recovery remain unverified.
The [runner-death drill card](RUNNER-DEATH-DRILL.md) is a files-only proposal
for exact-head integration review, not an executable run approval.

The updater's exact supported stable `ActiveState` (`active` or `inactive`) is saved;
transient/failed/unreadable states refuse staging rather than being collapsed to
inactive. Put-back restarts an originally active updater, explicitly stops an
originally inactive one and checks the resulting state. The stage moves aside only
after successful readback. A second successful put-back does not restart anything.
Errors/timeouts print `PUTBACK-INCOMPLETE`, return nonzero, retain the saved state
and keep the timer for retries; no success loan line is written before readback.
A partial failed attempt can already have removed drop-ins; retry is intentional.
Before moving any drop-in, put-back saves a unit-restoration marker. It clears
that marker by moving it into the recovery archive only after reload, restart
and matching found exe/environment readback.
Later receipt retries leave those verified units running; a retained marker or
changed readback requires another reload and restart. An unresolved receipt keeps
the stage and watchdog available for inspection and retry.

**Timer receipts (preparation for full recovery).** `lamp/call.sh` also supplies
`receipt begin|create|restore`, plus the AB `stage|dispatch|owned-create` path.
A timer call writes a pending intent under the
root-owned 0700 `/run/pai-eval/timer-receipts` before calling Actions, then saves
only the schedule store ID, timer ID, delivery and due time from the committed
response and readback. `run.py` uses it for its direct timer calls. Receipt files
contain no reminder text. A failed/uncertain create stops that run.

Both `lamp/restore.sh` and the AB lamp-side put-back clean these exact identities.
The latter finishes receipt cleanup before moving its stage aside. Cleanup reads
each item and uses Schedule's store/revision guard for cancellation. An item with
a changed delivery or due time stays as found, with incomplete recovery; a vanished
item needs no cancellation. A lost cancellation response is reconciled by reading
that exact ID on retry. Unknown, partial or pending receipts never become a zero
count. All files remain for inspection, with 64 receipts maximum; moving a completed
archive aside is a separate preparation step. A legacy `start-max-id` without the
new format marker also requires explicit preparation, not automatic adoption.
The helper has a 60-second RPC budget (10 seconds per call), inside the AB restore
attempt's existing 120-second timeout. A failed attempt retains the watchdog.

**AB creation owner.** Staging saves a 0400 worker and a random generation under
its root-owned 0700 `receipts` subdirectory. The runner must receive that generation
before starting a block; a missing or malformed generation stops staging. Its timer
calls ask for a transient `systemd-run --wait --collect` service with `Type=exec`,
60-second runtime and 5-second stop limits. The service belongs to the system
manager, has null standard input/output/error, and is not a scope or pipe tied to
SSH. The dispatcher waits at most 70 seconds, inside the runner's 75-second call
budget. Base64 transports the fixture arguments without systemd argument expansion;
it is encoding, not encryption. Receipts still contain numeric identity only.
See [systemd-run](https://www.freedesktop.org/software/systemd/man/latest/systemd-run.html)
and [service timeouts](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html).

The worker takes the put-back lock before the receipt lock and checks its generation
after acquiring it. Put-back closes the generation under the same lock before any
unit restoration. A queued old worker then exits without making a timer, including
after another stage replaces the old one. Each operation key can create only once.
The dispatcher returns only its persisted owned receipt; it never retries a failed
or timed-out create. Baseline runs retain their synchronous creation path.

**Remaining device validation:** the legacy Actions path can leave pending intent
requiring inspection after an uncertain backend commit. The integrated direct
Schedule path instead uses the reviewed guarded reconciliation ledger, complete
saved-state comparison and fresh input observation; it also requires the local
speaker owner. These remain host-tested candidate paths. Actual Linux systemd
and whole-process-tree behavior, native speaker-state recovery and an authorized
end-to-end SIGKILL drill on the exact sealed kit are still required. The integrated
836-second estimate and legacy 756-second estimate are conditional, not measured
recovery results. The drill remains a proposal and operational runner pins are
unchanged.

Local verification: `bash test_renewer_follows.sh`, `python3 test_deadman_bound.py`
`python3 test_reminder_receipts.py`, `python3.12 -B -m unittest -v test_timer_owner`,
and `bash dry-9784.sh`. The owner tests use a separate local manager and real
process groups: killing the dispatch group leaves the worker able to persist a
receipt, then exact cleanup succeeds. They cover generation close/replacement,
duplicate keys, a lost reply, simulated service timeout, and required runner
generation. The healthy local dispatch-to-owned-receipt target is under 5 seconds;
this is not a device latency measurement. The optional local
Schedule contract check runs with
`LAMP_SCHEDULE_TEST_BIN=/absolute/path/to/pai-schedule python3.12 -m unittest test_reminder_receipts`:
it starts that binary with a temporary
store, bus and socket, creates two synthetic timers, and checks exact-ID cleanup.
Actions is a stand-in in that check; Schedule's wire protocol and guarded Cancel
are real. The focused Python suite executes extracted generators and
the actual renewer/SSH wrapper against a local fake lamp; it covers repeated live
renewals with transport work, delayed/reordered samples, death during lock renewal
or clock sampling, stale/hard boundaries, stopped/active updater state,
idempotence, failed reload, stuck restart, wrong exe, updater readback failure,
shared restore lock, and a delayed arm after put-back. macOS adapters for GNU
commands are explicit test dependencies; they do not validate Linux systemd or
prove hardware recovery time. Logs for this run are `/tmp/core-deadman-*.log`.


```
LAMP=lamp-52e6 ./row-9784.sh sha                   # the kit's sha12: line 1 of V2's YES file
LAMP=lamp-52e6 PREFLIGHT_ONLY=1 ./row-9784.sh      # every read and guard, nothing changed
LAMP=lamp-52e6 [EMPTY_ROOM=1] ./row-9784.sh        # live, 22:00-07:00
LAMP=lamp-b028 AB=1 [PAIRS=2] ./row-9784.sh        # the interleaved A/B on Finn, same YES/turn/lock/night rules
./dry-9784.sh                                      # stubs only (dry/): writes dry-9784.txt
```

Kept in `~/lamp-rows/seventh-9784/` (`KIT_HOME`), never in a repo: the frozen copy `frozen/<sha12>/` (mode 0555; the
sha12 covers every `.py`/`.sh` of the kit but the tests and the DRY's), V2's `KIT9784-YES-<hex>` (line 1 = the sha12),
`posts.txt` (START/END lines) and `out-*` (log, results, state before/after). The turn line is
`~/lamp-rows/<hex>-next` (written when empty, refused when another's, our line 1 cleared at the end); the lock is
`~/seventh-watch/lamp-lock-keep.sh` (pinned 4595f83830aa: lamp-lock.sh plus KEEP in run mode; try, renew,
release; kept when the put-back fails). A put-back STOP writes its reason into `$LAMP_LOCK_KEEP` when set (run mode),
and replaces our turn line 1 with `PUTBACK-STOP row-9784: look at the lamp` (a builder's line stays below it): a kept
lock lapses 600 s after its last renew, so that line is the real hold. The put-back runs `lamp/restore.sh`
again and diffs `lamp/state.sh` before and after (build, running exe sha256 of the six units, every file under
`/run/systemd/system`, Speaker, live mute): any difference is STOPPED with the lock kept. Lamp-side scripts reach
pai-actions through `lamp/call.sh`, sent inline, so nothing is written on the lamp but `/run/pai-eval`.

**Quiet gate (8 Dec 20:10, the Lead).** Each block starts after 60 s with no heard line, checked every minute for up to 40 min (`run.py` `QUIET_WAIT_MIN`). Room talk pauses that block; only 40 min without a quiet minute VOIDs the run (rc 4). The wait comes before the block's `started`, so it is not part of `measurement.duration_s`, and per-hour rates leave it out on both arms.
