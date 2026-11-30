"""Builds the playback blocks for recording Backend's "Hey Lamp" clips through lamp-dbda (28 Nov 2026, first builder).

    python -I build_blocks.py TAR OUTDIR

Picks 1,200 calls + 1,200 not-calls from the train split (ElevenLabs and Gemini), 300 + 300 from the held-out test
split (the same providers) and 100 + 100 from the OpenAI test-only slice, spread evenly over voices and styles
(seed 1128). Writes blocks of 100 clips: a 0.3 s sync chirp (500 Hz to 4 kHz), 0.5 s of silence, then each clip and
0.6 s of silence, 16 kHz mono 16-bit. index.tsv gives each clip's block and exact offset in it.
"""
import csv, io, math, os, random, sys, tarfile, wave
import numpy as np

tar_path, out = sys.argv[1], sys.argv[2]
RATE, GAP, LEAD = 16000, 0.6, 0.5
with tarfile.open(tar_path) as t:
    rows = list(csv.DictReader(io.TextIOWrapper(t.extractfile('manifest.tsv'), encoding='utf-8'), delimiter='\t'))
rng = random.Random(1128)
def spread(cands, n):
    by = {}
    for r in cands: by.setdefault((r['voice'], r['style']), []).append(r)
    for v in by.values(): rng.shuffle(v)
    keys = sorted(by); rng.shuffle(keys); picked = []
    while len(picked) < n and any(by[k] for k in keys):
        for k in keys:
            if by[k] and len(picked) < n: picked.append(by[k].pop())
    return picked
def pool(split, providers, label):
    return [r for r in rows if r['split'] == split and r['provider'] in providers and r['label'] == label]
plan = []
for split, provs, n in (('train', ('elevenlabs', 'gemini'), 1200), ('test', ('elevenlabs', 'gemini'), 300), ('test', ('openai',), 100)):
    for label in ('call', 'not-call'):
        got = spread(pool(split, provs, label), n)
        plan += [dict(r, use='train' if split == 'train' else ('test-extra' if provs == ('openai',) else 'test')) for r in got]
        print(f'{split} {"+".join(provs)} {label}: {len(got)}')
rng.shuffle(plan)
want = {r['file'] for r in plan}
audio = {}
with tarfile.open(tar_path) as t:
    for m in t:
        if m.name in want:
            with wave.open(t.extractfile(m)) as w:
                assert w.getframerate() == RATE and w.getnchannels() == 1 and w.getsampwidth() == 2, m.name
                audio[m.name] = np.frombuffer(w.readframes(w.getnframes()), dtype='<i2')
print(f'read {len(audio)} of {len(want)} clips')
tt = np.arange(int(0.3 * RATE)) / RATE
chirp = (0.6 * 32767 * np.sin(2 * math.pi * (500 * tt + (4000 - 500) * tt * tt / (2 * 0.3))) * np.hanning(len(tt))).astype('<i2')
idx = open(os.path.join(out, 'index.tsv'), 'w')
idx.write('block\tlevel\tclip_in_block\toffset_s\tduration_s\tfile\tprovider\tvoice\tstyle\tlabel\tsplit\tuse\ttext\n')
plan = [r for r in plan if r['file'] in audio]
for b in range(0, len(plan), 100):
    part = plan[b:b + 100]; bn = b // 100; level = '1.0' if bn % 2 == 0 else '0.5'
    pieces = [chirp, np.zeros(int(LEAD * RATE), '<i2')]; pos = len(chirp) + int(LEAD * RATE)
    for i, r in enumerate(part):
        a = audio[r['file']]
        idx.write(f"{bn}\t{level}\t{i}\t{pos / RATE:.4f}\t{len(a) / RATE:.4f}\t{r['file']}\t{r['provider']}\t{r['voice']}\t{r['style']}\t{r['label']}\t{r['split']}\t{r['use']}\t{r['text']}\n")
        pieces += [a, np.zeros(int(GAP * RATE), '<i2')]; pos += len(a) + int(GAP * RATE)
    with wave.open(os.path.join(out, 'blocks', f'block-{bn:03d}.wav'), 'wb') as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE); w.writeframes(np.concatenate(pieces).tobytes())
idx.close()
print(f'{(len(plan) + 99) // 100} blocks, {len(plan)} clips')
