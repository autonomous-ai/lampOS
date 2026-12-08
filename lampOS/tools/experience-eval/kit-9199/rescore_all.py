#!/usr/bin/env python3
"""Write one corrected counts/time table without changing original evidence."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reporting


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bases', nargs='*', help='saved run bases without extensions')
    parser.add_argument('--results', type=Path, default=Path(__file__).resolve().parent / 'results')
    parser.add_argument('--output', type=Path)
    parser.add_argument('--evidence', type=Path, help='new derived JSON, never an original result')
    args = parser.parse_args(argv)
    bases = [Path(p) for p in args.bases] if args.bases else reporting.saved_bases(args.results)
    protected = {p.with_suffix(suffix).resolve() for p in bases for suffix in ('.json', '.journal', '.log', '.txt')}
    protected.update(Path(str(p) + '.plays.json').resolve() for p in bases)
    # Protect other saved runs too, even when only one base was selected.
    for directory in {args.results.resolve(), *(p.parent.resolve() for p in bases)}:
        protected.update(p.resolve() for p in directory.iterdir()
                         if p.is_file() and p.suffix in ('.json', '.journal', '.log', '.txt'))
    for destination in (args.output, args.evidence):
        if destination is not None and destination.resolve() in protected:
            parser.error('output must not overwrite an original run file')
    if args.output and args.evidence and args.output.resolve() == args.evidence.resolve():
        parser.error('table and evidence need different destinations')
    results = [reporting.rescore(p) for p in bases]
    table = reporting.corrected_table(results)
    if args.output:
        args.output.write_text(table)
    else:
        print(table, end='')
    if args.evidence:
        args.evidence.write_text(json.dumps(results, indent=2, allow_nan=False) + '\n')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
