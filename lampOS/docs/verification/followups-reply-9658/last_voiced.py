"""Each clip's last voiced frame, the c baseline's definition, numbers only.

last_word_ms: the end of the last 10 ms frame whose level is within 35 dB of
the clip's loudest frame and over -60 dBFS, from the clip file itself (as in
c-last-word-ms-400.tsv's header). 16-bit PCM WAV, any rate, channels averaged.

    python3.12 -I last_voiced.py CLIPS.tsv > last-voiced.tsv

CLIPS.tsv: one `id<TAB>path` per line (no header). Output: `id`, `sha256`,
`ms` (clip length) and `last_word_ms`, tab-separated, with a header.
"""

import hashlib
import math
import struct
import sys
import wave


def frame_dbfs(samples):
    if not samples:
        return -math.inf
    rms = math.sqrt(sum(s * s for s in samples) / len(samples))
    return 20 * math.log10(rms / 32768) if rms > 0 else -math.inf


def last_word_ms(path):
    with wave.open(str(path), "rb") as w:
        if w.getsampwidth() != 2:
            raise ValueError(f"{path}: not 16-bit PCM")
        rate, ch, n = w.getframerate(), w.getnchannels(), w.getnframes()
        raw = w.readframes(n)
    values = struct.unpack(f"<{len(raw) // 2}h", raw)
    mono = [sum(values[i:i + ch]) / ch for i in range(0, len(values), ch)] if ch > 1 else list(values)
    step = rate // 100
    levels = [frame_dbfs(mono[i:i + step]) for i in range(0, len(mono) - step + 1, step)]
    if not levels:
        return None, round(len(mono) * 1000 / rate)
    loudest = max(levels)
    last = None
    for k, level in enumerate(levels):
        if level > -60 and level >= loudest - 35:
            last = k
    return (None if last is None else (last + 1) * 10), round(len(mono) * 1000 / rate)


def main(lines, out):
    out.write("id\tsha256\tms\tlast_word_ms\n")
    for line in lines:
        line = line.rstrip("\n")
        if not line:
            continue
        clip, path = line.split("\t")
        with open(path, "rb") as f:
            sha = hashlib.sha256(f.read()).hexdigest()
        last, length = last_word_ms(path)
        out.write(f"{clip}\t{sha}\t{length}\t{'-' if last is None else last}\n")


if __name__ == "__main__":
    with open(sys.argv[1]) as f:
        main(f, sys.stdout)
