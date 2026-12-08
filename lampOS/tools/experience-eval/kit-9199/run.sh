#!/bin/bash
# The experience eval on lamp-dbda (first builder, 30 Nov 2026).
#   ./run.sh                                   baseline: all scenes, the build and switches as installed
#   ./run.sh --label B --switches "LAMP_X=on" --installed-wake   one arm of an A/B (see hillclimb.md)
#   ./run.sh --real-use 24                     score the last 24 h of real use; plays nothing
# Results: results/<build>-<label>-<time>.{json,txt,log,journal}. Counts and times only, kept on this Mac.
cd "$(dirname "$0")" || exit 1
eval_python=python3
for arg in "$@"; do
  if [ "$arg" = --judge-answers ]; then eval_python="$PWD/.venv-answer/bin/python"; fi
done
exec nice -n 5 "$eval_python" -I run.py "$@"
