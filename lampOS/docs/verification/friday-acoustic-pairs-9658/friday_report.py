"""Friday's result post, from the run's own outputs, with the decision rule applied.

Inputs (all from the kit, numbers only):
- RUN_DIR/summary.json and RUN_DIR/ledger.jsonl (friday_run.py);
- friday-cases.json (friday_cases.py: speaker events by arm);
- friday-words.json (friday_words.py: first words by arm), optional;
- quality.json, optional: {"off"|"end"|"pause": {"judged": n, "both_pass": n,
  "spoken_discarded": n}} from the judges.

The rule is the one posted before the run (#9658 c7546142006): end is the goal
row's arm; pause replaces it only if it is eligible (at least 30 timed first
words, no spoken discarded reply, a both-judges pass rate no more than one
judged reply below end's), and if, on the clips timed in both arms, pause is
faster by at least 100 ms at the median of pause - end and its 90th-percentile
slowdown (pause - end) is at most 200 ms, and it asks at most 2.2 times end's
chat requests per answered reply. The 2.2 s verdict is the chosen arm's first-word median.
"""

import argparse
import json
import math
from collections import Counter
from pathlib import Path

ARMS = ("off", "end", "pause")
TARGET_MS = 2200


def ms(v):
    return "—" if v is None else f"{v:,.0f}"


def ledger_counts(ledger, cases):
    """Per arm: chat requests per answered reply, routes, keep rate, splits."""
    answered = {r["attempt"]: r for r in cases["rows"] if r.get("answered")}
    out = {}
    for arm in ARMS:
        rows = [r for r in ledger if r.get("arm") == arm and r.get("played")]
        req = [len(r["chat_requests"]) for r in rows if r.get("chat_requests") is not None and r["attempt"] in answered]
        routes = [r["routes"] for r in rows if r.get("routes")]
        # The voice writes its routes line at its start and when they change, so in a
        # block (one voice run) only its first case reads it (12 Dec, the PM's
        # c7642513608): a case is near when any case of its block read near.
        # Every row names its block (Reviewer 3's P3, c7645353312): rows without
        # one would all count as one block.
        missing = sum(1 for r in rows if r.get("routes") and r.get("block") is None)
        if missing:
            raise ValueError(f"{missing} ledger rows with routes name no block")

        def block_reads(key):
            return {r.get("block") for r in rows if (r.get("routes") or {}).get(key, 0) > 0}
        chat_blocks, speech_blocks = block_reads("chat_near"), block_reads("speech_near")
        near = sum(1 for r in rows if r.get("routes") and r.get("block") in chat_blocks)
        speech_near = sum(1 for r in rows if r.get("routes") and r.get("block") in speech_blocks)
        begun = sum(x.get("early_begun", 0) for x in routes)
        kept = sum(x.get("early_kept", 0) for x in routes)
        splits = sum(
            1 for r in cases["rows"]
            if r["arm"] == arm and r.get("eligible") and r.get("basis") == "multiple_verdicts"
        )
        speech = [p for r in rows for p in (r.get("speech_first") or [])]
        usage = [u for r in rows for u in (r.get("chat_usage") or [])]
        cached = sorted(u["cached_tokens"] for u in usage)
        out[arm] = dict(
            played=len(rows),
            requests_per_answered=(sum(req) / len(req)) if req else None,
            near_route_cases=near,
            speech_near_cases=speech_near,
            route_read=len(routes),
            keep_rate=(kept / begun) if begun else None,
            splits=splits,
            cached_p50=cached[len(cached) // 2] if cached else None,
            speech_first=dict(Counter(p["connection"] for p in speech)),
        )
    return out


def per_clip(words, cases):
    """pause - end in ms for every clip timed in both arms, from the reader the
    verdict uses (first words when given, else speaker events)."""
    rows, key = (words["rows"], "last_frame_to_mic_word_ms") if words else (cases["rows"], "last_voiced_to_answer_start_ms")
    by = {}
    for r in rows:
        if r.get(key) is not None and r["arm"] in ("end", "pause") and (words or r.get("eligible")):
            by.setdefault(r["clip"], {})[r["arm"]] = r[key]
    return [v["pause"] - v["end"] for v in by.values() if "end" in v and "pause" in v]


def nearest(values, q):
    values = sorted(values)
    return values[max(0, math.ceil(len(values) * q) - 1)] if values else None


def decide(words, cases, counts, quality):
    """The rule: which arm is the goal row's, and why."""
    def timed(arm):
        if words:
            return words["arms"][arm]["timed"]
        return cases["arms"][arm]["last_voiced_to_answer_start"]["timed"]

    reasons = []
    q = quality or {}
    eligible = timed("pause") >= 30
    if not eligible:
        reasons.append(f"pause has {timed('pause')} timed replies, under 30")
    if q.get("pause", {}).get("spoken_discarded", 0):
        eligible = False
        reasons.append("pause spoke a discarded reply")
    if q.get("pause") and q.get("end"):
        # Rates on the clips both arms answered: pause may be at most one
        # judged reply below end's rate.
        e, p = q["end"], q["pause"]
        if not e.get("judged") or not p.get("judged"):
            eligible = False
            reasons.append("an arm has no judged replies on the common clips")
        elif p["both_pass"] / p["judged"] < e["both_pass"] / e["judged"] - 1 / e["judged"]:
            eligible = False
            reasons.append("pause's both-judges pass rate is more than one reply below end's")
    slower = per_clip(words, cases)
    # The same nearest rank on end - pause as the paired table shows.
    saving = nearest([-d for d in slower], 0.5) if slower else None
    tail = nearest(slower, 0.9) if slower else None
    faster = saving is not None and saving >= 100 and tail <= 200
    if not faster:
        reasons.append(
            f"on {len(slower)} common clips pause saves {ms(saving)} ms at the median (needs ≥ 100) "
            f"and its 90th-percentile slowdown is {ms(tail)} ms (needs ≤ 200)"
        )
    e, p = counts["end"]["requests_per_answered"], counts["pause"]["requests_per_answered"]
    cheap = e is not None and p is not None and p <= 2.2 * e
    if not cheap:
        reasons.append("pause's chat requests per answered reply are over 2.2× end's, or unread")
    chosen = "pause" if eligible and faster and cheap else "end"
    return chosen, reasons


def render(summary, ledger, cases, words, quality):
    # A first-word reader that read no case in any arm (no mic audio or no
    # topic carrying words was recorded) cannot decide: speaker events do.
    unread = words is not None and all(words["arms"][a]["timed"] == 0 for a in ARMS)
    if unread:
        words = None
    counts = ledger_counts(ledger, cases)
    paired = (words or cases)["paired_saving"]
    chosen, reasons = decide(words, cases, counts, quality)
    if words:
        measure = "first word"
    elif cases.get("measure") == "first_answer_playout_from_stages":
        # A run without voice_exchange (friday_cases.run_measure): the answer's own
        # first sound, a wait sound skipped, from each case's answer_stages.
        measure = "speaker event: the answer's first sound, a wait sound skipped"
    else:
        measure = "speaker event: first answer playout"
    if words:
        median = words["arms"][chosen]["p50_ms"]
        n = words["arms"][chosen]["timed"]
    else:
        stats = cases["arms"][chosen]["last_voiced_to_answer_start"]
        median, n = stats["nearest_rank_p50_ms"], stats["timed"]
    hit = median is not None and median <= TARGET_MS and n >= 30
    product_route = all(counts[a]["near_route_cases"] == counts[a]["route_read"] > 0 for a in ARMS)
    lines = [
        f"**Friday 11 Dec, lamp-dbda, three arms: {'REACHED' if hit else 'MISSED'} — "
        f"the {chosen} arm's {measure} median is {ms(median)} ms on {n} replies "
        f"(goal ≤ {TARGET_MS} ms on ≥ 30).**",
        "",
        f"Run: {summary['outcome']}, {summary['product']}. Cases played: "
        + ", ".join(f"{a} {summary['played'][a]}" for a in ARMS)
        + f". Route: {'the product reached the near chat in every read case' if product_route else 'the near chat was not read in every case (see per arm)'}"
        + (f"; kit near option set for {', '.join(summary['near_route'])}" if summary.get("near_route") else "")
        + ".",
        "",
        "| Arm | First word p50 / p90 (n) | Speaker event p50 / p90 (n) | Within 2.2 s | Requests per answered | Early chats kept | Lines split | Near-route cases |",
        "|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for a in ARMS:
        w = words["arms"][a] if words else None
        s = cases["arms"][a]["last_voiced_to_answer_start"]
        c = counts[a]
        first = f"{ms(w['p50_ms'])} / {ms(w['p90_ms'])} ({w['timed']})" if w else "—"
        event = f"{ms(s['nearest_rank_p50_ms'])} / {ms(s['p90_ms'])} ({s['timed']})"
        within = (w or {}).get("within_2200", s["within_2200"])
        req = "—" if c["requests_per_answered"] is None else f"{c['requests_per_answered']:.2f}"
        keep = "—" if c["keep_rate"] is None else f"{c['keep_rate']:.0%}"
        lines.append(f"| {a} | {first} | {event} | {within} | {req} | {keep} | {c['splits']} | {c['near_route_cases']}/{c['route_read']} |")
    if words:
        # A sound just before the first word is refused, not timed (code 14,
        # 10 Dec): in a noisy room it can cut an arm's count, so it is shown
        # apart from the other refusals (Pipeline's note on b135adf9a6).
        def refused(a, sound):
            got = words["arms"][a].get("reasons", {})
            return sum(v for k, v in got.items() if k != "0" and (k == "14") == sound)
        lines += ["", "First words not timed: " + "; ".join(
            f"{a} {refused(a, True)} with a sound just before the word, {refused(a, False)} for other reasons"
            for a in ARMS) + "."]
    if cases.get("measure") == "first_answer_playout_from_stages":
        beside = "; ".join(
            f"{a} {ms(cases['arms'][a]['last_voiced_to_first_sound']['nearest_rank_p50_ms'])} / "
            f"{ms(cases['arms'][a]['last_voiced_to_first_sound']['p90_ms'])} "
            f"({cases['arms'][a]['last_voiced_to_first_sound']['timed']}), {cases['arms'][a]['cued']} cued"
            for a in ARMS)
        lines += ["", "The goal's measure is the answer's first sound (a wait sound skipped; cued cases stay in). "
                  "Beside it, the first reply sound with a wait sound counted, p50 / p90 (n): " + beside + "."]
    lines += ["", "| Paired by clip | Clips | p50 | p90 |", "|---|---:|---:|---:|"]
    for k, v in paired.items():
        lines.append(f"| {k.replace('_minus_', ' − ')} | {v['clips']} | {ms(v['p50_ms'])} | {ms(v['p90_ms'])} |")
    if quality:
        lines += ["", "| Quality | Judged | Both judges pass | Spoken discarded |", "|---|---:|---:|---:|"]
        for a in ARMS:
            if a in quality:
                q = quality[a]
                lines.append(f"| {a} | {q['judged']} | {q['both_pass']} | {q.get('spoken_discarded', 0)} |")
    else:
        lines += ["", "Quality: the judges' results are not in yet; the arm choice above holds only if they keep it."]
    lines += ["", f"**Rule** (c7546142006): the goal row's arm is **{chosen}**, on the {measure}."]
    if chosen == "end" and reasons:
        lines.append("Pause stays out because: " + "; ".join(reasons) + ".")
    if unread:
        lines.append("The first-word reader read no case (no mic audio or no topic carrying words was recorded), so the speaker event decides.")
    lines.append(
        "Cases whose relay routes named near speech: "
        + "; ".join(f"{a} {counts[a]['speech_near_cases']}/{counts[a]['route_read']}" for a in ARMS)
        + "."
    )
    lines.append(
        "Speech's first piece, by connection (#9658, `LAMP_SECOND_SPEECH_WARM_SOON`): "
        + "; ".join(
            f"{a} " + (", ".join(f"{k} {v}" for k, v in sorted(counts[a]["speech_first"].items())) or "unread")
            for a in ARMS
        )
        + "."
    )
    tiers = {a: cases["arms"][a].get("endpoint_tiers_timed", {}) for a in ARMS}
    lines.append(
        "End-of-turn holds among timed cases: "
        + "; ".join(f"{a} {dict(Counter(tiers[a]))}" for a in ARMS)
        + "."
    )
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    p.add_argument("cases", type=Path)
    p.add_argument("--words", type=Path)
    p.add_argument("--quality", type=Path)
    a = p.parse_args()
    load = lambda path: json.loads(path.read_bytes()) if path else None
    ledger = [json.loads(s) for s in (a.run / "ledger.jsonl").read_text().splitlines()]
    print(render(load(a.run / "summary.json"), ledger, load(a.cases), load(a.words), load(a.quality)), end="")
