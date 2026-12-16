"""Friday's goal row for #9658 (start replying within 2.2 s median on at least 30
lamp-dbda replies), from the two results, by the first builder's rules (#9658
c7571796826, 10 Dec 08:32 and 14:35). Numbers only.

- The product's number: the three-arm run's arm chosen by the kit's own rule
  (friday_report.decide), its median and timed count on the goal's measure.
- The one hop's number (#9658 c7656939559) uses timed replies with a confirmed
  full route and matching paired block receipts. Report all assigned timings and
  route causes beside it. Claim the trial goal only when both populations meet
  the timing bar and the paired verdict is conclusive, pending Third's read.

    python3.12 -I goal_row.py KIT RUN_DIR friday-cases.json onehop-rule.json

KIT is the SEALED Friday kit folder (second/9658-friday-kit at 1b10d291e5,
lampOS/docs/verification/friday-acoustic-pairs-9658): its SHA256SUMS must hash to
SEALED, so the readers are the ones read and sealed, never this branch's older copy.
"""

import json
import sys
from pathlib import Path

# Isolated mode omits the script directory from the import path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from onehop_rule import TIMED  # noqa: E402
from three_arm_post import sealed_kit  # noqa: E402

ONE_HOP = "met with #9942's one hop (default off, not in stable)"


def ms(v):
    return "—" if v is None else f"{round(v):,}"


def row(ledger, cases, onehop, kit):
    _, _, report = sealed_kit(kit)
    TARGET_MS = report.TARGET_MS
    counts = report.ledger_counts(ledger, cases)
    chosen, _ = report.decide(None, cases, counts, None)
    stats = cases["arms"][chosen]["last_voiced_to_answer_start"]
    p50, n = stats["nearest_rank_p50_ms"], stats["timed"]
    product_met = p50 is not None and p50 <= TARGET_MS and n >= 30
    on = onehop["arms"]["on"]
    has_answer_measure = onehop.get("timing_measure") == TIMED
    coverage = on.get("route_coverage") if has_answer_measure else None
    refused_fifth = onehop.get("fifth_block") not in (None, "counted")
    if refused_fifth and coverage is not None and "all_played" not in coverage:
        coverage = None  # Previous scorer included the refused block in its goal median.
    confirmed = on.get("route_confirmed") if coverage is not None else None
    assigned = coverage["assigned"] if coverage is not None else on

    def meets_bar(stats):
        return stats["timed"] >= 30 and stats["p50_ms"] is not None and stats["p50_ms"] <= TARGET_MS

    assigned_met = meets_bar(assigned)
    confirmed_met = confirmed is not None and meets_bar(confirmed)
    conclusive = onehop["verdict"] != "inconclusive"
    if confirmed is not None and confirmed_met != assigned_met:
        passing, missing = ("confirmed route", "assigned arm") if confirmed_met else ("assigned arm", "confirmed route")
        status = f"one-hop results disagree ({passing} meets the bar, {missing} misses it)"
        if product_met:
            status = "met in the product. The " + status
    elif product_met:
        status = "met in the product"
    elif confirmed_met and conclusive:
        status = ONE_HOP + ", pending Third's read of the trial"
    elif confirmed is None:
        status = "one-hop goal unverified"
    else:
        status = "missed"

    lines = [
        f"**#9658 goal row — {status}.** The target is {TARGET_MS:,} ms median to first sound on at least 30 lamp-dbda replies.",
        "",
        f"- **The product** (three-arm run, the rule's arm **{chosen}**) took {ms(p50)} ms on {n} replies, "
        + ("met" if product_met else "missed") + ".",
    ]
    if has_answer_measure:
        lines.append(f"- **Paired verdict** for #9422 was {onehop['verdict']} ({onehop['counted_pairs']} counted pairs).")
    if confirmed is None:
        lines.append(f"- Archived on-arm median was {ms(assigned['p50_ms'])} ms on {assigned['timed']} timed replies. "
                     "Rescore the block manifest to verify answer timing, matched receipts and route coverage.")
    else:
        routes = coverage["routes"]
        full = routes.get("all_relay", 0)
        exclusions = coverage["receipt_exclusions"]
        untimed = full - sum(exclusions.values()) - confirmed["timed"]
        all_played = coverage.get("all_played", assigned)
        lines.extend([
            f"- **Confirmed one-hop route** (default off) had {confirmed['timed']} timed replies "
            f"(p50 {ms(confirmed['p50_ms'])} ms, p90 {ms(confirmed['p90_ms'])} ms).",
            f"- **All assigned on-arm plays** had a median of {ms(all_played['p50_ms'])} ms on {all_played['timed']} "
            f"timed replies from {coverage['played']} plays.",
            f"- The complete route was observed on {full} of {coverage['played']} plays.",
        ])
        other = [f"{reason}={n}" for reason, n in sorted(routes.items()) if reason != "all_relay"]
        if other:
            lines[-1] += " Other route outcomes were " + ", ".join(other) + "."
        if refused_fifth:
            lines.append(f"- The assigned median used for the goal was {ms(assigned['p50_ms'])} ms "
                         f"on {assigned['timed']} timed replies after excluding block 5 ({onehop['fifth_block']}).")
        if exclusions:
            reasons = ", ".join(f"{reason}={n}" for reason, n in sorted(exclusions.items()))
            lines.append(f"- Full-route plays excluded by block receipts ({reasons}).")
        if untimed:
            lines.append(f"- {untimed} full-route plays had matching receipts and lacked a reply timing.")
        if confirmed["timed"] < 30:
            lines.append(f"- The confirmed sample is under 30 by {30 - confirmed['timed']} replies.")
    return status, "\n".join(lines)


if __name__ == "__main__":
    kit, run = sys.argv[1], Path(sys.argv[2])
    ledger = [json.loads(l) for l in (run / "ledger.jsonl").read_text().splitlines()]
    cases = json.loads(Path(sys.argv[3]).read_text())
    onehop = json.loads(Path(sys.argv[4]).read_text())
    print(row(ledger, cases, onehop, kit)[1])
