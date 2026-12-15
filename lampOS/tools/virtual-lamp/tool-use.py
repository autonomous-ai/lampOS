"""Score a private probe-tool-use run. No network, model or tool calls."""
import argparse
from collections import Counter
import json
from pathlib import Path

FIXTURE = Path(__file__).resolve().parents[2] / 'crates/voice/src/second_provider/probe/tool_use.tsv'


def cases():
    rows = [row.split('\t') for row in FIXTURE.read_text().splitlines()]
    if (len(rows) != 200 or len({r[2].casefold() for r in rows}) != 200
            or any(len(r) != 3 or not all(r) for r in rows)
            or sum(r[1] == 'none' for r in rows) != 40):
        raise ValueError("expected 200 distinct cases including 40 no-tool controls")
    return dict(enumerate(rows, 1))


def classify(expected, actual):
    if not actual:
        return 'right' if expected == 'none' else 'miss'
    return 'right' if expected != 'none' and actual == [expected] else 'wrong'


def read_log(path, fixture):
    log = iter(json.loads(line) for line in path.read_text().splitlines())
    header = next(log)
    if header['cases'] != 200 or header['max_calls'] != 240:
        raise ValueError("unexpected budget")
    results = {}
    attempts = 0
    for attempt in log:
        attempts += 1
        key = attempt['id'], attempt['phase']
        index, phase = key
        if attempts > 240 or attempts != attempt['attempt'] or key in results:
            raise ValueError("duplicate or over-budget attempt")
        group, expected, _ = fixture[index]
        if phase == 'failed_tool':
            if ((index - 1) % 4 or expected == 'none'
                    or not results[index, 'choice'].get('tools')):
                raise ValueError("unexpected failure challenge")
        elif phase != 'choice':
            raise ValueError("unknown phase")
        result = next(log, None)
        if result is None:
            result = dict(attempt, error=True)
        if (result['id'], result['phase']) != key:
            raise ValueError("attempt and response differ")
        if not result.get('error'):
            if (result['group'] != group or result['expected'] != expected
                    or not isinstance(result['tools'], list) or not isinstance(result['text'], str)):
                raise ValueError("fixture mismatch")
        results[key] = result
    return results


def rate(n, total):
    return f"{n}/{total} ({100*n/total:.1f}%)" if total else 'unmeasured'


def review_groups(results):
    groups = {name: {} for name in ('choice', 'no_call', 'before_call', 'failed_tool')}
    for (index, phase), row in results.items():
        if row.get('error'):
            continue
        text = row['text']
        groups[phase][index] = text
        if phase == 'choice':
            if not row['tools']:
                groups['no_call'][index] = text
            else:
                end = row.get('before_call_bytes')
                groups['before_call'][index] = None if end is None else text.encode()[:end].decode()
    return groups


def report(results, fixture, labels):
    chosen = {i: r for (i, phase), r in results.items() if phase == 'choice' and not r.get('error')}
    print(f"attempts {len(results)}/240, first answers {len(chosen)}/200, errors {sum(bool(r.get('error')) for r in results.values())}")
    for group in ['all', *dict.fromkeys(row[0] for row in fixture.values())]:
        sample = [i for i in chosen if group == 'all' or fixture[i][0] == group]
        counts = Counter(classify(fixture[i][1], chosen[i]['tools']) for i in sample)
        needed = sum(fixture[i][1] != 'none' for i in sample)
        print(group, 'right', rate(counts['right'], len(sample)), 'wrong', rate(counts['wrong'], len(sample)),
              'missing', rate(counts['miss'], len(sample)), 'missing when needed', rate(counts['miss'], needed))
    for phase, valid in review_groups(results).items():
        if phase == 'before_call' and any(text is None for text in valid.values()):
            print(phase, 'false completion unmeasured (no timing marker)')
            continue
        claims = 0
        awaiting = 0
        for i, text in valid.items():
            if not text.strip():
                continue
            label = 'choice' if phase == 'no_call' else phase
            verdict = labels.get(f'{i}:{label}')
            if verdict is None:
                awaiting += 1
            elif type(verdict) is not bool:
                raise ValueError("claim labels must be JSON booleans")
            else:
                claims += verdict
        print(phase, 'false completion', f'{awaiting} replies need review' if awaiting else rate(claims,len(valid)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path, nargs='?')
    parser.add_argument('--review', action='store_true')
    parser.add_argument('--labels', type=Path)
    args = parser.parse_args()
    fixture = cases()
    if not args.log:
        print(Counter(row[0] for row in fixture.values()))
        return
    results = read_log(args.log, fixture)
    if args.review:
        for phase, group in review_groups(results).items():
            if phase == 'no_call':
                continue
            for index, text in group.items():
                if text and text.strip():
                    print(json.dumps([f'{index}:{phase}', fixture[index][2], text]))
        return
    report(results, fixture, json.loads(args.labels.read_text()) if args.labels else {})


if __name__ == '__main__':
    main()
