# Timer recovery artifact

13 December 2026, #10173. The separate `lamp-schedule` example in #10428
through #10432 provides numeric observation, manager-owned fixture creation,
retained ledger restoration and preparation/restoration under the caller's lock.
Its contract is in the selected source's
`lampOS/docs/schedule.md`. This artifact is a local integration candidate;
the existing kit and runner do not invoke it.

## Source-only build

`build-timer-recovery.sh SOURCE_COMMIT ABSOLUTE_NEW_OUTPUT_DIR` archives
only that commit's `lampOS` tree into a temporary directory outside the
repository. The archive command is anchored at the repository root, so invoking
the builder from a nested tools directory archives the same full source tree.
The source must include the example, restoration module and preparation
module before an output directory is created.
The archived toolchain selects Rust; its `aarch64-unknown-linux-musl` standard
library must already be installed. The builder uses its bundled `rust-lld`
for the Rust link and Zig's `aarch64-linux-musl` compiler/archive tools for
bundled SQLite. No host SQLite archive is substituted. Cargo uses `--locked`
with a fresh temporary target directory. Rust and SQLite C source paths map
the archive to `/source/lampOS` and the resolved Cargo home to `/cargo`.
The temporary source and target are
removed on exit.

The new output directory contains `recovery-timer` (static ARM64 ELF),
`RUSTC`, `ZIG`, `build.log`, `MANIFEST` and a `READY` marker written last.
The manifest records the source commit/tree, target, builder-script hash,
binary hash and byte count. Compiler versions remain beside it. Failed
builds retain their diagnostics but have no READY marker. Existing outputs
are never reused. Binary artifacts stay outside Git.

The builder checks the ELF architecture/static-link description and hashes
the copied executable. This is a source-only cross-build on the Mac, not
Linux execution, device latency evidence or a claim of byte-identical
independent rebuilds. It uses the local Cargo registry/cache and installed
compiler tools; it is not a hermetic toolchain distribution.

Host controls: `test_timer_recovery_build.sh SOURCE_COMMIT` exercises six
argument/output admission cases and an injected Cargo failure. It verifies
the archived Cargo files/example from a nested working directory, retained
diagnostics, absent completion/artifact and temporary cleanup.
The successful build is performed separately with the real compilers.

## Earlier local candidate

The successful source-only build used Rust 1.96.0 and Zig 0.17.1:

- Source: `60228eb1345709bd0582df94fe4aa4eade26c0d5` (#10428 after its
  patch-equivalent rebase; Reviewer 1's read is c7661361960 on `11b6a01d7a`).
- Source tree: `135642c5e471490f02656c15b7e9cf4c0770b4ad`.
- Target: `aarch64-unknown-linux-musl`, static ARM64 ELF, 3154136 bytes.
- Binary SHA-256:
  `61d5c03c8b5df1f6c65208e1e3d3173d0d7ab2dc899eaec2b0e7a9dd172e3131`.
- Builder SHA-256:
  `f5c7f98eeba9ab72f7ccfedce3908c2c9bfd15837d55d8bced5283e311e9fe63`.

Manifest, READY, size, source and executable/metadata modes were checked
after the build. Both this source and the original reviewed source produced
the same binary hash in two fresh local builds. This is a local observation,
not an independent reproducibility result or an operational pin.

## Shared-lock candidate

The next source-only build includes #10429's shared-lock mode and its
close-on-exec duplicate. Rust 1.96.0 and Zig 0.17.1 produced:

- Source: `f2f328ab39be19a6813e3c7e50ecefe27904c05a`.
- Source tree: `3d7f2cb3255ea963e3dc6255a33dd5f691046e78`.
- Target: `aarch64-unknown-linux-musl`, static ARM64 ELF, 3156384 bytes.
- Binary SHA-256:
  `531775e476636d60ec2b741c7d18bb97ecb48d458a748d508f3fd78f63190c8e`.
- Builder SHA-256:
  `8043af26813d67b3a6b933058192f06e3895aafe391a95aac73e6c6f8a5071b7`.

The builder now resolves Cargo home before compilation and maps that prefix
in Rust and SQLite C paths to `/cargo`, alongside the existing source-tree
mapping. The finished binary contains 17 `/cargo/registry/` locations and
zero matches for the local home/Cargo path prefixes. Source/hash/size/READY,
file modes and builder hash match the manifest. Six admission controls and
injected compilation failure/cleanup pass again. The earlier artifact stays
separate; this candidate has no operational pin or Linux execution result.

## Prepared-generation candidate

The source-only build includes #10432's `prepare-shared` mode and its
existing-snapshot creation precondition (Reviewer 1 READ-OK c7662998568).
Rust 1.96.0 and Zig 0.17.1 produced:

- Source: `b253b431b53145ef865be2141a5f6c2ba698c3dc`.
- Source tree: `cd5c04c1e50126dde874fe2f78c9465e3677f85d`.
- Target: `aarch64-unknown-linux-musl`, static ARM64 ELF, 3168408 bytes.
- Binary SHA-256:
  `fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0`.
- Builder SHA-256:
  `b051c0ea7f7500a63210062ce5b6963b0e20041b17d6383ddf18dd4ed4f8956c`.

An initial invocation from the tools directory extracted no Cargo manifest;
its failed output remains separate with no READY. The builder now anchors
`git archive` at the repository root. The host control checks that a nested
invocation provides Cargo.toml, Cargo.lock, the example and preparation module before its injected
compile failure. Six admission controls and failure cleanup pass. The fresh
real build's manifest/source/hash/size/READY/modes and builder hash match;
the binary has 17 mapped Cargo paths and zero local home-prefix matches.
The four Actions/direct-fixture comparison tests pass on this exact source.
Neither this build nor those host tests execute the ARM64 artifact.

## Integration contract

The future stage must keep the exact executable and its sealed hash in a
root-owned directory with verified path components and no untrusted writer.
The consumer must compare to that retained hash, not hash an arbitrary
current executable and call the result its pin. Select a generation and run
`prepare-shared` with the held lock, accepting only its state-3 receipt before
launching one manager-owned create operation. Preparation needs its own outer
40-second bound; an existing or partial stage is retained. Retain the operation key and
keep the private ledger through restoration and the final state check.

Creation requires the existing 60-second manager runtime and five-second
stop bound, with control-group termination. Restoration requires its own
outer 40-second process bound, inclusive of filesystem work. Standard create
and restore acquire `/run/ee9784-ab-putback.lock` themselves. The newer
`restore-shared` mode takes the same open description from standard input,
validates it against that path, and retains the caller's exclusive lock.
The watchdog must pass its held descriptor (for example `<&9`) through the
exact timeout wrapper and keep it until final readback. The duplicate is
close-on-exec and is never explicitly unlocked by the helper. Missing
output, numeric incomplete, or a timeout
leaves the recovery obligation open. Success from this binary concerns its
retained timer generation only.

Before a new kit seal, repeat the #10421 field comparison against the selected
source, preserving room ownership, fixed duration, label, kind and delivery.
Old and new scene-D rows remain separate under the PM's #9697 c7659692379
decision. Manager dispatch/staging, full saved lamp-state comparison, voice
readiness, speaker ownership and the exact runner-death drill remain open.
No artifact build or host test establishes the 900-second device bound.
