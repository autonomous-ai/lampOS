# Played shell fixtures: offline Linux candidate for #9860

This lane composes the six frozen shell fixtures from
`7c9b0e9fde2bdcaad0c341d35c7c73d976b2036e` with the **unchanged** pidfd
lifecycle in `lampOS/tools/mocked_controls_ci.py` at
`17c00fededd953b6a6c30b031db6cbc1baf5a92e` (SHA256
`47e17e09f6df2a0b5707df6808d28cab0735119079eb959ea7f30ec60199baf0`).
The standalone entrypoint is `lampOS/tools/played_shell_ci.py`; it imports only
the parent's lifecycle, never its three-suite `main`, transcript gate or report.
A different/missing parent file fails before a child is launched. The parent
helper and its existing signal-free tests must be carried unchanged if absent.

This is a reviewable, unexecuted Linux candidate. Mocked controls and syntax checks
do not qualify Bubblewrap, hosted admission, pidfd cleanup on Linux, or suite
compatibility. The parent must inspect and qualify the hosted boundary before
calling this six-suite CI coverage. There is no passing HOLD, skip or partial mode.

## Exact observed contract

Only the following existing suites are allowed, in this order, with no arguments:

| Suite in `lampOS/tools/played/` | Outer assertion rows | Source scenario groups | Complete outer success transcript |
| --- | ---: | ---: | --- |
| `addon-say-test.sh` | none emitted | 9 | Exactly `addon-say-test: all passed` |
| `cut-in-keeps-test.sh` | none emitted | 7 | Exactly `cut-in-keeps-test: all passed` |
| `desk-kit-test.sh` | 15 | 4 | Exact ordered `ok   ` labels, then `desk-kit-test: 0 failed` |
| `full-look-row-test.sh` | 31 | 8 | Exact ordered `ok   ` labels, then `full-look-row-test: 0 failed` |
| `stand-in-test.sh` | 66 | 16 numbered groups | Exact ordered `ok   ` labels; no final summary |
| `stop-lines-test.sh` | none emitted | 7 | Exactly `stop-lines-test: all passed` |

An assertion row means one successful invocation of the suite's `check` function,
not a product PASS substring or a scenario. There are 112 emitted assertion rows
across three suites. The other three have 23 source-defined scenarios, whose
individual execution is not observable in their successful stdout. Never add
these metrics together as an assertion total. The 16 stand-in groups include five
iterations of the bad-path check; 62 static check sites produce 66 runtime rows.

`lampOS/tools/played_ci_gate.py`'s `EXPECTED` inventory lists every expected row. It is independent
of current checked-out test source, so deleting an assertion cannot silently
reduce the gate's expectation. Update the inventory only after reviewing a real
test-contract change. Labels include dynamic current username and mktemp root
only for stand-in; those are substituted from that suite's execution receipt.
Exact sequence comparison rejects missing, duplicate, replaced or reordered rows,
extra diagnostics, skips, outer FAIL lines, missing/duplicate summary markers,
CR/NUL bytes and an incomplete final newline. No blanket product-level FAIL scan
is used: cut-in-keeps' unheard case and stop-lines' silent/model/unfinished/quiet
cases intentionally assert failing product reports, captured inside the suite.

Source scenario groups are:

- addon-say: word-for-word, own-words, unsaid, refused, live, already, no-say,
  too-long, no-host. All `run` invocations check expected exit, supplied report
  substrings and no leftover fake drop-in; extra checks bind switching, quote,
  report creation, restoration and refusal-before-contact.
- cut-in-keeps: normal, unheard, no-switch, baseline, already, old, no-host.
  `run` checks exit, supplied report substrings and fake drop-in absence; normal
  additionally checks both switch arms, exactly one restore and report creation.
- desk-kit: stops (8 rows), die (4), other (2), one-trial (1). These test guard
  command construction and refusal/restoration, stopping before scene/audio use.
- full-look-row: healthy (9), loud (5), face (3), restore-once (3),
  restore-never (3), die (4), scene-fails (2), other-dropin (2).
- stand-in groups 1 through 16 respectively emit
  `15,4,3,3,2,6,3,1,1,1,7,5,3,3,6,3` rows. Checks cover isolated store/HOME,
  conditions and ExecStart, ownership/permissions, targets/plan, service and
  guard command construction, failure rollback, repeated setup, and cloud setup.
- stop-lines: normal, silent, model, unfinished, quiet, dropin, no-host. `run`
  checks expected exit/report substrings and volume set/restore. Extra checks
  bind turn-finished timing, no after-stop without an observed turn finish, and
  exactly one fake drop-in restoration.

## Audited source and dependency closure


All files listed below were read in full, including inline Python and every
heredoc fake. No real remote-command string was executed by the reviewed SSH
fakes: they match strings and synthesize local fixture responses.

| Suite | Reached repository code | Fakes and boundaries |
| --- | --- | --- |
| addon-say | `addon-say.sh` | Inline fake `lamp_ssh`; canned service/socket/session replies. The socket Python body is transmitted text, not locally run. Contrary to the older broad dependency note, this product does not source settings. |
| cut-in-keeps | `cut-in-keeps.sh`, `settings.sh` | Inline fake SSH/scenario/quiet gate. Scenario writes timestamps and JSON metadata, not a WAV. No real scenario or quiet gate runs. |
| desk-kit | `desk-kit.sh`, `settings.sh`, copied to a temporary directory | Inline fake SSH, sleep and osascript. `DESK_KIT_TAR=none`, `LOANS=` and forced preflight refusal avoid network, loans, scene/scorer and audio. `pgrep` and `pkill` are still reached. |
| full-look-row | `full-look-row.sh`, `settings.sh`, copied to a temporary directory | Temporary sibling SSH/scenario/quiet stand-ins and fake sleep. The product hardcodes sibling paths; `LAMP_SSH` alone would not intercept it. Product is zsh; fake scenario is Python stdlib. |
| stand-in | `stand-in.sh` | Absolute fake SYSTEMCTL/SYSTEMD_RUN, generated task scripts and harness-fixture, temporary units/remote/store. Native chown/stat act on owned fixture files. Tasks are checked for executable bits/flag text, not launched. Guards and harness wrapper are inspected as text, not executed. No settings dependency. |
| stop-lines | `stop-lines.sh`, `settings.sh` | All SSH/QUIET/SAY/PLAY/VOLUME/SOUND overrides supplied. Fake say writes text, fake afplay records text, fake osascript records volume; empty Funk file. Exported Bash sleep function is suite-owned. |

Additional product fallback closure read in full: `lamp_ssh`, `scenario.py`,
`quiet_gate.sh`, `desk_kit.py`, `hesitant.tsv`, all in the same played directory.
`scenario.py` and `quiet_gate.sh` call sibling `lamp_ssh`; its final exec is
absolute `/usr/bin/ssh`. Scenario and desk scorer can call absolute `/usr/bin/say`
and scenario calls `/usr/bin/afplay`. Desk scorer reads hesitant.tsv and optional
external AMI clips.tsv/WAV files; desk-kit can fetch a CDN/gsutil tar, open Chrome
and take screenshots. None of these fallback actions belongs to this lane.
A product dependency read here does not mean its behavior is covered by a suite.
No deploy units, Rust crates, compiled binaries, accounts or real media files are
required by the six supplied tests.


## Isolation and process ownership are separate

Each invocation of the parent's `run_suite` starts **Bubblewrap** with mandatory
`--unshare-user`, `--unshare-pid`, `--unshare-net`, `--unshare-ipc`,
`--unshare-uts`, `--die-with-parent`, no capabilities, and a non-root UID/GID.
`--unshare-all` is deliberately absent: its user/cgroup isolation is best-effort.
This lane does not rely on a cgroup namespace. There is no `--new-session`. The workflow installs Bubblewrap and zsh explicitly from the Ubuntu package repository; it does not relax host namespace or AppArmor policy. There is no
fallback if namespaces are disabled, Bubblewrap is absent, or any flag/mount fails.
The outer unreaped leader stays under the reviewed parent's ownership policy.
The outer runner redirects fd 0 to `/dev/null` for the parent call and restores it
in a finally block; no inherited host terminal reaches Bubblewrap. The unchanged
parent writes stdout/stderr to the suite log. Its pidfd cleanup is retained without
numeric process-group signaling. A PID
namespace limits the suite's intentional numeric child kills to that suite.
The desk-kit/full-look fakes' exact-child SIGKILL and exit-137 assertions are
unchanged. No blanket signal or sleep no-op is added.

The sandbox has a readonly root, a readonly `/src` containing only the 18
manifest files, private tmpfs `/tmp` and `/home`, minimal fresh `/proc` and `/dev`,
and empty `/run`. Only the required binaries are mounted individually at
`/usr/bin`; `/bin` points there. Host `/usr/lib` and optional `/usr/lib64`, plus
Perl's `/usr/share/perl` and `/usr/share/perl5`, are readonly runtime dependencies.
The only `/etc` files are generated passwd/group entries for the current UID/GID
and a files-only nsswitch configuration. Host HOME, `/etc`, `/run`, `/var`, `/opt`,
`/usr/local`, service sockets, SSH credentials, provider credentials, sound cards
and cameras are not mounted. The isolated `/dev` is Bubblewrap's minimal device
set, not the host device tree. No external network is shared.

This trusts the hash-reviewed fixture closure and the Linux tool/library supply
chain. It is not a general sandbox for arbitrary malicious PR code: repository
Python runner code executes on the hosted worker outside the fixture namespaces.
Use the ordinary unprivileged `pull_request` event, never `pull_request_target`.

Native pgrep/pkill are absent from the filesystem presented to suites. Both names
map to `played_ci_policy.py`; it never imports subprocess, inspects processes or
sends signals. It accepts only suite `desk-kit`, exactly two arguments:

```text
-f user-data-dir=/tmp/played-desk-kit/desk-kit-face-chrome
```

Accepted calls return 1 (no match) and append structured records to a separate
process-policy log. The required order is `pgrep, pkill, pgrep, pgrep, pkill`:
preflight/put-back in `stops`, preflight before the intentional death in `die`,
no call in `other`, and preflight/put-back in `one-trial`. Unknown tool, suite,
arguments, extra arguments, altered profile or extra/missing/reordered calls fail.
This fake establishes only that no face process is present in the isolated
fixture; it does not test live browser discovery or cleanup.

Every denied tool, including `/usr/bin/ssh`, `/usr/bin/say`, `/usr/bin/afplay` and
`/usr/bin/osascript`, is mounted as the same executable deny logger. `/bin` aliases
those guards; other Mac application/system paths are absent. Suite-owned fakes
at temporary absolute paths remain available. A denied command logs and exits
97, and any log hit fails even when a product swallows that status. A PATH-only
wrapper would not meet this boundary. The frozen full-look sibling replacements
and stop-lines explicit overrides are preserved.

## Prerequisites and resource policy

Use a non-root Linux worker with Python >=3.12, pidfd_open, pidfd_send_signal,
waitid/WNOWAIT, SIGCHLD at SIG_DFL, CPU affinity APIs, merged `/usr`, Bubblewrap
with the listed namespaces enabled, Bash, POSIX sh, zsh, Python and Perl stdlibs,
shasum, and every utility in the runner's `REQUIRED` list. Binary resolution is
restricted to `/usr/bin:/bin`; inherited PATH is not consulted. The runner does
not install packages, escalate privilege or relax namespace settings. The hosted
Ubuntu 24.04 tool inventory/user-namespace policy still requires qualification;
a missing prerequisite is a hard failure, never a skipped suite.

Start at nice 19; the runner checks it and restricts affinity to at most two
available CPUs. Every pool in `POOLS` is the numeric string `2`. Suites run
sequentially, each under the parent's 180-second deadline; the job has a
25-minute limit. Suite env starts empty via Bubblewrap `--clearenv`, with only
PATH/HOME/TMPDIR, locale/timezone, ZSH, offline/resource settings and the exact
suite identity. No inherited LAMP/PLAYED/FAKE overrides, credentials, startup
hooks or exported functions enter. Internal fake overrides, and stop-lines'
exported sleep function, are kept in suite descendants.

## Source and evidence gates

`played_ci_sources.json` binds all 18 audited paths, modes, Git blob IDs and
SHA256 values. The runner checks source bytes and executable modes before any
child, copies only this closure, mounts it readonly, and rechecks both original
and snapshot afterward, including on failure. A modified fixture requires source
review and an explicit manifest update; the contract is not derived from the
new test's emitted assertions. Do not merely refresh hashes to make CI green.

The evidence directory must not exist at startup. Receipts, main stdout/stderr
logs, commands, dependency paths and final verification are outside all suite
mounts. Only each suite's two individual canary files are writable bindings;
these canaries are not an adversarial attestation mechanism against malicious
code. Original inputs and runner/helper/gate/policy/manifest hashes are bound to
the receipt. The exact 40-hex checkout revision is captured with `git rev-parse
HEAD`, including a PR merge preview, alongside the workflow run ID and attempt.

A successful `execution.json` requires exactly six ordered records, executed=true,
integer exit 0, no timeout, successful cleanup, duration in (0,180], nice=19,
pools=2, matching source-before/source-after maps, matching runner input hashes,
and the reviewed parent identity. The parent's normal return is the cleanup
contract; exceptions keep cleanup false and cannot produce success. Cleanup
qualification remains the parent's Linux test obligation, not proof from a flag.
The runner stops at the first failure and retains an incomplete/failing receipt.
Unknown/missing receipt keys, duplicate JSON keys, missing/duplicate/reordered
suites, boolean statuses/counts, stale identity, nonfinite duration, nonempty or
missing canaries, wrong process-policy sequence, symlink/nonregular evidence,
log-hash mismatch, or transcript drift fail closed.

Stand-in's username comes from the isolated passwd mapping; its actual mktemp
root is extracted from its emitted bad-path assertion and restricted to
`/tmp/played-stand-in/tmp.<alphanumeric>`. Every expected label is then checked
with the same root. `verified.json` is created only after the complete gate.
Uploads preserve complete logs and receipts on success or failure for 14 days.
No historical Mac log is promoted to fresh execution evidence.

## Matching workflow inputs

Both PRs targeting `lamp-voice` and pushes to `lamp-voice` use exactly these paths;
manual dispatch takes no inputs and invokes all six:

```text
lampOS/tools/played/**
lampOS/tools/mocked_controls_ci.py
lampOS/tools/test_mocked_controls_ci.py
lampOS/tools/played_shell_ci.py
lampOS/tools/test_played_shell_ci.py
lampOS/tools/played_ci_*.py
lampOS/tools/played_ci_sources.json
.github/workflows/lampos-played-shell.yml
.github/scripts/**
.github/actions/**
lampOS/docs/ci-played-shell.md
```

The entire played directory includes fixtures/fallbacks. Shared scripts/actions
remain conservative inputs. No matrix, glob suite discovery or optional mode is
used. Matching controls cover rename old/new paths and exclusions, but do not
establish GitHub registration, diff generation or hosted trigger behavior.

## Validation and remaining qualification

Safe commands (run from the assembled checkout, at nice 19 with numeric pools 2):

```sh
nice -n 19 python3 -B -I lampOS/tools/test_mocked_controls_ci.py
nice -n 19 python3 -B -I lampOS/tools/test_played_shell_ci.py
nice -n 19 python3 -B -I lampOS/tools/played_ci_gate.py --selftest
```

These controls mock process/signal/network APIs; they test all 112 assertion
rows and three markers, receipt/schema/hash/canary corruption, prerequisite
refusals, source/mode drift, strict fake process arguments, boundary argv, and
modeled success/nonzero/timeout/cleanup/cancellation paths. Mocked success is
synthetic, not a shell execution. Syntax checks use only bash/sh/zsh `-n` and
Python compile; never import scenario.py, which calls its live main at import.

Before acceptance, the parent must run the composed candidate on isolated Linux
and retain six full logs and receipts, verify absolute fallback denial, source
readonly behavior, no host credentials/services/devices/network, and no surviving
owned descendants after normal exit, injected failure, timeout and cancellation.
Check both intentional 137 cases, all 112 rows and three terminal markers without
weakening a test or count. No device, SSH, sound, model, remote guard/service,
build, deployment or account behavior is qualified by this lane. The three
marker-only suites still do not expose per-scenario progress.
