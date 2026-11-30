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
Normally all three binaries come from that checkout. For First's explicitly
approved 30 November P1-b re-apply only, retain the prior Eyes and Cloud binaries
and replace Voice from the new green, reviewed ARM64 run. `BUILD_HEAD` records
that new Voice CI checkout; a retained bundle README must name each binary's
actual source checkout, artifact and SHA256. The checksum file still pins exactly
the three supplied binaries. This exception does not authorize other mixed sets.
Bundle files must be owned by root and not writable by group/others. The
retention directory must be a **new**, absolute path below an existing root-owned
0700 parent, on the same filesystem as the restored state directories. Paths
use only letters, digits, `/`, `.`, `_` and `-`, without symlink ancestors.

The script requires Linux, root, Bash, systemd, `flock`, GNU core utilities,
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

Preflight checks both that exact unit-text directive (including `-+`) and the
effective single command, with `%n` expanded to that service and errors ignored.
Other paths, arguments, unit names, prefixes, resets, extra commands or mismatched
loaded/file views are refused before a service is stopped. Both views are retained
in the catalog. An existing environment-only `LAMP_SIMPLE_CALL=on` drop-in is
accepted and preserved; it does not replace the required onboarding/camera gates.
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
These checks do not exercise real
systemd namespaces, Linux `flock` or a lamp.
