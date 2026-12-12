# Voice readiness artifact

13 December 2026, #10173. The reviewed collector is the optional
`lamp-health` example from #10417 at source
`716a12a634cbcfe72a3312d9dc3583c54ab8caf8`. It is a read-only report of current
voice input acceptance, not a complete recovery receipt.

## Local build

`build-voice-readiness.sh SOURCE_COMMIT ABSOLUTE_NEW_OUTPUT_DIR` archives
only the committed `lampOS` tree into a temporary directory outside the
parent repository. The archived toolchain file selects Rust. Its
`aarch64-unknown-linux-musl` standard library must already be installed;
the script uses the toolchain's bundled `rust-lld` and `cargo build --locked`.
The source copy and target directory are removed after the build.

The output must be a new directory outside the calling worktree. It contains
`recovery-voice` (static ARM64 ELF), `RUSTC`, `build.log`, `MANIFEST`, and a
`READY` marker written last. The manifest records the source commit/tree,
target, builder-script hash, binary hash and size. A failed build leaves its
diagnostics but no READY marker. Binary artifacts stay outside Git. Building
an ELF on a Mac is not execution or latency evidence from Linux.

The source-only build on 13 December used Rust 1.96.0 and produced 1015344
bytes, SHA-256 `f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991`.
This is the local candidate artifact, not an operational pin or a claim that
an independent rebuild has identical bytes. Its manifest names source tree
`f22e45c3490020b37f859589132b14033e241f55` and the exact builder hash.

## Staged readback component

Kit `lamp/voice-ready.sh` takes an absolute executable path and its expected
full SHA-256. The caller supplies the hash from its sealed artifact pin,
not a fresh hash computed from whatever happens to be at that path. The
reader checks the regular executable file and hash, then invokes the
collector under a six-second KILL timeout. It accepts the fixed numeric
success object and exit 0 together, with age below 500000 microseconds and
observation span at most 2000000 microseconds. A handled refusal is exit 3
and `VOICE-INPUT-INCOMPLETE`; collector stderr is not exposed. Missing output
or any nonzero exit, including an outer timeout or missing utility, is
incomplete evidence.

The complete wrapper, including hashing and parsing, needs an outer bound:

```sh
/usr/bin/timeout --signal=KILL 8s /bin/sh /absolute/staged/voice-ready.sh \
  /absolute/staged/recovery-voice FULL_SEALED_SHA256
```

Future staging must put both files in the run's root-owned directory with
no untrusted writer and retain them through restoration. The root directory
and each path component must be verified by the stage owner; the wrapper
does not establish parent-directory ownership. Capture a baseline report
before the first unit change. After restoration, require saved-state
equality and a fresh synchronous report before moving the stage aside.
Incomplete input evidence must retain recovery ownership without repeatedly
restarting already restored units. A person's later mute remains as chosen.

The wrapper does not change units or settings, enumerate publishers, write
receipts or release a lock. It is not yet called by the row or watchdog.
Its local tests replace only the Linux utility paths in a private copy and
use synthetic executables. Real Linux collection, complete staging and
recovery integration, and the exact frozen-kit device drill remain open.
