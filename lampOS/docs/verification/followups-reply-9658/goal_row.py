"""Friday's goal row for #9658 (start replying within 2.2 s median on at least 30
lamp-dbda replies), from the two results, by the first builder's rules (#9658
c7571796826, 10 Dec 08:32 and 14:35). Numbers only.

- The product's number: the three-arm run's arm chosen by the kit's own rule
  (friday_report.decide), its median and timed count on the goal's measure.
- The one hop's number (#9422): the one-hop arm's median and timed count from
  onehop_rule.py. It counts only with at least 30 timed replies and a verdict on
  one release (at least 20 counted pairs, so not 'inconclusive'), and is labelled
  "met with #9942's one hop (default off, not in stable)"; Third's read of the
  trial is a condition no file shows, so the row says it is still needed.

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
    countable = on["timed"] >= 30 and onehop["verdict"] != "inconclusive"
    hop_met = countable and on["p50_ms"] is not None and on["p50_ms"] <= TARGET_MS
    if product_met:
        status = "met in the product"
    elif hop_met:
        status = ONE_HOP + ", pending Third's read of the trial"
    else:
        status = "missed"
    why = [] if countable else [w for w, bad in (
        (f"{on['timed']} timed one-hop replies, under 30", on["timed"] < 30),
        ("no verdict on one release (inconclusive)", onehop["verdict"] == "inconclusive")) if bad]
    lines = [
        f"**#9658 goal row: {status}.** Goal: the answer's first sound within {TARGET_MS:,} ms median on at least 30 lamp-dbda replies.",
        "",
        f"- **The product** (three-arm run, the rule's arm **{chosen}**): {ms(p50)} ms on {n} replies, "
        + ("met" if product_met else "missed") + ".",
        f"- **With #9942's one hop** (#9422, default off, not in stable): {ms(on['p50_ms'])} ms on {on['timed']} replies, "
        + (("met" if hop_met else "missed") if countable else "not countable: " + "; ".join(why))
        + f". The paired rule's verdict: {onehop['verdict']} ({onehop['counted_pairs']} counted pairs).",
    ]
    confirmed = on.get("route_confirmed")
    if confirmed is None:
        lines.append("- Route-confirmed timing coverage is unavailable in this scorer output.")
    else:
        lines.append(
            f"- **Confirmed one-hop route** on {confirmed['timed']} of {on['timed']} timed replies"
            f" in the reported one-hop arm (p50 {ms(confirmed['p50_ms'])} ms, p90 {ms(confirmed['p90_ms'])} ms)."
        )
    return status, "\n".join(lines)


if __name__ == "__main__":
    kit, run = sys.argv[1], Path(sys.argv[2])
    ledger = [json.loads(l) for l in (run / "ledger.jsonl").read_text().splitlines()]
    cases = json.loads(Path(sys.argv[3]).read_text())
    onehop = json.loads(Path(sys.argv[4]).read_text())
    print(row(ledger, cases, onehop, kit)[1])
