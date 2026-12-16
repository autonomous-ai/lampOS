#!/usr/bin/env python3
"""What a speech-to-text stand-in writes where lamp-name heard something (#9697). Counts only.

    python words_standin.py stream --replay REPLAY.tsv --sound FILE [--bar 0.5] [--model small.en]
    python words_standin.py plays  --clips clips.tsv --manifest lamp-manifest.tsv --sound rec.pcm
    python words_standin.py lines  --replay REPLAY.tsv --sound FILE --out LINES.tsv [--floor -45] [--quiet 0.6]

Needs faster-whisper (a local model: no sound leaves this machine). It is a stand-in: the product's
speech to text is another service and writes other words. `stream`: for each hearing at --bar in
`name_replay`'s output, the sound from 2 s before it began to 3 s after is written down, and what
the words hold is counted by the hearing's band. `plays`: each play's own sound, and what its words
began with (as `second_provider::name_words::began_with`), by label, kind and band. No word is
printed or kept. `lines`: the stream cut into lines by level alone (a 20 ms frame at --floor dBFS or over
after --quiet seconds with none; a stand-in for the voice's detector), and for each line lamp-name's best step
score from 0.3 s before its start to 2.5 s after (the replay needs --scores), what the stand-in's words for
the line began with, and what they hold (of its first 8 s). One row a line; no word is written.
"""
import argparse
import collections
import csv
import re

import numpy as np

GREETINGS = ('hey', 'hi', 'hello')
FILLERS = ('um', 'uh', 'oh', 'so', 'well', 'hmm')


def began_with(heard):
    """As `name_words::began_with` in lamp-voice."""
    pieces = [p for p in heard.split() if re.search(r"[\w']", p)]
    if not pieces:
        return 'no_words'
    words = []
    for p in pieces:
        word = ''.join(ch for ch in p if ch.isalnum() or ch == "'")
        words.append((word.lower(), p[-1] in ',.!?;:', word[:1].isupper()))
    words[-1] = (words[-1][0], True, words[-1][2])
    while words and words[0][0] in FILLERS:
        words = words[1:]
    if len(words) >= 2 and words[0][0] in ('ok', 'okay'):
        if words[1][0] == 'lamp':
            return 'ok_lamp'
        words = words[1:]
    if len(words) >= 2 and words[0][0] in GREETINGS:
        name, set_off, capital = words[1]
        if name == 'lamp':
            return 'greeting_lamp'
        if name in ('lam', 'lamb'):
            return 'greeting_lam_or_lamb'
        if set_off or (capital and name != 'i' and not name.startswith("i'")):
            return 'greeting_another_name'
    return 'other'


def holds(text):
    """For a cut of a stream, which is no line: what its words hold anywhere."""
    words = re.findall(r"[a-z']+", text.lower())
    if not words:
        return 'no_words'
    for a, b in zip(words, words[1:]):
        if a in GREETINGS and b == 'lamp':
            return 'greeting_lamp'
    for a, b in zip(words, words[1:]):
        if a in GREETINGS and b in ('lam', 'lamb'):
            return 'greeting_lam_or_lamb'
    for a, b in zip(words, words[1:]):
        if a in ('ok', 'okay') and b == 'lamp':
            return 'ok_lamp'
    if any(w in ('lamp', 'lamps') for w in words):
        return 'lamp_elsewhere'
    return 'other'


def sound(path):
    data = np.fromfile(path, dtype='<i2')
    if open(path, 'rb').read(4) == b'RIFF':
        data = data[22:]
    return data.astype(np.float32) / 32768


def written(model, samples):
    segments, _ = model.transcribe(samples, language='en', beam_size=5, condition_on_previous_text=False)
    return ' '.join(s.text.strip() for s in segments)


def band(score):
    return 'bar (0.9 and up)' if score >= 0.9 else 'near (0.5 to 0.9)' if score >= 0.5 else 'under 0.5'


def stream(args, model):
    samples = sound(args.sound)
    counts = collections.Counter()
    for line in open(args.replay):
        c = line.rstrip('\n').split('\t')
        if c[1] != 'hearing' or float(c[2]) != args.bar:
            continue
        began, score = float(c[3]), float(c[4])
        cut = samples[max(0, int((began - 2.0) * 16000)):int((began + 3.0) * 16000)]
        counts[(band(score), holds(written(model, cut)))] += 1
    print(f'{args.sound.split("/")[-1]}: hearings at {args.bar} or over, by band and what the stand-in wrote around them')
    for (b, what), n in sorted(counts.items()):
        print(f'{b}\t{what}\t{n}')


def plays(args, model):
    samples = sound(args.sound)
    rows = {(r['original'], r['level']): r for r in csv.DictReader(open(args.manifest), delimiter='\t')}
    counts = collections.Counter()
    out = open(args.out, 'w') if args.out else None
    if out:
        out.write('file\tlevel\tlabel\tkind\tband\tbegan\n')
    for clip in csv.DictReader(open(args.clips), delimiter='\t'):
        best = float(clip['best_0.5'])
        if args.only == 'missed-or-woken' and not (
                (clip['label'] == 'call' and float(clip['best_0.9']) == 0) or (clip['label'] != 'call' and best > 0)):
            continue
        row = rows[(clip['file'], clip['level'])]
        lo = float(row['cut_start_s'])
        cut = samples[max(0, int((lo - 0.3) * 16000)):int((lo + float(row['duration_s']) + 0.5) * 16000)]
        began = began_with(written(model, cut))
        b = band(max(best, float(clip['best_0.9'])))
        kind = clip['kind'].split(' (')[0] if clip['label'] != 'call' else 'call'
        counts[(clip['label'], kind, b, began)] += 1
        if out:
            out.write(f"{clip['file']}\t{clip['level']}\t{clip['label']}\t{kind}\t{b}\t{began}\n")
            out.flush()
    print('label\tkind\tband\twords began with (stand-in)\tclips')
    for key, n in sorted(counts.items()):
        print('\t'.join(key) + f'\t{n}')


def lines(args, model):
    samples = sound(args.sound)
    steps = []
    for line in open(args.replay):
        c = line.rstrip('\n').split('\t')
        if c[1] == 'step':
            steps.append((float(c[2]), float(c[3])))
    steps.sort()
    times = [t for t, _ in steps]
    frames = len(samples) // 320
    peak = np.abs(samples[:frames * 320]).reshape(frames, 320).max(axis=1)
    loud = peak >= 10 ** (args.floor / 20)
    need = int(args.quiet / 0.02)
    found, quiet, start, last = [], need, None, 0
    for i in range(frames):
        if loud[i]:
            if quiet >= need:
                if start is not None:
                    found.append((start, last + 1))
                start = i
            quiet, last = 0, i
        else:
            quiet += 1
    if start is not None:
        found.append((start, last + 1))
    import bisect
    with open(args.out, 'w') as out:
        out.write('line\tstart_s\tend_s\tbest_step_score\tbegan\tholds\n')
        for n, (a, b) in enumerate(found):
            lo, hi = a * 0.02, b * 0.02
            i, j = bisect.bisect_left(times, lo - 0.3), bisect.bisect_right(times, lo + 2.5)
            best = max((s for _, s in steps[i:j]), default=0.0)
            cut = samples[max(0, int((lo - 0.2) * 16000)):int((min(hi, lo + 8.0) + 0.3) * 16000)]
            text = written(model, cut) if hi - lo >= 0.1 else ''
            out.write(f'{n}\t{lo:.2f}\t{hi:.2f}\t{best:.4f}\t{began_with(text)}\t{holds(text)}\n')
            out.flush()
    print(f'{len(found)} lines in {frames * 0.02 / 3600:.2f} h')


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest='what', required=True)
    s = sub.add_parser('stream')
    s.add_argument('--replay', required=True)
    s.add_argument('--sound', required=True)
    s.add_argument('--bar', type=float, default=0.5)
    p = sub.add_parser('plays')
    p.add_argument('--clips', required=True)
    p.add_argument('--manifest', required=True)
    p.add_argument('--sound', required=True)
    p.add_argument('--only', default='all')
    p.add_argument('--out')
    li = sub.add_parser('lines')
    li.add_argument('--replay', required=True)
    li.add_argument('--sound', required=True)
    li.add_argument('--out', required=True)
    li.add_argument('--floor', type=float, default=-45.0)
    li.add_argument('--quiet', type=float, default=0.6)
    for q in (s, p, li):
        q.add_argument('--model', default='small.en')
        q.add_argument('--models-dir')
    args = ap.parse_args()
    from faster_whisper import WhisperModel
    model = WhisperModel(args.model, device='cpu', compute_type='int8', download_root=args.models_dir, cpu_threads=4)
    {'stream': stream, 'plays': plays, 'lines': lines}[args.what](args, model)


if __name__ == '__main__':
    main()
