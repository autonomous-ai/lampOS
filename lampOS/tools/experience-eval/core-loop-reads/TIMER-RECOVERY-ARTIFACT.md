# Timer recovery artifact

13 December 2026, #10173. The separate `lamp-schedule` example in #10428
provides numeric observation, manager-owned fixture creation and retained
ledger restoration. Its contract is in the selected source's
`lampOS/docs/schedule.md`. This artifact is a local integration candidate;
the existing kit and runner do not invoke it.

## Source-only build

`build-timer-recovery.sh SOURCE_COMMIT ABSOLUTE_NEW_OUTPUT_DIR` archives
only that commit's `lampOS` tree into a temporary directory outside the
repository. The source must include both the example and restoration module.
The archived toolchain selects Rust; its `aarch64-unknown-linux-musl` standard
library must already be installed. The builder uses its bundled `rust-lld`
for the Rust link and Zig's `aarch64-linux-musl` compiler/archive tools for
bundled SQLite. No host SQLite archive is substituted. Cargo uses `--locked`
with a fresh temporary target directory. The temporary source and target are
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
retained diagnostics, absent completion/artifact and temporary cleanup.
The successful build is performed separately with the real compilers.

## Local candidate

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

## Integration contract

The future stage must keep the exact executable and its sealed hash in a
root-owned directory with verified path components and no untrusted writer.
The consumer must compare to that retained hash, not hash an arbitrary
current executable and call the result its pin. Select a generation before
launching one manager-owned create operation, retain its operation key, and
keep the private ledger through restoration and the final state check.

Creation requires the existing 60-second manager runtime and five-second
stop bound, with control-group termination. Restoration requires its own
outer 40-second process bound, inclusive of filesystem work. Both modes
acquire `/run/ee9784-ab-putback.lock` themselves. The watchdog must coordinate
that ownership explicitly rather than invoke a second independent flock
while holding the first. Missing output, numeric incomplete, or a timeout
leaves the recovery obligation open. Success from this binary concerns its
retained timer generation only.

Before a new kit seal, repeat the #10421 field comparison against the selected
source, preserving room ownership, fixed duration, label, kind and delivery.
Old and new scene-D rows remain separate under the PM's #9697 c7659692379
decision. Manager dispatch/staging, full saved lamp-state comparison, voice
readiness, speaker ownership and the exact runner-death drill remain open.
No artifact build or host test establishes the 900-second device bound.
