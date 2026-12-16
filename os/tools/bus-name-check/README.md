# Bus names checked before CI accepts a change

Run from `os/`:

```sh
cargo test --locked --manifest-path tools/bus-name-check/Cargo.toml
cargo run --locked --release --manifest-path tools/bus-name-check/Cargo.toml -- .
```

When resolving Rust constants, the checker adds the `pai_` prefix once.
For example, it resolves `crates/pai-env` as `pai_env`.

Add `--inventory` after the root to print every resolved value and unresolved
argument. The normal command prints unexpected refusals and exits nonzero.
The existing `lampOS clippy` workflow runs this standalone host tool, its
formatting, strict Clippy and tests before checking the product workspace.
It is not a product dependency and opens no bus, socket, recording or device.

The tool parses every `.rs` file under `crates`, including conditional code,
tests and examples. It compiles `crates/bus/src/name.rs` directly: the runtime
validator decides token length, alphabet, reserved topic components and total
topic length. No regex copy can drift from those rules. The standalone
manifest/lock keep parser dependencies out of the product workspace.

It checks the `subscribe` and publisher variants, Bus-qualified calls, and
topic readers (`latest`, `declaration`, `publishers`, `drops`, `subscribers`).
Known public forwarding APIs include `Logger::start`,
`NameIn::on_topic`, `NameIn::on_topic_as`, `NameIn::from_environment_as`,
`LeaseReader::open`/`with_clock`, `LeaseWatch::open` and `BusEars::named`.
The scanner recognizes literals (including raw/escaped strings), resolvable
lexical or exact-namespace constants, local aliases and supported reassignments,
finite arrays/tuples,
`concat!`, bounded `repeat`, and one plain `format!` capture. Unsigned atomic
counters contribute zero and their maximum decimal value, so a 14-byte prefix
with an `AtomicU64` fails the 32-byte name bound. The production search-name
regression scans the actual Skills source and validates both boundary values.
Known array indexes and tuple fields select their actual element; unknown or
lost shapes remain unresolved. A set of possible scalar values is never treated
as an indexable array. Module scopes do not inherit bare parent bindings;
unsupported imports are masked. Receiver and argument effects are visited in
Rust evaluation order, and each argument is captured before later arguments.
Plain assignment captures its right side before visiting its left side. Nested
effects, ambiguous compound assignments and duplicate conditional item names
remain unresolved. Unbound names never borrow a matching bare name or short
type name from another module; no macro expansion or import resolution is inferred.

This is a conservative source check, not Rust type checking, macro expansion
or arbitrary data-flow analysis. It does not certify unresolved expressions,
user/CLI/skill-package strings, replay headers, every wrapper, cross-block
mutations, all formatting syntax, socket path lengths or filesystem access.
The summary counts unresolved arguments separately and `--inventory` prints
their source expressions. Runtime bus validation remains mandatory. A passing
scan means no rejected value in its resolved source set, not that all possible
runtime calls succeed. The 8 December audit traced the unresolved production
catalogs and callers separately; see [the audit](../../docs/verification/bus-names-20261208/README.md).

Exceptions are narrow: the exact known negative-test path/function/role/value
combinations are reported as `EXPECTED_REFUSAL`. The historical bad Voice
names are not excepted. USB `KernelLog::drops` on the `records` receiver in
`selftest/src/mic.rs` and settings declaration lookup in `settings/src/model.rs`
on `catalog`/`self.catalog` are known non-bus APIs. Bare function/closure calls
are not treated as Bus methods; their bodies and nested calls are still scanned. New uses of those method names need a type/scope review;
there is no whole-crate or all-tests exemption.

A new unresolvable name is not automatically proven safe. Review its source,
add a bounded resolver/real-bus regression where appropriate, and retain the
runtime failure path. Source checks do not demonstrate acoustic behavior,
interactive latency, goal performance, installed identity or device readiness.
