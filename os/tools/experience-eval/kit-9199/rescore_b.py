#!/usr/bin/env python3
"""Scene B uses the same exclusive attribution and first-verdict rules as the main scorer."""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reporting


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bases', nargs='+', help='saved run bases without extensions')
    args = parser.parse_args(argv)
    print('B: direct/late/held/not-heard/unknown; early call responses are separate; no inferred merge.')
    for base in args.bases:
        result = reporting.rescore(base)
        if result['status'] == 'journal_only':
            print(f"{result['run']}: journal-only; B unknown")
            continue
        rows = result['rows']
        b = rows['call_then_pause_answered']
        early = rows['B_early_calls']
        print(f"{result['run']}: question {reporting.outcomes(b)} (n={b['n']}); "
              f"early-call answered={early['answered']} unknown={early['unknown']}; "
              f"question latency {reporting.latency(rows, 'B_')}")
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
