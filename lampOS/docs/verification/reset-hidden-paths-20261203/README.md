# Reset inventory excludes inaccessible paths

Fourth, 3 December2026. Test-only #9438 headab081b0fde7e7dee3cb172c6fd6338d57961ee3a on2169. [READ ASK](https://github.com/autonomous-ai/lampOS/pull/9438#issuecomment-7370335259). Train1413 run47046835101/job144065442755 failed the product-data inventory with five paths mentioned only by hardening's InaccessiblePaths declarations.

Before: the exact test was executed locally at2169 and failed0passed/1failed on the same5 paths (before.txt). After: all96 reset integration tests pass (after.txt), including the original guard and new scanner regression. Text copies normalize only trailing blank lines. Raw logs remain under /private/tmp/fourth-kit-recovery/.

Only crates/setup/tests/it/reset.rs changes. The existing path scan is extracted so a regression can exercise it. InaccessiblePaths directives, including continued values, comment lines and whitespace around '=', do not declare owned data. Hidden-only paths disappear from this inventory; the same path's ReadWritePaths, environment or command occurrence still counts. The regression also retains a path when InaccessiblePaths appears merely as an ExecStart argument. StateDirectory/tmpfiles scans, source-constant checks, reset plan and keep/forget lists are unchanged. There are no new keep exemptions or runtime edits.

Commands run in the parent worktree's lampOS with CARGO_INCREMENTAL=0 and the dedicated Fourth target:

```sh
cargo test -q -p lamp-setup --test it reset::every_product_data_folder_is_wiped_by_the_reset_or_kept_for_a_reason -- --exact
cargo fmt -p lamp-setup --check
TMPDIR=/tmp cargo test -q -p lamp-setup --test it reset:: -- --test-threads=1
cargo clippy -q -p lamp-setup --all-targets -- -D warnings
```

The first command is the failing control. Final fmt and strict all-target Setup Clippy passed. The first edit had an incorrectly escaped Rust character literal caught by fmt; it was corrected before the passing run. Test documentation was line-wrapped afterward and final fmt rechecked. No full Setup suite, new ARM64, device, activation or merge qualification. Fresh hosted checks/reviews are requested separately.
