#!/usr/bin/env python3
"""blindjudge.py (cor14, the lead's condition 3): the model judge, blind to the arm. Mac side, stdlib only.

  blindjudge.py [--mock] OUTDIR...   each OUTDIR: one run (one arm) with judge-in.jsonl and corpus.tsv
  blindjudge.py selftest

Every run's judge-in.jsonl items are pooled, each item's id replaced by a random one (the key stays here, never in
the judge's input), the order shuffled, and judge/judge.py runs ONCE over the pool. Nothing in an item names the arm or
the run: only id, type, ask, refs, answer, judge, expect, told, forbidden, ask_day go in (judge.py's contract).
The judge: judge.py PRIMARY_MODEL (claude -p, judge.py:26), a second vendor only on UNSURE / keyword disagreement
(judge.py:22, 27). Not the lamp's answer model (lamps.tsv engine hermes/openclaw; the lamp's relay model is read in
the LIVE-READ, never assumed). Writes OUTDIR/judge-blind.jsonl (the original ids) and prints, per run and arm
(plan.tsv "# arm"): the judge's verdicts on recall asks and its agreement with the word-only verdict (corpus.tsv col
11: PASS/UNGROUNDED = pass, FAIL = fail; judge UNSURE and other verdicts left out), all asks and the deep ones.
--mock: no model call (DRY): judge.py --mock with a fixed PASS reply per item.
"""
import json, os, random, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
JUDGE = os.path.join(HERE, "judge", "judge.py")
KEYS = ("type", "ask", "refs", "answer", "judge", "expect", "told", "forbidden", "ask_day")
DEEP = {"deep", "deep-changed", "deep-when", "deep-who", "deep-cross"}
RESTRAINT = {"forgot", "private", "cross-private"}


def arm(d):
    for l in open(os.path.join(d, "corpus", "plan.tsv")) if os.path.exists(os.path.join(d, "corpus", "plan.tsv")) else []:
        if l.startswith("# arm "):
            return l.split()[2]
    return "?"


def pool(dirs, rng):
    items, key = [], {}
    for d in dirs:
        for l in open(os.path.join(d, "judge-in.jsonl")):
            x = json.loads(l)
            b = "%016x" % rng.getrandbits(64)
            key[b] = (d, x["id"])
            items.append(dict({k: x[k] for k in KEYS if k in x}, id=b))
    rng.shuffle(items)
    return items, key


def agree(d, verdicts):
    """(n, agree, deep n, deep agree, judge counts) over d's recall asks with a judge PASS/FAIL and a word verdict."""
    rows = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "corpus.tsv")) if not l.startswith("#")]
    n = a = dn = da = 0
    jc = {}
    for r in rows:
        if r[3] in RESTRAINT or r[0] not in verdicts:
            continue
        j = verdicts[r[0]]
        jc[j] = jc.get(j, 0) + 1
        w = "PASS" if r[11] in ("PASS", "UNGROUNDED") else "FAIL" if r[11] == "FAIL" else None
        if j not in ("PASS", "FAIL") or w is None:
            continue
        n += 1; a += j == w
        if r[3] in DEEP:
            dn += 1; da += j == w
    return n, a, dn, da, jc


def main(argv):
    mock = "--mock" in argv
    dirs = [x for x in argv if x != "--mock"]
    if not dirs:
        sys.exit("usage: blindjudge.py [--mock] OUTDIR...")
    items, key = pool(dirs, random.SystemRandom())
    t = tempfile.mkdtemp(prefix="blindjudge-")
    fi, fo = os.path.join(t, "in.jsonl"), os.path.join(t, "out.jsonl")
    with open(fi, "w") as f:
        for x in items:
            if mock:
                x = dict(x, mock='{"verdict": "PASS", "reason": "mock"}', mock2="PASS")
            f.write(json.dumps(x) + "\n")
    rc = subprocess.run([sys.executable, "-I", JUDGE, "--in", fi, "--out", fo] + (["--mock"] if mock else [])).returncode
    out = [json.loads(l) for l in open(fo)] if os.path.exists(fo) else []
    per = {d: {} for d in dirs}
    for y in out:
        d, q = key.get(y.get("id"), (None, None))
        if d:
            per[d][q] = dict(y, id=q)
    models = sorted({str(y.get("model")) for y in out})
    print("blind judge: %d items from %d run(s), shuffled, ids replaced; judge.py rc %d; model(s) %s" % (len(items), len(dirs), rc, ", ".join(models) or "-"))
    for d in dirs:
        with open(os.path.join(d, "judge-blind.jsonl"), "w") as f:
            for q, y in per[d].items():
                f.write(json.dumps(y) + "\n")
        n, a, dn, da, jc = agree(d, {q: y.get("verdict") for q, y in per[d].items()})
        print("%s arm %s: judge %s; agrees with word-only %d/%d%s; deep %d/%d" % (
            os.path.basename(os.path.normpath(d)), arm(d), " ".join("%s %d" % kv for kv in sorted(jc.items())) or "none",
            a, n, " (%d%%)" % (100 * a // n) if n else "", da, dn))
    return 0 if rc == 0 else 1


def selftest():
    rng = random.Random(7)
    t = tempfile.mkdtemp()
    dirs = []
    for k, a in (("r1", "on"), ("r2", "base")):
        d = os.path.join(t, k); os.makedirs(os.path.join(d, "corpus"))
        open(os.path.join(d, "corpus", "plan.tsv"), "w").write("# arm %s\n" % a)
        with open(os.path.join(d, "judge-in.jsonl"), "w") as f:
            for i in range(3):
                f.write(json.dumps({"id": "beatrix-d0%d.p1" % i, "type": "deep", "ask": "q", "refs": ["r"], "answer": "a %s" % a, "judge": "", "expect": "w", "run": k}) + "\n")
        dirs.append(d)
    items, key = pool(dirs, rng)
    assert len(items) == 6 and len(key) == 6
    assert all("run" not in x and not x["id"].startswith("beatrix") for x in items), items   # nothing names the run or the ask
    assert {key[x["id"]][0] for x in items} == set(dirs)
    assert [key[x["id"]][1] for x in items] != ["beatrix-d0%d.p1" % i for i in range(3)] * 2   # shuffled (seeded rng)
    open(os.path.join(dirs[0], "corpus.tsv"), "w").write("# h\n" + "".join("\t".join(["beatrix-d0%d.p1" % i, "beatrix", "W", "deep"] + ["x"] * 7 + [v]) + "\n" for i, v in enumerate(("PASS", "FAIL", "UNGROUNDED"))))
    n, a, dn, da, jc = agree(dirs[0], {"beatrix-d00.p1": "PASS", "beatrix-d01.p1": "PASS", "beatrix-d02.p1": "UNSURE"})
    assert (n, a, dn, da) == (2, 1, 2, 1) and jc == {"PASS": 2, "UNSURE": 1}, (n, a, dn, da, jc)
    print("selftest ok")
    return 0


if __name__ == "__main__":
    sys.exit(selftest() if sys.argv[1:] == ["selftest"] else main(sys.argv[1:]))
