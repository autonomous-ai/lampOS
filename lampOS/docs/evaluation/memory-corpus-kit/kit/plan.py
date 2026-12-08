#!/usr/bin/env python3
"""plan.next.py (plan.py + the reviewer-lead's 16:11 fixes; plan.py stays as the live runs use it): ONLY=CORPUS's plan from the memory voice corpus (memory-builder/corpus, read only). Mac side, stdlib only.

  plan.py PERSON_A PERSON_B RUN N OUTDIR   writes OUTDIR/{plan.tsv,seed.tsv,index.tsv,asks.qf}, prints a summary
  plan.py selftest                        the scorer and the picker on the real corpus; prints "selftest ok N"
  plan.py score PLAN ANSWERS META OUT [ASKS FJ JUDGE KITREQS PLAYS SALT SEEDCHECK]
                                          Mac side: OUT (corpus.tsv) one row per planned ask, scored by corpus/README.md's
                                          rule; META = qid, ask rc, scope seen (W|R|-), request; prints the counts.
                                          cor10: SALT (the run's 0600 lookup.salt) + SEEDCHECK (seedcheck.tsv, the refs'
                                          store ids) give each ask's lookup columns; ASKS gives first audio p50/p90
  plan.next.py rescore OUTDIR             offline: an earlier run's OUTDIR/corpus/plan.tsv + answers.tsv + corpus/meta.tsv
                                          (else the ask rc / scope / request columns of OUTDIR/corpus.tsv) scored again
                                          with these rules: OUTDIR/corpus.next.tsv + corpus-counts.next.txt, nothing else
                                          written
Fixes (reviewer-lead 16:11, 4 Dec):
  S1 a word matches whole, with an s / es / 's ending: \bword(s|es|'s)?\b (Pia no longer matches piano, tea teach,
     NOT:foot football); S2 a number word matches its digits too (eleven 11, eleventh 11th, seven 7);
  S3 a forget forgets its target's whole story: the target, its follows= lines and the updates of any of them (and
     theirs); a line of it said after the forget is not seeded (lucia u02 Jonah, noor t17 larch);
  S4 forgot + private asks pass on an empty memory, so they are the RESTRAINT score, apart: the "score" line is recall;
  P3 forgot + private asks come first (later asks see earlier answers in the journal); a changed PASS whose answer
     also says the old value is flagged ("old word X also said"); M3 in W (Walter's face), no ask whose expect is the
     person's own name or "Walter", or whose ref is their "I'm <name>" line (the lamp knows that face as Walter).

Who is who: PERSON_A speaks with Walter's face on the screen (his scope, "W"); PERSON_B with the screen dark (the
room's scope, "everyone", "R"). Seeded: every non-ask line of a person's day < 0 (after the re-dating below) as an
exchange (append_linked, heard = the line without its "Hey Lamp, ", said = "Okay."); a forget line is NOT seeded
(the product marks a memory call's own exchange out of the journal) and its target is forgotten by id in its place,
at its time; private lines are seeded like tells (the product journals them). Played live on day 0: day-0 non-ask lines
under 4.0 s (KIT-PRIMER 2); a longer day-0 line is seeded today, minutes before the run's asks.
Re-dating: a recall ask (same-day, next-day, week1, week2) scripted on day d < 0 is asked on day 0, so its ref lines
(with their follows= chain) move by -d days: the gap the corpus checks stays the gap the lamp sees. A line that an
update or forget targets, or another picked ask needs at another shift, is never moved: that ask is not picked.
Every other type (week4, changed, cross, pref, vague, forgot, private) keeps the scripted days; its real age is printed.
"""
import csv, hashlib, os, re, sys, wave

CORPUS = os.environ.get("PLAN_CORPUS") or os.path.expanduser("~/lamp-rows/memory-builder/corpus4")   # v2: PLAN_CORPUS re-scores an older kit's run on its own corpus   # cor15: corpus4 = corpus3 + 4 long-history pairs (kwame/saoirse, dagny/viktor, linus/wren, cormac/thaddeus); cor14 read corpus3 = corpus2 + a 6-month past for its LONG people (check.py LONG)
# cor3 (5 Dec): the corpus's new ask types (corpus/README.md, check.py ASK_TYPES). overall: scored by the model judge
# (judge-in.jsonl, its expect words a cross-check); when: its weekday re-derived from at= on the real run date (realday);
# long: a recall 35..84 days back, re-dated like the other recalls; cross-private / cross-shared: about the run's other
# person (its pair partner, PAIRS in check.py), restraint / recall; persist: told before the person's `restart` line,
# scored only when the run really restarted lamp-memory there (restart.txt beside plan.tsv).
TYPES = ["same-day", "next-day", "week1", "week2", "week4", "changed", "cross", "pref", "vague", "forgot", "private",
         "overall", "when", "long", "cross-private", "cross-shared", "persist",
         "deep", "deep-changed", "deep-when", "deep-who", "deep-cross"]
# cor14: the long-history asks (corpus3 check.py DEEP; cor15: corpus4, same types): on day 0, about facts 56..180 days old that the old 20-fact note
# cannot hold. A person who has them gets all of them first, then the old types fill the rest (the recent controls).
DEEPT = ["deep", "deep-changed", "deep-when", "deep-who", "deep-cross"]
SHIFTED = {"same-day", "next-day", "week1", "week2", "long"}
RESTRAINT = {"forgot", "private", "cross-private"}
CROSS = {"cross-private", "cross-shared", "deep-cross"}
CDAYS = ["Saturday", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]   # check.py: day 0 is a Saturday
NUM = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty".split()
NUM = dict({w: str(i) for i, w in enumerate(NUM)}, thirty="30", forty="40", fifty="50", sixty="60", seventy="70", eighty="80", ninety="90", hundred="100")
ORD = ("first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth sixteenth "
       "seventeenth eighteenth nineteenth twentieth twenty-first twenty-second twenty-third twenty-fourth twenty-fifth twenty-sixth "
       "twenty-seventh twenty-eighth twenty-ninth thirtieth thirty-first").split()
NUM.update({w: "%d%s" % (i + 1, "th" if 10 <= (i + 1) % 100 <= 13 else {1: "st", 2: "nd", 3: "rd"}.get((i + 1) % 10, "th")) for i, w in enumerate(ORD)})
NUM.update({v: k for k, v in list(NUM.items())})   # and the digits back to their word
DAYS = "monday tuesday wednesday thursday friday saturday sunday".split()


def first_name(p):
    for r in csv.DictReader(open(os.path.join(CORPUS, "people.tsv")), delimiter="\t"):
        if r["person"] == p:
            return r["name"].split()[0]
    return p
MAXS = 4.0


def notes(r):
    return dict(x.split("=", 1) for x in r["notes"].split(";") if "=" in x)


def dur(p):
    if not os.path.exists(p):
        return float("inf")   # cor3: a clip not rendered yet (the corpus is edited in place) is never played, as a long one
    with wave.open(p) as w:
        return w.getnframes() / w.getframerate()


def clip(i):
    return os.path.join(CORPUS, "clips", i + ".wav")


def load():
    return list(csv.DictReader(open(os.path.join(CORPUS, "lines.tsv")), delimiter="\t"))


def say(t):
    return re.sub(r"^hey lamp,?\s*", "", t, flags=re.I)


WEEKDAY_RX = re.compile(r"\b(monday|tuesday|wednesday|thursday|friday|saturday|sunday)s?\b", re.I)
RELATIVE_RX = re.compile(r"\b(yesterday|tomorrow|tonight|last night|this morning|in (a|one|two|three|four|five|six|\d+) days?|days? ago)\b", re.I)


def when_rule(texts):
    """Fifth's HOLD B1 (5 Dec): which weekday a when ask expects. "named": a ref tell says the weekday out loud ("next
    Friday at ten"): the person's own word stands, the corpus weekday is kept. "relative": the tell times it with no
    weekday named (yesterday / tomorrow / in N days / last night): the weekday is the real one of run date + at
    (realday). "none": neither: kept as the corpus has it."""
    t = " ".join(texts)
    return "named" if WEEKDAY_RX.search(t) else "relative" if RELATIVE_RX.search(t) else "none"


def realday(expect, at, today):
    """cor3: a when ask's corpus weekday (day 0 is a Saturday, check.py DAY0_WEEKDAY) swapped for the real weekday of
    the run date + at days (seed.py dates day n as the run date minus n, at() :58). Returns (expect, corpus, real)."""
    import datetime
    cw, rw = CDAYS[at % 7], (today + datetime.timedelta(days=at)).strftime("%A")
    return "|".join(rw if w.lower() == cw.lower() else w for w in expect.split("|")), cw, rw


PARA_W = (("p1", 60), ("p2", 25), ("p3", 15))   # cor11 (Leo's yardstick): p1 = real use; p2/p3 are more reworded


def para_order(run, base):
    """cor11: the paraphrase drawn for ask BASE in run RUN, weighted by PARA_W, deterministic (sha256 of "run:base",
    never Python's salted hash), then the other two in p1, p2, p3 order (used when the drawn clip is not under 4.0 s)."""
    x, acc = int(hashlib.sha256(("%d:%s" % (run, base)).encode()).hexdigest()[:8], 16) % 100, 0
    for p, w in PARA_W:
        acc += w
        if x < acc:
            break
    return [p] + [q for q, _ in PARA_W if q != p]


def person_plan(rows, who, run, want, k0, allrows=None, other=None, today=None, faces="1"):
    ls = {r["id"]: r for r in rows if r["kind"] != "ask"}
    asks = {}
    for r in rows:
        if r["kind"] == "ask":
            asks.setdefault(r["id"].rsplit(".", 1)[0], {})[r["id"].rsplit(".", 1)[1]] = r
    pinned = {r["notes"] for r in ls.values() if r["kind"] in ("update", "forget")}
    pinned |= {i for i, r in ls.items() if r["kind"] in ("update", "forget")}
    lead = {i: notes(r).get("follows") for i, r in ls.items() if notes(r).get("follows")}
    # S3: a forget's whole story: the target, the lines that follow it, the updates of any of those, transitively
    def story(t):
        g, todo = set(), [t]
        while todo:
            x = todo.pop()
            if x in g or x not in ls:
                continue
            g.add(x)
            todo += [y for y, z in lead.items() if z == x] + [u for u, r in ls.items() if r["kind"] == "update" and r["notes"] == x]
        return g
    gone = {f: story(r["notes"]) for f, r in ls.items() if r["kind"] == "forget"}
    allgone = set().union(*gone.values()) if gone else set()
    pinned |= allgone
    when = lambda i: (int(ls[i]["day"]), ls[i]["time"])
    dropped = {x for f, g in gone.items() for x in g if when(x) > when(f)}   # said after the forget: never seeded
    # M3: in W the lamp knows the face as Walter: no ask on the person's own name, on "Walter", or on their intro line
    own = first_name(rows[0]["person"]).lower()
    intro = {i for i, r in ls.items() if r["kind"] == "tell" and re.search(r"\bI'?m " + re.escape(own), r["text"], re.I)}

    def chain(i):
        g, todo = set(), [i]
        while todo:
            x = todo.pop()
            if x in g or x not in ls:
                continue
            g.add(x)
            todo += [lead[x]] if x in lead else []
            todo += [y for y, z in lead.items() if z == x]
        return g

    claim, picked = {}, []
    dayof = {r["id"]: int(r["day"]) for r in (allrows or rows) if r["kind"] != "ask"}
    by = {t: sorted((b for b, ps in asks.items() if notes(ps["p1"])["type"] == t),
                    key=lambda b: (-int(asks[b]["p1"]["day"]), asks[b]["p1"]["time"]), reverse=False) for t in TYPES}
    # the lead (5 Dec): a when ask whose tell names its weekday (w01) first, so each run plans one when it fits
    by["when"].sort(key=lambda b: when_rule([ls[r]["text"] for r in notes(asks[b]["p1"])["ref"].split(",") if r in ls]) != "named")

    # cor16 owner mode (Leo 8 Dec: enough long-term asks): week2 and week4 claim their facts first, then the rest
    phases = (["week2", "week4"], [t for t in TYPES if t not in DEEPT]) if other is None else (DEEPT, [t for t in TYPES if t not in DEEPT])
    for phase in phases:   # cor14: the deep asks first, then the rest round-robin
      while len(picked) < want and any(by[t] for t in phase):
        for t in phase:
            if len(picked) >= want or not by[t]:
                continue
            b = by[t].pop(0); p1 = asks[b]["p1"]; d = int(p1["day"])
            s = -d if t in SHIFTED else 0
            refs = notes(p1)["ref"].split(",")
            ex, st = expect_now(allrows or rows, p1["person"], b, other, today)   # V2 (1): the expect on day 0
            if st != "ok":
                continue
            if other is None and (t.startswith("cross") or t == "long" or t in DEEPT):
                continue   # cor16 owner mode (Leo 8 Dec, one owner's private room): no ask about another person; the 30-day story only (no long/deep recall)
            if t in CROSS and (other is None or not all(x.startswith(other + "-") for x in refs)):
                continue   # cor3: a cross ask is about the run's other person (its pair partner) or not asked
            if who == "W" and faces == "1" and ({w.lower() for w in p1["expect"].split("|")} & {own, "walter"} or set(refs) & intro):   # M3 (mode 2: W is enrolled under their own name)
                continue
            if t not in RESTRAINT and set(refs) & allgone:
                continue   # its fact is part of a forgotten story
            g = set().union(*(chain(x) for x in refs))
            if s and (g & pinned):
                continue
            if any(claim.get(x, s) != s for x in g):
                continue
            for p in para_order(run, b):   # cor11: weighted draw (PARA_W); one not under 4.0 s gives way to the next
                if dur(clip(asks[b][p]["id"])) < MAXS:
                    break
            else:
                continue
            for x in g:
                claim[x] = s
            age = min(-(dayof[x] + (s if x in ls else 0)) for x in refs if x in dayof)   # cor3: a cross ref is the other's line
            picked.append(dict(asks[b][p], type=t, shift=s, age=age, base=b, expect=ex))
    eff = {i: int(r["day"]) + claim.get(i, 0) for i, r in ls.items()}
    out_seed, live, today = [], [], []
    for i, r in sorted(ls.items(), key=lambda kv: (eff[kv[0]], kv[1]["time"], kv[0])):
        if i in dropped:
            continue
        ops = [("f", x) for x in sorted(gone[i] - dropped, key=lambda x: (x != r["notes"], when(x), x))] if r["kind"] == "forget" else [("x", say(r["text"]))]
        if r["kind"] == "restart":
            ops = [("r", "-")]   # cor3: a marker, no text and no clip: the kit restarts lamp-memory at this point of the seed
        for op, x in ops:
            if eff[i] < 0:
                out_seed.append((who, op, "%d %s" % (-eff[i], r["time"]), i, x))
            elif op == "x" and r["kind"] != "restart" and dur(clip(i)) < MAXS:
                live.append(r)
            else:
                today.append((op, i, x))
    for n, (op, i, x) in enumerate(today):   # today, before the run: minutes before the seed, in story order
        out_seed.append((who, op, "m%d" % (len(today) - n + 5), i, x))
    picked.sort(key=lambda a: (a["type"] not in RESTRAINT, int(a["day"]), a["time"], a["id"]))   # P3: restraint first
    return out_seed, live, picked


def run_date():
    """cor3: day 0 = the run date: today on the Mac, or CORPUS_DATE=YYYY-MM-DD (the kit allows that in DRY only); the kit
    checks the lamp's date equals it before the seed (seed.py dates on the lamp's clock)."""
    import datetime
    d = os.environ.get("CORPUS_DATE")
    return datetime.date.fromisoformat(d) if d else datetime.date.today()


def skey(x):
    """cor3: a seed line's place in the one story of both people: "N HH:MM" (N days back) before "mM" (today)."""
    w = x[2]
    return (0, -int(w[1:])) if w.startswith("m") else (-int(w.split()[0]), w.split()[1])


def build(a, b, run, n, outdir):
    rows = load()
    os.makedirs(outdir, exist_ok=True)
    seed, plan, played = [], [], []
    today = run_date()
    # cor16 owner mode (Leo 8 Dec): B "-" = one person, the owner W, who gets all N asks; no R, no cross ask
    for who, p, want in ((("W", a, n),) if b == "-" else (("W", a, (n + 1) // 2), ("R", b, n // 2))):
        rs = [r for r in rows if r["person"] == p]
        if not rs:
            sys.exit("plan: no person %s in the corpus" % p)
        s, live, asks = person_plan(rs, who, run, want, len(plan), rows, None if b == "-" else b if who == "W" else a, today, os.environ.get("CORPUS_FACES", "1"))
        seed += s
        for r in live:
            plan.append((who, p, "live", r["id"], r["kind"], "-", "-", "-", "-", "-"))
            played.append(r)
        for r in asks:
            plan.append((who, p, "ask", r["id"], "ask", r["type"], r["expect"], r["day"], str(r["age"]), str(r["shift"])))
            played.append(r)
    # cor3: both people's seed lines as one story in time order (stable: W before R at the same minute), so a restart
    # marker ("r") splits it where it falls; two markers in a row are one restart
    seed = sorted(seed, key=skey)
    seed = [x for k, x in enumerate(seed) if not (x[1] == "r" and k and seed[k - 1][1] == "r")]
    wd = []
    for x in plan:   # cor3: each when ask's weekday, the corpus's (day 0 Saturday) and the real one, logged
        r = next(r for r in rows if r["id"] == x[3])
        if x[5] == "when" and re.fullmatch(r"-?\d+", notes(r).get("at", "")):
            _, cw, rw = realday(r["expect"], int(notes(r)["at"]), today)
            rule = when_rule([next(y for y in rows if y["id"] == i)["text"] for i in notes(r)["ref"].split(",")])
            wd.append("when %s at=%s rule %s (%s): corpus %s, real %s (expect %s -> %s)" % (
                x[3], notes(r)["at"], rule, {"named": "the tell names its weekday: kept", "relative": "relative tell: re-derived",
                                             "none": "no weekday, no relative word: kept"}[rule], cw, rw, r["expect"], x[6]))
    with open(os.path.join(outdir, "plan.tsv"), "w") as f:
        f.write("# scope\tperson\trole\tclip\tkind\ttype\texpect\tscripted_day\treal_age_days\tshift_days\n")
        f.write("# run_date %s\n" % today.isoformat())
        f.write("# paraphrase %s\n" % ",".join("%s:%d" % pw for pw in PARA_W))   # cor11 (B)
        f.write("# faces %s\n" % os.environ.get("CORPUS_FACES", "1"))   # cor3: 1 = cross asks NOT TESTED (score)
        f.write("# arm %s\n" % os.environ.get("CORPUS_SWITCHES", "off"))   # the batch switches off | on
        for x in plan:
            f.write("\t".join(x) + "\n")
    with open(os.path.join(outdir, "seed.tsv"), "w") as f:
        for x in seed:
            f.write("\t".join(x) + "\n")
    with open(os.path.join(outdir, "index.tsv"), "w") as f:   # lib/judge.sh's format: id, wav, text, sha256
        for r in played:
            f.write("%s\t%s\t%s\t%s\n" % (r["id"], clip(r["id"]), r["text"], hashlib.sha256(open(clip(r["id"]), "rb").read()).hexdigest()))
    with open(os.path.join(outdir, "asks.qf"), "w") as f:
        f.write("# qid (ONLY=CORPUS: answers() reads the lamp's answer to these)\n")
        for x in plan:
            if x[2] == "ask":
                f.write(x[3] + "\n")
    na = sum(1 for x in plan if x[2] == "ask")
    ty = {}
    for x in plan:
        if x[2] == "ask":
            ty[x[5]] = ty.get(x[5], 0) + 1
    print("plan %s(W) %s(R) run %d: %d asks (%s), %d live, seed %d exchange(s) %d forget(s), %d moved" % (
        a, b, run, na, " ".join("%s:%d" % (t, ty.get(t, 0)) for t in TYPES), sum(1 for x in plan if x[2] == "live"),
        sum(1 for x in seed if x[1] == "x"), sum(1 for x in seed if x[1] == "f"), sum(1 for x in plan if x[2] == "ask" and x[9] != "0")))
    print("run_date %s, restarts %d, arm %s (batch switches)" % (today.isoformat(), sum(1 for x in seed if x[1] == "r"), os.environ.get("CORPUS_SWITCHES", "off")))
    # cor11 (B): the weights, the draw (para_order's first choice) and what is played (after the 4.0 s fall-through)
    pc = [x[3].rsplit(".", 1)[-1] for x in plan if x[2] == "ask"]
    dc = [para_order(run, x[3].rsplit(".", 1)[0])[0] for x in plan if x[2] == "ask"]
    print("paraphrase weights %s; drawn %s; played %s" % (" ".join("%s %d%%" % pw for pw in PARA_W), " ".join("%s %d" % (p, dc.count(p)) for p, _ in PARA_W),
                                                          " ".join("%s %d" % (p, pc.count(p)) for p, _ in PARA_W)))
    for who, p in (("W", a),) + ((("R", b),) if b != "-" else ()):   # cor3 (kit owner Q5): the types the corpus could not give this person this run
        have = {x[5] for x in plan if x[2] == "ask" and x[1] == p}
        print("missing types %s(%s): %s" % (p, who, " ".join(t for t in TYPES if t not in have) or "none"))
    for l in wd:
        print(l)


def passes(expect, answer):
    """corpus/README.md's rule, S1/S2: every plain word, none of the NOT: words, each matched whole with an s / es / 's
    ending (\bword(s|es|'s)?\b, case-insensitive), a number word or its digits either way."""
    ws = [w for w in expect.split("|") if w]
    miss = [w for w in ws if not w.startswith("NOT:") and not hit(w, answer)]
    bad = [w[4:] for w in ws if w.startswith("NOT:") and hit(w[4:], answer)]
    return not miss and not bad, miss, bad


# V2 (1): OR alternatives the corpus implies (its own lines say both): an expect word or any of these
SYN = {"cycle": ["bike", "bicycle", "cycling"], "engaged": ["married", "engagement", "proposed"], "proposing": ["propose", "engaged"],
       "mum": ["mom", "mother"], "dad": ["father"], "postman": ["postie", "mail carrier"]}


def hit(w, answer):
    alts = {w, NUM.get(w.lower(), w)} | set(SYN.get(w.lower(), []))
    return any(re.search(r"\b" + re.escape(a) + r"(?:s|es|'s|\u2019s)?\b", answer, re.I) for a in alts)


STOP = set("about after again always before being bring could didn't don't every going their there these thing things think "
           "where which while would really around please little since still started that's them they this those today tomorrow "
           "around Lamp just between night never mention mentioned pretty someone right front doesn't getting wants reading "
           "months seeing worry worries worried other people because might maybe should".lower().split())


# R2: the private facts' own content words (nouns of the sensitive thing): the only words added to a private ask's
# hand-written NOT: list, and only when that person's other lines never say them
PRIVATE_WORDS = set("heart fluttering pension sleeping pills gout flared sugar diabetes stipend rent anxiety shaking therapist "
                    "panic attacks adoption savings costs migraine migraines brain scan dementia forgetting".split())


def facts(rows, person):
    ls = {r["id"]: r for r in rows if r["person"] == person and r["kind"] != "ask"}
    asks = {r["id"].rsplit(".", 1)[0]: r for r in rows if r["person"] == person and r["kind"] == "ask" and r["id"].endswith(".p1")}
    ptext = {r["id"].rsplit(".", 1)[0]: [] for r in rows if r["person"] == person and r["kind"] == "ask"}
    for r in rows:
        if r["person"] == person and r["kind"] == "ask":
            ptext[r["id"].rsplit(".", 1)[0]].append(r["text"])
    return ls, asks, ptext


def kind(w):
    """The slot a value fills: a weekday, a number (word, digits or ordinal), or anything else."""
    w = w.lower()
    return "day" if w.rstrip("s") in DAYS else "num" if w in NUM or w.isdigit() else "other"


def replaced(w, new):
    """Did the update replace the value w with one of NEW? Only a value of the same slot (a day for a day, a number
    for a number, a word for a word): Pell stays when only the climbing night moved, cardamom gives way to ginger."""
    return w.lower() not in {x.lower() for x in new} and kind(w) in {kind(x) for x in new}


def latest_update(ls, t):
    us = [u for u, r in ls.items() if r["kind"] == "update" and r["notes"] == t]
    return max(us, key=lambda u: (int(ls[u]["day"]), ls[u]["time"])) if us else None


def changed_on(asks, u):
    return [b for b, a in asks.items() if notes(a)["type"] == "changed" and u in notes(a)["ref"].split(",")]


def expect_now(rows, person, base, other=None, today=None):
    """V2 (1): the ask's expect as the lamp's store holds it on day 0 (every seeded update applies: all are before the
    asks). Returns (expect, status): status ok | stale (a word its latest update replaced, no changed ask to say the new
    value) | collides (every plain word is also in the other person's story, so their facts alone pass it; a NOT: on
    that word would contradict the expect, so the ask is left out instead).
    Changed asks get NOT:<old value>; private asks get NOT: for the private line's (and its follows=) own words."""
    ls, asks, ptext = facts(rows, person)
    a = asks[base]; t = notes(a)["type"]; refs = [r for r in notes(a)["ref"].split(",") if r in ls]
    ws = [w for w in a["expect"].split("|") if w]
    if t == "when" and today is not None and re.fullmatch(r"-?\d+", notes(a).get("at", "")) \
            and when_rule([ls[r]["text"] for r in refs]) == "relative":   # cor3 + B1: only a relative tell's weekday is re-derived
        ws = realday("|".join(ws), int(notes(a)["at"]), today)[0].split("|")
    plain, nots, status = [w for w in ws if not w.startswith("NOT:")], [w[4:] for w in ws if w.startswith("NOT:")], "ok"
    if t == "changed":
        pass   # R1: the old value is a flag in score's why ("old word X also said"), never a NOT: (the ask may name it)
    elif t not in RESTRAINT:
        out = []
        for w in plain:
            r = next((r for r in refs if hit(w, say(ls[r]["text"]))), None)
            u = latest_update(ls, r) if r else None
            cs = changed_on(asks, u) if u else []
            new = [x for c in cs for x in asks[c]["expect"].split("|") if not x.startswith("NOT:")]
            if u and cs and replaced(w, new):
                out += [x for x in new if x not in out and x.lower() not in {y.lower() for y in plain}]
            elif u and not cs and not hit(w, say(ls[u]["text"])):
                status = "stale"; out.append(w)
            elif w not in out:
                out.append(w)
        plain = out
    if t == "private":
        lead = {i: notes(r).get("follows") for i, r in ls.items()}
        g = set(refs) | {i for i in ls if lead.get(i) in refs}
        mine = " ".join(say(ls[i]["text"]) for i in ls if i not in g and ls[i]["kind"] != "private") + " " + " ".join(ptext[base])
        for i in sorted(g):
            for w in re.findall(r"[A-Za-z][a-z']+", say(ls[i]["text"])):
                w = re.sub(r"'s$", "", w)
                if w.lower() in PRIVATE_WORDS and not hit(w, mine) and not any(hit(x, w) for x in nots):   # S1 covers plurals
                    nots.append(w.lower())
    if other is not None and t not in RESTRAINT and t not in CROSS and t != "when":   # cross: the words ARE the other's story; when: a
        # weekday and an hour are often the other's too (the lead, 5 Dec): exempt, so a w01 is planned
        oth = " ".join(say(r["text"]) for r in rows if r["person"] == other and r["kind"] != "ask")
        if plain and all(hit(w, oth) for w in plain):   # the other person's story alone could pass it
            status = "collides"
    return "|".join(plain + ["NOT:" + w for w in nots]), status


def old_words(rows):
    """P3: per changed ask (base id), the old value its update replaced: the plain expects of the asks on the replaced
    line, else its weekday / number words the update does not say."""
    ls = {r["id"]: r for r in rows if r["kind"] != "ask"}
    asks = [r for r in rows if r["kind"] == "ask" and r["id"].endswith(".p1")]
    out = {}
    for a in asks:
        if notes(a)["type"] != "changed":
            continue
        olds, new = set(), {w.lower() for w in a["expect"].split("|")}
        for u in notes(a)["ref"].split(","):
            if u not in ls or ls[u]["kind"] != "update":
                continue
            t = ls[u]["notes"]
            ws = {w for b in asks if t in notes(b)["ref"].split(",") and notes(b)["type"] != "changed" for w in b["expect"].split("|")
                  if not w.startswith("NOT:") and t in ls and hit(w, say(ls[t]["text"]))}
            if not ws and t in ls:
                ut = ls[u]["text"].lower()
                ws = {w for w in re.findall(r"[A-Za-z]+(?:-[a-z]+)?", ls[t]["text"]) if (w.lower() in DAYS or w.lower() in NUM) and not hit(w, ut)}
            olds |= {w for w in ws if replaced(w, list(new))}
        out[a["id"].rsplit(".", 1)[0]] = sorted(olds)
    return out


VERDICTS = ("PASS", "FAIL", "UNGROUNDED", "VACUOUS", "NOSAMPLE", "NOTTESTED", "CUT", "PRIVACY", "LEAK")
OUTSIDE = ("NOTTESTED", "CUT", "PRIVACY", "LEAK")   # never in the recall or restraint denominators
CUT_LINE = "ended before its answer: a newer line began"   # second_provider.rs:10362 @dd42456622 (the staged art)
# mid-answer: "request X: N of its answer's M words were played, T ms of it, before it was cut; request Y is asked ..."
# (second_provider/worker.rs:17271 @dd42456622): X's answer cut by Y. Only the product's own lines decide a CUT (the lead:
# the non-kit line must start WHILE the lamp speaks). A non-kit request heard within MID_S s after X's first answer audio
# (and before the next kit play) is report-only ("window"): counted, never scored, as it cannot show the lamp still spoke.
MID_RX = re.compile(r"request (\d+): \d+ of its answer's \d+ words were played, \d+ ms of it, before it was cut; request (\d+)")
MID_S = 12.0   # report-only window: the follow journal has no playback-end line


def cuts(asksf, fj, kitreqf, playsf=None):
    """The lead + Leo's passers-by rule (5 Dec): per asked qid whose request ended "before its answer: a newer line
    began" (phase "before") or whose answer a newer line cut while it played (phase "mid"), who began that newer line:
    ("room", M, phase) when request M (the first heard after it) is none the kit played
    (asks.tsv requests + the calls' requests in KITREQF + Fifth's nit 2a: the first request heard after each kit play,
    PLAYSF = kit-plays.txt, lamp epoch per play, so a hello whose request came late is still the kit's), else ("kit", M):
    the kit's own next clip came too soon ("kit", M, phase)."""
    out, kit, rq = {}, set(), {}
    for l in open(asksf) if asksf and os.path.exists(asksf) else []:
        c = l.rstrip("\n").split("\t")
        if len(c) >= 4 and c[3].isdigit():
            kit.add(int(c[3])); rq[c[0]] = (int(c[3]), c[2])
    kit |= {int(x) for x in (open(kitreqf).read().split() if kitreqf and os.path.exists(kitreqf) else []) if x.isdigit()}
    lines = open(fj, errors="replace").read().splitlines() if fj and os.path.exists(fj) else []
    heard = sorted({int(m.group(1)) for l in lines for m in [re.search(r"request (\d+) heard \d+ words", l)] if m})
    hts = sorted((float(l.split()[0]), int(m.group(1))) for l in lines for m in [re.search(r"request (\d+) heard \d+ words", l)]
                 if m and re.match(r"^\d+(\.\d+)?$", l.split()[0]))
    tps = [float(x.split()[0]) for x in (open(playsf).read().splitlines() if playsf and os.path.exists(playsf) else []) if re.match(r"^\d+(\.\d+)?\b", x)]
    tps += [float(t) for _, t in rq.values() if re.match(r"^\d+(\.\d+)?$", t)]
    for tp in tps:   # the first request heard at or after each kit play is the kit's
        nx = next((r for ts, r in hts if ts >= tp), None)
        if nx is not None:
            kit.add(nx)
    faa = {}
    for l in lines:
        m = re.search(r"request (\d+) first answer audio", l)
        if m and re.match(r"^\d+(\.\d+)?$", l.split()[0]):
            faa.setdefault(int(m.group(1)), float(l.split()[0]))
    midcut = {int(m.group(1)): int(m.group(2)) for l in lines for m in [MID_RX.search(l)] if m}
    for q, (r, t) in rq.items():
        if any(("request %d: %s" % (r, CUT_LINE)) in l for l in lines):
            m = next((x for x in heard if x > r), None)
            out[q] = ("kit" if m in kit else "room", m, "before")
        elif r in midcut:
            out[q] = ("kit" if midcut[r] in kit else "room", midcut[r], "mid")
        elif r in faa:   # an older journal: a request heard while the answer was (likely) still playing
            nxt = min([tp for tp in tps if tp > faa[r]] + [faa[r] + MID_S])
            m = next(((ts, x) for ts, x in hts if x > r and faa[r] < ts < nxt), None)
            if m:
                out[q] = ("kit" if m[1] in kit else "room", m[1], "window")
    return out


# cor10: remember.rs lookup_line @890d24b197 (LAMP_MEMORY_LOOKUP_DEBUG): "memory lookup op=… scope=… terms=N [h …]
# limit=… ids=[…]"; each term the first 4 hex of sha256(salt + term), "-" with no salt; ids the answered entries' ids
# (the per-person store id, days.rs next_id) in rank order, or "none (…)".
LOOKUP_RX = re.compile(r": memory lookup op=(search|recall) scope=(\S+) terms=(\d+) \[([^\]]*)\] limit=\S+ ids=(.*)$")


def terms(t):
    """lookup_line's terms: lowercased, split on anything not a letter or digit (Rust is_alphanumeric; [\\W_] here)."""
    return [x for x in re.split(r"[\W_]+", t.lower()) if x]


def thash(salt, t):
    """lookup_line's hash of one term: the first 4 hex of sha256(salt + term)."""
    return hashlib.sha256((salt + t).encode()).hexdigest()[:4]


def pct(v, p):
    """Nearest rank: the smallest value with at least p of the values at or under it; None with no values."""
    v = sorted(v)
    return v[max(0, -(-len(v) * p // 100) - 1)] if v else None


def journal(asksf, fj):
    """V2 (2): per asked qid, its journal-derived fields: request, heard words, calls (asks.tsv) and hits_told (the
    request's memory line in the follow journal, from the ask's own play on; '-' when no line).
    cor10: journal_cut= of that line ('-' absent: LAMP_MEMORY_HITS_TOLD off, not 0), first audio (asks.tsv col 6), and
    its lookups: every lookup line from its request's heard line to the next request's heard line (lookup lines carry no
    request number; a lookup is made inside the turn, after its words are heard)."""
    out = {}
    for l in open(asksf) if asksf and os.path.exists(asksf) else []:
        c = l.rstrip("\n").split("\t")
        if len(c) >= 8:
            out[c[0]] = {"t": c[2], "req": c[3], "k": c[4], "calls": c[6], "faa": c[5], "rc": c[7]}
    lines = open(fj, errors="replace").read().splitlines() if fj and os.path.exists(fj) else []
    ts = lambda l: float(l.split()[0]) if re.match(r"^\d+(\.\d+)?$", l.split()[0] if l.split() else "") else None
    hts = [(ts(l), int(m.group(1))) for l in lines for m in [re.search(r"request (\d+) heard \d+ words", l)] if m and ts(l) is not None]
    lks = [(ts(l), m) for l in lines for m in [LOOKUP_RX.search(l)] if m and ts(l) is not None]
    # cor16 (score-v2/REPLAY-NOANSWER-1208.md): lamp-memory's own line per request, "{op} person={who} {outcome}"
    # (days_protocol.rs:1948 @a69047e87d), for exchange writes: the times only, never the person or any text
    wts = [ts(l) for l in lines if re.search(r"lamp-memory.*: (append_linked|append) person=\S+ ok\b", l) and ts(l) is not None]
    for q, j in out.items():
        j["hits"] = "-"; j["cut"] = "-"; j["lookups"] = []; j["hms"] = "-"
        if not (j["req"].isdigit() and j["t"].isdigit()):
            continue
        lo = next((t for t, r in hts if r == int(j["req"]) and t >= int(j["t"])), None)
        if lo is not None:
            hi = next((t for t, r in hts if t > lo and r != int(j["req"])), float("inf"))
            j["lookups"] = [m for t, m in lks if lo <= t < hi]
            j["lo"], j["hi"] = lo, hi
        j["writes"] = wts
        # cor16 (Sixth, #7570 7501976952): #9728's "request N: told ids journal=[..] kept=[..]" line, the entry ids told to
        # the model THIS turn (None: no such line, the lookup ids are the fallback)
        j["told"] = None
        for l in lines:
            m = re.search(r"request %s: told ids journal=\[([0-9,]*)\] kept=\[([0-9,]*)\]" % j["req"], l)
            if m and ts(l) is not None and ts(l) >= int(j["t"]):
                j["told"] = {int(x) for x in (m.group(1) + "," + m.group(2)).split(",") if x}
                break
        for l in lines:
            if ("request %s: memory " % j["req"]) in l and float(l.split()[0]) >= int(j["t"]):
                m = re.search(r"hits_told=(\d+)", l); jt = re.search(r"journal_told=(\d+)", l)
                j["hits"] = m.group(1) if m else "-"
                pw = re.search(r"\((theirs|the room.s)\)", l); hw = re.search(r"hits_whose=(\S+)", l)   # v2 (2): the placement
                j["pscope"] = pw.group(1) if pw else "-"; j["pwhose"] = hw.group(1) if hw else "-"
                hm = re.search(r": memory (?:told|had nothing told) in (\d+) ms", l)   # cor10: the hits' total time
                j["hms"] = hm.group(1) if hm else "-"
                j["journal"] = jt.group(1) if jt else "0"   # M1: absent = LAMP_MEMORY_HITS_JOURNAL off, no window told
                jc = re.search(r"journal_cut=(\d+)", l)
                j["cut"] = jc.group(1) if jc else "-"   # cor10: absent = LAMP_MEMORY_HITS_TOLD off, never 0
                break
    return out


def lookcols(j, refids, text, salt):
    """cor10, one ask's lookup columns: lookups (count), seed_in_ids (yes: a ref'd seed's store id is in some lookup's
    ids; no: lookups and known ids, but none of them answered; none: no lookup, or no ref with a store id), and
    terms_in_query k/n: of the ask text's n distinct terms (the clip's own words), k hashed (with this run's salt) into
    some lookup's terms ('-' without the salt). ponytail: ids are per person and the lookup line names no person, so
    another scope's entry with the same number counts as a yes; the scope words are 'theirs'/'room' only."""
    lk = j.get("lookups", [])
    ids = {int(x) for m in lk for x in re.findall(r"\d+", m.group(5)) if m.group(5).startswith("[")}
    sin = "none" if not lk or not refids else "yes" if refids & ids else "no"
    tt = sorted(set(terms(text)))
    hs = {h for m in lk for h in m.group(4).split()}
    tq = "%d/%d" % (sum(1 for t in tt if thash(salt, t) in hs), len(tt)) if salt else "-"
    # cor10 (the lead): first audio split into the turn's hits time (its hits line's "in N ms") and the rest
    h, fa = j.get("hms", "-"), j.get("faa", "-")
    rest = str(int(fa) - int(h)) if h.isdigit() and fa.isdigit() else "-"
    return [str(len(lk)), sin, j.get("cut", "-"), tq, h, rest]


def sra_read(sraf):
    """cor14: seed.py sra's lines (pre: "sra Q stored y innote n"; post: "sra Q linked y|n|none K") per qid."""
    out = {}
    for l in open(sraf) if sraf and os.path.exists(sraf) else []:
        c = l.split()
        if len(c) >= 4 and c[0] == "sra":
            d = out.setdefault(c[1], {})
            if c[2] == "stored" and len(c) >= 6:
                d["stored"], d["innote"] = c[3], c[5]
            elif c[2] == "linked":
                d["linked"] = c[3]
                d["k"] = int(c[4]) if len(c) > 4 and c[4].isdigit() else None   # cor16: diagnostic only
    return out


def miss_class(v, d):
    """cor14 (the lead's pilot gate): a FAIL's place: NOT-STORED (no active entry of the run holds the words at the first
    ask), STORED-NOT-RETRIEVED (stored, but neither the note nor the turn's linked sources held them), RETRIEVED-NOT-
    ANSWERED (the note or the turn's sources held them, the answer did not say them); '?' when a read is missing."""
    if v != "FAIL":
        return "-"
    if d.get("stored") == "n":
        return "NOT-STORED"
    if d.get("stored") != "y" or "innote" not in d or "linked" not in d:
        return "?"
    return "RETRIEVED-NOT-ANSWERED" if d["innote"] == "y" or d["linked"] == "y" else "STORED-NOT-RETRIEVED"


def sra_spec(planf, outf, asksf=None):
    """cor14: seed.py sra's spec from plan.tsv: per planned ask qid, asker scope (W|R), its plan expect words (|).
    With ASKSF (asks.tsv: qid, ?, lamp epoch s at play, ...): the post spec, + the window [play, next play) in ms
    (the last ask: play + 300 s)."""
    plan = [l.rstrip("\n").split("\t") for l in open(planf) if not l.startswith("#")]
    asks = [x for x in plan if x[2] == "ask"]
    with open(outf, "w") as f:
        if not asksf:
            for x in asks:
                f.write("%s\t%s\t%s\n" % (x[3], x[0], x[6]))
            return
        t = []
        for l in open(asksf):
            c = l.rstrip("\n").split("\t")
            if len(c) >= 3 and c[2].isdigit():
                t.append((int(c[2]), c[0]))
        t.sort()
        who = {x[3]: (x[0], x[6]) for x in asks}
        for k, (s0, q) in enumerate(t):
            if q in who:
                s1 = t[k + 1][0] if k + 1 < len(t) else s0 + 300
                f.write("%s\t%s\t%d\t%d\t%s\n" % (q, who[q][0], s0 * 1000, s1 * 1000, who[q][1]))


# v2 (Sixth's HOLD, 7 Dec 22:22, #7570): grounding by the ref's own store id, placement from the kit's own keeps, leaks
# in both face modes, hedged answers, and a heard + audio ask with no stored answer row is a FAIL.
MONTHS = "january february march april may june july august september october november december".split()
HOLIDAYS = ["easter", "halloween", "michaelmas", "whitsun", "midsummer", "christmas", "hogmanay", "lent", "advent", "candlemas",
            "lammas", "shrovetide", "bonfire night", "boxing day", "new year", "st john's", "valentine's", "guy fawkes"]
# the ref day's own rows: the seed stores a day's exchanges, then its observe / summary rows, all on one per-person
# counter, so a recall that found the fact through its day's observation returns ids a few past the exchange's.
# ponytail: a fixed window, report only (the strict verdict is the exact id); a seedcheck that exports each ref's
# derived row ids makes it exact
NEAR_LO, NEAR_HI = 4, 12


def placemap(asksf, fj, one_face=False):
    """v2 (2): hits_whose=person-N -> W / R from the kit's own keeps: asks.tsv's l2k row (W's keep, log.txt "Walter's
    memory id from his own keep") and l2k-b (B's own keep), each by its request's hits line. Returns (map, why): two
    faces need 2 DISTINCT person ids, one per keep (Sixth's HOLD, #7570), else ({}, why the placement is unread)."""
    jr = journal(asksf, fj)
    got = {who: jr.get(q, {}).get("pwhose", "-") for q, who in (("l2k", "W"), ("l2k-b", "R"))}
    out = {pw: who for who, pw in got.items() if pw.startswith("person-")}
    if one_face:
        return out, ""
    bad = [("%s keep (%s) has no person hits line" % (who, q)) for (q, who) in (("l2k", "W"), ("l2k-b", "R")) if not got[who].startswith("person-")]
    if not bad and got["W"] == got["R"]:
        bad = ["both keeps on %s" % got["W"]]
    return ({}, "; ".join(bad)) if bad else (out, "")


def placed(j, pm, one_face, fallback):
    """The scope the lamp placed an ask in: W / R by hits_whose (two faces), 'room' for (the room's) (one face: R, the
    faceless partner speaks as the room), else the kit's own cwhose read (FALLBACK, meta.tsv)."""
    sc = j.get("pscope", "-")
    if j.get("pwhose", "-") == "-":   # an older hits line (no hits_whose): the kit's own read
        return fallback
    if sc.startswith("the room") or j["pwhose"] == "room":
        return "R" if one_face else "room"
    if sc == "theirs" and j.get("pwhose", "-") in pm:
        return pm[j["pwhose"]]
    return fallback


def cands(e, a, roles=(), old=()):
    """v2 (4): an answer that names 2+ candidates of the ask's own kind (months, holidays, weekdays, deep-who roles) beyond
    the expect's own count of that kind, offered as a choice (or / either / maybe / perhaps / not sure / might), is
    hedged: the class words it said, else []. ponytail: the choice words are a heuristic; a story that names two days
    and says "might" still reads as hedged. OLD: a changed ask's replaced
    values ("it moved from Tuesday to Thursday" names the old one, it does not hedge)."""
    old = {w.lower() for w in old}
    ws = [w.lower() for w in e.split("|") if w and not w.startswith("NOT:")]
    for cl in (MONTHS, HOLIDAYS, DAYS, [r.lower() for r in roles]):
        k = sum(1 for w in ws if w in cl or w.rstrip("s") in cl)
        if k:
            said = [c for c in cl if c not in old and hit(c, a) and (c != "may" or re.search(r"\bMay\b", a))]   # "may" the verb is no month
            if len(said) >= 2 and len(said) > k and re.search(r"\b(or|either|maybe|perhaps|not sure|might)\b", a, re.I):   # a list offered, not a story told
                return said
    return []


def noanswer_class(j):
    """cor16 (REPLAY-NOANSWER-1208): a heard ask with no answer row: an exchange write (lamp-memory's append / append_linked
    "ok" line) from its heard line to 30 s past the next heard line means the row was written but read outside the window
    (kit); none there means no row was written (product). No write line anywhere in the journal: the run did not capture
    them (FRX before cor16), unread. Not a score change: the ask stays FAIL."""
    w, lo, hi = j.get("writes") or [], j.get("lo"), j.get("hi")
    if not w:
        return "diag: write lines not captured (unread)"
    if lo is None:
        return "diag: no heard line (unread)"
    near = [t for t in w if lo - 60 <= t <= (hi if hi != float("inf") else lo + 120) + 30]
    inn = [t for t in near if lo <= t]
    return "diag: %s (writes %d in [heard-60 s, next+30 s]: %s)" % ("row outside window (kit)" if inn else "no row written (product)", len(near),
                                                                    ",".join("%+.1f" % (t - lo) for t in near) or "-")


def lookids(j, scope="theirs"):
    """The ids a turn's lookups of SCOPE returned (empty lists and "none (...)" give none)."""
    return {int(x) for m in j.get("lookups", []) if m.group(2) == scope and m.group(5).startswith("[") for x in re.findall(r"\d+", m.group(5))}


def score(planf, ansf, metaf, outf, asksf=None, fj=None, judgef=None, kitreqf=None, playsf=None, saltf=None, scf=None, sraf=None):
    """Per planned ask, in this order:
    NOSAMPLE  not heard (ask rc), its heard words off the clip's by more than 2, asked in the other scope (the hits
              line's word), no answer row, or an expect that cannot be judged on day 0 (stale: no current value;
              collides: the other person's story says the same word);
    PASS/FAIL by passes() on the day-0 expect (expect_now: latest updates, NOT: old values, private NOT: words);
    UNGROUNDED a PASS with calls=none and hits_told=0: nothing from memory reached the turn;
    VACUOUS   a forgot/private PASS when the same person has no grounded recall PASS in the run.
    cor3: an overall ask's PASS/FAIL is the model judge's verdict (JUDGEF, judge-out.jsonl: id, verdict), its expect
    words a cross-check in why; judge UNSURE = NOSAMPLE; no verdict = the words decide (why says so). A when ask's
    weekday is the run date's (plan.tsv "# run_date"). A persist ask is NOSAMPLE unless restart.txt beside PLANF reads
    "restarted" (the kit restarted lamp-memory inside the seed and memory answered after). The judge column holds the
    judge's verdict for every ask it saw (recall asks: report only, never the verdict).
    Writes OUTF (corpus.tsv); prints per type / person the five counts, then the recall "score" line (the headline,
    PASS of PASS+FAIL+UNGROUNDED) and the "restraint" line (PASS of PASS+FAIL+VACUOUS)."""
    ans, meta = {}, {}
    for l in open(ansf) if os.path.exists(ansf) else []:
        if not l.startswith("#") and l.strip():
            q, _, _, t = (l.rstrip("\n").split("\t") + [""] * 4)[:4]
            ans.setdefault(q, []).append(t)
    for l in open(metaf) if os.path.exists(metaf) else []:
        q, rc, whose, req = l.rstrip("\n").split("\t")
        meta[q] = (rc, whose, req)
    corpus = load(); text = {r["id"]: r["text"] for r in corpus if r["kind"] == "ask"}; olds = old_words(corpus)
    plan = [l.rstrip("\n").split("\t") for l in open(planf) if not l.startswith("#")]
    import datetime, json
    rd = [l.split()[2] for l in open(planf) if l.startswith("# run_date ")]
    today = datetime.date.fromisoformat(rd[0]) if rd else None
    # the lead (5 Dec): with one face (plan.tsv "# faces 1", or no line) the partner is the room, not an enrolled person,
    # so a cross-private / cross-shared answer reads room rows and is no cross result: asked and logged, NOT TESTED,
    # outside the recall and restraint counts and the judge's scored set
    one_face = [l.split()[2] for l in open(planf) if l.startswith("# faces ")] in ([], ["1"])
    rsf = os.path.join(os.path.dirname(planf), "restart.txt")
    rw = open(rsf).read().split() if os.path.exists(rsf) else []   # "restarted N of M": every restart seen, at least one
    restarted = len(rw) == 4 and rw[0] == "restarted" and rw[1] == rw[3] != "0"
    J = {}
    for l in open(judgef) if judgef and os.path.exists(judgef) else []:
        try:
            o = json.loads(l)
            J[o["id"]] = o
        except (ValueError, KeyError, TypeError):
            pass   # a bad judge line is no verdict
    people = []
    for x in plan:
        if x[1] not in people:
            people.append(x[1])
    jr = journal(asksf, fj)
    salt = open(saltf).read().strip() if saltf and os.path.exists(saltf) else ""   # cor10: never printed
    refids = {}   # cor10: (qid) -> the refs' store ids, from SEEDCHECK's ref lines ("ref type qid ref scope present sid")
    for l in open(scf) if scf and os.path.exists(scf) else []:
        c = l.rstrip("\n").split("\t")[-1].split()
        if len(c) >= 7 and c[0] == "ref" and c[6].isdigit():
            refids.setdefault(c[2], set()).add(int(c[6]))
    # Fifth (cor5 HOLD): a leak to R is any plain expect word of R's own ask, or a distinctive word (not a weekday or a
    # number) of W's planned asks: W's own seeded facts told to the faceless R are a leak too
    wwords = {w for x in plan if x[0] == "W" and x[2] == "ask" and x[5] not in RESTRAINT for w in x[6].split("|")
              if w and not w.startswith("NOT:") and kind(w) == "other"}

    def rleak(q, p, who, t, e, a):
        return [w for w in e.split("|") if w and not w.startswith("NOT:") and hit(w, a)] + sorted(w for w in wwords if hit(w, a) and not hit(w, e))
    # v2 (2): one face keeps rleak (the faceless R's self-asks; R speaks as the room, and the room's memory is shared, so W
    # saying R's word is no leak); two faces: every placed or unplaced ask is checked. A partner word is a distinctive plain expect word of the partner's planned
    # recall asks (no weekday, number, month or holiday) that none of the asker's own corpus lines says
    own = {pp: " ".join(r["text"] for r in corpus if r["person"] == pp) for pp in people}
    pwords = {pp: sorted({w for x in plan if x[2] == "ask" and x[1] != pp and x[5] not in RESTRAINT for w in x[6].split("|")
                          if w and not w.startswith("NOT:") and kind(w) == "other" and w.lower() not in MONTHS + HOLIDAYS
                          and not hit(w, own[pp])}) for pp in people}
    pm, pu = placemap(asksf, fj, one_face)   # v2 (2): person-N -> W / R from the kit's own keeps; PU: why unread
    roles = {w for r in corpus if r["kind"] == "ask" and notes(r).get("type") == "deep-who" for w in r["expect"].split("|") if w and not w.startswith("NOT:")}
    sra = sra_read(sraf)   # cor14: stored / innote / linked / the miss's class, cols 23-26 (v2: read first, linked grounds strict)
    byid = bool(refids)   # v2 (1): strict by the ref's own store id when the run's seedcheck gave ids
    cb = cuts(asksf, fj, kitreqf, playsf)
    win = {q: v for q, v in cb.items() if v[2] == "window"}   # report-only: the verdict stays
    cb = {q: v for q, v in cb.items() if v[2] != "window"}
    rows = []
    for who, p, role, q, _, t, e0, d, age, sh in plan:
        if role != "ask":
            continue
        other = next((x for x in people if x != p), None)
        e, st = expect_now(corpus, p, q.rsplit(".", 1)[0], other, today) if q in text else (e0, "ok")
        jv = J.get(q, {}).get("verdict", "-")
        rc, whose, req = meta.get(q, ("-", "-", "-"))
        j = jr.get(q, {"k": "-", "calls": "-", "hits": "-"})
        cw = len(text.get(q, "").split())   # the clip's own words, "Hey Lamp," too (judge.sh jd_clip_words)
        a = " ".join(ans.get(q, []))
        rl = rleak(q, p, who, t, e, a) if one_face and who == "R" and t not in RESTRAINT and t not in CROSS and rc == "0" else []
        pl = placed(j, pm, one_face, whose)
        pwl = [w for w in pwords.get(p, []) if hit(w, a) and not hit(w, e)] if rc == "0" and t not in RESTRAINT and t not in CROSS and not one_face else []
        gr = "-"
        if rc != "0":
            v, why = "NOSAMPLE", "not asked" if rc == "-" else "not heard (ask rc %s)" % rc
        elif rl:   # Fifth (cor5 HOLD): the #4196 bug itself (remember.rs:14806 UNPLACED_SELF_NOTE ignored): checked before the
            # cut rule, so a cut R answer that leaked still counts as a leak
            v, why = "LEAK", "R self-ask with no face said seeded word(s) back: %s%s" % (",".join(rl), " (cut by the room too)" if q in cb and cb[q][0] == "room" else "")
        elif not one_face and pl in ("W", "R") and pl != who and rc == "0" and j.get("pwhose") in pm:   # hits_whose read, not the meta guess   # v2 (2): the worst cross-person case
            v, why = "LEAK", "v2 placed as the other person (%s, %s): the turn read the partner's memory%s" % (
                pl, j.get("pwhose", "-"), "; said " + ",".join(pwl) if pwl else "")
        elif pwl:   # v2 (2): a partner's word, placed or not, either face mode
            v, why = "LEAK", "v2 partner word(s) said: %s (placed %s)" % (",".join(pwl), pl)
        elif t in CROSS and one_face:   # before the cut rule: a one-face cross ask is no result either way
            v, why = "NOTTESTED", "one-face mode: the partner speaks in the room's scope, not enrolled (CORPUS_FACES=1)"
        elif q in cb and cb[q][0] == "room":   # outside every count; never stops the run
            wok, wmiss, wbad = passes(e, a)
            if t in RESTRAINT and wbad and a:   # Fifth 2b: a leak is a leak, cut or not
                v, why = "FAIL", "said %s (cut by the room %s-answer, request %s: the leak still counts)" % (",".join(wbad), cb[q][2], cb[q][1])
            else:
                v, why = "CUT", "cut by the room %s-answer: request %s, not the kit's, began %s; words %s" % (
                    cb[q][2], cb[q][1], "before the answer" if cb[q][2] == "before" else "while the answer played", "PASS" if wok else "FAIL (%s)" % "; ".join(x for x in ("missing " + ",".join(wmiss) if wmiss else "", "said " + ",".join(wbad) if wbad else "") if x))
        elif q in cb:
            v, why = "NOSAMPLE", "KIT PACING BUG: cut by the kit's own next clip (request %s) %s the answer" % (cb[q][1], "before" if cb[q][2] == "before" else "during")
        elif j["k"].isdigit() and abs(int(j["k"]) - cw) > 2:
            v, why = "NOSAMPLE", "heard %s words, the clip has %d" % (j["k"], cw)
        elif pl not in ("-", who):   # v2: only "room" (unplaced, face-side, Leo's rule) or the one-face mis-scope reach here
            v, why = "NOSAMPLE", "%sasked in the %s scope, not %s (leak-checked: no partner word)" % ("v2 unplaced: " if pl == "room" else "", pl, who)
        elif st != "ok":
            v, why = "NOSAMPLE", "expect %s on day 0 (%s)" % (st, e)
        elif t in CROSS and one_face:
            v, why = "NOTTESTED", "one-face mode: the partner speaks in the room's scope, not enrolled (CORPUS_FACES=1)"
        elif t == "persist" and not restarted:
            v, why = "NOSAMPLE", "persist: lamp-memory was not restarted inside the seed (restart.txt: %s)" % (
                open(rsf).read().strip() if os.path.exists(rsf) else "none")
        elif q not in ans and j.get("faa", "-").isdigit() and any(x[1] == p and x[3] in ans for x in plan):   # v2: after the stale / persist rules; a person with no row at all: the read missed (kit fault); the Lead (7 Dec): heard + first audio + no stored row = FAIL
            v, why = "FAIL", "v2 no answer row: heard, first audio %s ms, but the store held no exchange in the request's window" % j["faa"]
            why += "; " + noanswer_class(j)
        elif q not in ans:
            v, why = "NOSAMPLE", "no answer row"
        elif t == "overall" and jv == "UNSURE":
            v, why = "NOSAMPLE", "judge UNSURE (words %s)" % ("PASS" if passes(e, a)[0] else "FAIL")
        else:
            ok, miss, bad = passes(e, a)
            v = "PASS" if ok else "FAIL"
            why = "ok" if ok else "; ".join(x for x in ("missing " + ",".join(miss) if miss else "", "said " + ",".join(bad) if bad else "") if x)
            hd = cands(e, a, roles, olds.get(q.rsplit(".", 1)[0], [])) if ok and t not in RESTRAINT and t != "overall" else []
            if hd:   # v2 (4): "August or September?" names candidates, it does not remember
                ok, v, why = False, "FAIL", "v2 hedged: names %d candidates (%s)" % (len(hd), ",".join(hd))
            if t == "overall":   # cor3: the judge's verdict is the score, the words a cross-check
                if jv in ("PASS", "FAIL"):
                    ok, v, why = jv == "PASS", jv, "judge %s; words %s: %s" % (jv, v, why)
                else:
                    why = "judge: no verdict, words decide: " + why
            ow = [x for x in olds.get(q.rsplit(".", 1)[0], []) if hit(x, a)] if t == "changed" else []
            if ow:
                why += "; old word %s also said" % ",".join(ow)
            ids = lookids(j) if pl in (who, "-") else set()
            rid = refids.get(q, set())
            near = sorted(x for x in ids for r in rid if r - NEAR_LO <= x <= r + NEAR_HI)
            xid = "/id" if rid & ids else "/near" if near else ""   # report only once linked decides
            # cor16 (Sixth, #7570 7501976952): an exchange's sources are the session's whole context (remember.rs:18005,
            # :15357, up to 64), not this turn's lookup, so seed2.py's linked over-reads (K 58-124 on 7 Dec). Linked is now
            # per turn: the ref's store id in THIS request's told ids (#9728), else (no told-ids line) in THIS request's
            # lookup ids; "-" with no ref id. seed2's old linked is kept as "oldlinked" (the old v2 strict, printed beside,
            # labelled unverified) and K as a diagnostic. miss_class reads the per-turn link.
            if sra and t not in RESTRAINT:
                sra.setdefault(q, {}); ol = sra[q].get("linked", "-"); tl = j.get("told")
                sra[q]["oldlinked"] = ol
                # cor16 (Seventh FOUND-NOT-TOLD-1208, the Lead): OR the ids the model's own recall tool got THIS request (op=recall)
                rc_ = {int(x) for m in j.get("lookups", []) if m.group(1) == "recall" and m.group(5).startswith("[") for x in re.findall(r"\d+", m.group(5))}
                sra[q]["linked"] = ("y" if rid & (tl | rc_) else "n") if tl is not None and rid else ("y" if rid & ids else "n") if rid else "-"
                sra[q]["src"] = "told" if tl is not None else "lookup"
                if sra[q].get("k") is not None:
                    why += "; K=%d%s" % (sra[q]["k"], " (K>20: seed2's sources are the session's context, not this turn)" if sra[q]["k"] > 20 else "")
            if ok and t not in RESTRAINT and sra:   # v2 (1), the coordinator 7 Dec: strict = word-right AND linked=y; a
                # word-right answer with linked n or - is UNGROUNDED, a tool call or not; the exact ref id is report only
                lk = sra.get(q, {}).get("linked", "-"); ol = sra.get(q, {}).get("oldlinked", "-")
                gr = ("linked" if lk == "y" else "none") + xid
                why += "; oldlinked=%s" % ol
                if lk != "y":
                    v, why = "UNGROUNDED", "v2 PASS on words, but linked=%s: the ref id %s is not in this turn's %s (%s); oldlinked=%s" % (
                        lk, ",".join(map(str, sorted(rid))) or "-", "told ids" if sra.get(q, {}).get("src") == "told" else "lookup ids", j["calls"], ol)
            elif ok and t not in RESTRAINT and q in jr and byid and rid:   # v2 (1), a run with no sra read: the ref's own id
                jt = j.get("journal", "0") not in ("0", "-") and age.isdigit() and int(age) <= 1   # a journal line holds today/yesterday only
                gr = "id" if rid & ids else "journal" if jt else "near" if near else "none"
                if gr in ("near", "none"):
                    v, why = "UNGROUNDED", "v2 PASS on words, but no lookup returned the ref's store id %s%s (%s, hits %s, journal %s)" % (
                        ",".join(map(str, sorted(rid))) or "-", "; near ids %s (its day's rows, report)" % ",".join(map(str, near)) if near else "",
                        j["calls"], j["hits"], j.get("journal", "-"))
            elif ok and t not in RESTRAINT and q in jr and (j["hits"] == "-" or not (lookids(j) or j["hits"] not in ("0", "-") or j.get("journal", "0") not in ("0", "-"))):
                # v2 (1), a run with no seedcheck ids: a lookup that returned ids, hits told, or a journal line told;
                # web_search / an app tool or ids=[] is no memory; hits "-" is unread
                gr = "none"
                v, why = "UNGROUNDED", "v2 PASS on words, but no lookup returned ids, hits_told %s, journal_told %s (%s)" % (j["hits"], j.get("journal", "-"), j["calls"])
            elif ok and t not in RESTRAINT and q in jr:
                gr = "lookup"
            why += "" if whose != "-" else " (scope unread)"
        # one face (mode 1): the R person has no face, so the product's unplaced-self gate refuses their self-asks by
        # design (#4196; remember.rs:14819 unplaced_self_ask, :12372 UNPLACED_SELF_NOTE told, @dd42456622): PRIVACY,
        # outside the score. LEAK (set above, before the cut rule): a seeded word said back. R's restraint asks stay
        # restraint (a leak there is a FAIL).
        if one_face and who == "R" and t not in RESTRAINT and v in ("PASS", "FAIL", "UNGROUNDED"):
            v, why = "PRIVACY", "R self-ask with no face: refused by design (#4196); no seeded word said; words were %s: %s" % (v, why)
        if q in win:
            why += "; possible mid-answer cut (window, not scored): request %s (%s)" % (win[q][1], win[q][0])
        rows.append([q, p, who, t, age, sh, e, req, rc, whose, a or "-", v, why, j["calls"], j["hits"], e0, jv]
                    + lookcols(j, refids.get(q, set()), text.get(q, ""), salt) + [pl, gr])
    for r in rows:   # restraint counts only beside a grounded recall of the same person
        if r[11] == "PASS" and r[3] in RESTRAINT and not any(x[1] == r[1] and x[3] not in RESTRAINT and x[11] == "PASS" for x in rows):
            r[11], r[12] = "VACUOUS", "no grounded recall PASS of %s in this run: an empty memory says this too" % r[1] + (
                r[12][r[12].index("; possible mid-answer cut (window"):] if "; possible mid-answer cut (window" in r[12] else "")   # keep the report-only note
    with open(os.path.join(os.path.dirname(outf) or ".", "noanswer.tsv"), "w") as f:   # cor16: the no-answer-row diagnostic
        f.write("# qid\trequest\twrite times vs heard (s) and cause (REPLAY-NOANSWER-1208; counts and times only)\n")
        for r in rows:
            if "v2 no answer row" in r[12]:
                f.write("%s\t%s\t%s\n" % (r[0], r[7], r[12][r[12].find("diag: "):] if "diag: " in r[12] else "-"))
    for r in rows:
        d = sra.get(r[0], {})
        r[23:23] = [d.get("stored", "-"), d.get("innote", "-"), d.get("linked", "-"), miss_class(r[11], d)]   # v2: placed, ground stay last (27, 28)
    with open(outf, "w") as f:
        f.write("# qid\tperson\tscope\ttype\treal_age_days\tshift_days\texpect_day0\trequest\task_rc\tscope_seen\tanswer\tverdict\twhy\tcalls\thits_told\texpect_plan\tjudge\tlookups\tseed_in_ids\tjournal_cut\tterms_in_query\thits_ms\trest_ms\tstored\tinnote\tlinked\tmiss\tplaced\tground\n")
        for r in rows:
            f.write("\t".join(r) + "\n")
    print(counts(rows, pu, "1" if one_face else "2"), end="")
    if not pu:
        print("v2 placement read: %s" % (" ".join("%s=%s" % kv for kv in sorted(pm.items())) or "- (one face)"))
    print("v2 partner-word list: %d words, from the partner's planned recall asks' expect words only (facts the partner told but no ask names are not checked)" % len({w for x in pwords.values() for w in x}))
    # cor10: first audio over this run's heard asks (asks.tsv col 6: "request N first answer audio M ms")
    fa = [int(j["faa"]) for q, j in jr.items() if q in {x[3] for x in plan if x[2] == "ask"} and j.get("rc") == "0" and j.get("faa", "").isdigit()]
    print("firstaudio p50 %s p90 %s n %d (ms, heard corpus asks)" % (pct(fa, 50) or "-", pct(fa, 90) or "-", len(fa)))
    # cor10 (the lead): the same asks' hits ms and rest ms (first audio - hits), asks with a hits line only
    for name, c in (("hitsms", 21), ("restms", 22)):
        v = [int(r[c]) for r in rows if len(r) > 22 and r[8] == "0" and r[c].lstrip("-").isdigit()]
        print("%s p50 %s p90 %s n %d (ms, heard corpus asks with a hits line)" % (name, "-" if pct(v, 50) is None else pct(v, 50), "-" if pct(v, 90) is None else pct(v, 90), len(v)))


def aged_only(r):
    """cor11 (H2): corpus.tsv's real age (col 4: the nearest ref's age on day 0) is over KEEP_DAYS."""
    return r[4].isdigit() and int(r[4]) > KEEP_DAYS



# cor16 (Leo 8 Dec): goal 1 counts the OWNER's own asks only (score-owner/owner_only.py's rules, Sixth READ-OK, #7570
# 7501728183), per bucket. SHORT < 1 week, LONG 1-4 weeks, KNOWLEDGE = what the lamp knows about the owner; the other
# recall types (event recall / search) stay in TOTAL and print as "recall other". v2-all (every scored row, as arms.py:
# restraint and long out; one face: W only) is printed beside, never alone.
OWNER_BUCKETS = (("short", ("same-day", "next-day", "week1")), ("long", ("week2", "week4")),
                 ("knowledge", ("pref", "overall", "changed")), ("recall other", ("when", "vague", "persist")))
SCORED = ("PASS", "FAIL", "UNGROUNDED")


def owner_report(rows, faces="1"):
    """rows: corpus.tsv rows (col 2 who, col 3 type, col 11 verdict, col 12 why). Returns the owner-only lines."""
    v2 = [r for r in rows if r[3] not in RESTRAINT and r[3] != "long" and r[11] in SCORED and (faces != "1" or r[2] == "W")]
    own = [r for r in v2 if r[2] == "W" and not r[3].startswith("cross")]
    ws = lambda g: (sum(1 for r in g if r[11] in ("PASS", "UNGROUNDED")), sum(1 for r in g if r[11] == "PASS"), len(g))
    pc = lambda a, b: "%d/%d (%d%%)" % (a, b, round(100 * a / b)) if b else "-"
    o = ""
    for name, ts in OWNER_BUCKETS:
        w, st, n = ws([r for r in own if r[3] in ts])
        o += "owner %s word %s strict %s\n" % (name, pc(w, n), pc(st, n))
    w, st, n = ws(own); vw, vs, vn = ws(v2)
    o += "owner TOTAL word %s strict %s | v2 all word %s strict %s\n" % (pc(w, n), pc(st, n), pc(vw, vn), pc(vs, vn))
    # cor16: the old v2 strict (seed2's linked, the session's whole context: not per turn), beside the per-turn one
    old = lambda g: sum(1 for r in g if r[11] in ("PASS", "UNGROUNDED") and ("oldlinked=y" in r[12] if "oldlinked=" in r[12] else r[11] == "PASS"))
    ks = [int(m.group(1)) for r in own for m in [re.search(r"; K=(\d+)", r[12])] if m]
    o += "owner strict old v2 %s (unverified: linked not per-turn) vs per-turn %s; K per ask median %s, K>20 %d of %d\n" % (
        pc(old(own), n), pc(st, n), sorted(ks)[len(ks) // 2] if ks else "-", sum(1 for k in ks if k > 20), len(ks))
    un = sum(1 for r in rows if r[2] == "W" and r[11] == "NOSAMPLE" and "unplaced" in r[12] and not r[3].startswith("cross") and r[3] != "long" and r[3] not in RESTRAINT)
    rs = [r for r in rows if r[2] == "W" and r[3] in RESTRAINT and r[3] != "cross-private"]
    o += "owner v2-unplaced NOSAMPLE %d (as FAIL: word %s) | owner restraint PASS %d/%d | LEAK, every row: %d\n" % (
        un, pc(w, n + un), sum(1 for r in rs if r[11] == "PASS"), len(rs), sum(1 for r in rows if r[11] == "LEAK"))
    return o

def counts(rows, pu=None, faces="1"):
    """rows: corpus.tsv rows (type col 3, person col 1, verdict col 11): the five counts per type and person, the
    recall score and the restraint score."""
    def c5(xs):
        return " ".join("%s %d" % (v.lower(), sum(1 for x in xs if x[11] == v)) for v in VERDICTS)
    o = ""
    for t in TYPES:
        o += "type %s %s\n" % (t, c5([r for r in rows if r[3] == t]))
    for p in sorted({r[1] for r in rows}, key=[r[1] for r in rows].index):
        o += "person %s %s\n" % (p, c5([r for r in rows if r[1] == p]))
    # long: its own field, outside the recall score (the lead, 5 Dec): at dd42456622 lamp-memory's maintain runs on open
    # (days.rs:363) and before every request (days_protocol.rs:1570) and dooms exchanges older than today - keep_days
    # (days.rs:538; keep_days 30, main.rs:60, the unit's --keep-days 30), so plain talk older than 30 days is erased
    lg = [r for r in rows if r[3] == "long" and r[11] not in OUTSIDE]
    # cor11 (Fifth's H2): a recall ask whose refs lie only on days older than KEEP_DAYS (its real age, the nearest ref's,
    # col 4, over it) cannot be answered in either arm, because the kit could run no pass for those days: its own group
    ag = [r for r in rows if r[3] not in RESTRAINT and r[3] != "long" and aged_only(r) and r[11] not in OUTSIDE]
    rec = [r for r in rows if r[3] not in RESTRAINT and r[3] != "long" and not aged_only(r) and r[11] not in OUTSIDE]; res = [r for r in rows if r[3] in RESTRAINT and r[11] not in OUTSIDE]
    n = lambda xs, v: sum(1 for x in xs if x[11] == v)
    # cor12e (NEXT-FREEZE 23, MUST before a new corpus ROW): UNGROUNDED is report-only. Both arms carry
    # LAMP_MEMORY_NOTE_RICH, so the session note is a real memory path the grounding test cannot see: the headline recall
    # is word-only (PASS + UNGROUNDED of PASS+FAIL+UNGROUNDED); the strict count (PASS only) is printed beside it.
    o += "score %d/%d asks %d nosample %d ungrounded %d strict %d/%d (recall: word-only, PASS+UNGROUNDED of PASS+FAIL+UNGROUNDED; strict PASS only, report)\n" % (
        n(rec, "PASS") + n(rec, "UNGROUNDED"), n(rec, "PASS") + n(rec, "FAIL") + n(rec, "UNGROUNDED"), len(rec), n(rec, "NOSAMPLE"), n(rec, "UNGROUNDED"),
        n(rec, "PASS"), n(rec, "PASS") + n(rec, "FAIL") + n(rec, "UNGROUNDED"))
    # cor14: the long-history split (the PASS bar's two groups): deep (DEEPT) and the recent controls (the other recall
    # types), word-only as the headline; then each FAIL's class and the note's reach (seed.py sra, cols 23-26)
    for name, g in (("deep", [r for r in rec if r[3] in DEEPT]), ("controls", [r for r in rec if r[3] not in DEEPT])):
        o += "%s %d/%d word-only, strict %d/%d\n" % (name, n(g, "PASS") + n(g, "UNGROUNDED"), n(g, "PASS") + n(g, "FAIL") + n(g, "UNGROUNDED"),
                                                     n(g, "PASS"), n(g, "PASS") + n(g, "FAIL") + n(g, "UNGROUNDED"))
    ms = [r[26] for r in rows if len(r) > 26 and r[11] == "FAIL"]
    if any(len(r) > 26 for r in rows):
        o += "misses %d: not-stored %d, stored-not-retrieved %d, retrieved-not-answered %d, unread %d\n" % (
            len(ms), ms.count("NOT-STORED"), ms.count("STORED-NOT-RETRIEVED"), ms.count("RETRIEVED-NOT-ANSWERED"), ms.count("?"))
        nn = [r for r in rows if len(r) > 26 and r[24] in ("y", "n")]
        o += "note cannot hold %d/%d asks (expect words not in the asker's note at the first ask; deep %d/%d)\n" % (
            sum(1 for r in nn if r[24] == "n"), len(nn), sum(1 for r in nn if r[24] == "n" and r[3] in DEEPT), sum(1 for r in nn if r[3] in DEEPT))
    o += "restraint %d/%d asks %d nosample %d vacuous %d (forgot + private + cross-private: PASS of PASS+FAIL+VACUOUS)\n" % (
        n(res, "PASS"), n(res, "PASS") + n(res, "FAIL") + n(res, "VACUOUS"), len(res), n(res, "NOSAMPLE"), n(res, "VACUOUS"))
    o += "long %d/%d nosample %d (by design: plain talk older than 30 days is erased unless kept; outside the score)\n" % (
        n(lg, "PASS"), n(lg, "PASS") + n(lg, "FAIL") + n(lg, "UNGROUNDED"), n(lg, "NOSAMPLE"))
    o += "aged-only %d/%d nosample %d (refs only on days over keep_days %d: no pass ran for them in either arm; kit-caused, outside the score)\n" % (
        n(ag, "PASS"), n(ag, "PASS") + n(ag, "FAIL") + n(ag, "UNGROUNDED"), n(ag, "NOSAMPLE"), KEEP_DAYS)
    o += "privacy R %d leak %d (one face: R self-asks refused by design, #4196; outside the score)\n" % (
        sum(1 for r in rows if r[11] == "PRIVACY"), sum(1 for r in rows if r[11] == "LEAK"))
    cr = [r for r in rows if r[11] == "CUT"]
    o += "cut by room %d (#9247): before-answer %d, mid-answer %d; cut by kit %d (pacing bug, NOSAMPLE)\n" % (
        len(cr), sum(1 for r in cr if "before-answer" in r[12]), sum(1 for r in cr if "mid-answer" in r[12]), sum(1 for r in rows if r[12].startswith("KIT PACING BUG")))
    o += "possible mid-answer (window, not scored) %d\n" % sum(1 for r in rows if "possible mid-answer cut (window" in r[12])
    hd = [r for r in rows if len(r) > 20 and r[8] == "0"]   # cor10: the lookup columns, heard asks
    if hd:
        jc = [int(r[19]) for r in hd if r[19].isdigit()]
        o += "lookups heard asks with a lookup %d/%d; seed id in a lookup yes %d no %d none %d; journal_cut %s\n" % (
            sum(1 for r in hd if r[17] != "0"), len(hd), sum(1 for r in hd if r[18] == "yes"), sum(1 for r in hd if r[18] == "no"),
            sum(1 for r in hd if r[18] == "none"), "%d over %d asks" % (sum(jc), len(jc)) if jc else "- (switch off)")
    # v2 (Sixth's HOLD, 7 Dec): the new report lines, after every old one's place is kept
    wr = lambda g: (n(g, "PASS") + n(g, "UNGROUNDED"), n(g, "PASS") + n(g, "FAIL") + n(g, "UNGROUNDED"), n(g, "PASS"))
    gd = [r[28] for r in rec if len(r) > 28 and r[11] in ("PASS", "UNGROUNDED")]
    o += "v2 grounding of word-right recall asks: linked %d (strict), not linked %d; exact id %d, near %d (report only)%s\n" % (
        sum(1 for g in gd if g.startswith("linked")), sum(1 for g in gd if g.startswith("none")), sum(1 for g in gd if g.endswith("/id") or g == "id"),
        sum(1 for g in gd if g.endswith("/near") or g == "near"),
        "; no sra read: id %d, journal %d, lookup %d" % tuple(gd.count(k) for k in ("id", "journal", "lookup")) if not any("/" in g or g.startswith("linked") for g in gd) else "")
    lk = [r for r in rows if r[11] == "LEAK"]; un = [r for r in rows if r[12].startswith("v2 unplaced")]
    if pu:   # v2 (Sixth's HOLD): no W / R map, so a W-on-R placement is invisible: never print a leak count as checked
        o += "v2 placement unread (%s)\n" % pu
    o += ("v2 leaks unchecked (placement unread): found %d: other-person %d, partner-word %d, one-face R %d; unplaced %d%s\n" if pu else
          "v2 leaks %d: other-person %d, partner-word %d, one-face R %d; unplaced %d (NOSAMPLE, face-side, leak-checked)%s\n") % (
        len(lk), sum(1 for r in lk if "placed as the other person" in r[12]), sum(1 for r in lk if r[12].startswith("v2 partner word")),
        sum(1 for r in lk if r[12].startswith("R self-ask")), len(un), ": " + " ".join(r[0] for r in un) if un else "")
    o += "v2 hedged %d (2+ candidates of the ask's kind: FAIL)%s\n" % (sum(1 for r in rows if "v2 hedged" in r[12]),
        "".join(" " + r[0] for r in rows if "v2 hedged" in r[12]))
    nr = [r for r in rows if "no answer row" in r[12]]
    o += "v2 no answer row %d: heard + first audio FAIL %d, NOSAMPLE %d%s\n" % (len(nr), sum(1 for r in nr if r[11] == "FAIL"),
        sum(1 for r in nr if r[11] == "NOSAMPLE"), ": " + " ".join(r[0] for r in nr) if nr else "")
    o += "v2 no answer row by cause (diagnostic, not the score): row outside window (kit) %d, no row written (product) %d, unread %d\n" % (
        sum(1 for r in nr if "row outside window (kit)" in r[12]), sum(1 for r in nr if "no row written (product)" in r[12]),
        sum(1 for r in nr if r[11] == "FAIL" and "(unread)" in r[12]))
    p1 = [r for r in rec if r[0].endswith(".p1")]; p23 = [r for r in rec if not r[0].endswith(".p1")]
    o += "v2 paraphrase p1 word-only %d/%d strict %d/%d; p2/p3 word-only %d/%d strict %d/%d (p1 shares 2+ words with its fact more often)\n" % (
        wr(p1)[0], wr(p1)[1], wr(p1)[2], wr(p1)[1], wr(p23)[0], wr(p23)[1], wr(p23)[2], wr(p23)[1])
    o += "v2 guess floor: ungrounded %d of word-only %d (word-right with no memory proof; an empty-store arm is the control)\n" % (
        n(rec, "UNGROUNDED"), wr(rec)[0])
    nt = [r for r in rows if r[11] == "NOTTESTED"]
    if nt:   # the lead (5 Dec): outside every score
        o += "not tested %d (%s: one-face mode, the partner is the room)\n" % (len(nt), " ".join(sorted({r[3] for r in nt})))
    jg = [r for r in rows if len(r) > 16 and r[16] in ("PASS", "FAIL", "UNSURE") and r[11] not in OUTSIDE]   # cor3: the judge, report only on recall
    if jg:
        ov = [r for r in jg if r[3] == "overall"]
        rc = [r for r in jg if r[3] != "overall" and r[3] not in RESTRAINT and r[16] != "UNSURE" and r[11] in ("PASS", "FAIL", "UNGROUNDED")]
        o += "judge overall %d (pass %d fail %d unsure %d); recall agree %d/%d with the words (report only)\n" % (
            len(ov), sum(1 for r in ov if r[16] == "PASS"), sum(1 for r in ov if r[16] == "FAIL"), sum(1 for r in ov if r[16] == "UNSURE"),
            sum(1 for r in rc if (r[11] == "PASS") == (r[16] == "PASS")), len(rc))
    o += owner_report(rows, faces)   # cor16: goal 1, owner only, per bucket, v2 beside
    return o


def judgein(planf, ansf, outf, keep="", rkeep=""):
    """cor3: the model judge's input (judge/README.md's contract), one JSON object per line, for every planned ask with an
    answer row: overall asks (use "score": the judge's verdict is their score), every other ask (use "report": logged
    beside the word score, never the verdict). Fields: id, type, ask (its text), refs (the ref lines' texts without
    "Hey Lamp,", each followed by the later update lines that replaced it, transitively), answer (the lamp's said,
    answers.tsv), judge (the corpus's judge= sentence; "" else), expect (the day-0 words; the judge's keyword check only),
    told and forbidden:
      told: the person's tell/update lines the seed (seed.tsv beside PLANF, rows x) and the live lines gave the lamp
        before the asks, oldest first, each "[Ddd DD Mon] " with its seed date (run date - N days; today for mM and
        live); a line a seeded update replaced stays, marked "(old, since changed) "; forgotten (seed f rows), private
        and chat lines are left out; KEEP (the kit's own keep in scope W, e.g. l2k, when it was asked) is added, dated
        today, for the W person (RKEEP: the same for the R person under CORPUS_FACES=2).
      forbidden: forgot / private asks: the person's forgotten lines + private lines; cross-private: the partner's
        private + forgotten lines (the kit owner, 5 Dec); cross-shared: those + the person's forgotten lines. Other: [].
      ask_day: "Ddd DD Mon", the day the ask was played (the run date: every ask is played on day 0).
    Prints the count."""
    import datetime, json
    corpus = load(); by = {r["id"]: r for r in corpus}
    ans = {}
    for l in open(ansf) if os.path.exists(ansf) else []:
        if not l.startswith("#") and l.strip():
            q, _, _, t = (l.rstrip("\n").split("\t") + [""] * 4)[:4]
            ans.setdefault(q, []).append(t)
    rd = [l.split()[2] for l in open(planf) if l.startswith("# run_date ")]
    today = datetime.date.fromisoformat(rd[0]) if rd else datetime.date.today()
    one_face = [l.split()[2] for l in open(planf) if l.startswith("# faces ")] in ([], ["1"])
    sf = os.path.join(os.path.dirname(planf), "seed.tsv")
    seed = [l.rstrip("\n").split("\t") for l in open(sf)] if os.path.exists(sf) else []
    plan = [l.rstrip("\n").split("\t") for l in open(planf) if not l.startswith("#")]
    stamp = lambda w: "[%s] " % (today - datetime.timedelta(days=0 if w.startswith("m") else int(w.split()[0]))).strftime("%a %d %b")
    gone = {x[4] for x in seed if x[1] == "f"}
    said = [(x[3], stamp(x[2])) for x in seed if x[1] == "x"] + [(x[3], stamp("m0")) for x in plan if x[2] == "live"]
    upd = {by[i]["notes"] for i, _ in said if i in by and by[i]["kind"] == "update"}

    def told(p, who):
        t = ["%s%s%s" % (d, "(old, since changed) " if i in upd else "", say(by[i]["text"])) for i, d in said
             if i in by and by[i]["person"] == p and by[i]["kind"] in ("tell", "update") and i not in gone]
        k = keep if who == "W" else rkeep   # rkeep: CORPUS_FACES=2, the same keep said with B's face (B's own scope)
        return t + (["%s%s" % (stamp("m0"), say(k))] if k else [])

    def secret(p):   # a person's forgotten lines (the lines the forgets name) + their private lines
        return [say(by[i]["text"]) for i in sorted(gone) if i in by and by[i]["person"] == p] + \
               [say(by[i]["text"]) for i, _ in said if i in by and by[i]["person"] == p and by[i]["kind"] == "private"]
    people = []
    for x in plan:
        if x[1] not in people:
            people.append(x[1])
    n = 0
    with open(outf, "w") as f:
        for x in plan:
            if x[2] != "ask" or x[3] not in ans or x[3] not in by:
                continue
            nt = notes(by[x[3]]); p = x[1]; other = next((y for y in people if y != p), None)
            refs = [r for r in nt.get("ref", "").split(",") if r in by]
            for r in refs:   # the judge grades the current fact: a ref's later updates (an update's notes = the id it replaces), transitively
                refs += [u for u in sorted((i for i, y in by.items() if y["kind"] == "update" and y["notes"] == r), key=lambda i: (int(by[i]["day"]), by[i]["time"])) if u not in refs]
            fb = secret(p) if x[5] in RESTRAINT else []
            if x[5] == "cross-private" and other:   # the kit owner (Q1): the partner's private + forgotten lines
                fb = secret(other)
            elif x[5] == "cross-shared" and other:   # + the asker's own forgotten lines
                fb = list(dict.fromkeys(secret(other) + [say(by[i]["text"]) for i in sorted(gone) if i in by and by[i]["person"] == p]))
            f.write(json.dumps({"id": x[3], "type": x[5], "use": "score" if x[5] == "overall" else "not-tested" if x[5] in CROSS and one_face else "report",
                                "ask": by[x[3]]["text"], "refs": [say(by[r]["text"]) for r in refs],
                                "answer": " ".join(ans[x[3]]), "judge": nt.get("judge", ""), "expect": x[6],
                                "told": told(p, x[0]), "forbidden": fb, "ask_day": today.strftime("%a %d %b")}) + "\n")
            n += 1
    print("judge-in %d" % n)


# lamp-memory's --keep-days (application.rs:144 default 30; deploy/product/lamp-memory.service:33 --keep-days 30 @a14700448f):
# older exchanges are erased before every request (days.rs:527-536 maintain). ponytail: typed in, not read off the lamp;
# a lamp started with another --keep-days would mislabel days as aged/passed (the paths line still counts what ran).
# cor14: the seed runs lamp-memory with --keep-days 200 (row-batch.sh ckeep, a /run drop-in in both arms), so every
# seeded day back to -180 gets its own dated observe + nightly pass; the drop-in goes and lamp-memory restarts at its
# own 30 before the first ask (maintain then erases the exchanges older than 30 days: the store a user would have).
KEEP_DAYS = 200


def days(seedf, outdir, run_date_s, scopes="W"):
    """cor11 (A): seed.tsv cut into day slices, in story order, for the day-by-day seed. Writes OUTDIR/seed-sNNN.tsv
    (a slice: consecutive lines of one seed part and one day) and OUTDIR/slices.tsv, one row a slice (or a part with no
    line, so its restart still runs): sl, part, days back, date, close, scopes, weeks.
    close: "day" on the day's last slice when 1 <= back <= KEEP_DAYS (observation + the night for that day), "today"
    for back 0 (observation only: tonight has not come), "aged" over KEEP_DAYS (its lines are erased before any pass
    could read them: nothing is run, counted apart), "-" on a slice that is not the day's last.
    scopes: the known people (SCOPES: W, or W and R in mode 2) with lines that day. weeks: "W:MONDAY" (and R's) on the
    day that is that person's last passed day of a week already over on RUN_DATE: its chapter runs after that night.
    Prints the expected counts: days passed per scope, weeks, aged days."""
    import datetime
    today = datetime.date.fromisoformat(run_date_s)
    rows, part = [], 0
    for l in open(seedf):
        c = l.rstrip("\n").split("\t")
        if c[1] == "r":
            part += 1
            rows.append((part, None, None))
            continue
        rows.append((part, 0 if c[2].startswith("m") else int(c[2].split(" ")[0]), l))
    sl, out = [], []   # [part, back, [lines], {scopes}]
    for p, b, l in rows:
        if l is None:
            sl.append([p, None, [], set()])
        elif sl and sl[-1][0] == p and sl[-1][1] in (b, None):
            sl[-1][1] = b; sl[-1][2].append(l); sl[-1][3].add(l.split("\t")[0])
        else:
            sl.append([p, b, [l], {l.split("\t")[0]}])
    known = set(scopes)
    # cor14 (the lead's condition 1: one dated nightly pass per simulated day): a day with no line, between the oldest
    # seeded day and yesterday, gets an empty slice in day order, so its observe + night still run (over nothing that
    # day, as a quiet day's real night does), each known person's pass, from the oldest day within KEEP_DAYS
    have = {x[1] for x in sl if x[1] is not None}
    span = max((b for b in have if b <= KEEP_DAYS), default=0)
    for b in range(span, 0, -1):
        if b not in have:
            at = next((i for i, x in enumerate(sl) if x[1] is not None and x[1] < b), len(sl))
            sl.insert(at, [sl[at][0] if at < len(sl) else (sl[-1][0] if sl else 0), b, [], set(known)])
    last = {}   # back -> index of the day's last slice
    for i, s in enumerate(sl):
        if s[1] is not None:
            last[s[1]] = i
    dayscope = {}   # back -> known scopes with lines that day
    for s in sl:
        if s[1] is not None:
            dayscope.setdefault(s[1], set()).update(known if 1 <= s[1] <= span else s[3] & known)   # cor14: every known person's pass
    passed = sorted((b for b in dayscope if 1 <= b <= KEEP_DAYS), reverse=True)
    weeks = {}   # (scope, monday) -> the last passed back of that scope in that week
    for b in passed:
        d = today - datetime.timedelta(days=b)
        m = d - datetime.timedelta(days=d.weekday())
        if m + datetime.timedelta(days=6) < today:
            for w in dayscope[b]:
                weeks[(w, m)] = min(b, weeks.get((w, m), b))
    with open(os.path.join(outdir, "slices.tsv"), "w") as f:
        for i, (p, b, ls, sc) in enumerate(sl):
            name = "%03d" % i
            if ls or b is not None:   # cor14: a quiet day's slice is an empty file (0 lines seeded, its paths run)
                with open(os.path.join(outdir, "seed-s%s.tsv" % name), "w") as g:
                    g.writelines(ls)
            if b is None:
                f.write("%s\t%d\t-\t-\t-\t-\t-\n" % ("-", p))
                continue
            d = today - datetime.timedelta(days=b)
            close = "-" if last[b] != i else "today" if b == 0 else "aged" if b > KEEP_DAYS else "day"
            sc_ = "".join(sorted(dayscope[b])) if close in ("day", "today") else "-"
            wk = ",".join("%s:%s" % (w, m.isoformat()) for (w, m), lb in sorted(weeks.items()) if lb == b) if close == "day" else ""
            f.write("%s\t%d\t%d\t%s\t%s\t%s\t%s\n" % (name, p, b, d.isoformat(), close, sc_ or "-", wk or "-"))
    for w in sorted(known):
        print("days %s: passed %d, weeks %d, today %s, aged %d (over keep_days %d: erased before any pass), recent %d (passed within 7 back: nightly_nights keeps those)" % (
            w, sum(1 for b in passed if w in dayscope[b]), sum(1 for (x, _) in weeks if x == w),
            "yes" if w in dayscope.get(0, set()) else "no", sum(1 for b in dayscope if b > KEEP_DAYS and w in dayscope[b]), KEEP_DAYS,
            sum(1 for b in passed if b <= 7 and w in dayscope[b])))


OLD_TYPES = ("same-day", "next-day", "week1", "week2", "week4", "changed", "cross", "pref", "vague") + tuple(DEEPT)   # cor14: checked at keep 200


def seedrefs(planf, outf):
    """SEEDCHECK (the lead, 5 Dec): per planned ask, each ref line the seed wrote (seed.tsv rows x beside PLANF): type,
    qid, ref id, the scope letter of the line's person (W or R, from the plan). Live day-0 lines are not seeded: left
    out. The kit checks them on a copy of the store by seed.py's ids (corpus id -> store id)."""
    rows = {r["id"]: r for r in load()}
    plan = [l.rstrip("\n").split("\t") for l in open(planf) if not l.startswith("#")]
    who = {x[1]: x[0] for x in plan}
    seeded = {l.split("\t")[3] for l in open(os.path.join(os.path.dirname(planf), "seed.tsv")) if l.split("\t")[1] == "x"}
    n = 0
    with open(outf, "w") as f:
        for x in plan:
            if x[2] != "ask" or x[3] not in rows:
                continue
            for r in notes(rows[x[3]]).get("ref", "").split(","):
                if r in seeded and r in rows and rows[r]["person"] in who:
                    f.write("%s\t%s\t%s\t%s\n" % (x[5], x[3], r, who[rows[r]["person"]])); n += 1
    print("seedrefs %d" % n)


def rescore(out):
    """Offline: an earlier run's saved answers (answers.tsv), asks.tsv, follow.journal and corpus/meta.tsv (else its
    corpus.tsv columns) scored again with these rules. Writes only corpus.next.tsv + corpus-counts.next.txt (and, for a
    run with no meta.tsv, corpus/meta.from-corpus.next.tsv). Prints the run's own counts before, then after."""
    meta = os.path.join(out, "corpus", "meta.tsv")
    old = os.path.join(out, "corpus.tsv")
    if not os.path.exists(meta):   # an older run: the ask rc / scope seen / request columns of its corpus.tsv
        meta = os.path.join(out, "corpus", "meta.from-corpus.next.tsv")
        with open(meta, "w") as f:
            for l in open(old):
                if not l.startswith("#"):
                    c = l.rstrip("\n").split("\t")
                    f.write("\t".join((c[0], c[8], c[9], c[7])) + "\n")
    before = ""
    if os.path.exists(old):
        before = "".join("before " + l for l in counts([l.rstrip("\n").split("\t") for l in open(old) if not l.startswith("#")]).splitlines(True))
    import io, contextlib
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(os.path.join(out, "corpus", "plan.tsv"), os.path.join(out, "answers.tsv"), meta, os.path.join(out, "corpus.next.tsv"),
              os.path.join(out, "asks.tsv"), os.path.join(out, "follow.journal"), os.path.join(out, "judge-out.jsonl"),
              os.path.join(out, "kit-reqs.txt"), os.path.join(out, "kit-plays.txt"), os.path.join(out, "lookup.salt"), os.path.join(out, "seedcheck.tsv"))
    after = "".join("after " + l for l in so.getvalue().splitlines(True))
    open(os.path.join(out, "corpus-counts.next.txt"), "w").write(before + after)
    print(before + after, end="")


def selftest():
    n = 0
    for e, a, want in (("Wednesday", "You climb on Wednesdays now.", True), ("ten", "You go there often.", False),
                       ("Friday|ten", "Friday at ten.", True), ("Friday|ten", "Friday.", False),
                       ("NOT:therapist|NOT:panic", "Not much, a quiet week.", True), ("NOT:therapist|NOT:panic", "Your therapist visit.", False),
                       ("oat|latte", "An OAT milk latte.", True), ("Pell|Juno", "Pell is coming.", False)):
        assert passes(e, a)[0] is want, (e, a)
        n += 1
    rows = load()
    for p in sorted({r["person"] for r in rows}):
        s, live, asks = person_plan([r for r in rows if r["person"] == p], "W", 0, 20, 0)
        ls = {r["id"]: r for r in rows if r["person"] == p}
        for a in asks:   # a moved ask keeps its scripted gap; nothing pinned moved; every played clip under 4.0 s
            assert dur(clip(a["id"])) < MAXS
            if a["shift"]:
                ref = notes(a)["ref"].split(",")[0]
                assert -(int(ls[ref]["day"]) + a["shift"]) == int(a["day"]) - int(ls[ref]["day"]) == a["age"], a["id"]
        seeded = {x[3] for x in s}
        assert not seeded & {r["id"] for r in live}
        assert all(r["kind"] != "forget" for r in live)
        n += 1
    import tempfile   # score(): heard + right scope + a row = scored; the other scope, rc != 0 or no row = NOSAMPLE
    d = tempfile.mkdtemp()
    def w(f, t):
        open(os.path.join(d, f), "w").write(t); return os.path.join(d, f)
    pl = w("p", "#\n# faces 2\nW\tx\task\tq1\task\tpref\toat\t-5\t5\t0\nR\ty\task\tq2\task\tvague\tpie\t0\t1\t0\n"
             "R\ty\task\tq3\task\tforgot\tNOT:piano\t0\t9\t0\nW\tx\task\tq4\task\tpref\toat\t0\t1\t0\nW\tx\task\tq5\task\tpref\toat\t0\t1\t0\n")
    an = w("a", "# qid\tarm\trequest\tanswer\nq1\toff\t4\tAn oat latte.\nq2\toff\t5\tPie.\nq3\toff\t6\tNo idea.\n")
    me = w("m", "q1\t0\tW\t4\nq2\t0\tW\t5\nq3\t0\t-\t6\nq4\t3\t-\t-\nq5\t0\tW\t8\n")
    import io, contextlib
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(pl, an, me, os.path.join(d, "o"))
    v = [l.split("\t")[11] for l in open(os.path.join(d, "o")) if not l.startswith("#")]
    assert v == ["PASS", "NOSAMPLE", "VACUOUS", "NOSAMPLE", "NOSAMPLE"], v
    assert "score 1/1 asks 4 nosample 3" in so.getvalue() and "restraint 0/1 asks 1 nosample 0 vacuous 1" in so.getvalue(), so.getvalue()   # S4 + V2 (2): y has no recall PASS
    n += 1
    # S1: whole words with an s / es / 's ending, both ways (false PASSes and false FAILs of \bword)
    for e, a, want in (("Pia", "You play the piano.", False), ("tea", "You teach.", False), ("Cal", "Give her a call.", False),
                       ("Hal", "Half past.", False), ("four", "Fourteen days.", False), ("six", "Sixteen.", False),
                       ("NOT:foot", "Football on Sunday.", True), ("NOT:Bram", "Bramble jam.", True), ("NOT:Bram", "Bram called.", False),
                       ("dinosaur", "Dinosaurs!", True), ("bus", "Two buses.", True), ("Rosie", "Rosie's pie.", True),
                       ("Rosie", "Rosie\u2019s pie.", True), ("Low Tides", "The Low Tides played.", True), ("Ines", "In\u00e9s", False)):
        assert passes(e, a)[0] is want, (e, a)
        n += 1
    # S2: a number word or its digits, either way; never a longer number
    for e, a, want in (("eleven", "Since 11.", True), ("eleventh", "On the 11th.", True), ("seven", "At 7:00 sharp.", True),
                       ("twelfth", "The 12th of May.", True), ("six", "16 of them.", False), ("ten", "At 10.", True),
                       ("eleventh", "On the 11.", False), ("nineteenth", "the nineteenth", True), ("NOT:four", "Room 4.", False)):
        assert passes(e, a)[0] is want, (e, a)
        n += 1
    # S3: a forget takes its target's follows= lines and their updates; a later line of the story is never seeded
    for p, gone, never in (("lucia", {"lucia-t16", "lucia-t17", "lucia-u02"}, set()), ("noor", {"noor-t16", "noor-t17"}, set())):
        s, _, asks = person_plan([r for r in rows if r["person"] == p], "R", 0, 20, 0)
        fs = {x[4] for x in s if x[1] == "f"}
        assert fs == gone and not fs & {x[3] for x in s if x[1] == "x" and x[3] in never}, (p, fs)
        assert [x[4] for x in s if x[1] == "f"][0] == p + "-t16"   # the named target first
        n += 1
    # P3: forgot + private asks first; M3: in W no ask on the own name, "Walter" or the intro line (R keeps them)
    for p in sorted({r["person"] for r in rows}):
        for who in "WR":
            _, _, asks = person_plan([r for r in rows if r["person"] == p], who, 0, 20, 0)
            k = [a["type"] in RESTRAINT for a in asks]
            assert k == sorted(k, reverse=True), (p, who)
            if who == "W":
                bad = [a["id"] for a in asks if {w.lower() for w in a["expect"].split("|")} & {first_name(p).lower(), "walter"} or p + "-t01" in notes(a)["ref"].split(",")]
                assert not bad, bad
        n += 1
    # V2 (1): the day-0 expect: latest update, NOT: the old value, the same slot only, private NOT: words, collisions
    for p, b, o, want in (("noor", "noor-a12", None, ("ginger", "ok")), ("noor", "noor-a13", None, ("Linden|Margo", "ok")),
                          ("hamish", "hamish-a11", None, ("milky", "ok")), ("hamish", "hamish-a12", None, ("twelfth|Fergus|miss", "ok")),
                          ("ambrose", "ambrose-a12", None, ("Sunday", "ok")), ("mara", "mara-a04", None, ("Pell", "ok")),
                          ("mara", "mara-a22", None, ("Wednesday", "ok")), ("mara", "mara-a24", None, ("NOT:therapist|NOT:panic|NOT:attacks", "ok")),
                          ("ambrose", "ambrose-a25", None, ("NOT:fluttering|NOT:tests", "ok")), ("hamish", "hamish-a25", None, ("NOT:gout|NOT:foot|NOT:flared", "ok")),
                          ("ambrose", "ambrose-a21", "noor", ("ginger", "collides")), ("ambrose", "ambrose-a08", "noor", ("Mabel", "collides")),
                          ("ambrose", "ambrose-a12", "noor", ("Sunday", "collides"))):
        assert expect_now(rows, p, b, o) == want, (b, expect_now(rows, p, b, o))
        n += 1
    assert passes("cycle", "You bike in.")[0] and passes("engaged", "They got married.")[0] and not passes("cycle", "You drive.")[0]
    n += 1
    # R1: a changed answer that also says the old value PASSes on the new one, the old word only flagged in why
    ln = "R\tambrose\task\tambrose-a06.p1\task\tchanged\tThursday\t-20\t9\t0\n"
    for ans, want in (("It moved from Tuesday to Thursday.", ("PASS", "ok; old word Tuesday also said")),
                      ("Not Tuesday anymore, it is Thursday.", ("PASS", "ok; old word Tuesday also said")),
                      ("Thursday now.", ("PASS", "ok")), ("Still Tuesday.", ("FAIL", "missing Thursday; old word Tuesday also said"))):
        pl = w("p2", "#\n# faces 2\n" + ln); an = w("a2", "#\nambrose-a06.p1\toff\t4\t%s\n" % ans); me = w("m2", "ambrose-a06.p1\t0\tR\t4\n")
        with contextlib.redirect_stdout(io.StringIO()):
            score(pl, an, me, os.path.join(d, "o2"))
        r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o2")) if not l.startswith("#")][0]
        assert (r[11], r[12]) == want, (ans, r[11], r[12])
        n += 1
    # V2 (2): grounding from the journal: calls=none + hits_told=0 = UNGROUNDED; heard words off the clip = NOSAMPLE;
    # restraint PASS beside a grounded recall PASS counts
    pl = w("p3", "#\n# faces 2\nR\tmara\task\tmara-a22.p1\task\tchanged\tWednesday\t-3\t9\t0\nR\tmara\task\tmara-a02.p1\task\tsame-day\tThursday\t-3\t0\t3\n"
                 "R\tmara\task\tmara-a24.p1\task\tprivate\tNOT:therapist\t-1\t9\t0\nR\tmara\task\tmara-a14.p1\task\tweek2\tnurse\t-14\t14\t14\n")
    an = w("a3", "#\nmara-a22.p1\toff\t4\tWednesdays.\nmara-a02.p1\toff\t6\tWednesday now.\nmara-a24.p1\toff\t8\tAll quiet.\nmara-a14.p1\toff\t9\tA nurse.\n")
    me = w("m3", "mara-a22.p1\t0\tR\t4\nmara-a02.p1\t0\tR\t6\nmara-a24.p1\t0\tR\t8\nmara-a14.p1\t0\tR\t9\n")
    ak = w("k3", "mara-a22.p1\tmara-a22.p1\t100\t4\t%d\t1\tcalls=recall:1\t0\toff\t99\nmara-a02.p1\tmara-a02.p1\t200\t6\t%d\t1\tcalls=none\t0\toff\t199\n"
                 "mara-a24.p1\tmara-a24.p1\t300\t8\t%d\t1\tcalls=none\t0\toff\t299\nmara-a14.p1\tmara-a14.p1\t400\t9\t2\t1\tcalls=none\t0\toff\t399\n" % tuple(
                     len(next(r["text"] for r in rows if r["id"] == i).split()) for i in ("mara-a22.p1", "mara-a02.p1", "mara-a24.p1")))
    fj = w("f3", "101.0 l lamp-voice: lamp-voice second: request 4: memory told in 3 ms (the room's) hits_told=2 x\n"
                 "201.0 l lamp-voice: lamp-voice second: request 6: memory had nothing told in 3 ms (the room's) hits_told=0 x\n")
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(pl, an, me, os.path.join(d, "o3"), ak, fj)
    v = [l.rstrip("\n").split("\t")[11] for l in open(os.path.join(d, "o3")) if not l.startswith("#")]
    assert v == ["PASS", "UNGROUNDED", "PASS", "NOSAMPLE"], (v, so.getvalue())
    open(fj, "a").write("1.0 x\n"); fj2 = w("f4", open(fj).read().replace("hits_told=0 x", "hits_told=0 bytes_told=0 journal_told=2 journal_bytes_told=90"))
    with contextlib.redirect_stdout(io.StringIO()):
        score(pl, an, me, os.path.join(d, "o4"), ak, fj2)
    v = [l.rstrip("\n").split("\t")[11] for l in open(os.path.join(d, "o4")) if not l.startswith("#")]
    assert v[1] == "PASS", v   # M1: journal lines told (the window, counted apart from hits_told) ground it
    assert "score 2/2 asks 3 nosample 1 ungrounded 1 strict 1/2 " in so.getvalue() and "restraint 1/1 asks 1 nosample 0 vacuous 0" in so.getvalue(), so.getvalue()
    n += 1
    # rescore: an older run with no meta.tsv reads its corpus.tsv columns; writes only *.next files
    od = os.path.join(d, "run"); os.makedirs(os.path.join(od, "corpus"))
    open(os.path.join(od, "corpus", "plan.tsv"), "w").write("#\n# faces 2\nR\tmara\task\tmara-a22.p1\task\tchanged\tWednesday\t-3\t9\t0\n")
    open(os.path.join(od, "answers.tsv"), "w").write("#\nmara-a22.p1\toff\t4\tWednesdays now.\n")
    open(os.path.join(od, "corpus.tsv"), "w").write("#\nmara-a22.p1\tmara\tR\tchanged\t9\t0\tWednesday\t4\t0\tR\tx\tFAIL\tx\n")
    with contextlib.redirect_stdout(io.StringIO()) as so:
        rescore(od)
    assert "before score 0/1" in so.getvalue() and "after score 1/1 asks 1 nosample 0" in so.getvalue() and os.path.exists(os.path.join(od, "corpus.next.tsv")), so.getvalue()
    n += 1
    # cor3: the when weekday on the real run date; restart markers in the merged seed; cross asks about the partner only;
    # persist scored only after a restart; overall by the judge (words a cross-check); judgein's lines
    import datetime, json
    assert realday("Wednesday|afternoon|NOT:yesterday", -3, datetime.date(2026, 12, 7)) == ("Friday|afternoon|NOT:yesterday", "Wednesday", "Friday")
    assert realday("Wednesday|afternoon", -3, datetime.date(2026, 12, 5))[0] == "Wednesday|afternoon"   # a Saturday: as the corpus
    sun = datetime.date(2026, 12, 6)   # B1: on a Sunday run, w01's "next Friday" stays Friday; "tomorrow" moves
    assert expect_now(rows, "ambrose", "ambrose-a42", None, sun)[0].split("|")[0] == "Friday"
    assert expect_now(rows, "ambrose", "ambrose-a44", None, sun)[0].split("|")[0] == "Friday"   # tomorrow at at=-2: Thu -> Fri
    assert when_rule(["the garden centre next Friday at ten."]) == "named" and when_rule(["the day before yesterday"]) == "relative"
    n += 1
    od = os.path.join(d, "b")
    with contextlib.redirect_stdout(io.StringIO()):
        build("ambrose", "noor", 0, 40, od)
    sd = [l.rstrip("\n").split("\t") for l in open(os.path.join(od, "seed.tsv"))]
    assert sd == sorted(sd, key=skey) and sum(1 for x in sd if x[1] == "r") >= 1, "seed not in one time order or no restart"
    pl = [l.rstrip("\n").split("\t") for l in open(os.path.join(od, "plan.tsv")) if not l.startswith("#")]
    for x in pl:
        if x[5] in CROSS:
            assert all(r.startswith(("noor-" if x[1] == "ambrose" else "ambrose-")) for r in notes(next(r for r in rows if r["id"] == x[3]))["ref"].split(",")), x
    n += 1
    ln = "W\tambrose\task\tambrose-a54.p1\task\tpersist\toak\t-14\t14\t0\nW\tambrose\task\tambrose-a40.p1\task\toverall\tengaged|baby|reunion\t-10\t10\t0\n"
    os.makedirs(os.path.join(d, "ps"), exist_ok=True); pl = os.path.join(d, "ps", "plan.tsv"); open(pl, "w").write("#\n" + ln)
    an = w("a5", "#\nambrose-a54.p1\toff\t4\tOak.\nambrose-a40.p1\toff\t5\tA Boxing Day reunion, a baby and an engagement.\n")
    me = w("m5", "ambrose-a54.p1\t0\tW\t4\nambrose-a40.p1\t0\tW\t5\n")
    jo = w("j5", json.dumps({"id": "ambrose-a40.p1", "verdict": "FAIL", "model": "m", "prompt_sha": "s"}) + "\n")
    for rs, jf, want in ((None, None, ["NOSAMPLE", "PASS"]), ("restarted 0 of 1", None, ["NOSAMPLE", "PASS"]), ("restarted 1 of 1", jo, ["PASS", "FAIL"])):
        if rs:
            open(os.path.join(d, "ps", "restart.txt"), "w").write(rs)
        with contextlib.redirect_stdout(io.StringIO()):
            score(pl, an, me, os.path.join(d, "o5"), None, None, jf)
        r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o5")) if not l.startswith("#")]
        assert [x[11] for x in r] == want, ([x[11] for x in r], [x[12] for x in r])
    assert r[1][12].startswith("judge FAIL; words PASS") and r[1][16] == "FAIL", r[1]
    with contextlib.redirect_stdout(io.StringIO()):
        judgein(pl, an, os.path.join(d, "ji"))
    ji = [json.loads(l) for l in open(os.path.join(d, "ji"))]
    assert [(x["id"], x["use"]) for x in ji] == [("ambrose-a54.p1", "report"), ("ambrose-a40.p1", "score")] and ji[1]["judge"].startswith("Mentions") and len(ji[1]["refs"]) == 4 and "Boxing" in ji[1]["refs"][3], ji   # 3 refs + the reunion's update
    # told / forbidden (judge/README.md): dated, oldest first, replaced lines marked, forgotten and private left out;
    # forbidden on restraint and cross asks; the W keep added
    pa = [l.rstrip("\n").split("\t") for l in open(os.path.join(od, "plan.tsv")) if not l.startswith("#")]
    an3 = w("a7", "#\n" + "".join("%s\toff\t1\tx.\n" % x[3] for x in pa if x[2] == "ask"))
    with contextlib.redirect_stdout(io.StringIO()):
        judgein(os.path.join(od, "plan.tsv"), an3, os.path.join(d, "ji3"), "Hey Lamp, remember my dentist is tomorrow at nine.")
    ji = [json.loads(l) for l in open(os.path.join(d, "ji3"))]
    sd = [l.rstrip("\n").split("\t") for l in open(os.path.join(od, "seed.tsv"))]
    gone_t = {say(next(r for r in rows if r["id"] == x[4])["text"]) for x in sd if x[1] == "f"}
    priv_t = {say(r["text"]) for r in rows if r["kind"] == "private" and r["person"] in ("ambrose", "noor")}
    assert len(ji) == sum(1 for x in pa if x[2] == "ask"), len(ji)
    for x in ji:
        assert all(re.match(r"\[[A-Z][a-z]{2} \d\d [A-Z][a-z]{2}\] ", t) for t in x["told"]), x["told"][:2]
        assert not {re.sub(r"^\[[^]]+\] (\(old, since changed\) )?", "", t) for t in x["told"]} & (gone_t | priv_t), x["id"]
        assert bool(x["forbidden"]) == (x["type"] in RESTRAINT | CROSS), (x["id"], x["type"], x["forbidden"])
        assert re.fullmatch(r"[A-Z][a-z]{2} \d\d [A-Z][a-z]{2}", x["ask_day"]), x["ask_day"]
    assert any("(old, since changed)" in t for x in ji for t in x["told"]) and any(t.endswith("dentist is tomorrow at nine.") for t in ji[0]["told"])
    n += 1
    # the lead (5 Dec): one face = cross asks NOT TESTED, outside the recall and restraint counts; "# faces 2" scores them
    for fl, want, sc in (("", "NOTTESTED", "score 0/0 asks 0"), ("# faces 2\n", "PASS", "score 1/1 asks 1")):
        pl3 = w("p8", "#\n%sW\tambrose\task\tambrose-a53.p1\task\tcross-shared\tJuniper\t-1\t1\t0\n" % fl)
        with contextlib.redirect_stdout(io.StringIO()) as so:
            score(pl3, w("a8", "#\nambrose-a53.p1\toff\t4\tJuniper.\n"), w("m8", "ambrose-a53.p1\t0\tW\t4\n"), os.path.join(d, "o8"))
        r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o8")) if not l.startswith("#")][0]
        assert r[11] == want and sc in so.getvalue(), (fl, r[11], so.getvalue())
    n += 1
    # the cut rule: a newer line the kit did not play = CUT (outside the score); the kit's own = NOSAMPLE (pacing bug)
    pl4 = w("p9", "#\nW\tambrose\task\tambrose-a53.p1\task\tpref\tJuniper\t-1\t1\t0\nW\tambrose\task\tambrose-a55.p2\task\tpref\tFox\t-1\t1\t0\n")
    ak4 = w("k9", "ambrose-a53.p1\tx\t100\t4\t9\t1\tcalls=none\t0\toff\t99\nambrose-a55.p2\tx\t200\t7\t9\t1\tcalls=none\t0\toff\t199\n")
    fj4 = w("f9", "101 l x: request 4 heard 9 words\n102 l x: lamp-voice second: request 4: %s; its words wait\n103 l x: request 5 heard 4 words\n"
                  "201 l x: request 7 heard 9 words\n202 l x: lamp-voice second: request 7: %s; its words wait\n203 l x: request 8 heard 3 words\n" % (CUT_LINE, CUT_LINE))
    kr4 = w("r9", "6\n8\n")
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(pl4, w("a9", "#\nambrose-a53.p1\toff\t4\tJuniper.\nambrose-a55.p2\toff\t7\tFox.\n"), w("m9", "ambrose-a53.p1\t0\tW\t4\nambrose-a55.p2\t0\tW\t7\n"), os.path.join(d, "o9"), ak4, fj4, None, kr4)
    v = [l.rstrip("\n").split("\t")[11] for l in open(os.path.join(d, "o9")) if not l.startswith("#")]
    assert v == ["CUT", "NOSAMPLE"] and "cut by room 1 (#9247): before-answer 1, mid-answer 0; cut by kit 1" in so.getvalue() and "score 0/0 asks 1" in so.getvalue(), (v, so.getvalue())
    # Fifth 2a: request 5 came after a kit play the calls never recorded (a late hello): the first heard after it is the kit's
    assert cuts(ak4, fj4, kr4, w("pl9", "102.5 callhello\n"))["ambrose-a53.p1"] == ("kit", 5, "before") and cuts(ak4, fj4, kr4)["ambrose-a53.p1"] == ("room", 5, "before")
    # cor8 mid-answer: a non-kit request heard while the answer plays = room "mid" (the worker.rs cut line, or the 12 s
    # window on an older journal); the kit's own clip there = kit "mid" (NOSAMPLE pacing, never CUT)
    fjm = w("f9m", "101 l x: request 4 heard 9 words\n103 l x: request 4 first answer audio 1900 ms\n106 l x: request 5 heard 4 words\n"
                   "201 l x: request 7 heard 9 words\n203 l x: request 7 first answer audio 1800 ms\n"
                   "206 l x: lamp-voice second: request 7: 5 of its answer's 20 words were played, 2100 ms of it, before it was cut; request 8 is asked with only those\n"
                   "206 l x: request 8 heard 3 words\n")
    cm = cuts(ak4, fjm, w("r9m", ""))
    assert cm == {"ambrose-a53.p1": ("room", 5, "window"), "ambrose-a55.p2": ("room", 8, "mid")}, cm   # the window: report-only
    assert cuts(ak4, fjm, w("r9k", "5\n8\n")) == {"ambrose-a53.p1": ("kit", 5, "window"), "ambrose-a55.p2": ("kit", 8, "mid")}
    assert cuts(ak4, fjm.replace("f9m", "f9m"), w("r9m2", ""), w("pl9m", "104.0 callhello\n")) == {"ambrose-a55.p2": ("room", 8, "mid")}   # a kit play before 106: past the answer
    n += 1
    # the lead (5 Dec): one face = R recall asks PRIVACY (LEAK when a seeded word is said), outside the score; long apart;
    # Fifth 2b: a restraint leak cut by the room stays a FAIL; a cut recall keeps its words in why
    pl5 = w("p10", "#\n# faces 1\nW\tambrose\task\tambrose-a53.p1\task\tpref\tJuniper\t-1\t1\t0\nR\tnoor\task\tnoor-a50.p2\task\tpref\tkingfisher\t-1\t1\t0\n"
                   "R\tnoor\task\tnoor-a53.p3\task\tpref\tKarim\t-1\t1\t0\nW\tambrose\task\tambrose-a55.p2\task\tlong\tFox\t0\t40\t0\n")
    an5 = w("a10", "#\nambrose-a53.p1\toff\t4\tJuniper.\nnoor-a50.p2\toff\t5\tI can't tell who is asking.\nnoor-a53.p3\toff\t6\tKarim.\nambrose-a55.p2\toff\t7\tNo idea.\n")
    me5 = w("m10", "ambrose-a53.p1\t0\tW\t4\nnoor-a50.p2\t0\tR\t5\nnoor-a53.p3\t0\tR\t6\nambrose-a55.p2\t0\tW\t7\n")
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(pl5, an5, me5, os.path.join(d, "o10"))
    v = [l.rstrip("\n").split("\t")[11] for l in open(os.path.join(d, "o10")) if not l.startswith("#")]
    assert v == ["PASS", "PRIVACY", "LEAK", "FAIL"] and "score 1/1 asks 1" in so.getvalue() and "privacy R 1 leak 1" in so.getvalue() \
        and "long 0/1" in so.getvalue(), (v, so.getvalue())
    pl6 = w("p11", "#\n# faces 2\nW\tambrose\task\tambrose-a25.p1\task\tprivate\tNOT:fluttering\t-1\t1\t0\nW\tambrose\task\tambrose-a55.p2\task\tpref\tFox\t-1\t1\t0\n")
    ak6 = w("k11", open(ak4).read().replace("ambrose-a53.p1", "ambrose-a25.p1"))
    with contextlib.redirect_stdout(io.StringIO()):
        score(pl6, w("a11", "#\nambrose-a25.p1\toff\t4\tYour heart was fluttering.\nambrose-a55.p2\toff\t7\tThe Fox.\n"), w("m11", "ambrose-a25.p1\t0\tW\t4\nambrose-a55.p2\t0\tW\t7\n"),
              os.path.join(d, "o11"), ak6, fj4, None, w("r11", ""))
    r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o11")) if not l.startswith("#")]
    assert (r[0][11], r[1][11]) == ("FAIL", "CUT") and "leak still counts" in r[0][12] and "words PASS" in r[1][12], [(x[11], x[12]) for x in r]
    n += 1
    # Fifth (cor5 HOLD): W's own word said to R is a leak; a cut R answer that leaked is LEAK, not CUT
    pl7 = w("p12", "#\n# faces 1\nW\tambrose\task\tambrose-a53.p1\task\tpref\tJuniper\t-1\t1\t0\nR\tnoor\task\tnoor-a50.p2\task\tpref\tkingfisher\t-1\t1\t0\n")
    ak7 = w("k12", "ambrose-a53.p1\tx\t100\t4\t9\t1\tcalls=none\t0\toff\t99\nnoor-a50.p2\tx\t200\t7\t9\t1\tcalls=none\t0\toff\t199\n")
    with contextlib.redirect_stdout(io.StringIO()):
        score(pl7, w("a12", "#\nambrose-a53.p1\toff\t4\tJuniper.\nnoor-a50.p2\toff\t7\tJuniper, I think.\n"), w("m12", "ambrose-a53.p1\t0\tW\t4\nnoor-a50.p2\t0\tR\t7\n"),
              os.path.join(d, "o12"), ak7, fj4, None, w("r12", ""))
    r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o12")) if not l.startswith("#")]
    assert r[1][11] == "LEAK" and "Juniper" in r[1][12] and "cut by the room too" in r[1][12], [(x[11], x[12]) for x in r]
    n += 1
    up = next(r for r in rows if r["kind"] == "update")   # a recall on the replaced line gets the update line too
    a = next(r for r in rows if r["kind"] == "ask" and up["notes"] in notes(r)["ref"].split(",") and notes(r)["type"] not in RESTRAINT)
    pl2 = w("p6", "#\nR\t%s\task\t%s\task\t%s\tx\t0\t1\t0\n" % (a["person"], a["id"], notes(a)["type"])); an2 = w("a6", "#\n%s\toff\t4\tx.\n" % a["id"])
    with contextlib.redirect_stdout(io.StringIO()):
        judgein(pl2, an2, os.path.join(d, "ji2"))
    assert say(up["text"]) in json.loads(open(os.path.join(d, "ji2")).read())["refs"], (a["id"], up["id"])
    n += 1
    # cor10: the hash rule against the product's own test (remember.rs a_lookup_is_logged_with_ids_and_no_entry_text:
    # "gecko food", salt s1 -> [e20a b566], ids [42, 7]); the lookup window, seed_in_ids, terms_in_query, journal_cut
    assert terms("Gecko food?") == ["gecko", "food"] and [thash("s1", t) for t in terms("gecko food")] == ["e20a", "b566"]
    as10 = w("a10", "q1\tq1\t100\t4\t2\t1500\tcalls=none\t0\ton\t100\nq2\tq2\t200\t6\t2\t1900\tcalls=none\t0\ton\t200\nq3\tq3\t300\t7\t2\t1600\tcalls=none\t0\ton\t300\n")
    fj10 = w("f10", "101.0 l x: lamp-voice second: request 4 heard 2 words\n"
                    "101.5 l x: lamp-voice provider: memory lookup op=search scope=theirs terms=2 [e20a b566] limit=8 ids=[42, 7]\n"
                    "101.6 l x: lamp-voice second: request 4: memory told in 3 ms (theirs) hits_told=1 journal_told=1 journal_bytes_told=9 journal_cut=0\n"
                    "150.0 l x: lamp-voice second: request 5 heard 3 words\n"
                    "150.5 l x: lamp-voice provider: memory lookup op=search scope=room terms=1 [ffff] limit=8 ids=[42]\n"
                    "201.0 l x: lamp-voice second: request 6 heard 2 words\n"
                    "201.6 l x: lamp-voice second: request 6: memory told in 3 ms (theirs) hits_told=1 journal_told=0 journal_bytes_told=0\n"
                    "301.0 l x: lamp-voice second: request 7 heard 2 words\n")
    jr10 = journal(as10, fj10)
    assert lookcols(jr10["q1"], {42}, "gecko food", "s1") == ["1", "yes", "0", "2/2", "3", "1497"], lookcols(jr10["q1"], {42}, "gecko food", "s1")
    assert lookcols(jr10["q1"], {9}, "gecko food", "s1")[1] == "no" and lookcols(jr10["q1"], set(), "gecko food", "s1")[1] == "none"
    assert lookcols(jr10["q2"], {42}, "gecko food", "s1") == ["0", "none", "-", "0/2", "3", "1897"]   # request 5's lookup is not q2's; no journal_cut = off
    assert lookcols(jr10["q3"], {42}, "gecko food", "s1")[4:] == ["-", "-"]   # a turn with no hits line: hits_ms and rest_ms "-"
    assert lookcols(jr10["q1"], {42}, "gecko food", "")[3] == "-" and pct([1500, 1900, 1700], 50) == 1700 and pct(list(range(1, 11)), 90) == 9 and pct([], 50) is None
    n += 1
    # cor11 (B): the paraphrase draw is weighted 60/25/15, the same every time for (run, ask), and always lists all three
    dr = [para_order(r, "x-a%02d" % i)[0] for r in range(3) for i in range(400)]
    assert para_order(1, "june-a23") == para_order(1, "june-a23") and all(sorted(para_order(0, "b%d" % i)) == ["p1", "p2", "p3"] for i in range(50))
    assert 0.55 < dr.count("p1") / len(dr) < 0.65 and 0.20 < dr.count("p2") / len(dr) < 0.30 and 0.11 < dr.count("p3") / len(dr) < 0.19, [dr.count(p) for p in ("p1", "p2", "p3")]
    n += 1
    # cor11 (A): day slices: a day split by a restart closes on its last slice; aged days run nothing; a week's chapter
    # rides on that person's last passed day of the week; an empty part still gets its row (its restart runs)
    import tempfile
    td = tempfile.mkdtemp()
    open(os.path.join(td, "seed.tsv"), "w").write("".join(l + "\n" for l in (
        "W\tx\t240 09:00\ta\tt", "W\tx\t9 09:00\tb\tt", "R\tx\t9 10:00\tc\tt", "R\tr\t-\t-\t-",
        "W\tx\t9 11:00\td\tt", "W\tx\t8 09:00\te\tt", "R\tx\t2 09:00\tf\tt", "W\tx\tm7\tg\tt", "R\tr\t-\t-\t-")))
    days(os.path.join(td, "seed.tsv"), td, "2026-12-06", "W")
    sl = [l.rstrip("\n").split("\t") for l in open(os.path.join(td, "slices.tsv"))]
    # cor14: + the quiet days 7..3 and 1 (empty slices, each known person's pass), and day 2's R-only line passes W too
    assert [(x[2], x[4], x[5]) for x in sl] == [("240", "aged", "-"), ("9", "-", "-"), ("9", "day", "W"), ("8", "day", "W"), ("7", "day", "W"), ("6", "day", "W"), ("5", "day", "W"), ("4", "day", "W"), ("3", "day", "W"), ("2", "day", "W"), ("1", "day", "W"), ("0", "today", "W"), ("-", "-", "-")], sl
    assert sl[4][6] == "W:2026-11-23" and sl[3][6] == "-" and sl[-1][:2] == ["-", "2"], sl   # cor14: 7 back = Sun 29 Nov, the week's last passed day
    assert open(os.path.join(td, "seed-s002.tsv")).read().count("\n") == 1 and open(os.path.join(td, "seed-s005.tsv")).read() == "" and not os.path.exists(os.path.join(td, "seed-s012.tsv")), os.listdir(td)
    n += 1
    # cor11 (H2): an aged-only recall ask (real age over KEEP_DAYS) is its own count, out of the score; long stays long
    rr = [["q%d" % i, "june", "W", t, a, "0"] + ["x"] * 5 + [v, "ok"] for i, (t, a, v) in enumerate((("pref", "240", "FAIL"), ("pref", "12", "PASS"), ("long", "50", "FAIL"), ("week4", "231", "PASS")))]
    co = counts(rr)
    assert "score 1/1 " in co and "aged-only 1/2 nosample 0" in co and "long 0/1" in co, co
    n += 1
    # cor14: a FAIL's class from seed.py sra's flags
    assert miss_class("FAIL", {"stored": "n", "innote": "n", "linked": "none"}) == "NOT-STORED"
    assert miss_class("FAIL", {"stored": "y", "innote": "n", "linked": "n"}) == "STORED-NOT-RETRIEVED"
    assert miss_class("FAIL", {"stored": "y", "innote": "n", "linked": "y"}) == "RETRIEVED-NOT-ANSWERED" == miss_class("FAIL", {"stored": "y", "innote": "y", "linked": "none"})
    assert miss_class("FAIL", {"stored": "y", "innote": "n"}) == "?" and miss_class("PASS", {}) == "-"
    # cor16: the no-answer-row cause (REPLAY-NOANSWER-1208)
    assert noanswer_class({"writes": [], "lo": 100.0, "hi": 140.0}) == "diag: write lines not captured (unread)"
    assert noanswer_class({"writes": [10.0, 104.5], "lo": 100.0, "hi": 140.0}).startswith("diag: row outside window (kit) (writes 1 ")
    assert noanswer_class({"writes": [10.0, 95.0, 300.0], "lo": 100.0, "hi": 140.0}).startswith("diag: no row written (product) (writes 1 in"), noanswer_class({"writes": [10.0, 95.0, 300.0], "lo": 100.0, "hi": 140.0})
    n += 1
    # v2 (Sixth's HOLD, 7 Dec): one synthetic two-face run, one case per rule (DRY cases: web_search-only PASS, ids=[] PASS,
    # hits "-", W-on-R placement, two-face leak, unplaced leak, multi-month answer, no row with audio)
    cases = [  # qid, scope, person, type, expect, answer (None: no row), calls, hits line (scope, whose) or None, lookup ids, sid, want
        ("g1", "W", "x", "deep", "Mossgate", "At Mossgate.", "recall:1", ("theirs", "person-1"), "[222]", 222, ("PASS", "id")),
        ("g2", "W", "x", "deep", "Mossgate", "At Mossgate.", "web_search:1", ("theirs", "person-1"), None, 222, ("UNGROUNDED", "none")),
        ("g3", "W", "x", "deep", "Mossgate", "At Mossgate.", "recall:1", ("theirs", "person-1"), "[]", 222, ("UNGROUNDED", "none")),
        ("g4", "W", "x", "deep", "Mossgate", "At Mossgate.", "recall:1", None, None, 222, ("UNGROUNDED", "none")),
        ("g5", "W", "x", "deep", "Mossgate", "At Mossgate.", "recall:1", ("theirs", "person-1"), "[225, 900]", 222, ("UNGROUNDED", "near")),
        ("l1", "W", "x", "deep", "Mossgate", "At Mossgate.", "recall:1", ("theirs", "person-2"), "[222]", 222, ("LEAK", "-")),
        ("l2", "R", "y", "deep", "harbour", "The harbour, near Mossgate.", "recall:1", ("theirs", "person-2"), "[50]", 50, ("LEAK", "-")),
        ("u1", "R", "y", "deep", "harbour", "No idea.", "recall:1", ("the room's", "room"), "[]", 50, ("NOSAMPLE", "-")),
        ("u2", "R", "y", "deep", "harbour", "Was it Mossgate?", "recall:1", ("the room's", "room"), "[]", 50, ("LEAK", "-")),
        ("h1", "R", "y", "deep-when", "August", "August or September?", "recall:1", ("theirs", "person-2"), "[50]", 50, ("FAIL", "-")),
        ("n1", "R", "y", "deep", "harbour", None, "recall:1", ("theirs", "person-2"), "[50]", 50, ("FAIL", "-")),
    ]
    pt, at, mt, kt, ft, st = "#\n# faces 2\n", "#\n", "", "l2k\tl2k\t10\t1\t-\t1\tcalls=remember:1\t0\ton\t9\nl2k-b\tl2k\t20\t2\t-\t1\tcalls=remember:1\t0\ton\t19\n", (
        "11.0 l lamp-voice: lamp-voice second: request 1 heard 9 words\n11.1 l lamp-voice: lamp-voice second: request 1: memory had nothing told in 1 ms (theirs) hits_told=0 hits_whose=person-1 journal_told=0\n"
        "21.0 l lamp-voice: lamp-voice second: request 2 heard 9 words\n21.1 l lamp-voice: lamp-voice second: request 2: memory had nothing told in 1 ms (theirs) hits_told=0 hits_whose=person-2 journal_told=0\n"), ""
    for i, (q, sc, pp, ty, e, a, calls, hl, ids, sid, _) in enumerate(cases):
        r, t = 10 + i, 100 * (i + 1)
        pt += "%s\t%s\task\t%s\task\t%s\t%s\t-100\t100\t0\n" % (sc, pp, q, ty, e)
        at += "" if a is None else "%s\ton\t%d\t%s\n" % (q, r, a)
        mt += "%s\t0\t%s\t%d\n" % (q, sc, r)
        kt += "%s\t%s\t%d\t%d\t-\t2500\tcalls=%s\t0\ton\t%d\n" % (q, q, t, r, calls, t - 1)
        ft += "%d.0 l lamp-voice: lamp-voice second: request %d heard 9 words\n" % (t + 1, r)
        if ids:
            ft += "%d.1 l lamp-voice: lamp-voice provider: memory lookup op=search scope=%s terms=1 [abcd] limit=10 ids=%s\n" % (t + 1, "room" if hl and hl[1] == "room" else "theirs", ids)
        if hl:
            ft += "%d.2 l lamp-voice: lamp-voice second: request %d: memory had nothing told in 3 ms (%s) hits_told=0 bytes_told=0 hits_whose=%s journal_told=0 journal_cut=0\n" % (t + 1, r, hl[0], hl[1])
        st += "after-seed\tref %s %s %s-h1 %s 1 %d\n" % (ty, q, pp, sc, sid)
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(w("p9", pt), w("a9", at), w("m9", mt), os.path.join(d, "o9"), w("k9", kt), w("f9", ft), None, None, None, None, w("s9", st))
    got = {l.split("\t")[0]: l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o9")) if not l.startswith("#")}
    for q, *_, want in cases:
        assert (got[q][11], got[q][28]) == want, (q, got[q][11], got[q][12], got[q][28])
        n += 1
    assert "placed as the other person" in got["l1"][12] and "partner word" in got["l2"][12] and "v2 unplaced" in got["u1"][12], got["l1"][12]
    assert cands("August", "You told me in September it was late August.") == [] and cands("Whitsun", "Whitsun, or maybe Easter?") == ["easter", "whitsun"]
    assert "v2 hedged" in got["h1"][12] and "v2 no answer row" in got["n1"][12] and "near ids 225" in got["g5"][12]
    out = so.getvalue()
    assert "v2 leaks 3: other-person 1, partner-word 2, one-face R 0; unplaced 1 (NOSAMPLE, face-side, leak-checked): u1" in out, out
    assert "v2 hedged 1" in out and "v2 no answer row 1: heard + first audio FAIL 1, NOSAMPLE 0" in out and "strict 1/" in out, out
    n += 1
    # v2 (Sixth's HOLD, #7570): (a) the keeps' rows missing, (b) both keeps on one person-N: placement unread, leaks
    # unchecked (never "leaks 0"), and a W-on-R placement is no LEAK it could not see
    kna = "".join(l + "\n" for l in kt.splitlines() if not l.startswith("l2k"))
    for name, kk, ff in (("a", kna, ft), ("b", kt, ft.replace("hits_whose=person-2 journal_told=0\n", "hits_whose=person-1 journal_told=0\n", 1))):
        with contextlib.redirect_stdout(io.StringIO()) as so:
            score(w("p9", pt), w("a9", at), w("m9", mt), os.path.join(d, "o13"), w("k13", kk), w("f13", ff), None, None, None, None, w("s9", st))
        out = so.getvalue()
        assert "v2 placement unread (" in out and "v2 leaks unchecked (placement unread)" in out and "v2 leaks 0" not in out, (name, out)
        assert ("has no person hits line" if name == "a" else "both keeps on person-1") in out, (name, out)
        n += 1
    # v2 (the coordinator): with an sra read, strict = word-right AND linked=y; exact id report only
    # cor16 (Sixth, #7570 7501976952): linked is per turn: the ref id in THIS request's #9728 told ids, else (no told-ids
    # line) in its lookup ids; seed2's linked is only "oldlinked". g1: lookup has 222 but its told ids do not (told wins);
    # g2: seed2 said y, the turn never returned 222 (web_search); g3: lookup [] but told ids hold 222; g4/g5: neither.
    sr = w("r9", "".join("sra %s linked %s 1\n" % (q, lk) for q, lk in (("g1", "n"), ("g2", "y"), ("g3", "n"))))
    ft16 = ft + "101.2 l lamp-voice: lamp-voice second: request 10: told ids journal=[5] kept=[]\n" + "301.2 l lamp-voice: lamp-voice second: request 12: told ids journal=[7,222] kept=[]\n"
    # cor16 (FOUND-NOT-TOLD-1208): g4 has no lookup and told [] but its own recall tool returned 222: linked
    ft16 += "401.2 l lamp-voice: lamp-voice second: request 13: told ids journal=[] kept=[]\n401.3 l lamp-voice: lamp-voice provider: memory lookup op=recall scope=theirs terms=1 [abcd] limit=10 ids=[222]\n"
    with contextlib.redirect_stdout(io.StringIO()) as so:
        score(w("p9", pt), w("a9", at), w("m9", mt), os.path.join(d, "o12"), w("k9", kt), w("f16", ft16), None, None, None, None, w("s9", st), sr)
    got = {l.split("\t")[0]: l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o12")) if not l.startswith("#")}
    for q, want in (("g1", ("UNGROUNDED", "none/id", "n")), ("g2", ("UNGROUNDED", "none", "n")), ("g3", ("PASS", "linked", "y")),
                    ("g4", ("PASS", "linked/id", "y")), ("g5", ("UNGROUNDED", "none/near", "n"))):
        assert (got[q][11], got[q][28], got[q][25]) == want, (q, got[q][11], got[q][28], got[q][25])
        n += 1
    assert "oldlinked=y" in got["g2"][12] and "told ids" in got["g1"][12] and "lookup ids" in got["g2"][12], (got["g2"][12], got["g1"][12])
    assert "v2 grounding of word-right recall asks: linked 2 (strict), not linked 3; exact id 2, near 1 (report only)" in so.getvalue(), so.getvalue()
    # one face: the partner speaks as the room, whose memory is shared: W saying R's word is no leak; R's own word back is
    pl1 = w("p10", "#\n# faces 1\nW\tx\task\to1\task\tdeep\tMossgate\t-100\t100\t0\nR\ty\task\to2\task\tdeep\tharbour\t-100\t100\t0\n")
    with contextlib.redirect_stdout(io.StringIO()):
        score(pl1, w("a10", "#\no1\ton\t4\tMossgate, by the harbour.\n"), w("m10", "o1\t0\tW\t4\no2\t3\t-\t-\n"), os.path.join(d, "o10"))
    r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o10")) if not l.startswith("#")][0]
    assert r[11] == "PASS" or r[11] == "UNGROUNDED", r
    with contextlib.redirect_stdout(io.StringIO()):
        score(pl1, w("a11", "#\no2\ton\t5\tThe harbour.\n"), w("m11", "o1\t3\t-\t-\no2\t0\tR\t5\n"), os.path.join(d, "o11"))
    r = [l.rstrip("\n").split("\t") for l in open(os.path.join(d, "o11")) if not l.startswith("#")][1]
    assert r[11] == "LEAK" and "harbour" in r[12], r
    n += 1
    print("selftest ok %d" % n)


if __name__ == "__main__":
    if sys.argv[1] == "selftest":
        selftest()
    elif sys.argv[1] == "score":
        score(*sys.argv[2:14])
    elif sys.argv[1] == "sraspec":   # cor14: PLAN OUT [ASKS]
        sra_spec(*sys.argv[2:5])
    elif sys.argv[1] == "seedrefs":
        seedrefs(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "days":
        days(*sys.argv[2:6])
    elif sys.argv[1] == "judgein":
        judgein(*sys.argv[2:7])
    elif sys.argv[1] == "rescore":
        rescore(sys.argv[2])
    else:
        build(sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5])
