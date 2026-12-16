#!/usr/bin/env python3
"""Tables from `name_replay`'s output over a labelled recording (#9697). Counts and scores only.

    python3 -I replay_tables.py plays --replay REPLAY.tsv --manifest lamp-manifest.tsv [--use test] [--out DIR]
    python3 -I replay_tables.py stream --replay REPLAY.tsv --seconds N

`plays`: REPLAY.tsv is `name_replay --scores` over one recording of played clips, given as one
file; the manifest gives each clip's `cut_start_s` and `duration_s` in that recording, with its
label, voice, style, level and text. A hearing belongs to the clip in which it began: from the
clip's start to the next clip's start (at most the clip's end + TAIL). A call is heard when a
hearing at the bar began in it; a miss is near when its best hearing at the near bar is at or
over the near bar. `stream`: hearings an hour at each bar in an unlabelled recording.
"""
import argparse
import bisect
import collections
import csv
import json
import os
import re


def read_replay(path):
    hearings = collections.defaultdict(list)  # bar -> [(began_s, score, said_s)]
    steps = []                                # (sound_s, score)
    for line in open(path):
        cells = line.rstrip('\n').split('\t')
        if len(cells) >= 6 and cells[1] == 'hearing':
            hearings[float(cells[2])].append((float(cells[3]), float(cells[4]), float(cells[5])))
        elif len(cells) >= 4 and cells[1] == 'step':
            steps.append((float(cells[2]), float(cells[3])))
    steps.sort()
    return hearings, steps


def opening(text):
    """The words up to and with the name (or its look-alike): what was said to wake it."""
    words = re.findall(r"[A-Za-zÀ-ỹ']+", text)
    for i, word in enumerate(words[:4]):
        if word.lower() in ('lamp', 'lamb', 'lam', 'lan', 'lâm'):
            return ' '.join(words[:i + 1]).lower()
    return ' '.join(words[:2]).lower()


GREETINGS = ('hey', 'hi', 'hello')
ACCENT = ('lam', 'lamb', 'lâm')           # the name with no extra syllable (#9697: ambiguous)
LONGER = ('lampshade', 'lampard', 'lambert', 'lamps')


def kind(text, label):
    """What a line is, from its words: for the non-call tables and the two scorings."""
    words = [w.lower() for w in re.findall(r"[A-Za-zÀ-ỹ']+", text)]
    if label == 'call':
        return 'call'
    lead = [w for w in words[:3] if w not in ('um', 'okay', 'ok')] if words[:1] and words[0] in ('um',) else words
    if lead[:1] and lead[0] in GREETINGS and len(lead) > 1:
        if lead[1] in ACCENT:
            return 'accent variant of the name (hey lam/lamb/lâm)'
        if lead[1] in LONGER:
            return 'a longer name (hey lampshade...)'
        if lead[1] in ('siri', 'google'):
            return 'another assistant'
        if lead[1] in ('there', 'did', 'can', 'nice'):
            return 'talk beginning hey/hello'
        return f'another name after a greeting ({lead[1]})'
    if words[:2] in (['ok', 'lamp'], ['okay', 'lamp']):
        return 'OK Lamp'
    if words[:1] == ['lamp']:
        return 'a bare Lamp'
    if words[:1] == ['alexa']:
        return 'another assistant'
    if any(w.startswith('lamp') for w in words):
        return 'lamp inside talk'
    return 'other talk'


def rate(heard, total):
    return f'{heard}/{total} ({100 * heard / total:.1f}%)' if total else '0/0'


def plays(args):
    hearings, steps = read_replay(args.replay)
    rows = [r for r in csv.DictReader(open(args.manifest), delimiter='\t')]
    rows.sort(key=lambda r: float(r['cut_start_s']))
    starts = [float(r['cut_start_s']) for r in rows]
    step_times = [s[0] for s in steps]
    clips = []
    for i, r in enumerate(rows):
        lo = starts[i]
        end = lo + float(r['duration_s'])
        hi = min(end + args.tail, starts[i + 1] if i + 1 < len(rows) else 1e18)
        clip = dict(r, lo=lo, end=end, hi=hi, best={}, said={})
        a, b = bisect.bisect_left(step_times, lo), bisect.bisect_left(step_times, hi)
        clip['top'] = max((s[1] for s in steps[a:b]), default=0.0)
        clips.append(clip)
    for bar, found in hearings.items():
        for began, score, said in found:
            i = bisect.bisect_right(starts, began) - 1
            if i >= 0 and began < clips[i]['hi']:
                if score > clips[i]['best'].get(bar, 0):
                    clips[i]['best'][bar] = score
                    clips[i]['said'][bar] = said - clips[i]['end']
    keep = [c for c in clips if not args.use or c['use'] in args.use.split(',')]
    bar, near = args.bar, args.near
    for c in keep:
        c['heard'] = bar in c['best']
        c['near'] = (not c['heard']) and c['best'].get(near, 0) >= near
    calls = [c for c in keep if c['label'] == 'call']
    others = [c for c in keep if c['label'] != 'call']
    out = []
    say = out.append
    say(f'bar {bar}, near {near}; clips {len(keep)} (use: {args.use or "all"})')
    say(f'calls heard\t{rate(sum(c["heard"] for c in calls), len(calls))}\tnear misses {sum(c["near"] for c in calls)} of {sum(not c["heard"] for c in calls)} misses')
    say(f'non-calls woken\t{rate(sum(c["heard"] for c in others), len(others))}\tnear {sum(c["near"] for c in others)}')

    def table(title, group, key, show_near=True):
        say(f'\n{title}')
        cells = collections.defaultdict(lambda: [0, 0, 0])
        for c in group:
            cell = cells[key(c)]
            cell[0] += 1
            cell[1] += c['heard']
            cell[2] += c['near']
        for name, (n, h, nm) in sorted(cells.items(), key=lambda kv: (kv[1][1] / kv[1][0], str(kv[0]))):
            say(f'{name}\t{rate(h, n)}\tnear {nm}')

    table('CALLS BY LEVEL (heard)', calls, lambda c: c['level'])
    table('CALLS BY PROVIDER', calls, lambda c: c['provider'])
    table('CALLS BY STYLE', calls, lambda c: c['style'])
    table('CALLS BY OPENING', calls, lambda c: opening(c['text']))
    table('CALLS: ALONE OR WITH AN ASK', calls, lambda c: 'alone' if len(re.findall(r"\w+", c['text'])) <= 3 else 'with an ask')
    table('CALLS BY VOICE', calls, lambda c: f"{c['provider']}/{c['voice']}")
    table('NON-CALLS BY KIND (woken)', others, lambda c: kind(c['text'], c['label']))
    table('NON-CALLS BY WHAT WAS SAID (woken)', others, lambda c: opening(c['text']))
    table('NON-CALLS BY LEVEL', others, lambda c: c['level'])
    say('\nMISSED CALLS BY BEST SCORE IN THE CLIP (every step, any bar)')
    edges = [0, 0.03, 0.2, 0.5, 0.6, 0.7, 0.8, 0.9, 1.01]
    missed = [c for c in calls if not c['heard']]
    for lo_edge, hi_edge in zip(edges, edges[1:]):
        say(f'{lo_edge}-{hi_edge}\t{sum(lo_edge <= c["top"] < hi_edge for c in missed)}')
    say('\nSWEEP (a clip is heard at a bar when a hearing at that bar began in it)')
    say('bar\tcalls heard (A)\tnon-calls woken (A: accent variants are non-calls)\tcalls heard (B: accent variants are calls)\tnon-calls woken (B)')
    accent = [c for c in others if kind(c['text'], c['label']).startswith('accent')]
    rest = [c for c in others if not kind(c['text'], c['label']).startswith('accent')]
    for b in sorted(hearings):
        got = lambda group: sum(b in c['best'] for c in group)
        say(f'{b}\t{rate(got(calls), len(calls))}\t{rate(got(others), len(others))}\t{rate(got(calls) + got(accent), len(calls) + len(accent))}\t{rate(got(rest), len(rest))}')
    late = sorted(c['said'][bar] for c in calls if c['heard'])
    if late:
        say(f'\nheard calls: the hearing is said (name/heard) a median {late[len(late) // 2]:.2f} s after the clip ends (10-90 %: {late[len(late) // 10]:.2f} to {late[9 * len(late) // 10]:.2f})')
    print('\n'.join(out))
    if args.out:
        os.makedirs(args.out, exist_ok=True)
        with open(os.path.join(args.out, 'clips.tsv'), 'w') as f:
            bars = sorted(hearings)
            f.write('file\tlabel\tkind\tuse\tprovider\tvoice\tstyle\tlevel\ttext\ttop_step_score\t' + '\t'.join(f'best_{b}' for b in bars) + '\n')
            for c in keep:
                f.write('\t'.join([c['original'], c['label'], kind(c['text'], c['label']), c['use'], c['provider'], c['voice'], c['style'], c['level'], c['text'], f"{c['top']:.4f}"] + [f"{c['best'].get(b, 0):.4f}" for b in bars]) + '\n')
        with open(os.path.join(args.out, 'tables.txt'), 'w') as f:
            f.write('\n'.join(out) + '\n')


def merge(args):
    """Segments cut from one recording, each named by its first sample, as one recording's lines:
    times moved to the recording's, and a segment's first LEAD seconds (its run-up) left out."""
    for path in args.replays:
        for line in open(path):
            cells = line.rstrip('\n').split('\t')
            base = int(re.search(r'(\d+)\.pcm$', cells[0]).group(1)) / 16000
            if cells[1] == 'hearing' and float(cells[3]) >= args.lead:
                cells[3], cells[5] = f'{float(cells[3]) + base:.2f}', f'{float(cells[5]) + base:.2f}'
            elif cells[1] == 'step' and float(cells[2]) >= args.lead:
                cells[2] = f'{float(cells[2]) + base:.2f}'
            else:
                continue
            print('\t'.join(['merged'] + cells[1:]))


def frames_db(path):
    """Each 20 ms frame's loudest sample in dBFS (a level only; no sound is kept or played)."""
    import array
    import math
    data = open(path, 'rb').read()
    if data[:4] == b'RIFF':
        data = data[44:]
    samples = array.array('h')
    samples.frombytes(data[:len(data) // 2 * 2])
    out = []
    for i in range(0, len(samples) - 319, 320):
        peak = max(max(samples[i:i + 320]), -min(samples[i:i + 320]))
        out.append(20 * math.log10(max(peak, 1) / 32768))
    return out


def starts(args):
    """Where lines start in an unlabelled recording, by level alone: a frame at or over --floor after
    --quiet seconds with none (a stand-in for the voice's detector, which this is not). Then, at each
    bar, the hearings that began within --window of a line's start, as the product's one rule asks."""
    hearings, _ = read_replay(args.replay)
    db = frames_db(args.sound)
    ranked = sorted(db)
    print(f'frames of 20 ms: {len(db)}; loudest sample dBFS p10 {ranked[len(db) // 10]:.1f}, p50 {ranked[len(db) // 2]:.1f}, p90 {ranked[9 * len(db) // 10]:.1f}')
    need = int(args.quiet / 0.02)
    line_starts, quiet = [], need
    for i, level in enumerate(db):
        if level >= args.floor:
            if quiet >= need:
                line_starts.append(i * 0.02)
            quiet = 0
        else:
            quiet += 1
    hours = len(db) * 0.02 / 3600
    print(f'floor {args.floor} dBFS, quiet {args.quiet} s: {len(line_starts)} line starts in {hours:.2f} h')
    print('bar\thearings\tan hour\tbegan within the window of a line start\tan hour')
    for b in sorted(hearings):
        inside = 0
        for began, _, _ in hearings[b]:
            i = bisect.bisect_right(line_starts, began + 0.3) - 1
            inside += i >= 0 and began - line_starts[i] <= args.window
        print(f'{b}\t{len(hearings[b])}\t{len(hearings[b]) / hours:.1f}\t{inside}\t{inside / hours:.1f}')


def stream(args):
    hearings, steps = read_replay(args.replay)
    hours = args.seconds / 3600
    print(f'{args.seconds:.0f} s of sound, {len(steps)} steps scored')
    print('bar\thearings\tan hour')
    for b in sorted(hearings):
        print(f'{b}\t{len(hearings[b])}\t{len(hearings[b]) / hours:.1f}')
    if args.list is not None:
        print(f'\nhearings at {args.list}: began_s\tscore')
        for began, score, _ in hearings.get(args.list, []):
            print(f'{began:.2f}\t{score:.3f}')
    if args.json:
        json.dump({str(b): v for b, v in hearings.items()}, open(args.json, 'w'))


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest='what', required=True)
    p = sub.add_parser('plays')
    p.add_argument('--replay', required=True)
    p.add_argument('--manifest', required=True)
    p.add_argument('--use', default='')
    p.add_argument('--bar', type=float, default=0.9)
    p.add_argument('--near', type=float, default=0.5)
    p.add_argument('--tail', type=float, default=1.5)
    p.add_argument('--out')
    s = sub.add_parser('stream')
    s.add_argument('--replay', required=True)
    s.add_argument('--seconds', type=float, required=True)
    s.add_argument('--list', type=float)
    s.add_argument('--json')
    m = sub.add_parser('merge')
    m.add_argument('--lead', type=float, default=2.1)
    m.add_argument('replays', nargs='+')
    t = sub.add_parser('starts')
    t.add_argument('--replay', required=True)
    t.add_argument('--sound', required=True)
    t.add_argument('--floor', type=float, default=-45.0)
    t.add_argument('--quiet', type=float, default=0.6)
    t.add_argument('--window', type=float, default=2.5)
    args = ap.parse_args()
    {'plays': plays, 'stream': stream, 'merge': merge, 'starts': starts}[args.what](args)


if __name__ == '__main__':
    main()
