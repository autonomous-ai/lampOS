"""Runner bridge to the local speaker owner; rendering writes files only."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import speaker_owner as owner


def enabled():
    return (os.environ.get('SPEAKER_OWNER', '0') != '0' or
            bool(os.environ.get('EVAL_SPEAKER_ROOT') or os.environ.get('EVAL_SPEAKER_GENERATION')))


def configured():
    root = Path(os.environ.get('EVAL_SPEAKER_ROOT', ''))
    generation = os.environ.get('EVAL_SPEAKER_GENERATION', '')
    if (os.environ.get('SPEAKER_OWNER') != '1' or not root.is_absolute() or
            not owner.token(generation) or os.environ.get('PLAY_AT')):
        raise owner.Incomplete()
    return root, generation


def check(root, generation):
    with owner.locked(root):
        config, current = owner.state(root, generation)
        if current['phase'] != 'active' or not owner.fresh(config, current, owner.clock()):
            raise owner.Incomplete()


def play(root, generation, wav):
    key = owner.enqueue(root, generation, wav)
    until = owner.clock() + 75
    while owner.clock() < until:
        path = root / 'replies' / (key + '.json')
        if path.exists():
            value = owner.read(path)
            if value.get('key') != key or value.get('status') != 'ok':
                raise owner.Incomplete()
            t0, t1 = value.get('t0'), value.get('t1')
            if (any(type(t) not in (int, float) or not math.isfinite(t) for t in (t0,t1)) or
                    not 0 < t0 <= t1):
                raise owner.Incomplete()
            return t0, t1
        time.sleep(.05)
    owner.close(root, generation, 'play_reply_incomplete')
    raise owner.Incomplete()


def say(text, voice=None):
    root, generation = configured()
    check(root, generation)
    with tempfile.TemporaryDirectory(prefix='eval-speaker-render-') as directory:
        aiff, wav = Path(directory)/'line.aiff', Path(directory)/'line.wav'
        line = Path(directory)/'line.txt'
        line.write_text(text, encoding='utf-8')
        # Both commands write files. Only the independent owner produces sound.
        subprocess.run(['/usr/bin/say', '-o', str(aiff), '-f', str(line)] + (['-v', voice] if voice else []),
                       check=True, timeout=30, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(['/usr/bin/afconvert', '-f', 'WAVE', '-d', 'LEI16', str(aiff), str(wav)],
                       check=True, timeout=30, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        check(root, generation)  # Rendering time counts against the lease.
        return play(root, generation, wav)


def finish(root, generation=None):
    if generation is None:
        with owner.locked(root):
            generation = owner.read(root/'config.json').get('generation')
    owner.close(root, generation)
    until = owner.clock() + 90
    while owner.clock() < until:
        with owner.locked(root):
            _, current = owner.state(root, generation)
        if current['phase'] == 'closed':
            if current.get('active') is not None or current.get('result') not in ('unchanged','preserved'):
                raise owner.Incomplete()
            owner.unload(root, generation)
            return current['result'].upper()
        if current['phase'] == 'incomplete':
            # Removal can succeed while cleanup evidence remains incomplete.
            try:
                owner.unload(root, generation)
            except owner.Incomplete:
                pass  # The exiting owner's group may still be present; retry within the bound.
            else:
                raise owner.Incomplete()  # Job removal does not complete the missing state read.
        time.sleep(.1)
    raise owner.Incomplete()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('operation', choices=('start','sample','renew','check','finish'))
    ap.add_argument('root', type=Path)
    ap.add_argument('value', nargs='?')
    ap.add_argument('extra', nargs='?')
    args = ap.parse_args()
    try:
        if args.operation == 'start':
            print(owner.start(args.root, int(args.value)))
        elif args.operation == 'sample':
            check(args.root, args.value)
            print(owner.clock())
        elif args.operation == 'renew':
            owner.renew(args.root, args.value, float(args.extra))
        elif args.operation == 'check':
            check(args.root, args.value)
            print('ACTIVE')
        else:
            print(finish(args.root, args.value))
    except Exception:
        print('INCOMPLETE')
        return 9
    return 0


if __name__ == '__main__':
    sys.exit(main())
