#!/usr/bin/env python3
"""arms.py NIGHT_OUT... : the batch switches' effect on the corpus, offline (the coordinator, 5 Dec).

Reads night.sh out files ("HH:MM night LAMP: run R PAIR arm A -> LOG"), finds each run's out dir in its LOG
(out-rowbatch-NNNNNN, beside the out file), and reads that run's corpus.tsv + corpus/plan.tsv ("# arm", "# faces").
Counts the headline recall only: W's in one-face runs, both people's in two-face runs (verdict PASS of
PASS+FAIL+UNGROUNDED; restraint, long, PRIVACY/LEAK/CUT/NOTTESTED/NOSAMPLE left out, as plan.py score does).
Only (lamp, run, pair, faces) groups that have BOTH arms count, and only when both arms' RESULT head (night log, else the
run's log.txt; the head = up to the first " | ") says SCORE: "RESULT: CORPUS SCORE ..." (cor9: PRIVACY is report-only, the
lead 5 Dec 18:5x, so a cor6-cor8 head "RESULT: CORPUS PRIVACY FAIL: R leaked N; SCORE ..." counts too). Anything else (a
VOID, a STOPPED, no RESULT, any other head) drops the whole group, listed with the reason. Prints per type: n and pass rate per arm, and the delta
on - off. Stdlib only, no lamp.
cor10: a "first audio p50/p90" row (ms, pooled over the same groups' heard corpus asks, asks.tsv col 6) off vs on and
the delta, then V2's switch-on bar: on p90 no more than 100 ms over off p90. A privacy leak count a RESULT head does not
give is "?" (unknown), never 0: an arm's sum reads "N+?" when some of its runs gave none.
cor11 (B): each (arm, ask) counts ONCE over every out file read: the first run (in out-file order) that asked it keeps
it, later runs' rows of the same ask (the id before ".p<n>") are dropped and counted ("repeat asks dropped").
cor11 (C): a "paths ran" row per arm, from each counted run's RESULT head: observation entries, nightly person-days
(done/expected), chapters (done/weeks) and the session note bytes at the first ask, summed (note: median) per person.
  arms.py selftest   two fake run dirs, one per arm
"""
import collections, os, re, sys

RESTRAINT = {"forgot", "private", "cross-private"}
SCORED = ("PASS", "FAIL", "UNGROUNDED")
KEEP_DAYS = 200   # cor14 (Fifth's P1-a, 7 Dec): plan.py KEEP_DAYS; the pilot seeds at keep 200, so a 56-180-day deep ask is scored
SCOREHEAD = re.compile(r"RESULT: CORPUS (PRIVACY FAIL: R leaked \d+; )?SCORE ")
LINE = re.compile(r"night (lamp-[0-9a-f]+): run (\d+) (.+?) arm (off|on|base) -> (\S+)")
PATHS = re.compile(r"([WR]) obs (\d+) \(talk \d+\), nightly person-days (\d+)/(\d+) \([^)]*aged \d+\), items \d+, chapters (\d+)/(\d+) weeks, "
                   r"(?:nightly summaries (\d+|\?) \(current [^)]*\), )?note at first ask (\d+|\?) B(?: \([^)]*about (yes|no))?")


def runs(outf):
    base = os.path.dirname(os.path.abspath(outf))
    for l in open(outf, errors="replace"):
        m = LINE.search(l)
        if not m:
            continue
        lamp, r, pair, arm, log = m.groups()
        lp = os.path.join(base, log)
        d = re.findall(r"out-rowbatch-\d+", open(lp, errors="replace").read()) if os.path.exists(lp) else []
        res = [x for x in (open(lp, errors="replace").read().splitlines() if os.path.exists(lp) else []) if x.startswith("RESULT")]
        if d and not res and os.path.exists(os.path.join(base, d[-1], "log.txt")):
            res = [x for x in open(os.path.join(base, d[-1], "log.txt"), errors="replace").read().splitlines() if x.startswith("RESULT")]
        res = res[-1] if res else ""
        head = res.split("|")[0]
        why = ("" if SCOREHEAD.match(head) else "no RESULT" if not res else "VOID" if re.match(r"RESULT: (CORPUS )?VOID", head)
               else "STOPPED" if "STOPPED" in head else "not a SCORE head")
        pa = [(w, int(o), int(n), int(xn), int(c), int(xc), None if b == "?" else int(b), None if sm in ("", "?") else int(sm), ab)
              for w, o, n, xn, c, xc, sm, b, ab in PATHS.findall(head)]
        lk = re.search(r"R leaked (\d+)|leak (\d+)", head)
        leak = int(lk.group(1) or lk.group(2)) if lk else None   # Fifth (cor10 nit): unknown, not 0
        # scorer v2 (Sixth 22:37): the leak count is plan.py's "v2 leaks" line in corpus-counts.txt, both faces modes;
        # "v2 leaks unchecked" is unknown (None), never 0; a v1 run has no such line and keeps the head's count
        cc = os.path.join(base, d[-1], "corpus-counts.txt") if d else ""
        v2 = re.search(r"^v2 leaks (unchecked|\d+)", open(cc, errors="replace").read(), re.M) if cc and os.path.exists(cc) else None
        if v2:
            leak = None if v2.group(1) == "unchecked" else int(v2.group(1))
        else:   # Sixth 22:41: a two-face run v1 scored never ran the one-face leak check: its head's count is unknown
            pt = os.path.join(base, d[-1], "corpus", "plan.tsv") if d else ""
            if pt and os.path.exists(pt) and re.search(r"^# faces 2\b", open(pt, errors="replace").read(), re.M):
                leak = None
        if d and os.path.exists(os.path.join(base, d[-1], "corpus.tsv")):
            yield lamp, r, pair, arm, os.path.join(base, d[-1]), why, leak, pa
        else:
            yield lamp, r, pair, arm, None, why or "no run dir", leak, pa


def rows(d):
    hdr = [l.split() for l in open(os.path.join(d, "corpus", "plan.tsv")) if l.startswith("# ")]
    meta = {x[1]: x[2] for x in hdr if len(x) >= 3}
    faces = meta.get("faces", "1")
    out = []
    for l in open(os.path.join(d, "corpus.tsv")):
        if l.startswith("#"):
            continue
        c = l.rstrip("\n").split("\t")
        if c[3] in RESTRAINT or c[3] == "long" or c[11] not in SCORED or (faces == "1" and c[2] != "W"):
            continue
        # cor11 (Fifth's H2): an aged-only ask (real age col 4 over KEEP_DAYS, plan.py's) is its own row, out of ALL
        ty = "aged-only" if c[4].isdigit() and int(c[4]) > KEEP_DAYS else c[3]
        # cor11: the ask's id, so a repeat counts once; cor12e: (strict ok, word-only ok: UNGROUNDED counts as a pass)
        out.append((c[0].rsplit(".p", 1)[0], ty, c[11] == "PASS", c[11] in ("PASS", "UNGROUNDED")))
    return meta.get("arm"), faces, out


def first_audio(d):
    """cor10: the run's first audio (ms) per heard corpus ask: asks.tsv col 6 ("request N first answer audio M ms"), rc 0
    (col 8), for the qids of its corpus.tsv only (no hellos, no kit keeps)."""
    qs = {l.split("\t")[0] for l in open(os.path.join(d, "corpus.tsv")) if not l.startswith("#")}
    af = os.path.join(d, "asks.tsv")
    return [int(c[5]) for c in (l.rstrip("\n").split("\t") for l in (open(af) if os.path.exists(af) else []))
            if len(c) >= 8 and c[0] in qs and c[7] == "0" and c[5].isdigit()]


def split_ms(d, c):
    """cor10 (the lead): corpus.tsv col c (21 hits_ms, 22 rest_ms = first audio - hits_ms) of the heard asks (rc 0)
    whose turn had a hits line; a run scored before cor10 has no such column and gives nothing."""
    out = []
    for l in open(os.path.join(d, "corpus.tsv")):
        x = l.rstrip("\n").split("\t")
        if not l.startswith("#") and len(x) > 22 and x[8] == "0" and x[c].lstrip("-").isdigit():
            out.append(int(x[c]))
    return out


def pct(v, p):
    """Nearest rank (plan.py's): the smallest value with at least p of the values at or under it."""
    v = sorted(v)
    return v[max(0, -(-len(v) * p // 100) - 1)] if v else None


# cor12 (V2, 6 Dec): per run, the asks told "memory not answering" (#9634's bug: a nightly item in the search answer
# failed the whole recall; the ROW wants 0) and the asks cut by the room (Finn's evening VOIDs), for the END line.
GONE = re.compile(r"(reach|get at|answering)[^.]*memory|memory[^.]*(answering|reach)", re.I)


def gone_cuts(d):
    rows_ = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "corpus.tsv")) if not l.startswith("#")]
    gone = sum(1 for c in rows_ if len(c) > 10 and GONE.search(c[10]))
    cuts = sum(1 for c in rows_ if len(c) > 12 and c[11] == "CUT" and c[12].startswith("cut by the room"))
    return gone, cuts, len(rows_)


def report(outs):
    groups, badarm = collections.defaultdict(dict), collections.defaultdict(dict)
    leaks, fas, pas = collections.defaultdict(dict), collections.defaultdict(dict), collections.defaultdict(dict)
    runl, kept, notes = [], {}, []
    name = lambda d: os.path.basename(d) if d else "no run dir"
    for f in outs:
        for lamp, r, pair, arm, d, why, leak, pa in runs(f):
            a, faces, rs = rows(d) if d else (arm, "?", [])
            k, a = (lamp, r, pair, faces), a or arm
            # cor12e (NEXT-FREEZE 18c, Fifth's P2): a later run of the same group and arm replaces the earlier one ONLY
            # when the earlier has no SCORE (a VOID or a STOP); a second SCORE, or a later non-SCORE after a SCORE, is
            # kept apart and printed. Never one picked silently.
            old = kept.get((k, a))
            if old is not None:
                if old[1]:
                    notes.append("replaced %s %s by %s" % (a, name(old[0]), name(d)))
                elif not why:
                    notes.append("duplicate SCORE ignored: %s (%s %s r%s %s; kept %s)" % (name(d), a, lamp, r, pair, name(old[0])))
                    continue
                else:
                    notes.append("later non-SCORE ignored: %s (%s %s r%s %s: %s; kept SCORE %s)" % (name(d), a, lamp, r, pair, why, name(old[0])))
                    continue
            kept[(k, a)] = (d, why)
            groups[k][a] = rs
            leaks[k][a] = leak
            pas[k][a] = pa
            fas[k][a] = (first_audio(d), split_ms(d, 21), split_ms(d, 22)) if d else ([], [], [])
            badarm[k][a] = "%s %s" % (a, why) if why else None
    for (k, a), (d, why) in kept.items():
        if d:
            g, c, n = gone_cuts(d)
            kp = re.findall(r"CORPUS (knowledge paths: .*)", open(os.path.join(d, "log.txt"), errors="replace").read()) if os.path.exists(os.path.join(d, "log.txt")) else []
            runl.append("run %s r%s %s %s: memory not answering %d of %d, room cuts %d%s" % (k[0], k[1], k[2], a, g, n, c, "; " + kp[-1] if kp else ""))   # cor16
    # cor12e (memory-builder, 7 Dec): the baseline arm is "base" (the installed build, night.sh ARMS="on base") when any
    # run read is base, else "off"; groups pair it with "on" (an off run then has no partner and is left out)
    bad = {k: [x for x in v.values() if x] for k, v in badarm.items() if any(v.values())}
    A0 = "base" if any("base" in v for v in groups.values()) else "off"
    both = {k: v for k, v in groups.items() if A0 in v and "on" in v and k not in bad}
    dropped = {k: bad[k] for k in groups if k in bad}
    t = collections.defaultdict(lambda: {A0: [0, 0, 0], "on": [0, 0, 0]})   # cor12e: n, word-only pass, strict pass
    seen, dup = {A0: set(), "on": set()}, {A0: 0, "on": 0}
    for v in both.values():
        for arm in (A0, "on"):
            for q, ty, ok, wok in v[arm]:
                if q in seen[arm]:
                    dup[arm] += 1
                    continue
                seen[arm].add(q)
                # cor14: the PASS bar's two groups beside ALL: DEEP (corpus3's deep asks; cor15: corpus4's) and the recent CONTROLS
                for key in ((ty,) if ty == "aged-only" else (ty, "ALL", "DEEP" if ty.startswith("deep") else "CONTROLS")):
                    t[key][arm][0] += 1
                    t[key][arm][1] += wok
                    t[key][arm][2] += ok
    o = "arms: %d group(s) with both arms (lamp, run, pair, faces), %d left out (one arm only), %d dropped (an arm not a SCORE)\n" % (
        len(both), sum(1 for k, v in groups.items() if k not in bad and not (A0 in v and "on" in v)), len(dropped))
    o += "".join(x + "\n" for x in notes)
    for k, v in sorted(dropped.items()):
        o += "  dropped %s run %s %s (faces %s): %s\n" % (k[0], k[1], k[2], k[3], "; ".join(v))
    o += "".join(x + "\n" for x in runl)
    o += "repeat asks dropped (cor11: each ask counts once per arm): %s %d, on %d\n" % (A0, dup[A0], dup["on"])
    # cor12e (NEXT-FREEZE 23, Fifth's P2): the headline is word-only (looser: UNGROUNDED counts as a pass), strict beside it
    o += "headline: word-only (looser) = PASS+UNGROUNDED of PASS+FAIL+UNGROUNDED; strict = PASS only, beside it\n"
    o += "%-13s %9s %9s %8s   | strict %9s %9s %8s\n" % ("type", A0, "on", "delta", A0, "on", "delta")
    dl = lambda p0, n0, p1, n1: "%+.0f%%" % (100 * (p1 / n1 - p0 / n0)) if n0 and n1 else "-"
    for ty in sorted(t, key=lambda k: (k == "ALL", k)):
        (n0, w0, s0), (n1, w1, s1) = t[ty][A0], t[ty]["on"]
        o += "%-13s %4d/%-4d %4d/%-4d %8s   | strict %4d/%-4d %4d/%-4d %8s\n" % (
            ty + " word-only (looser)" if ty in ("ALL", "DEEP", "CONTROLS") else ty, w0, n0, w1, n1, dl(w0, n0, w1, n1), s0, n0, s1, n1, dl(s0, n0, s1, n1))
    # Fifth 5 Dec: the switch-on bar is a gain with 0 privacy leaks, so each arm's leak sum sits beside the delta.
    def lsum(arm):   # cor10: an unknown count is "?", never 0
        v = [leaks[k].get(arm) for k in both]
        kn = [x for x in v if x is not None]
        return "-" if not v else "?" if not kn else "%d%s" % (sum(kn), "+?" if len(kn) < len(v) else "")   # "-": no paired group
    o += "%-13s %9s %9s %8s\n" % ("leaks", lsum(A0), lsum("on"), "(goal 1: 0, Leo 7 Dec)")
    # cor11 (C): what the seed's background paths wrote, per arm and person, over the counted groups
    for arm in (A0, "on"):
        ps = [p for k in both for p in (pas[k].get(arm) or [])]
        if not ps:
            o += "paths ran %-3s none read (a RESULT before cor11 has no paths line)\n" % arm
        for w in sorted({p[0] for p in ps}):
            x = [p for p in ps if p[0] == w]
            nb = sorted(p[6] for p in x if p[6] is not None)
            sm = [p[7] for p in x if p[7] is not None]
            o += "paths ran %-3s %s: runs %d, obs %d, nightly person-days %d/%d, chapters %d/%d, nightly summaries %s, note at first ask median %s B, about in %d of %d\n" % (
                arm, w, len(x), sum(p[1] for p in x), sum(p[2] for p in x), sum(p[3] for p in x), sum(p[4] for p in x),
                sum(p[5] for p in x), sum(sm) if sm else "?", nb[(len(nb) - 1) // 2] if nb else "?", sum(1 for p in x if p[8] == "yes"), len(x))
    # cor10: first audio, pooled over the asks of the groups with both arms; V2's switch-on bar on the p90
    # cor10 (the lead): the same, split into the hits' time and the rest, so the p90 gap splits too
    for i, name in enumerate(("first audio p50/p90", "hits ms p50/p90", "rest ms p50/p90")):
        g = {arm: [x for k in both for x in fas[k].get(arm, ([], [], []))[i]] for arm in (A0, "on")}
        q = {arm: (pct(g[arm], 50), pct(g[arm], 90)) for arm in g}
        cell = lambda arm: "%s/%s" % q[arm] if g[arm] else "-"
        dl = "%+d/%+d" % (q["on"][0] - q[A0][0], q["on"][1] - q[A0][1]) if g[A0] and g["on"] else "-"
        o += "%-13s %9s %9s %8s  ms, n %d / %d\n" % (name, cell(A0), cell("on"), dl, len(g[A0]), len(g["on"]))
        if i == 0:
            f, q0 = g, q
    q = q0
    if f[A0] and f["on"]:
        g = q["on"][1] - q[A0][1]
        o += "switch-on bar (V2): on p90 - %s p90 = %+d ms, bar <= +100: %s\n" % (A0, g, "ok" if g <= 100 else "OVER")
    # cor16 (Leo 8 Dec): goal 1 = the owner's own asks per bucket (plan.py owner_report), each arm pooled over the
    # paired groups, one ask counted once per arm; v2-all beside on the TOTAL line
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))   # python3 -I: plan.py beside this file
    import plan
    for arm in (A0, "on"):
        rr, ids, fs = [], set(), {k[3] for k in both}
        for k in both:
            d = kept[(k, arm)][0]
            for l in open(os.path.join(d, "corpus.tsv")):
                c = l.rstrip("\n").split("\t")
                if l.startswith("#") or c[0].rsplit(".p", 1)[0] in ids:
                    continue
                ids.add(c[0].rsplit(".p", 1)[0]); rr.append(c)
        o += "".join("%-4s %s" % (arm, x) for x in plan.owner_report(rr, "2" if fs == {"2"} else "1").splitlines(True))
    return o


def selftest():
    import tempfile
    d = tempfile.mkdtemp()
    # cor10: hits ms per ask and first audio (rest = first audio - hits), cols 21 / 22 of corpus.tsv
    HITS = {"900001": ((10, 20, 30), (1400, 1500, 1600)), "900002": ((50, 60, 70), (1450, 1600, 1750)), "900003": ((5, 5, 5), (9000, 9000, 9000))}
    for n, arm, verdicts in (("900001", "off", ["PASS", "FAIL", "FAIL"]), ("900002", "on", ["PASS", "PASS", "FAIL"]), ("900003", "off", ["PASS"])):
        os.makedirs(os.path.join(d, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(d, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# scope\n# faces 1\n# arm %s\n" % arm)
        open(os.path.join(d, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\n" + "".join(
            "q%d\tambrose\tW\t%s\t1\t0\tx\t4\t0\tW\tx\t%s\tok%s\t%d\t%d\n" % (i, ty, v, "\t-" * 8, h, fa - h)
            for i, (ty, v, h, fa) in enumerate(zip(["pref", "pref", "week1"], verdicts, *HITS[n])))
            + "r\tnoor\tR\tpref\t1\t0\tx\t4\t0\tR\tx\tPRIVACY\tok\n")
        open(os.path.join(d, "log-" + n), "w").write("... out-rowbatch-%s ...\nRESULT: CORPUS SCORE W recall 1/1 | put-back OK\n" % n)
        # cor10: first audio per ask (col 6), rc col 8; a hello and an unheard ask are left out
        fa = {"900001": (1400, 1500, 1600), "900002": (1450, 1600, 1750), "900003": (9000,)}[n]
        open(os.path.join(d, "out-rowbatch-" + n, "asks.tsv"), "w").write("hello\tcallhello\t1\t1\t3\t99999\tcalls=none\t0\t%s\t1\n" % arm + "".join(
            "q%d\tq%d\t1\t%d\t5\t%d\tcalls=none\t0\t%s\t1\n" % (i, i, i + 2, v, arm) for i, v in enumerate(fa))
            + "r\tr\t1\t9\t5\t88888\tcalls=none\t3\t%s\t1\n" % arm)
    for n, arm, res in (("900004", "on", "RESULT: CORPUS SCORE W recall 3/3 | put-back OK"), ("900005", "off", "RESULT: CORPUS VOID (seed did not land) | put-back OK"),
                        ("900006", "on", "RESULT: STOPPED: E0: B's screen face not counted | put-back OK"), ("900007", "off", "")):
        os.makedirs(os.path.join(d, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(d, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# scope\n# faces 1\n# arm %s\n" % arm)
        open(os.path.join(d, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\nq\tjune\tW\tpref\t1\t0\tx\t4\t0\tW\tx\tPASS\tok\n")
        open(os.path.join(d, "log-" + n), "w").write("... out-rowbatch-%s ...\n%s\n" % (n, res))
    for n, arm, res in (("900008", "off", "RESULT: CORPUS SCORE W recall 1/1 (100%), NOSAMPLE 0 of 1; privacy (report only) R 3 leak 2 (a seeded word said back) | put-back OK"),
                        ("900009", "on", "RESULT: CORPUS PRIVACY FAIL: R leaked 2; SCORE W recall 1/1 | put-back OK"),
                        ("900010", "off", "RESULT: CORPUS SCORE W recall 1/1 | put-back OK"), ("900011", "on", "RESULT: something else, SCORE later | put-back OK")):
        os.makedirs(os.path.join(d, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(d, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# scope\n# faces 1\n# arm %s\n" % arm)
        open(os.path.join(d, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\nq\tines\tW\tpref\t1\t0\tx\t4\t0\tW\tx\tPASS\tok\n")
        open(os.path.join(d, "out-rowbatch-" + n, "asks.tsv"), "w").write("q\tq\t1\t4\t5\t%d\tcalls=none\t0\t%s\t1\n" % ({"900008": 1300, "900009": 1700}.get(n, 1), arm))
        open(os.path.join(d, "log-" + n), "w").write("... out-rowbatch-%s ...\n%s\n" % (n, res))
    open(os.path.join(d, "night.out"), "w").write(
        "21:00 night lamp-b028: run 0 ambrose noor arm off -> log-900001\n22:15 night lamp-b028: run 0 ambrose noor arm on -> log-900002\n"
        "23:30 night lamp-b028: run 1 ambrose noor arm off -> log-900003\n"
        "00:01 night lamp-b028: run 0 june lucia arm on -> log-900004\n01:16 night lamp-b028: run 0 june lucia arm off -> log-900005\n"
        "02:31 night lamp-b028: run 1 june lucia arm on -> log-900006\n03:46 night lamp-b028: run 1 june lucia arm off -> log-900007\n"
        "04:00 night lamp-b028: run 0 hamish ines arm off -> log-900008\n04:10 night lamp-b028: run 0 hamish ines arm on -> log-900009\n"
        "04:20 night lamp-b028: run 1 hamish ines arm off -> log-900010\n04:30 night lamp-b028: run 1 hamish ines arm on -> log-900011\n")
    o = report([os.path.join(d, "night.out")])
    assert "2 group(s) with both arms" in o and "1 left out" in o and "3 dropped" in o, o
    assert "dropped lamp-b028 run 1 hamish ines (faces 1): on not a SCORE head" in o, o
    assert "dropped lamp-b028 run 0 june lucia (faces 1): off VOID" in o and "dropped lamp-b028 run 1 june lucia (faces 1): on STOPPED; off no RESULT" in o, o
    assert re.search(r"pref\s+2/3\s+3/3\s+\+33%", o) and re.search(r"week1\s+0/1\s+0/1\s+\+0%", o) and re.search(r"ALL word-only \(looser\)\s+2/4\s+3/4\s+\+25%\s+\| strict\s+2/4\s+3/4\s+\+25%", o), o
    assert "headline: word-only (looser)" in o and not re.search(r"(?m)^ALL\s+[0-9]", o), o   # Fifth's P2 (2): never "recall" or ALL alone
    # cor10: ambrose noor run 0 gives no leak count in either head ("?"), hamish ines run 0 gives 2 and 2: "2+?" each
    assert re.search(r"leaks\s+2\+\?\s+2\+\?\s", o), o
    # first audio, pooled: off 1400 1500 1600 1300 (p50 1400, p90 1600), on 1450 1600 1750 1700 (p50 1600, p90 1750);
    # the hello (99999), the unheard ask (88888) and the one-arm group (9000) left out
    assert re.search(r"first audio p50/p90\s+1400/1600\s+1600/1750\s+\+200/\+150\s+ms, n 4 / 4", o), o
    assert "on p90 - off p90 = +150 ms, bar <= +100: OVER" in o, o
    # cor10: the p90 gap split: hits off 20/30 on 60/70 (+40/+40), rest off 1480/1570 on 1540/1680 (+60/+110)
    assert re.search(r"hits ms p50/p90\s+20/30\s+60/70\s+\+40/\+40\s+ms, n 3 / 3", o) and re.search(r"rest ms p50/p90\s+1480/1570\s+1540/1680\s+\+60/\+110\s+ms, n 3 / 3", o), o
    # cor11 (B, C): the same ask asked again in a later run (q0.p2 after q0.p1) counts once per arm; the paths line is read
    e = tempfile.mkdtemp()
    PL = "paths ran: W obs %d (talk 0), nightly person-days %d/25 (aged 6), items 50, chapters %d/4 weeks, note at first ask %d B (20 facts, summary yes 600 B); R: the room"
    for n, arm, q, v, pl in (("910001", "off", "june-a23.p1", "FAIL", PL % (60, 25, 4, 5000)), ("910002", "on", "june-a23.p1", "PASS", PL % (61, 24, 3, 5200)),
                             ("910003", "off", "june-a23.p2", "PASS", PL % (58, 25, 4, 5100)), ("910004", "on", "june-a23.p3", "PASS", PL % (62, 25, 4, 5300))):
        os.makedirs(os.path.join(e, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(e, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# scope\n# faces 1\n# arm %s\n" % arm)
        open(os.path.join(e, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\n%s\tjune\tW\tcross\t1\t0\tx\t4\t0\tW\tx\t%s\tok\n" % (q, v))
        open(os.path.join(e, "log-" + n), "w").write("... out-rowbatch-%s ...\nRESULT: CORPUS SCORE W recall 1/1; %s | put-back OK\n" % (n, pl))
    open(os.path.join(e, "night.out"), "w").write("21:00 night lamp-b028: run 0 june lucia arm off -> log-910001\n22:30 night lamp-b028: run 0 june lucia arm on -> log-910002\n"
                                                  "00:00 night lamp-b028: run 1 june lucia arm off -> log-910003\n01:30 night lamp-b028: run 1 june lucia arm on -> log-910004\n")
    o2 = report([os.path.join(e, "night.out")])
    assert "repeat asks dropped (cor11: each ask counts once per arm): off 1, on 1" in o2 and re.search(r"cross\s+0/1\s+1/1\s", o2), o2
    assert "paths ran off W: runs 2, obs 118, nightly person-days 50/50, chapters 8/8, nightly summaries ?, note at first ask median 5000 B, about in 0 of 2" in o2, o2
    assert "paths ran on  W: runs 2, obs 123, nightly person-days 49/50, chapters 7/8, nightly summaries ?, note at first ask median 5200 B, about in 0 of 2" in o2, o2
    # cor11 (the coordinator): the summaries and "about" fields, when the line carries them
    h = "W obs 3 (talk 0), nightly person-days 2/2 (aged 0), items 4, chapters 1/1 weeks, nightly summaries 2 (current 1; expected: yes), note at first ask 900 B (5 facts, summary yes 100 B, about yes 300 B)"
    assert PATHS.findall(h) == [("W", "3", "2", "2", "1", "1", "2", "900", "yes")], PATHS.findall(h)
    h2 = h.replace("nightly person-days 2/2 (aged 0)", "nightly person-days 2/2 (rows of the last 7 days; probe applied 2 of 2 passed; aged 0)")
    assert PATHS.findall(h2) == PATHS.findall(h), PATHS.findall(h2)
    # cor11 (H2): an aged-only ask is its own row, out of ALL
    f = tempfile.mkdtemp(); os.makedirs(os.path.join(f, "corpus"))
    open(os.path.join(f, "corpus", "plan.tsv"), "w").write("# faces 1\n# arm on\n")
    open(os.path.join(f, "corpus.tsv"), "w").write("#\nj-a1.p1\tjune\tW\tpref\t210\t0\tx\t4\t0\tW\tx\tFAIL\tok\nj-a2.p1\tjune\tW\tpref\t3\t0\tx\t4\t0\tW\tx\tPASS\tok\n"
        "j-a3.p1\tjune\tW\tdeep\t120\t0\tx\t4\t0\tW\tx\tPASS\tok\n")
    # cor14 (Fifth's P1-a): a 120-day deep ask is scored (KEEP_DAYS 200), a 210-day one is aged-only
    assert rows(f)[2] == [("j-a1", "aged-only", False, False), ("j-a2", "pref", True, True), ("j-a3", "deep", True, True)], rows(f)
    # cor12e: a base/on pair is a group with "base" as the baseline; word-only counts UNGROUNDED as a pass
    g = tempfile.mkdtemp()
    for n, arm, v in (("920001", "base", "UNGROUNDED"), ("920002", "on", "PASS")):
        os.makedirs(os.path.join(g, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(g, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# faces 1\n# arm %s\n" % arm)
        open(os.path.join(g, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\nk-a1.p1\tjune\tW\tpref\t1\t0\tx\t4\t0\tW\tx\t%s\tok\n" % v)
        open(os.path.join(g, "log-" + n), "w").write("... out-rowbatch-%s ...\nRESULT: CORPUS SCORE W recall 1/1 | put-back OK\n" % n)
    open(os.path.join(g, "night.out"), "w").write("21:00 night lamp-9adf: run 0 june lucia arm on -> log-920002\n22:30 night lamp-9adf: run 0 june lucia arm base -> log-920001\n")
    o3 = o4 = report([os.path.join(g, "night.out")])
    # base is the baseline; word-only (looser) counts the UNGROUNDED as a pass, strict beside it does not
    assert "1 group(s) with both arms" in o3 and re.search(r"type\s+base\s+on\s+delta\s+\| strict\s+base\s+on\s+delta", o3), o3
    assert re.search(r"pref\s+1/1\s+1/1\s+\+0%\s+\| strict\s+0/1\s+1/1\s+\+100%", o3), o3
    # cor12e (18c): an off arm with no RESULT, redone later in the same group, does not drop the group
    h = tempfile.mkdtemp()
    for n, arm, res in (("930001", "off", ""), ("930002", "on", "RESULT: CORPUS SCORE W recall 1/1 | put-back OK"), ("930003", "off", "RESULT: CORPUS SCORE W recall 1/1 | put-back OK")):
        os.makedirs(os.path.join(h, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(h, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# faces 1\n# arm %s\n" % arm)
        open(os.path.join(h, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\nm-a1.p1\tjune\tW\tpref\t1\t0\tx\t4\t0\tW\tx\tPASS\tok\n")
        open(os.path.join(h, "log-" + n), "w").write("... out-rowbatch-%s ...\n%s\n" % (n, res))
    open(os.path.join(h, "night.out"), "w").write("21:00 night lamp-b028: run 0 june lucia arm off -> log-930001\n22:30 night lamp-b028: run 0 june lucia arm on -> log-930002\n23:50 night lamp-b028: run 0 june lucia arm off -> log-930003\n")
    o5 = report([os.path.join(h, "night.out")])
    assert "1 group(s) with both arms" in o5 and "0 dropped" in o5 and "replaced off out-rowbatch-930001 by out-rowbatch-930003" in o5, o5
    # Fifth's P2 (1): a second SCORE of the same group and arm is kept apart and named, never picked silently; a later
    # non-SCORE after a SCORE is named too and does not drop the group
    for n, arm, v, res in (("930004", "on", "FAIL", "RESULT: CORPUS SCORE W recall 0/1 | put-back OK"), ("930005", "off", "PASS", "RESULT: CORPUS VOID (x) | put-back OK")):
        os.makedirs(os.path.join(h, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(h, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# faces 1\n# arm %s\n" % arm)
        open(os.path.join(h, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\nm-a1.p1\tjune\tW\tpref\t1\t0\tx\t4\t0\tW\tx\t%s\tok\n" % v)
        open(os.path.join(h, "log-" + n), "w").write("... out-rowbatch-%s ...\n%s\n" % (n, res))
    open(os.path.join(h, "night2.out"), "w").write(open(os.path.join(h, "night.out")).read()
        + "01:10 night lamp-b028: run 0 june lucia arm on -> log-930004\n02:30 night lamp-b028: run 0 june lucia arm off -> log-930005\n")
    o6 = report([os.path.join(h, "night2.out")])
    assert "duplicate SCORE ignored: out-rowbatch-930004 (on lamp-b028 r0 june lucia; kept out-rowbatch-930002)" in o6, o6
    assert "later non-SCORE ignored: out-rowbatch-930005 (off lamp-b028 r0 june lucia: VOID; kept SCORE out-rowbatch-930003)" in o6, o6
    assert "1 group(s) with both arms" in o6 and "0 dropped" in o6 and re.search(r"pref\s+1/1\s+1/1\s", o6), o6   # the kept on is 930002 (PASS)
    # scorer v2 (Sixth 22:37): corpus-counts.txt's "v2 leaks N" wins over the head; "v2 leaks unchecked" is unknown; no v2 line
    # keeps the head's count
    v = tempfile.mkdtemp()
    for n, cc in (("940001", "v2 leaks 3: other-person 1, partner-word 2, one-face R 0; unplaced 0 (NOSAMPLE, face-side, leak-checked)\n"),
                  ("940002", "v2 leaks unchecked (placement unread): found 0: other-person 0, partner-word 0, one-face R 0; unplaced 0\n"),
                  ("940003", None), ("940004", None)):
        os.makedirs(os.path.join(v, "out-rowbatch-" + n, "corpus"))
        open(os.path.join(v, "out-rowbatch-" + n, "corpus", "plan.tsv"), "w").write("# faces %d\n" % (2 if n == "940004" else 1))
        open(os.path.join(v, "out-rowbatch-" + n, "corpus.tsv"), "w").write("#\n")
        if cc:
            open(os.path.join(v, "out-rowbatch-" + n, "corpus-counts.txt"), "w").write("score 1/1\n" + cc)
        open(os.path.join(v, "log-" + n), "w").write("... out-rowbatch-%s ...\nRESULT: CORPUS SCORE W recall 1/1; privacy (report only) R 3 leak 1 | put-back OK\n" % n)
    open(os.path.join(v, "night.out"), "w").write("".join("00:0%d night lamp-9adf: run 3 june lucia arm on -> log-%s\n" % (i, n)
                                                          for i, n in enumerate(("940001", "940002", "940003", "940004"))))
    lk = [x[6] for x in runs(os.path.join(v, "night.out"))]
    assert lk == [3, None, 1, None], lk   # 940004: faces 2, no v2 line: unknown
    print(o + o2 + o3 + o5 + o6 + "selftest ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["selftest"]:
        selftest()
    else:   # cor12e: one report, the word-only (looser) headline with strict beside it on every type line
        print(report(sys.argv[1:]), end="")
