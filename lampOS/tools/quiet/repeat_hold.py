#!/usr/bin/env python3
"""Replay a night's sound through a repeated-audio hold, for #9697 goal 2
(the PM, 12 Dec 07:5x, piece 2; the idea is c7627479747 item 5).

The hold: a line whose sound matches the sound of a line the lamp heard
earlier, within LOOKBACK seconds, is held and never answered. A screen
looping a clip repeats its own sound exactly; a person saying the lamp's
name again doesn't.

Word-free by construction: it reads only the microphone's samples, inside
each heard line's span, and turns them into 16-bit spectral fingerprints
(the sign of energy differences across 17 bands, 300-3000 Hz, in time and
frequency: Haitsma and Kalker, 2002). It prints only counts, times and
rates. No words are read or made.

    python3 -I repeat_hold.py WAV LINES.tsv [PLAYS.tsv]

WAV: the night's microphone, 16-bit PCM, first channel used, any rate of
8 kHz or more.

LINES.tsv: a header line, then every line the lamp heard, tab-separated,
times in seconds on the WAV's clock:

    req  start  end  answered  why  said_end

- answered: 1 if the lamp answered the line, else 0.
- why: the answer's reason (called, going_on, after_call, ...) or -.
- said_end: when the lamp's words for that answer ended, or -.

PLAYS.tsv (optional): a header line, then `start end` of each played clip
(the test kits). A line overlapping one is a 'play' line: the kit's own
calls, whose answers are wanted, counted apart.

The replay walks the answered lines in order. A line held by the hold is
not answered, and its words are gone. A going-on line then stands only if
a kept answer's words ended within 20 s before it began, and an after-call
line only if a kept call ended within 15 s before it. Every other answer
stands unless the hold takes it. The hold never adds an answer.

Needs numpy.
"""

import sys
import wave
from pathlib import Path

import numpy as np

BANDS = (300.0, 3000.0, 17)  # low Hz, high Hz, band edges' count - 1 + 1
FRAME_S = 0.256
HOP_S = 0.032
MATCH_BER = 0.30  # bit error rate at or under which two stretches match
MIN_OVERLAP_S = 1.0
MIN_LAG_S = 3.0  # a line never matches one begun less than this before it
LOOKBACKS = (60, 600, 3600)
WITHIN_S = 20.0  # the going-on window
AFTER_CALL_S = 15.0
LOOP_S = 35.85  # Friday's loop, to read the matched lags against
COMMON = 200  # an index value with more entries than this casts no votes

POP = np.array([bin(i).count("1") for i in range(1 << 16)], dtype=np.uint8)


def read_tsv(path):
    rows = []
    with open(path) as f:
        head = f.readline().rstrip("\n").split("\t")
        for raw in f:
            raw = raw.rstrip("\n")
            if raw:
                rows.append(dict(zip(head, raw.split("\t"))))
    return rows


def num(v):
    return None if v in (None, "", "-") else float(v)


def read_lines(path):
    out = []
    for r in read_tsv(path):
        out.append({
            "req": r["req"],
            "start": float(r["start"]),
            "end": float(r["end"]),
            "answered": r.get("answered", "0") == "1",
            "why": r.get("why", "-") or "-",
            "said_end": num(r.get("said_end")),
        })
    out.sort(key=lambda ln: ln["start"])
    return out


def read_plays(path):
    if path is None:
        return []
    return [(float(r["start"]), float(r["end"])) for r in read_tsv(path)]


class Wav:
    def __init__(self, path):
        self.w = wave.open(str(path), "rb")
        if self.w.getsampwidth() != 2:
            raise SystemExit("WAV must be 16-bit PCM")
        self.rate = self.w.getframerate()
        self.channels = self.w.getnchannels()
        self.frames = self.w.getnframes()
        if self.rate < 8000:
            raise SystemExit("WAV rate under 8 kHz")

    @property
    def seconds(self):
        return self.frames / self.rate

    def span(self, start, end):
        a = max(0, int(start * self.rate))
        b = min(self.frames, int(end * self.rate))
        if b <= a:
            return np.zeros(0, dtype=np.float32)
        self.w.setpos(a)
        raw = self.w.readframes(b - a)
        x = np.frombuffer(raw, dtype="<i2")
        if self.channels > 1:
            x = x[:: self.channels]
        return x.astype(np.float32)


def band_edges(rate, n_fft):
    lo, hi, n = BANDS
    edges_hz = np.geomspace(lo, min(hi, rate / 2 - 1), n + 1)
    return np.round(edges_hz * n_fft / rate).astype(int)


def fingerprint(x, rate):
    """One 16-bit value per hop, or an empty array if the span is short."""
    frame = int(FRAME_S * rate)
    hop = int(HOP_S * rate)
    if len(x) < frame + hop:
        return np.zeros(0, dtype=np.uint16)
    n = 1 + (len(x) - frame) // hop
    idx = np.arange(frame)[None, :] + hop * np.arange(n)[:, None]
    win = np.hanning(frame).astype(np.float32)
    spec = np.abs(np.fft.rfft(x[idx] * win, axis=1)) ** 2
    edges = band_edges(rate, frame)
    energy = np.stack([spec[:, edges[k]:max(edges[k + 1], edges[k] + 1)].sum(axis=1)
                       for k in range(len(edges) - 1)], axis=1)
    d = energy[:, :-1] - energy[:, 1:]  # n x 16
    bits = (d[1:] - d[:-1]) > 0  # (n-1) x 16
    weights = (1 << np.arange(16)).astype(np.uint32)
    return (bits.astype(np.uint32) * weights).sum(axis=1).astype(np.uint16)


def ber(a, b, off):
    """Bit error rate of a against b with a[i] aligned to b[i + off], over
    their overlap, and the overlap's length in frames."""
    i0 = max(0, -off)
    i1 = min(len(a), len(b) - off)
    if i1 <= i0:
        return 1.0, 0
    x = a[i0:i1] ^ b[i0 + off:i1 + off]
    return float(POP[x].sum()) / (16.0 * (i1 - i0)), i1 - i0


def find_matches(lines, fps):
    """For each line, the earlier lines whose sound it matches, as
    (index, lag_s, ber)."""
    index = {}
    min_ov = int(MIN_OVERLAP_S / HOP_S)
    flips = [0] + [1 << k for k in range(16)]
    out = []
    for i, ln in enumerate(lines):
        fp = fps[i]
        found = []
        if len(fp) >= min_ov:
            votes = {}
            for f, v in enumerate(fp.tolist()):
                for fl in flips:
                    hits = index.get(v ^ fl)
                    if not hits or len(hits) > COMMON:
                        continue
                    for j, g in hits:
                        key = (j, (g - f) // 2)
                        votes[key] = votes.get(key, 0) + 1
            best = {}
            for (j, ob), c in votes.items():
                if c >= 3 and c > best.get(j, (0, 0))[0]:
                    best[j] = (c, ob)
            for j, (c, ob) in best.items():
                if ln["start"] - lines[j]["start"] < MIN_LAG_S:
                    continue
                top = None
                for off in range(2 * ob - 2, 2 * ob + 4):
                    e, ov = ber(fp, fps[j], off)
                    if ov >= min_ov and (top is None or e < top[0]):
                        top = (e, ov)
                if top is not None and top[0] <= MATCH_BER:
                    found.append((j, ln["start"] - lines[j]["start"], top[0]))
        out.append(found)
        for f, v in enumerate(fp.tolist()):
            index.setdefault(v, []).append((i, f))
    return out


def in_play(ln, plays):
    return any(ln["start"] < e and ln["end"] > s for s, e in plays)


def replay(lines, held):
    """The answers kept when lines in `held` are held by the hold."""
    kept = []
    for i, ln in enumerate(lines):
        if not ln["answered"]:
            continue
        b = ln["start"]
        if i in held:
            continue
        if ln["why"] == "going_on":
            ends = [lines[k]["said_end"] for k in kept
                    if lines[k]["said_end"] is not None and lines[k]["said_end"] <= b + 0.5]
            if not ends or b - max(ends) > WITHIN_S:
                continue
        elif ln["why"] == "after_call":
            calls = [lines[k]["end"] for k in kept
                     if lines[k]["why"] == "called" and lines[k]["end"] <= b + 0.5]
            if not calls or b - max(calls) > AFTER_CALL_S:
                continue
        kept.append(i)
    return kept


def clusters(n, matches):
    parent = list(range(n))

    def root(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a

    for i, found in enumerate(matches):
        for j, _, _ in found:
            parent[root(i)] = root(j)
    return [root(i) for i in range(n)]


def main(argv):
    if len(argv) not in (3, 4):
        raise SystemExit(__doc__)
    wav = Wav(argv[1])
    lines = read_lines(argv[2])
    plays = read_plays(argv[3] if len(argv) == 4 else None)
    play = [in_play(ln, plays) for ln in lines]
    fps = [fingerprint(wav.span(ln["start"], ln["end"]), wav.rate) for ln in lines]
    matches = find_matches(lines, fps)
    hours = wav.seconds / 3600.0
    answered = [i for i, ln in enumerate(lines) if ln["answered"]]
    out_ans = [i for i in answered if not play[i]]
    print(f"NIGHT hours={hours:.3f} lines={len(lines)} play_lines={sum(play)} "
          f"answered={len(answered)} answered_outside_plays={len(out_ans)} "
          f"heads_outside_plays={sum(1 for i in out_ans if lines[i]['why'] == 'called')}")

    lags = [lag for found in matches for _, lag, _ in found]
    near = sum(1 for lag in lags if abs(lag / LOOP_S - round(lag / LOOP_S)) * LOOP_S <= 1.0)
    print(f"MATCHES pairs={len(lags)} lines_matching_earlier={sum(1 for f in matches if f)} "
          f"lag_within_1s_of_{LOOP_S}s_multiple={near}/{len(lags)} "
          f"chance={2.0 / LOOP_S:.2f}")

    for look in LOOKBACKS:
        held = {i for i, found in enumerate(matches)
                if any(lag <= look for _, lag, _ in found)}
        kept = replay(lines, held)
        kept_out = [i for i in kept if not play[i]]
        heads_held = sum(1 for i in out_ans if lines[i]["why"] == "called" and i in held)
        play_held = sum(1 for i in answered if play[i] and i in held)
        play_lost = sum(1 for i in answered if play[i] and i not in kept)
        print(f"HOLD lookback_s={look} held_lines={len(held)} "
              f"replies_outside_plays before={len(out_ans)} after={len(kept_out)} "
              f"an_hour before={len(out_ans) / hours:.2f} after={len(kept_out) / hours:.2f} "
              f"heads_held={heads_held} play_answers_held={play_held} play_answers_lost={play_lost}")

    look = max(LOOKBACKS)
    root = clusters(len(lines), [[m for m in f if m[1] <= look] for f in matches])
    groups = {}
    for i in range(len(lines)):
        groups.setdefault(root[i], []).append(i)
    held = {i for i, found in enumerate(matches) if any(lag <= look for _, lag, _ in found)}
    kept = set(replay(lines, held))
    rows = []
    for members in groups.values():
        if len(members) < 2:
            continue
        hearing = {i: n + 1 for n, i in enumerate(sorted(members, key=lambda k: lines[k]["start"]))}
        ans = [i for i in members if lines[i]["answered"] and not play[i]]
        first_held = min((hearing[i] for i in members if i in held), default=None)
        rows.append((len(members), len(ans), sum(1 for i in ans if i in kept), first_held,
                     sum(1 for i in members if play[i])))
    rows.sort(reverse=True)
    for size, ans, kept_n, first_held, plays_in in rows[:20]:
        print(f"SOUND hearings={size} answered_before={ans} answered_after={kept_n} "
              f"first_held_at_hearing={first_held} play_lines={plays_in}")
    print(f"SOUNDS repeated={len(rows)} lines_in_them={sum(r[0] for r in rows)} "
          f"single_lines={sum(1 for m in groups.values() if len(m) == 1)}")


if __name__ == "__main__":
    main(sys.argv)
