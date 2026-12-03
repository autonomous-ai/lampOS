# Service reference audit, 3 December 2026

Fourth; PR [#9582](https://github.com/autonomous-ai/lampOS/pull/9582), source fdefb30512482ff8ea147b97a23950cef0f6cc98, base lamp-voice a8afb00cdf2846f10ed6bfa0d98277940b9db071. Generator and two Markdown pages only. No runtime or library change, lamp access or playback/latency claim.

All 24 advertised service entries were compared with `dev/bridge/src/services.rs`, then their handlers. The ten app/skill management entries had an independent read-only audit ([report](apps-skills-source-audit.txt)); that worker was closed after its report. Fourth checked the fourteen remaining routes and spot-checked the independent findings.

- Voice: `services.rs::say`, `crates/voice/src/say.rs` parser/defaults/outcomes. Correct text/expiry bounds and describe the expiry-plus-five-minute outcome wait.
- Body: datagram routing, `bin/lamp-body.rs` mood/gesture intake, `moves.rs` and `gaze.rs`. Integer mood level and enum, move shape, socket acceptance versus physical completion.
- Actions/Skills tools: bridge tool defaults and file reads, Actions `lib.rs`/`server.rs`, Skills `main.rs` call wrapper and `lib.rs::tools_file`. Function-specific response variants and catalogue metadata.
- Schedule: `protocol.rs` operations/guards, including `forget` and unguarded `noticed`.
- Memory: bridge's unconditional refusal remains documented.
- Eyes: `who.rs::ask_of`, `main.rs` response/enrollment gating; common list/who operations and incomplete forget semantics, with a full-contract link.
- Tasks: `protocol.rs` public reads/guarded mutations, no public confirm; native contracts linked.
- Fast: `crates/tasks/src/think.rs` strict request, persona default/order, limits/model deadline; shared persona in msgs. SDK speech option is separate from the raw request.
- Slow: current base `slow.rs` admission/events/bounds plus #9461 head 63af498cbd7052a7a53111e8a8992f6edbb16984 for `say`. The speech paragraph explicitly requires that pending build; old bridge rejects the field, old Tasks refuses silent jobs, explicit say permits its one legacy resend.
- Socket: exact allowlist, whole-exchange timeout and line clamps, clean EOF versus deadline behavior.

## Completed checks

From `lampOS/`:

```sh
python3.12 dev/reference/gen.py
python3.12 dev/reference/gen.py --check
cargo test -q -p lamp-bridge --test reference_examples
```

Generation/check passed; topics and Rust example test remained byte-identical. Reference test: 1 passed. It checks topic examples, not curated service schemas; the service check above is a static audit, not runtime execution of all services.

From the repository root:

```sh
npm ci --prefix .github/scripts/docs-links --ignore-scripts --no-audit --no-fund
npm test --prefix .github/scripts/docs-links
node .github/scripts/docs-links/check.mjs lampOS
node lampOS/docs/verification/services-reference-20261203/check-reference-links.mjs
git diff --check
```

Nine checker tests; 212 maintained docs / 2,531 links / zero broken; changed README/services: 44 links/anchors checked. The extra script reuses the existing Markdown parser because the normal scan covers top-level docs only. Run it against the source PR checkout (or pass this saved script by absolute path while there).

Initial local command issues: the Rust test was first invoked from the parent repo, which has no Cargo manifest; the completed run used `lampOS/`. A temporary cache symlink was created one directory too deep and removed; generation completed in its correct cache. The extra link check caught a nonexistent say documentation link, changed to the actual say parser source before final generation/check. Only successful final results are retained here. No full Rust suite, Linux Clippy or device check was needed or claimed for this documentation-only change.
