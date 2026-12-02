# Local operator kit for the setup walk

`tools/setup-walk-trial.sh` prepares the pinned Eyes/Cloud/Voice build for the
owner-approved, default-off trial described in
[setup-required-face-trial.md](setup-required-face-trial.md). It is run by the
authorized lamp holder **on that lamp**. Preparing this kit does not install it,
authorize another lamp, merge the branch or qualify recognition quality.

## Supplied bundle and preflight

Use an absolute bundle directory containing exactly the required inputs:

| File | Required contents |
| --- | --- |
| `BUILD_HEAD` | The actual authorized source commit, 40 lowercase hex characters. |
| `SHA256SUMS` | Exactly three ordinary `sha256sum` lines, for `lamp-voice`, `lamp-eyes` and `lamp-cloud`. |
| `lamp-voice`, `lamp-eyes`, `lamp-cloud` | The gate-passing Linux binaries, with source provenance as below. |

The operator verifies the build provenance, passing gates and authorization
before supplying the bundle. For this trial, the first builder's 29 November
15:34 decision on #8971 permits installation while the two reads run alongside;
neither a merge nor a train is authorized before those reads. A checksum is an
integrity pin, not proof of a gate, review or installation authorization.
The script copies and verifies the supplied pins; it invents no build ID.
All three binaries come from that checkout. The original-bank correction needs
updated Eyes and Voice together. First restored the unasked, looping trial on
30 November at 08:47 and cancelled the 09:00 run. A new matched bundle and fresh
authorization are required for another run. Keep a bundle README with the actual source checkout, artifact and
each binary's SHA256.
Bundle files must be owned by root and not writable by group/others. The
retention directory must be a **new**, absolute path below an existing root-owned
0700 parent, on the same filesystem as the restored state directories. Paths
use only letters, digits, `/`, `.`, `_` and `-`, without symlink ancestors.

The script requires Linux, root, Bash, systemd, `busctl`, `flock`, GNU core utilities,
`diff`, `find`, and `journalctl`. It checks the actual effective services and
refuses alternate command/state paths, unknown pre/post hooks, existing namespace
bindings, and unreviewed environment files. Cloud's existing product pre-hook
may only stop an already inactive or absent `os-server.service`; an active
legacy service blocks this kit before any service is stopped.
The only accepted `ExecStopPost` is the product's single exit-note hook on each
of Eyes, Cloud and Voice, installed by `lamp-update` in `exit-note.conf`:

```ini
ExecStopPost=-+/opt/lampOS/cloud/current/lamp-cloud exit-note %n
```

Preflight requires `NeedDaemonReload=no` before using unit text. It checks that
exact directive (including `-+`) and reads the complete effective command through
the typed `ExecStopPostEx` D-Bus property: exactly one command, the three exact
arguments with `%n` expanded, and exactly `ignore-failure` and `privileged` flags.
Absence of a hook is accepted only when both loaded views and the disk directive agree
with an explicitly typed empty array. The read-only `busctl Properties.Get`
call has a five-second reply deadline. Unknown/unavailable evidence fails closed.
Other paths, arguments, unit names, prefixes, resets, extra commands or mismatched
loaded/file views are refused before a stop or `PREPARED`/`BACKUP_COMPLETE` marker.
The catalog retains `.stop-post`, `.stop-post-ex` and `.need-daemon-reload` for
each unit, alongside its disk definition. This deadline is not measured service
startup or interaction latency. An existing environment-only `LAMP_SIMPLE_CALL=on` drop-in is
accepted and preserved; it does not replace the required onboarding/camera gates.

Voice also needs one flag-free typed `ExecStartEx` command, one disk `ExecStart`,
and exact agreement between loaded and disk argument arrays. Exactly one
`--turn-taking duplex` or `--turn-taking v1-baseline` must be present: these
policies retain the original input/playback history used to authorize setup
controls. Missing, `VadOnly`, unknown, duplicate or conflicting policies fail
preflight, as do unavailable typed evidence and unreviewed complex arguments.
The only accepted expansion is `${INVOCATION_ID}` in the product session path.
These refusals precede `PREPARED`, service stops and `BACKUP_COMPLETE`. The
catalog keeps the raw `lamp-voice.service.exec-start-ex` and selected
`lamp-voice.service.turn-taking`. The extra read has a five-second deadline;
this is not a measured device latency result and changes no runtime default.

The existing product setup must be
complete (`/var/lib/lampos-setup/done`). Voice must already have its usual
onboarding and camera-permission gates. Cloud needs its existing
`LAMP_CLOUD=on`, `LAMP_APP_ONBOARDING_DONE=on` and `StateDirectory=lampos-cloud`.
The updated Cloud adapter advertises the six steps and forwards their asked and
ended events; retaining an old Cloud binary would omit that part of the walk.
Models, camera configuration, service
accounts, controls, skill services and the Who endpoint remain those of the
installed product. Stop concurrent updates, app setup edits and other trials
for this attended window; the kit does not disable those services itself.

## Apply and restore

For example, after creating the private parent and placing the reviewed bundle:

```sh
sudo bash /absolute/reviewed/setup-walk-trial.sh apply \
  --bundle /absolute/reviewed-bundle \
  --state /var/lib/lampos-trials/setup-walk-unique
```

The script records all three prior active states and effective unit definitions,
stops Voice, Cloud and then Eyes, and copies these quiescent paths before any switch,
binary binding or restart:

- `/var/lib/lampos-setup` — the installed setup service's actual durable state;
- `/var/lib/lampos-eyes` — legacy gallery, v2 sidecar and other persistent Eyes state;
- `/var/lib/lampOS/voice/onboarding` — progress, mailboxes and required-face checkpoint;
- `/etc/lampOS/person` and `/etc/lampOS/setup` — optional name and setup configuration.
- `/var/lib/lampos-cloud/onboarding-done` and `/var/lib/lampos-cloud/onboarding-step` — only Cloud's two setup delivery markers.

An absent directory or marker file is recorded as absent. Cloud's other state,
including a rotated broker credential, remains in place. The backup, copied kit, supplied
manifest, original binary hashes, unit definitions, command receipt and phase
markers stay in the private retention directory. The space check allows three
copies of the initial state plus a 256 MiB reserve; monitor additional trial
logs separately.

Only three uniquely named `zz-setup-walk-<run-id>.conf` files are added under
`/run/systemd/system/<service>.d/`. Eyes and Voice enable `LAMP_ONBOARDING_WALK_V2=on`;
Cloud reads the resulting Voice heartbeat and needs no additional walk switch.
Each binds its pinned binary over the existing executable **inside that
service's mount namespace**. No `ExecStart` override is used, so its arguments,
expansion and service identity are preserved. This uses systemd's documented
[unit-specific read-only bind mounts](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html#BindPaths=).
Installed binaries, `current` symlinks and all other drop-ins are untouched.
Eyes, Cloud and then Voice start for the trial; `/proc/<MainPID>/exe` hashes,
the actual process gates and Cloud's state directory must match. This checks
process startup, not broker connectivity or app delivery. Each service transition has a 30-second observation
bound. This is not a measured device startup or interaction latency result.

The kit does not erase progress or fabricate a new walk. If setup was already
completed, use the approved confirmed start-over flow. Follow the separate
trial protocol for consent, cases and observations.

The exact one-command restore is printed on apply:

```sh
sudo bash /var/lib/lampos-trials/setup-walk-unique/kit.sh restore \
  --state /var/lib/lampos-trials/setup-walk-unique
```

Restore uses the exact retained kit version, stops all three writers, retains
local journals, moves each trial-mutated state path into `posttrial/`, then
copies its verified baseline back. Initially absent paths become absent again
through the retained move. It preserves
failed/interrupted copy fragments on retry. Its own drop-ins are moved into
`removed-dropins/`, never discarded; changed foreign content is refused. After
checking the original units and installed binary pins, each service returns
to its recorded active or inactive state. A finished restore is idempotent.
An apply failure after preparation attempts this same restore automatically.
A restore failure stays visible and retains all evidence for the next call.

## Limits and retention

All originals and posttrial state remain local and private; never upload
templates, names, identities, private journals or session files. This kit
does not record new camera/audio media. Existing Voice sessions and ordinary
skill/memory state outside the five directories and two Cloud marker files remain in place; they are **not
reverted**. Use the product's tested forget flow before ending a consenting
person's trial; restoring a backup is not an erasure operation.
On an explicit forget request, the lamp holder also follows the
[trial erasure protocol](setup-required-face-trial.md#retention-decision-and-rollback)
for baseline, interrupted-copy and posttrial copies, and checks the canonical
v1 copy separately. Do not execute this retained restore against a pre-erasure
baseline: it would reinstate data. The kit does not perform cross-copy erasure;
the operator reviews a new baseline and hashes before another run.
Restoring local Cloud markers cannot retract events already delivered to the
app or broker; this kit does not roll back remote state.

A reboot removes runtime drop-ins but does not restore state. Run the retained
restore before resuming ordinary use. An updater or another operator changing
the installed build/configuration causes restore to fail closed with services
stopped; reconcile that separately without deleting the retained trial.
The kit does not claim to recover a storage device that has failed or securely
erase flash. Linux mount behavior, real service startup, caller qualification,
camera/privacy behavior and end-to-end latency still require the authorized
lamp run.

## Local generated checks

```sh
bash -n lampOS/tools/setup-walk-trial.sh lampOS/tools/setup-walk-trial-test.sh
bash lampOS/tools/setup-walk-trial-test.sh
```

The test script supplies a marked fake filesystem and its own mocked
`systemctl`, `journalctl` and failure-injection copy command. This mode cannot
fall back to host service control. It retains each generated fixture and log,
and exercises normal restore, prior inactive services, originally absent
directories, wrong pins/paths, failed backup/start, interrupted restore,
modified drop-ins, symlink refusal, all three binary pins, Cloud startup and
marker-restore failures, absent marker files, preserved rotated credentials,
an active legacy service, extra or unknown Cloud pre-hooks and startup post-hooks.
They also cover the exact product exit-note hook on all three services with the
simple-call environment override, retained apply/restore, and per-service refusal
of changed hook paths, unit names, arguments, flags, extra commands and stale views.
Voice policy checks cover the exact product command, both supported tracked
policies, missing/duplicate/conflicting policies, untracked input, malformed
typed commands, loaded/disk disagreement and unreviewed argument expansions.
These checks do not exercise real
systemd namespaces, Linux `flock` or a lamp.
