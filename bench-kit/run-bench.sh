#!/bin/bash
# Cases 3/4 (updater set), 1, 2 and 8 B on a kit-applied tree. Usage: run-bench.sh <tree>
# Set CARGO_TARGET_DIR. CASE4_ROOT (the seven starting layouts) is on Mac 2's locked disk:
# without it the case_four_* and case4_profile_matrix tests are skipped.
set -uo pipefail
T=$1; K=$(cd "$(dirname "$0")" && pwd); cd "$T/os"
names() { awk -F'\t' -v b="$1" 'index($1,b)==1{print $2}' "$K/case1-tests.tsv"; }
SKIP=""; [ -n "${CASE4_ROOT:-}" ] || SKIP="--skip case_four --skip case4_profile_matrix"
run() { label=$1; shift; echo "=== $label"; cargo test --locked --offline "$@" 2>&1 | grep -aE "^test .*FAILED|^matrix|test result|^error|panicked"; }
run case34     -p pai-update --lib -- migration:: openclaw_install:: hermes_install private_stores app_check update_now $SKIP --test-threads=4
run bus        -p pai-bus --lib -- --exact $(names pai_bus-) --test-threads=1
run setup-lock -p pai-setup --test update_lock -- --test-threads=1
run actions    -p pai-actions --lib -- --exact $(names pai_actions-) --test-threads=1
run skills-it  -p pai-skills --test it -- --exact $(names it-31baf2d224313687) --test-threads=1
run voice      -p pai-voice --lib -- --exact $(names pai_voice-) --test-threads=1
run voice-it   -p pai-voice --test it -- --exact $(names it-42c865d836d8059b) --test-threads=1
run eyes       -p pai-eyes --lib -- permit:: --include-ignored --test-threads=1
run update     -p pai-update --lib -- --exact $(names pai_update-) --test-threads=4
run stable     -p pai-update --test stable_writes
run c2-reset   -p pai-setup --test it -- reset:: --test-threads=1
run c2-round   -p pai-update --test round -- repeating_the_signed_return --test-threads=1
run c2-forget  -p pai-voice --lib -- move_people_forget_one --test-threads=1
