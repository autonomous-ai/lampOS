# Bus-name audit — 8 December 2026

Source audit at `4a4279679e` (build 18572), across all **2,301 Rust files in `lampOS/crates`**, including tests and conditional code. This is source/name validation, no lamp action.

| Production value the bus refuses | Definition / call (`lampOS/` prefix) | Reason |
|---|---|---|
| `second-name-steps` | `crates/voice/src/second_provider/name_ruler.rs:32`, passed to `subscribe_typed` at **84** | Subscriber permits only `[a-z][a-z0-9_]{0,31}`; hyphens rejected. Owned by #9901. |
| `voice-name-bright` | `crates/voice/src/name_bright.rs:772`, `subscribe_typed` | Same. Owned by #9901. |
| `skills_search_{n}` **when `n >= 1000000000000000000`** | `crates/skills/src/main.rs:5867–5870`, `AtomicU64 SEARCHES`, `subscribe` | Prefix is 14 bytes; 19/20 digits make 33/34 bytes. First rejected value `skills_search_1000000000000000000`; maximum `skills_search_18446744073709551615`. Theoretical counter-range defect, not a live failure claim. The guard PR shortens this third prefix to `skills_find_`, with Team Lead approval; zero and u64::MAX are checked against the actual production expression. |

No other unconditional hard-coded production subscriber/source/topic rejection found. A second reader traced the initial scan's **372 unresolved argument expressions (70 distinct role/expression groups)** through constants, arrays, wrapper callers and generated names. The other generated Skills prefixes (`skills_glow_`, `skills_seen_`, `skills_clip_`) are 12 bytes and fit every u64 value. Imported part names, message topic catalogs and `ActionServer::source()` variants are valid.

**Deliberate invalid calls retained as negative tests:** these also pass names the bus refuses, but are not production defects.

| File:line (`lampOS/` prefix) | Rejected values and role |
|---|---|
| `crates/bus/tests/it/bus.rs:630–632` | Topic: `../x`, `a//b`, `A`, 97 repeated `x` bytes (606), absolute temporary path (607/613), `/x`, empty string, `..`, `a/../b`, `a/`, `servos/subs`, `latest`, `servos/pubs`, `declaration`, `room.state`, `light.wanted`, `lamp-body/pose`, `2d/pose`; calls `publisher`, `subscribe`, `latest`. |
| `crates/bus/tests/it/bus.rs:653,656` | Subscriber/source: empty string, `a.b`, `a/b`, `../x`, `A`, `a b`, `lamp-body`, `_a`, `2a`, 33 repeated `n` bytes (640/651). |
| `crates/bus/tests/it/bus.rs:1666` | `publishers("../x")`, invalid topic. |
| `crates/bus/src/publisher_clock_tests.rs:76–78` | `publisher_with_cadence_clock`: topic `bad.topic`, source `BadSource`. |
| `crates/bus/src/logging/tests.rs:413` → `crates/bus/src/logging.rs:248` | `Logger::start(..., "Bad Part")`, invalid publisher source. |
| `crates/setup/tests/it/bus_names.rs:42` | `setup-change`, intentional #1959 subscriber regression. Current setup/setup_change are valid. |
| `crates/world/tests/program.rs:47` | `lamp-world`, intentional old publisher regression. Current publisher lamp_world is valid. |

The 96-byte topic in `crates/bus/tests/it/bus.rs:899–902` is **grammar-valid**, but its subscriber socket path exceeds the Unix path bound; the same topic is accepted for publishing at 912. Runtime bus roots, CLI/replay topics/names and Skills package topics can also be refused; they are arbitrary external inputs, not a finite source-name inventory. They remain runtime-validated. USB `KernelLog::drops("3-1.1.1")` and settings `declaration(name)` are not bus calls and are excluded.

**CI guard implemented on `fourth/bus-name-ci-guard`:** a host-only Rust syntax scan of every crate source, using the **actual** `crates/bus/src/name.rs` validator rather than a copied regex. It checks subscribe/publisher variants and topic readers, resolves literals/constants/local aliases/finite arrays and bounded numeric generated names, and exits nonzero on a rejected name. Narrow named negative-test exceptions remain visible; no Voice-name whitelist. Unresolved/runtime expressions are printed separately, never counted as validated; this is not arbitrary Rust data-flow or filesystem-path proof. Tests insert the historical bad names, reserved topics, overlong names and counter maxima to prove CI failure. #9901 retains ownership of its two fixes; its exact head `b71f8f0d9b` is the validation target. Guard PR due 07:00; source audit delivered before 01:00.

Private audit evidence: `/private/tmp/fourth-bus-name-inventory.tsv`, `/private/tmp/fourth-bus-name-dynamic-audit.md`. No device/audio/model action.

## Guard validation

The initial whole-source scan found the two unconditional names and the Skills counter maximum, with 77 expected negative-fixture refusals. An independent read traced all 372 initially unresolved argument rows. On an exact Rust-source snapshot of #9901 head `b71f8f0d9b47d219e4ff918a3ce48ff29218b6a9`, the two Voice findings disappear; only the Skills bound remains. No #9901 source change is included in this branch. The guard PR therefore depends on #9901 reaching its base.

The implementation and its explicit limits are in [the tool README](../../../tools/bus-name-check/README.md). The existing clippy workflow runs the guard; a newly added CI status is not needed. Product changes here are limited to the shorter Skills subscriber prefix. It keeps the same counter, subscriptions, failure path and timing; no new I/O, wait, allocation step or worker is added. This internal name change has no new interactive latency path; device behavior and timing were not measured.

### Initial candidate source checks (held)

Tests [held `1901ff4592`](https://github.com/autonomous-ai/lampOS/pull/9905#issuecomment-7523782096): child-module/block-local imports retained outer bindings and falsely reported valid names; an earlier argument mutation was missed when resolving the next argument; a known array index included an unused invalid element. The counts below describe that initial candidate, not clearance of its semantics. Replacement checks follow separately.


Guard source SHA-256: `2b9ccbfd761e7f51681cd8abc4dcef27aec30de013a6e7603467b5ef7d05cc71` (`tools/bus-name-check/src/main.rs`). Formatting, strict all-target Clippy, **34 unit tests and 3 CLI tests pass**, as do four retained independent adversarial CLI probe groups. The independent review's stale-binding, shadowing, tuple, format and counter-bound findings were repaired. A subsequent full-source check exposed bare local functions named `subscribe` being mistaken for methods; a separate regression now keeps their argument roles out while still scanning nested bus calls.

The initial candidate release executable scanned these 2,301-file Rust-source trees with `--inventory`:

| Source tree | Calls | Resolved values | Unresolved expressions | Expected refusals | Unexpected refusals | Exit |
|---|---:|---:|---:|---:|---|---:|
| Base `4a4279679e` plus this Skills prefix change | 2,121 | 3,661 | 240 | 77 | Both old Voice names | 1 |
| Exact #9901 `b71f8f0d9b` | 2,123 | 3,664 | 241 | 77 | `skills_search_18446744073709551615` | 1 |
| Exact #9901 plus this Skills prefix change | 2,123 | 3,664 | 241 | 77 | None | 0 |

The two overlaid Voice files are byte-identical to #9901; this branch contains neither hunk. The current-base scan took 124.02 seconds locally (maximum RSS 567,705,600 bytes); this is host tool cost, not device latency. Runtime/arbitrary inputs remain uncertified. The final unresolved set includes explicit `voice_faint` and `privacy_ring` constant paths that the independent source audit checked as valid; no inferred safety credit is given to those unresolved rows.

Product formatting, strict all-target Clippy for Skills and its 18 reverse-dependent crates, and the workspace build pass. The complete affected-crate test run is still pending; no product gate or readiness claim follows from the source checks. EN/VI links pass (214 documents, 2,577 links), and workflow YAML parses. Draft/dependency hold remains until #9901 lands, rebase and final CI checks pass, and the exact head is reviewed.

Private run outputs: `/private/tmp/fourth-bus-name-final-{own,9901,combined}.tsv` and matching `-summary.txt` files. The initial unresolved-group count is corrected to **70**, not 69, by grouping exact role/expression pairs; the 372 rows and defect inventory are unchanged.

### Replacement after the source-review HOLD

Guard source SHA-256: `d03f4b7ef26a5dd800100dc1b9aa0019072cc690915fa6716795f611bb8959ab`. Modules have independent lexical bindings; unsupported imports are masked. Only lexical or exact-namespace definitions resolve: unrelated bare names, short type names, function-local constants and generated bindings cannot supply a guessed value. Duplicate conditional const/static items are unresolved before aliases or atomic bounds are derived.

Actual arrays/tuples retain their shape separately from possible scalar-value sets. Known effect-free indexes select their actual element; uncertain/effectful selections stay unresolved. Receiver/argument effects follow evaluation order. Plain assignment captures its right side before visiting its left side; nested effects and ambiguous compound assignments remain unresolved. Unrelated calls are visited without unnecessary value resolution.

Formatting, strict all-target Clippy, **49 unit tests and 5 CLI tests pass**. The parent reran all 13 external probes, ten additional effect/binding probes and four earlier independent probe groups successfully. The repair reader ran 38 isolated CLI cases, including 31 compiled/executed Rust language probes. The original retained executable fails the five external import/index/order assertions and passes eight controls. Intermediate candidates still misread an effectful index, nested effects, assignment order and generated bindings; they were not published. The final regressions reject the actual invalid value or explicitly report DYNAMIC. A captured-mutation example was already DYNAMIC and remains a control.

| Final source tree (2,301 files each) | Calls | Resolved values | Unresolved expressions | Expected refusals | Unexpected refusals | Exit |
|---|---:|---:|---:|---:|---|---:|
| Base `4a4279679e` plus this Skills repair | 2,121 | 1,920 | 1,808 | 26 | Both old Voice names | 1 |
| Exact #9901 `b71f8f0d9b` | 2,123 | 1,920 | 1,812 | 26 | `skills_search_18446744073709551615` | 1 |
| Exact #9901 plus this Skills repair | 2,123 | 1,920 | 1,812 | 26 | None | 0 |

All three exit codes and exact unexpected-refusal sets were checked. The increase from 241 to 1,812 unresolved expressions in the combined tree deliberately removes unsupported resolved credit. The count of resolved expected-negative values also falls from 77 to 26; the negative tests remain in the product, and their unchanged invalid inputs remain listed in the audit above. A passing source scan does not certify unresolved values. Own-base scan: 110.83 seconds with another scan in flight, maximum RSS 523,927,552 bytes; not a controlled before/after latency comparison or a lamp measurement.

A separate source/import audit traced **1,501 newly unresolved sites** after the first repair: 1,446 rows in 189 new role/expression groups, plus 55 new sites in existing groups. The ten new source/subscriber groups resolve to `lamp_seen`, `actions`, `voice_ring_mark`, `skills`, `first_stand`, `privacy_ring` and `name`. The 179 new topic groups map to 137 concrete valid topics, maximum 24 bytes total and 16 bytes per component. Imports and parent-module paths were checked separately from spelling; `Request::TOPIC`, for example, means either `expression/rest_request` or `body/unplug_request` according to the actual import. No additional invalid static name was found in that bounded set. This audit does not declare every DYNAMIC argument safe. Its report and topic/import mapping are retained privately; the subsequent final delta is recorded below.

The final delta audit traced **70 newly unresolved sites** (66 Topic, four Source, 32 groups); three formerly unresolved arguments now resolve, giving net +67. These are source-traced message reexports, the bus logging topic, and valid source literals/conditionals; no additional static production invalid name was found. The 51 lost expected-negative values are exactly **17 bad topics × publisher/subscribe/latest** in `crates/bus/tests/it/bus.rs:630–632`. Their array also contains `absolute.to_str().unwrap()`, so the conservative resolver now leaves the whole mixed array unresolved. Those three argument identities already had unresolved rows. The runtime negative tests and narrow exception list are unchanged; none of the lost 51 values is counted as statically checked. Final delta evidence: `/private/tmp/fourth-bus-name-final-delta-audit.md` and `fourth-bus-name-final-delta-evidence.json`.

The original held head's ARM64 run **48107457810 / build 18676** passed 24,454 tests with 134 skipped; virtual-lamp and docs checks passed. Its clippy run **48107457758** passed the guard's 34+3 supplied tests and then failed on exactly the two old Voice names. Those historical results do not clear the source-review HOLD or certify this replacement head. Full host product tests remain pending; the replacement needs an exact reread and its own CI. #9901 dependency/draft hold remains.

Private replacement evidence: `/private/tmp/fourth-bus-name-replacement-{own,9901,combined}.tsv` and matching summaries; `/private/tmp/fourth-bus-name-external-final-repair.json`; `/private/tmp/fourth-bus-name-effects-final-repair.json`; `/private/tmp/fourth-bus-name-effects-r2-probes/results.json` and its runnable replay; `/private/tmp/fourth-bus-name-repaired-dynamic-audit.md`. No device/audio/model action.
