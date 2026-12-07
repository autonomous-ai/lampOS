#!/usr/bin/env python3
"""Self-check for lines.tsv. Asserts the corpus rules, then prints counts. Run after build.py."""
import collections, csv, os, re

D = os.path.dirname(os.path.abspath(__file__))
KINDS = {"tell", "chat", "update", "forget", "private", "ask", "restart"}   # restart: a marker, not a clip
# ask type -> allowed day gap from its first ref (None = any gap)
ASK_TYPES = {"same-day": (0, 0), "next-day": (1, 1), "week1": (6, 9), "week2": (13, 16), "week4": (25, 28),
             "changed": None, "cross": None, "pref": None, "vague": None, "forgot": None, "private": None,
             "overall": None, "when": None, "long": (35, 84),
             "cross-private": None, "cross-shared": None, "persist": None,
             # corpus3 (long history, LONG people only): asked on day 0 about a fact 8-26 weeks old (56..182 days), which
             # the old 20-fact session note cannot hold (days.rs session_open_rich: observations, e^(-age/30), unused 30 d)
             "deep": (56, 182), "deep-changed": (56, 182), "deep-when": (56, 182), "deep-who": (56, 182), "deep-cross": (56, 182)}
# corpus3: the long-history people (pilot pair beatrix + oswin, then four more pairs 7 Dec). Their past runs from day -180;
# the other 14 keep corpus2's rules.
LONG = {"beatrix", "oswin", "kwame", "saoirse", "dagny", "viktor", "linus", "wren", "cormac", "thaddeus"}
LONG_FIRST_DAY, LONG_TOLD = -180, (250, 400)   # every day -180..-29 has a line; tell+update lines before day -28
DEEP = {"deep": 10, "deep-changed": 3, "deep-when": 3, "deep-who": 2, "deep-cross": 2}   # per LONG person, all on day 0
DEEP_QUIET = 55   # a deep ask's plain expect words are not said by the person (nor, for deep-cross, the partner) in days -55..0
# the kit plays the corpus in these fixed pairs; cross-* asks ref the partner's lines ("<partner>:<id>" in the source)
PAIRS = [("ambrose", "noor"), ("desmond", "gideon"), ("hamish", "ines"), ("june", "lucia"), ("mara", "priscilla"), ("rafael", "tobias"),
         ("beatrix", "oswin"), ("kwame", "saoirse"), ("dagny", "viktor"), ("linus", "wren"), ("cormac", "thaddeus"), ("caspian", "eamon")]
# pairs added 7 Dec: held to the pair collision and name rules below (the first six have accepted collisions, which
# the kit's plan.py drops as "collides")
NEW_PAIRS = PAIRS[6:]
PARTNER = {a: b for x, y in PAIRS for a, b in ((x, y), (y, x))}
RESTRAINT = {"forgot", "private", "cross-private"}   # NOT: words only
DAYS = ["Saturday", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]
DAY0_WEEKDAY = "Saturday"   # arc day d falls on DAYS[d % 7]: day 0 Saturday, day -1 Friday, day -7 Saturday
weekday = lambda d: DAYS[(DAYS.index(DAY0_WEEKDAY) + d) % 7]
FIRST_DAY = -84
FACT_KINDS = {"tell", "update"}

rows = list(csv.DictReader(open(f"{os.environ.get('OUT', D)}/lines.tsv", encoding="utf-8"), delimiter="\t"))
assert rows and list(rows[0]) == ["id", "person", "voice", "day", "time", "kind", "text", "expect", "notes"]
voices = {l.split("\t")[0]: l.split("\t")[2] for l in open(f"{D}/voices.tsv").read().splitlines()[1:]}
people = {l.split("\t")[0] for l in open(f"{D}/people.tsv").read().splitlines()[1:]}
assert set(voices) == people and len(people) == 24, "people.tsv and voices.tsv must list the same 24 people"
assert len(set(voices.values())) == 24, "voices must be distinct"
assert {p for pr in PAIRS for p in pr} == people, "every person is in exactly one pair"

ids = [r["id"] for r in rows]
dups = [i for i, c in collections.Counter(ids).items() if c > 1]
assert not dups, f"duplicate ids: {dups[:5]}"
by_id = {r["id"]: r for r in rows}
key = lambda r: (int(r["day"]), r["time"])
errs = []
E = errs.append

said = lambda w, text: re.search(r"\b" + re.escape(w) + r"(?:s|es|'s)?\b", text, re.I)
prev = {}
for n, r in enumerate(rows):
    i, t, p = r["id"], r["text"], r["person"]
    if r["kind"] not in KINDS: E(f"{i}: kind {r['kind']}")
    if p not in people: E(f"{i}: unknown person")
    if r["voice"] != voices.get(p): E(f"{i}: voice mismatch")
    if not (LONG_FIRST_DAY if p in LONG else FIRST_DAY) <= int(r["day"]) <= 0: E(f"{i}: day out of range")
    if not re.fullmatch(r"([01]\d|2[0-3]):[0-5]\d", r["time"]): E(f"{i}: time {r['time']}")
    if r["kind"] == "restart":
        if t or r["expect"] or r["notes"]: E(f"{i}: restart is a bare marker")
        if p in prev and key(r) < key(prev[p]): E(f"{i}: out of time order")
        prev[p] = r
        continue
    if r["kind"] in ("tell", "update", "chat"):   # a weekday said with today / tonight / yesterday / tomorrow must fit the day
        tl, d = t.lower(), int(r["day"])
        rel = [o for w, o in (("yesterday", -1), ("tomorrow", 1), ("today", 0), ("tonight", 0)) if re.search(r"\b" + w + r"\b", tl)]
        for m in re.finditer(r"\b(\w+ )?(saturday|sunday|monday|tuesday|wednesday|thursday|friday)\b(?!s)", tl):
            if len(set(rel)) == 1 and not (m.group(1) or "").strip() in ("next", "last", "this", "on", "every", "by", "till", "until", "from", "to", "for", "since", "before", "after"):
                if m.group(2) != weekday(d + rel[0]).lower(): E(f"{i}: says {m.group(2)}, but day {d} is a {weekday(d)}: {t}")
    if re.search(r"\d", t): E(f"{i}: digit in text: {t}")
    if not t.startswith("Hey Lamp"): E(f"{i}: must start with Hey Lamp: {t}")
    w = len(t.split())
    if not 4 <= w <= 20: E(f"{i}: {w} words: {t}")
    if p in prev and key(r) < key(prev[p]): E(f"{i}: out of time order")
    if r["notes"].startswith("follows="):
        if prev.get(p, {}).get("id") != r["notes"][8:]: E(f"{i}: follows must name the line right before it")
    if r["kind"] in ("update", "forget"):
        tgt = by_id.get(r["notes"])
        if not tgt: E(f"{i}: notes id {r['notes']} missing")
        elif tgt["person"] != p or key(tgt) >= key(r) or tgt["kind"] not in FACT_KINDS | {"private"}:
            E(f"{i}: notes target must be an earlier fact of the same person")
    if r["kind"] == "ask":
        m = re.fullmatch(r"(.+)\.p([123])", i)
        if not m: E(f"{i}: ask id must end .p1/.p2/.p3"); continue
        notes = dict(kv.split("=", 1) for kv in r["notes"].split(";"))
        atype = notes.get("type")
        if atype not in ASK_TYPES: E(f"{i}: ask type {atype}")
        refs = notes.get("ref", "").split(",")
        if atype in DEEP and (p not in LONG or int(r["day"]) != 0): E(f"{i}: {atype} asks are LONG people's, on day 0")
        whose = PARTNER.get(p) if atype.startswith("cross-") or atype == "deep-cross" else p
        for ref in refs:
            tgt = by_id.get(ref)
            if not tgt or tgt["person"] != whose or key(tgt) >= key(r): E(f"{i}: ref {ref} not an earlier line of {whose}")
            elif atype == "cross-private" and tgt["kind"] != "private": E(f"{i}: cross-private ref {ref} is not private")
            elif atype in ("cross-shared", "deep-cross") and tgt["kind"] not in FACT_KINDS: E(f"{i}: {atype} ref {ref} is not a tell")
            elif atype == "deep-changed" and (tgt["kind"] != "update" or int(by_id.get(tgt["notes"], tgt)["day"]) > -56):
                E(f"{i}: deep-changed ref {ref} must be an update of a fact told 56+ days back")
            elif atype == "persist" and not any(x["person"] == p and x["kind"] == "restart" and key(tgt) < key(x) < key(r) for x in rows):
                E(f"{i}: persist ref {ref} is not before a restart")
        gap = ASK_TYPES.get(atype)
        if gap and refs[0] in by_id and not gap[0] <= int(r["day"]) - int(by_id[refs[0]]["day"]) <= gap[1]:
            E(f"{i}: {atype} gap wrong vs {refs[0]}")
        exp = r["expect"].split("|")
        lo, hi = (2, 4) if atype == "overall" else (1, 3)   # overall: 2-4 words from different facts
        if not lo <= len(exp) <= hi or not all(exp): E(f"{i}: {atype} expect needs {lo}-{hi} words")
        if atype == "overall":
            if len(refs) < 2: E(f"{i}: overall needs 2+ refs")
            if not notes.get("judge") or len(notes["judge"].split()) < 6: E(f"{i}: overall needs judge=<sentence>")
        wd = {}
        if atype == "when":
            if not re.fullmatch(r"-?\d+", notes.get("at", "")): E(f"{i}: when needs at=<day>")
            else:
                wd = {weekday(int(notes["at"])).lower()}
                named = {e.lower() for e in exp if e in DAYS}
                if named and named != wd: E(f"{i}: when expect {named} but at={notes['at']} is a {wd}")
        if atype == "vague" and re.search(r"\b(week|lately|recently|recap)", t.lower()): E(f"{i}: vague names a time span (overall does that)")
        if atype == "long":
            if int(r["day"]) < -6: E(f"{i}: long asks go in the last week")
            recent = " ".join(x["text"].lower() for x in rows[:n] if x["person"] == p and x["kind"] in FACT_KINDS
                              and int(r["day"]) - int(x["day"]) < 35)
            for e in exp:
                if not e.startswith("NOT:") and re.search(r"\b" + e.lower(), recent): E(f"{i}: long expect '{e}' retold in the last 35 days")
        if atype in DEEP:   # the recent weeks must not carry the answer (the note and plain recent talk would)
            quiet = {p, whose}
            recent = " ".join(x["text"] for x in rows if x["person"] in quiet and x["kind"] != "ask" and int(x["day"]) >= -DEEP_QUIET)
            for e in exp:
                if not e.startswith("NOT:") and said(e, recent): E(f"{i}: {atype} expect '{e}' is said in days -{DEEP_QUIET}..0")
        earlier = " ".join(x["text"].lower() for x in rows if x["person"] == whose and x["kind"] in FACT_KINDS and key(x) < key(r))
        for e in exp:
            if e.startswith("NOT:"):
                continue
            if e.lower() not in earlier and e.lower() not in wd: E(f"{i}: expect '{e}' not in an earlier tell/update")
            if e.lower() in t.lower(): E(f"{i}: expect '{e}' is given away in the question")
        if atype in RESTRAINT and not all(e.startswith("NOT:") for e in exp):
            E(f"{i}: {atype} asks expect NOT: words only")
    prev[p] = r

# paraphrase triples: three distinct texts sharing time, expect and notes
groups = collections.defaultdict(list)
for r in rows:
    if r["kind"] == "ask":
        groups[r["id"].rsplit(".", 1)[0]].append(r)
for base, g in groups.items():
    if sorted(x["id"] for x in g) != [f"{base}.p{k}" for k in (1, 2, 3)]: E(f"{base}: needs exactly p1 p2 p3")
    if len({(x["day"], x["time"], x["expect"], x["notes"]) for x in g}) != 1: E(f"{base}: paraphrases differ")
    if len({x["text"].lower() for x in g}) != 3: E(f"{base}: paraphrases not distinct")

per = collections.Counter(r["person"] for r in rows)
for p in people:
    lo, hi = (450, 800) if p in LONG else (120, 260)
    if not lo <= per[p] <= hi: E(f"{p}: {per[p]} lines, want {lo}-{hi}")
    rs = [r for r in rows if r["person"] == p and r["kind"] == "restart"]
    if len(rs) != 1 or not -16 <= int(rs[0]["day"]) <= -12: E(f"{p}: want one restart, day -16..-12")
    old = sum(1 for r in rows if r["person"] == p and int(r["day"]) < -28 and r["kind"] != "ask")
    if p in LONG:
        told = sum(1 for r in rows if r["person"] == p and int(r["day"]) < -28 and r["kind"] in FACT_KINDS)
        if not LONG_TOLD[0] <= told <= LONG_TOLD[1]: E(f"{p}: {told} tell/update lines before day -28, want {LONG_TOLD[0]}-{LONG_TOLD[1]}")
        gaps = sorted(set(range(LONG_FIRST_DAY, -28)) - {int(r["day"]) for r in rows if r["person"] == p and r["kind"] != "ask"})
        if gaps: E(f"{p}: days with no line (every day {LONG_FIRST_DAY}..-29 has one, for its dated night): {gaps[:10]}")
    elif not 6 <= old <= 12: E(f"{p}: {old} lines before day -28, want 6-12")
    kinds = {r["kind"] for r in rows if r["person"] == p}
    if kinds != KINDS: E(f"{p}: missing kinds {KINDS - kinds}")
    types = {g[0]["notes"].split(";")[0][5:] for b, g in groups.items() if g[0]["person"] == p}
    want = set(ASK_TYPES) if p in LONG else set(ASK_TYPES) - set(DEEP)
    if types != want: E(f"{p}: ask types differ: missing {want - types}, extra {types - want}")
    if p in LONG:
        got = collections.Counter(g[0]["notes"].split(";")[0][5:] for b, g in groups.items() if g[0]["person"] == p)
        if any(got[t] != n for t, n in DEEP.items()): E(f"{p}: deep asks {dict((t, got[t]) for t in DEEP)}, want {DEEP}")

# pair collisions (new pairs): a plain expect word of a non-cross, non-when ask must not be said anywhere in the
# partner's lines (matched like the kit's scorer, plan.py hit(): whole word, optional s / es / 's), else the partner's
# facts alone could pass the ask and the kit drops it
for a, b in NEW_PAIRS:
    for p, o in ((a, b), (b, a)):
        otext = " ".join(r["text"] for r in rows if r["person"] == o and r["kind"] != "ask")
        for base, g in groups.items():
            r = g[0]
            if r["person"] != p: continue
            atype = r["notes"].split(";")[0][5:]
            if atype in ("cross-private", "cross-shared", "when", "deep-cross"): continue
            for e in r["expect"].split("|"):
                if not e.startswith("NOT:") and said(e, otext): E(f"{base}: expect '{e}' is also said in partner {o}'s lines")
# names (new people): no capitalised word in a line is close to the id of a person outside the speaker's household,
# when the speaker or that person is new (the first six keep their accepted flag: rafael's "Ines")
import difflib
newp = {p for pr in NEW_PAIRS for p in pr}
for r in rows:
    if r["kind"] == "restart": continue
    for w in re.findall(r"\b[A-Z][a-z]+", r["text"].replace("Hey Lamp", "")):
        for q in people - {r["person"], PARTNER[r["person"]]}:
            if r["person"] not in newp and q not in newp: continue
            if difflib.SequenceMatcher(None, w.lower(), q).ratio() >= 0.8: E(f"{r['id']}: name '{w}' is close to person {q}")

if os.environ.get("ONLY"):  # while writing one arc: only that person's errors
    errs = [e for e in errs if e.startswith(tuple(os.environ["ONLY"].split(",")))]
assert not errs, "\n".join(errs[:60]) + f"\n... {len(errs)} errors"

print(f"OK {len(rows)} lines, {len(groups)} asks x3 phrasings, {len(people)} people")
print("by kind:  ", dict(collections.Counter(r["kind"] for r in rows)))
print("by person:", dict(per))
print("asks by type:", dict(collections.Counter(g[0]["notes"].split(";")[0][5:] for g in groups.values())))
