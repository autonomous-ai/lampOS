# Continuous integration

`.github/workflows/ci.yml` runs Go build/vet/tests, web build/lint, and Python
checks on pushes and pull requests. Python uses 3.12, matching the HAL runtime.

Run the Python source gate locally with:

```bash
python3 -B scripts/ci/check_python_syntax.py
python3 -B -m unittest discover -s scripts/ci -p 'test_*.py' -v
python3 -B -m unittest hal.test.test_route_contracts -v
python3 -B -m unittest discover -s runtimes/hermes -p '*_test.py' -v
```

The syntax gate compiles **every Git-tracked `.py` file**, including new HAL
routes, without importing hardware dependencies or writing bytecode. Add new
files to Git before running it locally. Invalid decorator syntax fails the
gate; a decorator that is syntactically valid but fails at runtime still needs
an import or behavior test.

The `/emotion` declaration contract also verifies that the registered POST
handler requires `EmotionRequest` and declares `EmotionResponse`. It catches
the historical misplaced decorator on `harness_blocks_sleep` even though that
source compiles. This is a targeted contract, not an import test of every route.

Embedded Hermes Python patches need a root-level `<patch_stem>_test.py` suite
under `runtimes/hermes/`. CI rejects newly embedded `*_patch.py` scripts or
scripts in `patches/` without a discoverable, non-empty suite. These suites
must apply patches to upstream-shaped fixtures, compile the resulting source,
verify repeated application, and check unsupported anchors. Compiling the
patch script alone cannot validate Python held in its replacement strings.

Channel configuration contract tests also run under `go test ./system/device`.
They check that empty and unrelated config updates preserve existing channel
settings, including new fields/channels discovered by the test. They do not
replace setup, credential delivery, or end-to-end channel tests in feature PRs.

Passing CI establishes the covered contracts, not freedom from all bugs or
compatibility with every future upstream Hermes revision. Changes to workflows
take effect when those changes are included in the tested branch/merge; an old
green run is not evidence that the new gates ran.

## lampOS Rust affected-package tests

The ARM64 workflow compiles and archives the whole workspace. Ordinary PRs
compare the merge commit's first parent with that merge, then run changed
workspace packages, all transitive normal/dev/build reverse dependencies, and
the mandatory readers `lamp-cloud`, `lamp-voice-eval`, and `lamp-update`.
Metadata membership, not the complete metadata package list, defines the graph.
Renamed dependencies and cycles are included. Realtime tests in those packages
still run; strict Clippy remains whole-workspace. Train PRs, pushes and full
manual runs keep their existing full-workspace coverage and publication gates.

The selector's full sentinel is `mode=full`, `args=--workspace`,
`filter=all()`. Selected output uses sorted `-p name` arguments and exact
`package(=name)` filters plus a sorted metadata member catalog for transport
validation. No empty selected plan is valid. Missing, malformed or contradictory
output runs all packages. A planner crash discards partial output and falls
back to full; build, regression-suite and test failures remain failures.

Binary NUL-delimited diffs preserve unusual paths. Deletions, renames, copies,
unknown statuses/owners, missing history, Git/Cargo errors, invalid metadata,
missing mandatory packages and empty diffs all run full. Manifests, lockfiles,
shared crates, deployment/configuration inputs, documents read by Rust and
cross-tree changes also run full. A Cargo failure does not enumerate packages
to recover. Summaries record exact revisions or `unavailable`, stable reasons
and escaped sorted path/status/package diagnostics.

Run `python3 -B -I .github/scripts/lampos-pr-crates-test.py` from the repository
root. ARM64 runs this dependency-free suite after checkout and before Rust
setup. Both ARM64 and Clippy admit changes to the selector and its tests.
The contract follows literal document reads in Rust through both workflow
admissions to full selector coverage, including attention, msgs, setup,
skill-format, skills and updates. The existing Rust `ci_paths.rs` guard remains;
both scans miss dynamically assembled paths, which must be registered explicitly.

Hosted Linux and selected-versus-full qualification are separate evidence;
local planner tests do not establish savings.

## Nightly full ARM64 qualification

`lampos-nightly.yml` belongs on the default branch, `lamp-voice`. At `0 19 * * *`
(19:00 UTC, 02:00 in Vietnam) it uses `actions: write` to dispatch
`lampos-arm64.yml` on `lamp-voice` with `full=true`. Its `start` job and manual
trigger preserve the historical dispatcher semantics. Full runs include realtime
tests and preserve the ARM64 workflow's existing failure issue reporting, which
can create or comment on an issue. The dispatched manual event does not satisfy
the push-only publish guard; no promotion sequence is supplied, so this dispatch
does not promote or mirror a release.

Adding this file does not prove that GitHub has registered or executed it.
Qualification requires observing the registered dispatcher and the resulting
full ARM64 run. Fork workflow registration and hosted execution remain separate
gates; this change does not alter repository settings or publish a release.

## V1 ownership observation (shadow only)

`scripts/ci/plan_jobs.py` reports a hypothetical full or selected job set beside
unchanged execution of all four V1 jobs admitted by `ci.yml`. The independent
`shadow-plan` job has no downstream `needs`, skip condition or output consumer;
its failure cannot prevent or replace imager, Go, web or Python checks. Existing
workflow-level path admission is unchanged. Go still runs build, then vet, then
test; image contracts, Python security/Hermes contracts and web build/lint remain.

For PRs, comparison is the exact merge commit against its first parent. Pushes
compare the exact event `before` and head commits. Missing shallow history or a
zero/missing revision produces a full plan, not an empty selection. Binary
NUL-delimited status records preserve both rename/copy paths. Empty or malformed
diffs, deletions/moves, unknown statuses/owners, root/shared/build/workflow inputs
and Git/planner errors select all four jobs. Reasons, revisions (or `unavailable`),
paths, statuses and owners are deterministic and escaped in the summary.

Ownership follows conservative directory contracts, not language extensions:
`system`, `runtimes` and `hal` include both Go and Python contracts; embedded
Python/shell/JavaScript/resources remain coupled to their Go owners. `system/web`
includes Go and web. Image-test inputs include imager; every `.py` change also
includes the repository-wide Python syntax gate. Manifests/lockfiles, configuration-named files, configuration/data formats
(JSON/TOML/YAML/INI/CFG), and shared robot, skill and document inputs select full. Unrecognized inputs
also select full. This is an explicit conservative map, not a complete dependency
graph: new dynamic or cross-tree readers require review before any future skips.

Run `python3 -B -I scripts/ci/test_plan_jobs.py` for dependency-free regressions.
The existing Python unittest discovery also runs them. Planner failure is only
observation; regression failures remain ordinary test failures. No measured
savings or equivalence to selected execution is claimed. Skipping jobs is outside
this change and would need separate evidence and approval.
