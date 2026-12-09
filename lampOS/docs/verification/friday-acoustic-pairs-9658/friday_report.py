"""Friday's result post, from the run's own outputs, with the decision rule applied.

Inputs (all from the kit, numbers only):
- RUN_DIR/summary.json and RUN_DIR/ledger.jsonl (friday_run.py);
- friday-cases.json (friday_cases.py: speaker events by arm);
- friday-words.json (friday_words.py: first words by arm), optional;
- quality.json, optional: {"off"|"end"|"pause": {"judged": n, "both_pass": n,
  "spoken_discarded": n}} from the judges.

The rule is the one posted before the run (#9658 c7546142006): end is the goal
row's arm; pause replaces it only if it is eligible (at least 30 timed first
words, no spoken discarded reply, both-judges passes no more than 1 below
end's), is faster by at least 100 ms at the paired median with the paired p90
no more than 200 ms worse, and asks at most 2.2 times end's chat requests per
answered reply. The 2.2 s verdict is the chosen arm's first-word median.
"""

import argparse
import json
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
        near = sum(1 for x in routes if x.get("chat_near", 0) > 0)
        begun = sum(x.get("early_begun", 0) for x in routes)
        kept = sum(x.get("early_kept", 0) for x in routes)
        splits = sum(
            1 for r in cases["rows"]
            if r["arm"] == arm and r.get("eligible") and r.get("basis") == "multiple_verdicts"
        )
        usage = [u for r in rows for u in (r.get("chat_usage") or [])]
        cached = sorted(u["cached_tokens"] for u in usage)
        out[arm] = dict(
            played=len(rows),
            requests_per_answered=(sum(req) / len(req)) if req else None,
            near_route_cases=near,
            route_read=len(routes),
            keep_rate=(kept / begun) if begun else None,
            splits=splits,
            cached_p50=cached[len(cached) // 2] if cached else None,
        )
    return out


def decide(words, cases, counts, quality, paired):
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
    if q.get("pause") and q.get("end") and q["pause"]["both_pass"] < q["end"]["both_pass"] - 1:
        eligible = False
        reasons.append("pause's both-judges passes are more than 1 below end's")
    saving = paired.get("end_minus_pause", {})
    faster = (saving.get("p50_ms") or 0) >= 100 and (saving.get("p90_ms") or 0) >= -200
    if not faster:
        reasons.append(f"pause's paired saving over end is {ms(saving.get('p50_ms'))} ms (needs ≥ 100)")
    e, p = counts["end"]["requests_per_answered"], counts["pause"]["requests_per_answered"]
    cheap = e is not None and p is not None and p <= 2.2 * e
    if not cheap:
        reasons.append("pause's chat requests per answered reply are over 2.2× end's, or unread")
    chosen = "pause" if eligible and faster and cheap else "end"
    return chosen, reasons


def render(summary, ledger, cases, words, quality):
    counts = ledger_counts(ledger, cases)
    paired = (words or cases)["paired_saving"]
    chosen, reasons = decide(words, cases, counts, quality, paired)
    measure = "first word" if words else "speaker event (no cleared first-word reader)"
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
    lines += ["", f"**Rule** (c7546142006): the goal row's arm is **{chosen}**."]
    if chosen == "end" and reasons:
        lines.append("Pause stays out because: " + "; ".join(reasons) + ".")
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
