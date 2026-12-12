#!/usr/bin/env python3
"""How much of each chat request the provider's cache held, against how soon it
answered (#9658, the PM's c7646035553, 12 Dec). Numbers only.

    python3.12 -I cache_share.py LEDGER.jsonl [CHAT.tsv]

LEDGER.jsonl is a three-arm run's ledger (friday_run.py): each played case carries
`chat_usage` (the voice's `chat answer:` lines: first words or call ms from when it was
asked, prompt tokens, tokens from the cache) and `chat_requests` (its `chat request`
lines: bytes, messages, tools, ms until the answer began). CHAT.tsv, if given, is the
helper's chat-timing follower's file (time, first words ms, end ms, prompt tokens, from
the cache; '-' where no usage was given).

For every answer with usage: the cache's share (cached / prompt) and the uncached
tokens (prompt - cached), against first words. Where a case's request and usage lines
are as many, they are paired in order, adding the request's bytes and when its answer
began (the first byte). Bins by share and by uncached tokens, each with n and p50s,
then Spearman's rank correlations. No words of anyone's leave: only counts and ms.
"""
import json
import sys

SHARE_BINS = ((0.0, 0.5), (0.5, 0.8), (0.8, 0.9), (0.9, 0.95), (0.95, 1.01))
MISS_BINS = ((0, 256), (256, 512), (512, 1024), (1024, 2048), (2048, 4096), (4096, 10**9))


def p(values, q):
    """Nearest rank, lower middle (as the kit's tables)."""
    v = sorted(values)
    return v[max(0, int(q * len(v) + 0.999999) - 1)] if v else None


def ranks(values):
    order = sorted(range(len(values)), key=lambda i: values[i])
    r = [0.0] * len(values)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and values[order[j + 1]] == values[order[i]]:
            j += 1
        for k in range(i, j + 1):
            r[order[k]] = (i + j) / 2 + 1
        i = j + 1
    return r


def spearman(xs, ys):
    if len(xs) < 3:
        return None
    rx, ry = ranks(xs), ranks(ys)
    mx, my = sum(rx) / len(rx), sum(ry) / len(ry)
    sxy = sum((a - mx) * (b - my) for a, b in zip(rx, ry))
    sxx = sum((a - mx) ** 2 for a in rx)
    syy = sum((b - my) ** 2 for b in ry)
    return round(sxy / (sxx * syy) ** 0.5, 2) if sxx and syy else None


def from_ledger(path):
    answers, unpaired = [], 0
    with open(path) as f:
        lines = f.readlines()
    for line in lines:
        row = json.loads(line)
        if not row.get("played"):
            continue
        usage = row.get("chat_usage") or []
        requests = row.get("chat_requests") or []
        paired = len(usage) == len(requests)
        unpaired += 0 if paired else 1
        for i, u in enumerate(usage):
            if not u.get("prompt_tokens"):
                continue
            a = dict(arm=row.get("arm"), first_ms=u["first_ms"], prompt=u["prompt_tokens"],
                     cached=u["cached_tokens"])
            if paired:
                a.update(bytes=requests[i]["bytes"], began_ms=requests[i]["answer_began_ms"])
            answers.append(a)
    return answers, unpaired


def from_tsv(path):
    answers = []
    with open(path) as f:
        lines = f.readlines()
    for line in lines:
        cells = line.split()
        if len(cells) < 5 or not cells[1].isdigit() or not cells[3].isdigit() or not cells[4].isdigit():
            continue
        if int(cells[3]) == 0:
            continue
        answers.append(dict(arm="follower", first_ms=int(cells[1]), prompt=int(cells[3]),
                            cached=int(cells[4])))
    return answers


def table(answers, title):
    out = [f"### {title}: {len(answers)} answers with usage", ""]
    if not answers:
        return out
    share = [a["cached"] / a["prompt"] for a in answers]
    miss = [a["prompt"] - a["cached"] for a in answers]
    began = [a for a in answers if "began_ms" in a]
    out.append(f"prompt tokens p50 {p([a['prompt'] for a in answers], .5)}, cache share p50 "
               f"{p(share, .5):.2f}, uncached tokens p50 {p(miss, .5)}; first words p50/p90 "
               f"{p([a['first_ms'] for a in answers], .5)}/{p([a['first_ms'] for a in answers], .9)} ms"
               + (f"; paired with its request: {len(began)}, bytes p50 {p([a['bytes'] for a in began], .5)}, "
                  f"answer began p50 {p([a['began_ms'] for a in began], .5)} ms" if began else ""))
    out.append("")
    for name, key, bins, fmt in (("cache share", lambda a: a["cached"] / a["prompt"], SHARE_BINS,
                                  lambda lo, hi: f"{lo:.2f}–{min(hi, 1):.2f}"),
                                 ("uncached tokens", lambda a: a["prompt"] - a["cached"], MISS_BINS,
                                  lambda lo, hi: f"{lo}–{hi if hi < 10**9 else '…'}")):
        out += [f"| {name} | n | first words p50 / p90 | answer began p50 (n) | prompt p50 |",
                "|---|---:|---:|---:|---:|"]
        for lo, hi in bins:
            sel = [a for a in answers if lo <= key(a) < hi]
            if not sel:
                continue
            b = [a["began_ms"] for a in sel if "began_ms" in a]
            out.append(f"| {fmt(lo, hi)} | {len(sel)} | {p([a['first_ms'] for a in sel], .5)} / "
                       f"{p([a['first_ms'] for a in sel], .9)} | {p(b, .5) if b else '—'} ({len(b)}) | "
                       f"{p([a['prompt'] for a in sel], .5)} |")
        out.append("")
    out.append("Spearman, first words against: cache share "
               f"{spearman(share, [a['first_ms'] for a in answers])}, uncached tokens "
               f"{spearman(miss, [a['first_ms'] for a in answers])}, prompt tokens "
               f"{spearman([a['prompt'] for a in answers], [a['first_ms'] for a in answers])}"
               + (f"; answer began against uncached tokens "
                  f"{spearman([a['prompt'] - a['cached'] for a in began], [a['began_ms'] for a in began])}, "
                  f"against bytes {spearman([a['bytes'] for a in began], [a['began_ms'] for a in began])}"
                  if len(began) >= 3 else ""))
    out.append("")
    return out


def main(argv):
    answers, unpaired = from_ledger(argv[1])
    lines = [f"cache_share.py: {len(answers)} answers from the ledger; {unpaired} played cases' "
             "request and usage lines not as many, so not paired", ""]
    lines += table(answers, "the run, all arms")
    for arm in sorted({a["arm"] for a in answers if a["arm"]}):
        lines += table([a for a in answers if a["arm"] == arm], f"arm {arm}")
    if len(argv) > 2:
        lines += table(from_tsv(argv[2]), "the follower's chat.tsv")
    print("\n".join(lines))


if __name__ == "__main__":
    main(sys.argv)
