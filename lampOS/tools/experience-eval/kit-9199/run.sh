#!/bin/bash
# The experience eval by hand (first builder, 30 Nov 2026). LAMP=lamp-xxxx picks the lamp from the team's lamp table
# (lamphost.sh). A team night run goes through row-9784.sh instead (YES, turn, lock, put-back by sha).
#   LAMP=lamp-xxxx ./run.sh                                  baseline: all scenes, the build and switches as installed
#   LAMP=lamp-xxxx ./run.sh --label B --switches "LAMP_X=on"  one arm of an A/B (see hillclimb.md)
#   LAMP=lamp-xxxx ./run.sh --real-use 24                    score the last 24 h of real use; plays nothing
# Results: results/<build>-<label>-<time>.{json,txt,log,journal}. Counts and times only, kept on this Mac.
cd "$(dirname "$0")" || exit 1
. ./lamphost.sh; lamp_from_table || exit 2
eval_python=python3
for arg in "$@"; do
  if [ "$arg" = --judge-answers ]; then eval_python="$PWD/.venv-answer/bin/python"; fi
done
exec nice -n 5 "$eval_python" -I run.py "$@"
