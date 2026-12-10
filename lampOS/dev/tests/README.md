# Kit conformance (#9421)

This checks the public `lamp` Python API against a bridge. The operator runs it
from the laptop in the lamp holder's test window, after installing the kit from
GitHub as the [guide](../README.md) describes. `pip install lamp` from PyPI is
not this project.

```sh
python conformance.py lamp-xxxx.local \
  --live-topic body/joint_states --live-topic mic1/audio \
  --report run-001.json
```

Run from this directory, or give the script's path. The script prints one line
per check and exits 1 if any check fails. Do not pipe it through a command that
hides its exit status. The JSON report must be a new file; an existing file is
refused before connecting. `--help` never connects.

This run speaks “Hello”, asks for one nod and the product's short “about” help,
and sends a no-face gaze sample. It reads volume/status/catalogs without changing
settings, reminders, memory or files. It asks each model/agent to reply “OK”
without tools. The agent may keep its ordinary task record. A timed-out agent
request may continue on the lamp; the runner does not claim it cancelled that
work. Physical clearance and the lamp holder's test window still apply.

For a holder window permitting only one spoken word and one nod, add
`--limited-live`. This sends `Hello` and `gesture: nod` once each, and runs the
read-only status/catalog/model requests. It does not publish a test topic, clear
gaze, invoke the speaking help skill, or start a slow agent task. Those four
checks are recorded as `FAIL not_run_read_only_scope`, so the run exits 1 and
cannot be mistaken for complete conformance. No automatic retry follows a
speech or nod failure. The ordinary full-run behavior is unchanged.

## Coverage

`python coverage.py lamp-xxxx.local` (or the address `lm sim` prints) says, by
group, how many of the reference's topics that lamp lists, which spoke in 5 s and
whether their fields are the documented ones, and which services it lacks. It only
lists and listens: nothing is published or called, no message is printed or kept,
and sound, pictures, and topics that carry people's words, faces or memory are
not listened to, only checked as listed. "Listed" is not "served": a subscriber
alone puts a name in the list, with the type `json`, so those not heard are named
apart. The lamp run of goal 1 is written up in
[goal1-lamp.md](goal1-lamp.md); the same measure through ROS 2, by `ros2_coverage.py
--groups` (and `--call-all --virtual-lamp`, for a virtual lamp only), in [goal1-ros2.md](goal1-ros2.md).

## What the verdict means

- Every advertised topic is listed and subscribed, including topics appearing
  during the observation window (three seconds by default). Samples are counted;
  their payloads are discarded. A topic with no samples is `QUIET`, not proof of
  delivery and not automatically a fault: event topics can be quiet. Name the
  streams expected to be live with repeated `--live-topic` options; each must be
  advertised and deliver at least two samples. One kept value is insufficient.
  The bridge's advertised inventory is the scope; this does not independently
  prove that its inventory equals every topic in the lamp's bus directory.
- A fresh `dev/tests/conformance/run_<random>` topic is created. After it becomes
  advertised, a new nonce is published and its exact JSON must be read back.
  The seed/kept value cannot satisfy this check. The small test topic remains in
  the bus; the kit currently exposes no delete-topic operation.
- All fourteen services from #9418 are required. Missing services fail even if
  all advertised services work. An extra service without a reviewed safe fixture
  also fails; the runner does not invent a request to it. The newer integrated
  bridge adds six `apps/*` services; this runner reports all six as explicit
  uncovered failures. Their deploy/start/logs/stop/remove lifecycle is tracked
  separately in `COVERAGE.md`; no app is created by this runner.
- A reply must match its service's success shape. An error-shaped JSON response,
  dropped/refused speech, blank fast answer, missing slow final answer, or a
  timeout fails. `think/slow` uses the library's task-correlated helper and counts
  its progress callbacks; job admission alone is not completion.
- Body replies of `sent: true` prove only datagram delivery. They do not prove
  that the body accepted or performed the request. Observe the nod separately
  in the physical-lamp record. Likewise an HTTP response is not a Mirror UI pass.

| Service | Request / success evidence |
|---|---|
| `voice/say` | `Hello`, expiry 5 s; `outcome: spoken` |
| `body/mood` | `gesture: nod`; `sent: true` (transport only) |
| `body/gaze` | `face: null`; `sent: true` (transport only) |
| `actions/call` | `volume_level`, empty args; `ok: true` and a `level` object with unsigned byte integers `volume`, `raw`, `max_volume` |
| `actions/tools`, `skills/tools` | empty request; tools array |
| `skills/call` | `lamp_help`, topic `about`; `ok: true` (RPC result) |
| `schedule/call` | `op: status`; store id and numeric item count |
| `memory/call` | `op: status`; `ok: true` and a people array, never printed |
| `eyes/who` | `list: true`; people array, never printed |
| `tasks/call` | `op: status`; store id and summary |
| `think/fast` | fixed one-line prompt; nonempty text |
| `think/slow` | same bounded prompt; nonempty final answer |
| `lamp/socket` | one status line to `/run/lampos-tasks/request.sock`; one valid task-status reply, no timeout |

Requests are grounded in the bridge service adapters, `crates/actions/src/lib.rs`
(`volume_level`), `skills/faq/skill.toml`, schedule/memory/tasks protocols and the
body gaze contract. No arbitrary caller-provided socket or mutation is selected.

Each call's `elapsed_ms` is host monotonic time from the public API invocation to
its return or exception. Publish/readback timing starts after topic discovery,
immediately before opening the listener; it includes subscription and the new
publish/readback, but not first-topic advertisement. These are diagnostic host
boundaries, not acoustic latency, motor response, or proof of the approximate
one-second fast-model target. Call timeout defaults to 10 s; slow completion to
90 s. Topics are capped at 256; callback queues at four samples per topic.

Reports contain names, counts, verdicts and timings, never room/model payloads,
face identities or error text. The CLI suppresses the SDK's free-text status
logger and reports exception classes. The Python `run()` helper controls its own
output only; an embedding caller owns its logging configuration.

## Host checks and CI

The dedicated `.github/workflows/lampos-dev.yml` runs Python 3.10 on Ubuntu and
Python 3.12 on Ubuntu/macOS. It exports `lampOS` outside the parent checkout,
builds and installs wheels without editable/source-path imports, runs package
and conformance tests plus the hackathon starter tests in `dev/examples/tests`
and exact beginner tutorial programs in `dev/tutorials/tests`,
plus the showcase test modules in `dev/showcase/tests` against their local
fake lamp. The Python jobs provision Node 22 for the `hello.mjs` examples.
Example and showcase reports must contain cases from every `test_*.py` module
and no skipped, failed or errored cases; a missing suite is not a pass.
Their JUnit reports are retained as `kit-required-cases-*` artifacts for 14 days,
including reports from failed attempts.
These fixtures do not use a lamp, physical sound, a camera or a model service.
The showcase fake uses monotonic deadlines for its 100 ms sensor ticks, accounting
for time spent emitting messages. After an overrun it discards accumulated
deadline debt; quiet senses still advance the schedule. It cannot guarantee
cadence through sustained host or send stalls. `test_fake_lamp.py` checks this
with a virtual clock and bounded emit delays, without constructing a bridge or
starting threads. The dance program's sample thresholds and test deadlines are
unchanged.
The workflow also checks that the package owns only the `lamp` namespace
and installs only the kit’s `lm`/`lampctl` commands, never the old SDK’s `lamp` command. The old SDK and its workflow are not changed or
used. The 3.12 jobs also build, lint and test `dev/bridge` and exercise it on
loopback. Existing workspace ARM64 and Linux Clippy remain required.

The host bridge jobs install Rust 1.96.0, Clippy and rustfmt into a fresh
`RUSTUP_HOME` at `$RUNNER_TEMP/kit-rustup`, exported to subsequent steps through
`GITHUB_ENV`. This avoids partial toolchains supplied by the runner image
(#9931). An existing directory is refused before installation; the job does
not repair or remove the image's toolchain. Installation errors still fail
the job, and all bridge formatting, lint, test and build checks remain required.

```sh
python -m pytest -q dev/tests/test_conformance.py
LAMP_BRIDGE_BIN=/absolute/path/to/lamp-bridge \
  python -m pytest -q dev/tests/test_bridge_client.py
```

The second suite uses the installed `lamp` package, the real Rust executable,
short private temporary Unix-socket paths, loopback TCP and fake local service
producers. The fixture overrides the runner's `lamp/socket` path with its own
fake Tasks socket and rejects any other socket target before forwarding; the
bridge's `--run` alone does not remap an absolute `lamp/socket` path. Both Tasks
status routes must reach that fake producer. The manual runner retains its
real-lamp default. Missing executables fail, never skip. It proves HTTP transport,
advertisement, nonce readback, voice/fast forwarding and refusal of missing
producers. It deliberately lacks a real agent and cannot qualify successful
slow-agent execution, camera/mic hardware, movement or Mirror's rendered UI.
Negative controls separately cover missing services, malformed/error replies,
wrong nonce, inventory problems, live-topic silence, privacy and CLI exit codes.
Memory controls reject missing/non-array `people`; volume controls reject
missing/non-object `level` and missing, boolean, non-integer or out-of-byte-range
Level fields, even when `ok` is true. The current native bridge intentionally
closes `memory/call`: native tests require its explicit ServiceError and zero
contact with even a valid fake memory producer. Memory reply-shape controls run
on the unit fixture; this does not request reopening the service. Full conformance
still reports the unavailable required service as FAIL. Good fixtures use the native Level shape
from `crates/actions/src/sound.rs` and the status reply from
`crates/memory/src/protocol.rs`.

## First-time walkthrough record still required

Use a fresh macOS machine and a fresh Linux machine, with the installed bridge
on the authorized lamp. Record OS/Python versions, exact source and installed
build identities, developer-mode steps, `.local` resolution, macOS Local Network
permission, opening Mirror, the first program and the conformance command's exit
code. Note every manual correction and retry. Observe the camera, microphone,
captions, nod and slow answer, rather than treating fake fixtures as those
observations. Post stumbles on #9418 and progress/results on #9421.

Not shown by host tests: a clean OS walkthrough, an installed lamp, real agent
completion, functional camera/mic, physical actuation, a rendered Mirror UI,
network discovery at the venue, or end-to-end interaction latency.

The native fixture sets `LAMP_BRIDGE_APPS` to its private temporary directory.
The integrated bridge can resume deployed apps during startup; host tests must
never read or resume the system app store, even when they make no apps calls.

On the integrated slow adapter, the full host run makes three private Tasks
status requests: tasks/call, slow preflight and lamp/socket. The deliberately
incomplete status stub fails preflight before prepare/confirm; no task starts.

The light-claim clock test controls only the light arithmetic's clock reads. It
checks exact timestamps with preparation and expression-stamp read delays,
including a 19 µs preparation delay; the fake's fixed lamp stamp need not
advance by the time spent preparing a request. Caller transport deadlines, transport threads and polling
keep real time; an expired-call control rejects any wait. The request, release and duplicate-release assertions still
use the local bridge. This removes a scheduler-dependent lower bound without
changing the product duration, deadlines or tolerance. It does not qualify
clock accuracy or long read/lock delays on a real lamp.
