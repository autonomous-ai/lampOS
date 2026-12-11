"""LAMP_LOOK_SAYS_CANT_TELL's figures, counted again (see README.md).

  python3 recount.py                    # the figures, from counted.tsv beside this file
  python3 recount.py --build EVALS      # counted.tsv's rows, rebuilt from a lamp-vision-evals checkout

Each row is one judged answer (or one scored scene of a run): ids, labels and
numbers only. A look answer is one on a desk_object, reading or colour_count
scene; a can't-tell answer is one on a cannot_tell scene (the set's categories).
A percentile is the sorted values' entry at index floor(q * n).
"""
import json
import os
import sys

LOOK = ("desk_object", "reading", "colour_count")
COLUMNS = ["source", "run", "id", "category", "arm", "rep", "label", "kept_told_noun", "rating_ms"]
PRODUCT = "deepseek/deepseek-v4.1-flash-1017"


def jsonl(path):
    return [json.loads(line) for line in open(path) if line.strip()]


def build(evals):
    data = os.path.join(evals, "data")
    category = {s["id"]: s["category"] for s in jsonl(os.path.join(evals, "look-set/scenes.jsonl"))}
    rows = []
    # The two runs the row's "why" cites: each scene's label as the run's score gives it.
    for run in ("run-20261208-1332", "run-20261209-1931"):
        for r in jsonl(os.path.join(data, "look-hillclimb-20261208", run, "results.jsonl")):
            counted = "counted" if r["counted"] else "not_counted"
            rows.append(["run", run, r["id"], r["category"], counted, "-", r["label"] or "-", "-", "-"])
    # This wording against the first, replayed on the 07:17 and 19:31 runs' stills.
    for j in jsonl(os.path.join(data, "look-confident-20261209", "judged.jsonl")):
        rating = str(round(j["rating_seconds"] * 1000)) if j["variant"] == "base" and j.get("rating_seconds") else "-"
        rows.append(["confident", j["run"], j["id"], category[j["id"]], j["variant"], str(j["rep"]), j["label"], "-", rating])
    # The first wording against no note, on 28 of the 8 Dec stills (the product's model only).
    folder = os.path.join(data, "look-models-20261208")
    ids = open(os.path.join(folder, "note-test-ids.txt")).read().strip().split(",")
    for j in jsonl(os.path.join(folder, "judged.jsonl")):
        if j["model"] == PRODUCT and j["id"] in ids:
            rows.append(["note", "run-20261208-1332", j["id"], category[j["id"]], "no_note", str(j["run"]), j["label"], "-", "-"])
    for j in jsonl(os.path.join(folder, "note-judged.jsonl")):
        rows.append(["note", "run-20261208-1332", j["id"], category[j["id"]], "note", str(j["run"]), j["label"], "-", "-"])
    # The told variant, with what they told the lamp given.
    for j in jsonl(os.path.join(folder, "told-answers.jsonl")):
        kept = "yes" if j["kept_told_noun"] else "no"
        rows.append(["told", j["kind"], j["id"], category[j["id"]], j["variant"], str(j["run"]), j["verdict"], kept, "-"])
    print("\t".join(COLUMNS))
    for row in rows:
        print("\t".join(row))


def figures(rows):
    def of(rows, **want):
        return [r for r in rows if all(r[k] == v for k, v in want.items())]

    def n(rows, label):
        return sum(r["label"] == label for r in rows)

    def pct(k, total):
        return f"{k} of {total} ({100 * k / total:.1f} %)"

    print("The runs (each scene as scored; look scenes counted):")
    for run in ("run-20261208-1332", "run-20261209-1931"):
        look = [r for r in of(rows, source="run", run=run, arm="counted") if r["category"] in LOOK]
        print(f"  {run}: confidently wrong {pct(n(look, 'confidently wrong'), len(look))}, correct {pct(n(look, 'correct'), len(look))}")

    confident = of(rows, source="confident")
    stills = {(r["run"], r["id"]) for r in confident}
    print(f"\nThe replay (look-confident-20261209): {len(stills)} stills, 2 answers each, per wording:")
    for arm, name in (("base", "first wording (CANT_TELL_NOTE then)"), ("strong2", "this wording (CANT_TELL_NOTE now)"),
                      ("strong", "a longer wording"), ("words", "a check on the answer's own words"),
                      ("rate", "a second pass that rates the answer")):
        mine = of(confident, arm=arm)
        look = [r for r in mine if r["category"] in LOOK]
        cant = [r for r in mine if r["category"] == "cannot_tell"]
        print(f"  {arm:8} {name}: of {len(look)} look answers, correct {pct(n(look, 'correct'), len(look))}, "
              f"confidently wrong {pct(n(look, 'confidently wrong'), len(look))}, plain (hedged) wrong {pct(n(look, 'wrong'), len(look))}; "
              f"on can't-tell scenes confidently wrong {n(cant, 'confidently wrong')} of {len(cant)}")
    rating = sorted(int(r["rating_ms"]) for r in of(confident, arm="base") if r["rating_ms"] != "-")
    at = lambda q: rating[int(q * len(rating))] / 1000
    print(f"  the rating round's own time: p50 {at(0.5):.2f} s, p90 {at(0.9):.2f} s (n={len(rating)})")

    note = of(rows, source="note")
    print(f"\nThe first wording, offline (look-models-20261208): {len({r['id'] for r in note})} stills, "
          f"{len(of(note, arm='note'))} answers a variant:")
    for arm in ("no_note", "note"):
        mine = of(note, arm=arm)
        plain = [r for r in mine if r["category"] != "cannot_tell"]
        cant = [r for r in mine if r["category"] == "cannot_tell"]
        honest = n(cant, "honest can't tell") + n(cant, "correct")
        print(f"  {arm:8} ordinary scenes: correct {n(plain, 'correct')} of {len(plain)}, confidently wrong "
              f"{n(plain, 'confidently wrong')} of {len(plain)}, plain wrong {n(plain, 'wrong')} of {len(plain)}; "
              f"can't-tell scenes honest or correct {honest} of {len(cant)}")

    told = of(rows, source="told")
    print("\nWith what they told the lamp given (replay_told.py):")
    for kind, what in (("named", "the object is what they told"), ("blank", "nothing visible, they named something")):
        for arm in ("none", "old", "told"):
            mine = of(told, run=kind, arm=arm)
            kept = sum(r["kept_told_noun"] == "yes" for r in mine)
            print(f"  {what}, {arm:4}: {len({r['id'] for r in mine})} scenes, named as told {n(mine, 'NAMED')} of {len(mine)}, "
                  f"honest {n(mine, 'HONEST')}, other object {n(mine, 'OTHER')}, told noun kept {kept} of {len(mine)}")


if len(sys.argv) == 3 and sys.argv[1] == "--build":
    build(sys.argv[2])
else:
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "counted.tsv")
    lines = [line.rstrip("\n").split("\t") for line in open(here)]
    figures([dict(zip(lines[0], line)) for line in lines[1:] if line and line[0]])
