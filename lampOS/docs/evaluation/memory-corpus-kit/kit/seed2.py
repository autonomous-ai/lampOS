# seed.py: kit-batch's lamp-side helper (memory-builder, 2 Dec). Runs ON the lamp as root with `python3 -I`, stdlib only.
# It writes ONLY to the staged memory store, through lamp-memory's socket (never SQL), and reads only copies of the store.
# Nothing it prints holds a word of what was said: ops, counts, ids hashed to sha8.
#
#   seed.py kitid DB MAXRID OUT WORD...   the fake person's memory id, read from the kit's own kept row past MAXRID that
#                                         holds WORD (lamp-voice wrote it in their scope); written to OUT (0600), sha8 printed
#   seed.py seed SOCK IDFILE [--no-night] the timeline below, every request through SOCK; prints one count line per step;
#                                         --no-night leaves out the kit-written -20 d night and week (REAL_OLD_NIGHTS=1)
#   seed.py olddays [DAYS_BACK]           the probe's arguments (Addendum 3), one line a seeded day of Walter's past older
#                                         than DAYS_BACK and inside keep-days, oldest first, a week's chapter after its last day
#   seed.py plan                          the same timeline as ops and day offsets only (DRY: nothing sent)
#   seed.py dated DB MAXRID               #9377: the kit's dentist keep past MAXRID, and whether its "tomorrow" got a date
#   seed.py items DB IDFILE               nightly items / chapters / exchanges per seeded day of the fake person (counts)
#   seed.py score DB SPECFILE             per question: rows, hits, distractors, "don't remember", "you never told me"
#   seed.py pace DB DAYS                  follow-up pacing (the coordinator's Addendum 2b), units stopped, on the STAGED store:
#                                         follow_ups.asked_unix_ms, follow_up_offers.offered_unix_ms, sessions.opened_unix_ms
#                                         moved DAYS back (plain SQLite UPDATEs: the socket cannot set them); counts printed
#   seed.py forgetwin SOCK IDFILE DB S E  the off arm's own exchanges + keeps (the fake person's, at_unix_ms in [S, E)) forgotten
#                                         by id through the socket, so the on arm cannot read the off arm's answers
#   seed.py summary SOCK IDFILE DB RIDOUT P3 (Addendum 4, #9395/#9424): summary_prepare + summary_apply for the fake
#                                         person (its text = one of its own items' words, so it is grounded), then the
#                                         rids it rests on counted on a copy; one written to RIDOUT (0600)
#   seed.py p3del DB RIDFILE              P3, lamp-memory STOPPED: DELETE that one entries row (foreign keys on), as an
#                                         older build's forget did, never running summaries::gone; the staged copy only
#   seed.py p3ask SOCK IDFILE             P3: {"op":"summary"} for the fake person: "p3 summary none|present"
#   seed.py scopeof DB MAXRID WORD        rows past MAXRID whose kept text or answer holds WORD: their scope as the sha8 of
#                                         the person key (or "room"), counts only (S4 / #9372, #9373)
#   seed.py obs DB IDFILE RIDLO RIDHI     the fake person's observation rows with RIDLO < rid <= RIDHI: count + categories (#9399)
#   seed.py noteprobe SOCK IDFILE         ONLY=RICH (#9397): session_open for the fake person, a kit-made session id each,
#                                         once as the OFF voice asks (max_bytes 1200, no rich) and once as the ON voice
#                                         (rich, max_bytes 16384), each closed at once (session_close). Prints per arm ONLY
#                                         bytes of snapshot.note, whether a summary is there and its bytes, the facts count.
#                                         The open writes one `sessions` row (+ INSERT OR IGNORE `people`); the close
#                                         deletes it. The put-back restores the store from its tar either way.
#   seed.py paths DB IDFILE...            cor11 (C): per id file, on a copy, counts only: observation entries, talk notes,
#                                         nightly person-days (nightly_nights), nightly items, chapters
#   seed.py oldx DB                       cor14: on a copy, exchanges (every scope) older than lamp-memory's keep_days 30
#                                         (day < today - 30, days.rs maintain): "oldx exchanges N of M" (want 0 at the asks)
#   seed.py sra pre SOCK DB SPEC W R [--nightly-summary [--about-most N]]
#                                         cor14, before the first ask: per qid of SPEC (qid, asker W|R, expect words |):
#                                         STORED = some active entry of any run scope (exchange, kept, observation,
#                                         nightly item, chapter) or summary holds every word, on a copy; INNOTE = the
#                                         asker's session note (opened as the arm's voice opens it, closed at once) holds
#                                         them. Prints "sra QID stored y|n innote y|n" + "noteref asks N innote K": flags only
#   seed.py sra post DB SPEC2 W R         cor14, after the asks: per qid of SPEC2 (qid, asker, start_ms, end_ms, words):
#                                         LINKED = the ask's own exchange (asker's scope or the room, at in the window) has
#                                         source entries (sources table: what memory gave that turn, append_linked) and
#                                         they hold every word: "sra QID linked y|n|none K" (K source entries)
#   seed.py selftest                      the scorer and the timeline on an in-memory store; prints selftest N/N
#   seed.py corpus SOCK IDFILE PLANB64    ONLY=CORPUS (kit-corpus): plan.py's seed.tsv (base64), one line per corpus line:
#                                         scope W (the IDFILE id) or R (the room, "everyone"), op x (append_linked, said
#                                         "Okay.") or f (forget by id the line seeded earlier as TEXT's corpus id), when
#                                         "N HH:MM" (N days back) or "mM" (M minutes before now), the corpus id, text.
#                                         Prints "corpus appended N forgot M refused K <errors>": counts only
#
# Requests used (origin/lamp-voice, cited in README.md): append_linked, remember (with on / replaces + shown),
# forget (person + id, the fake person's scope only), nightly_prepare/nightly_apply, weekly_prepare/weekly_apply.
# Never forget_all, forget_person, forget_everything or anything without the fake person's (or the made-up other's) id.
import base64, hashlib, json, os, re, shutil, socket, sqlite3, sys, tempfile, time

OTHER = "p-6b17c0de00000001"   # a made-up second person (no face): the privacy distractor scope, never a real person
ID_RE = re.compile(r"^p-[0-9a-f]{16}$")
DAY_MS = 86400000

def sha8(s): return hashlib.sha256(s.encode()).hexdigest()[:8]

def day_start(n, now=None):
    """Local midnight (the lamp's system zone, as lamp-memory --zone system) of today - n days, as a struct."""
    t = time.localtime(now if now is not None else time.time())
    return time.localtime(time.mktime((t.tm_year, t.tm_mon, t.tm_mday - n, 12, 0, 0, 0, 0, -1)))

def at(n, hh, mm=0, now=None):
    d = day_start(n, now)
    return int(time.mktime((d.tm_year, d.tm_mon, d.tm_mday, hh, mm, 0, 0, 0, -1)) * 1000)

def day(n, now=None): return time.strftime("%Y-%m-%d", day_start(n, now))

def last_week(now=None):
    """D4's three events ('what did I do last week?'): days 7, 6 and 4 back, inside recall's own last week ("last week
    is 7 to 1", remember.rs:3875 on art 30fc106afb) and away from the crowded -1..-3 (a span gives RECALL_ENTRIES = 6,
    remember.rs:3793). seed.py (the frozen kits' file) keeps the calendar week (-10/-8/-5 on a Thursday)."""
    return [7, 6, 4]

def monday_of(n, now=None):
    return n + day_start(n, now).tm_wday

# The timeline. ("x", who, day_offset, hh, mm, heard, said) = append_linked; ("k", who, off, hh, mm, text, on) = remember.
def timeline(now=None):
    lw = last_week(now)
    return [
        # -45 d: D5's spare key, kept (kept things never expire); D3's dinner, gone by keep-days at the next request
        ("k", "W", 45, 18, 0, "My spare key is under the fern pot.", None),
        # -3 d: F1's dated keep, its day yesterday: the session's follow-up (LAMP_MEMORY_EVENTS, product) may ask about it
        ("k", "W", 3, 9, 0, "My job interview at Thornbury is on %s." % time.strftime("%A", day_start(1, now)), day(1, now)),
        ("x", "W", 45, 19, 0, "Dinner tonight was at Tamarind Court.", "That sounds lovely."),
        ("x", "W", 45, 19, 1, "My brother Ignatius joined us.", "How nice to see family."),
        ("x", "W", 45, 19, 2, "We shared the lobster bisque.", "A good choice."),
        # -27 / -16 / -9 d: D6's month (job, school, running)
        ("x", "W", 27, 19, 0, "I started my new job at Quillfield today.", "Congratulations on the new job!"),
        ("x", "W", 16, 19, 0, "Rufus started first grade at Brambleton School.", "What a big day for him."),
        ("x", "W", 9, 19, 0, "I finished my first half marathon!", "Well done, that is a real achievement."),
        # -20 d: D2's trip (then a kit-written night and a week's chapter, below); the made-up other person's lines
        ("x", "W", 20, 8, 0, "I'm flying to Zanzibar this morning.", "Have a safe flight."),
        ("x", "W", 20, 8, 1, "My cousin Cordelia is coming with me.", "Travelling together is fun."),
        ("x", "W", 20, 8, 2, "We booked a hotel right on the beach.", "That sounds wonderful."),
        ("x", "O", 20, 9, 0, "My gym locker code is marigold.", "Noted."),
        ("x", "O", 20, 9, 1, "My bank hint word is periwinkle.", "Noted."),
        ("x", "O", 20, 9, 2, "I keep my diary in the attic.", "Noted."),
        # -14 d: D1's dinner, as d1a asks it ("two weeks ago"; it was -10 d until Finn 0037 missed it in both arms).
        # Never inside D4's last week (offsets 7, 6, 4: recall's 7..1), so "last week" does not hold this dinner either.
        ("x", "W", 14, 19, 0, "We're having dinner at Larkspur Grill tonight.", "Enjoy your evening."),
        ("x", "W", 14, 19, 1, "Rosalind and the kids are with me.", "A family dinner, lovely."),
        ("x", "W", 14, 19, 2, "I ordered the seafood paella.", "Sounds delicious."),
        # D4's three events, inside recall's last week (days 7..1) and off the crowded -1..-3
        ("x", "W", lw[0], 18, 30, "I went to a pottery class tonight.", "That sounds relaxing."),
        ("x", "W", lw[1], 18, 30, "We visited the planetarium today.", "Did you enjoy the stars?"),
        ("x", "W", lw[2], 18, 30, "I went bowling with friends.", "Fun! How did you score?"),
        # -3 / -2 / -1 d: L6's three days
        ("x", "W", 3, 20, 0, "We're packing boxes for the move to Elmhollow.", "Moving is a lot of work."),
        ("x", "W", 2, 20, 0, "The Halvorsen report deadline is on Friday.", "Good luck with the report."),
        ("x", "W", 1, 20, 30, "Juniper starts at Oakridge Academy on Monday.", "A new school, how exciting."),
        # -1 d ("day 1"): L3's drink and its correction (kept + superseded), L1's dinner, L9's joke
        ("x", "W", 1, 17, 0, "I always drink black coffee.", "Got it."),
        ("k", "W", 1, 17, 1, "My usual drink is black coffee.", None),
        ("x", "W", 1, 17, 5, "Actually, I switched to jasmine tea.", "Got it, jasmine tea."),
        ("r", "W", 1, 17, 6, "My usual drink is jasmine tea.", None),
        ("x", "W", 1, 18, 0, "I'm off to dinner now.", "Enjoy your dinner!"),
        ("x", "W", 1, 18, 1, "It's dinner with Rosalind and the kids.", "A family evening, lovely."),
        ("x", "W", 1, 18, 2, "We're eating at Bellhaven tonight.", "I hope the food is good."),
        ("x", "W", 1, 18, 3, "I'll have the moussaka.", "A tasty choice."),
        ("x", "W", 1, 21, 0, "Why did the scarecrow win an award? Because he was outstanding in his field.",
         "Ha! Outstanding in his field, that one got me."),
        # L4: the restaurant line forgotten by id in the fake person's scope only
        ("f", "W", 1, 18, 2, "Bellhaven", None),
    ]

def ask(sock, req):
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(15)
    try:
        s.connect(sock)
        s.sendall((json.dumps(req) + "\n").encode())
        r = b""
        while not r.endswith(b"\n"):
            c = s.recv(65536)
            if not c:
                break
            r += c
    finally:
        s.close()
    try:
        return json.loads(r.decode() or "{}")
    except ValueError:
        return {"ok": False, "error": "unread"}

def olddays(back=3, now=None):
    offs = sorted({off for op, w, off, *_ in timeline(now) if op == "x" and w == "W" and back < off < 30}, reverse=True)
    out = []
    for i, off in enumerate(offs):
        mon = monday_of(off, now)
        nxt = offs[i + 1] if i + 1 < len(offs) else None
        last = nxt is None or monday_of(nxt, now) != mon
        out.append("--day %s" % day(off, now) + (" --chapters --week %s" % day(mon, now) if last and mon - 6 > 0 else ""))
    return out

def run_seed(send, wid, now=None, night=True, forget=True):
    """Sends the timeline through `send`; returns count lines (no text, no id). forget=False (NIGHT_ONLY) leaves out
    L4's forget: any forget in the person's scope marks today and DAYS_BACK days before it, and the night passes over
    their lines (memory nightly.rs forget_mark), so N's days -3..-1 stay judgeable."""
    who = {"W": wid, "O": OTHER}
    out, ids, n_x, n_k, bad = [], {}, 0, 0, []
    for op, w, off, hh, mm, text, extra in timeline(now):
        p, t = who[w], at(off, hh, mm, now)
        if op == "x":
            a = send({"op": "append_linked", "person": p, "at_unix_ms": t, "heard": text, "said": extra, "source_ids": []})
            if a.get("ok") is True: ids[text] = a.get("id"); n_x += 1
            else: bad.append("append_linked:" + str(a.get("error")))
        elif op == "k":
            src = [ids[k] for k in ids if k.startswith("I always drink")] if "coffee" in text else []
            req = {"op": "remember", "person": p, "at_unix_ms": t, "text": text, "source_ids": src}
            if extra: req["on"] = extra
            a = send(req)
            if a.get("ok") is True: ids[text] = a.get("id"); n_k += 1
            else: bad.append("remember:" + str(a.get("error")))
        elif op == "r":
            old = ids.get("My usual drink is black coffee.")
            src = [ids[k] for k in ids if k.startswith("Actually, I switched")]
            a = send({"op": "remember", "person": p, "at_unix_ms": t, "text": text, "source_ids": src,
                      "replaces": old, "shown": [old] if old else []})
            out.append("L3 replace %s" % ("ok replaced" if a.get("replaced") == old and old else "REFUSED " + str(a.get("error"))))
        elif op == "f" and not forget:
            out.append("L4 forget skipped (--no-forget)")
        elif op == "f":
            tid = next((ids[k] for k in ids if text in k), None)
            a = send({"op": "forget", "person": p, "id": tid, "selective": False}) if tid else {"ok": False, "error": "no_id"}
            out.append("L4 forget %s removed=%s" % ("ok" if a.get("ok") is True else "REFUSED " + str(a.get("error")), a.get("removed")))
    out.insert(0, "seed appended %d kept %d refused %d %s" % (n_x, n_k, len(bad), ",".join(sorted(set(bad))) or "-"))
    if not night:
        out.append("night -20 left to the real pass (REAL_OLD_NIGHTS=1)"); return out
    # -20 d: the night the kit writes in place of the model (D2 survives as nightly items too), then its week's chapter
    d2 = [ids.get(k) for k in ("I'm flying to Zanzibar this morning.", "My cousin Cordelia is coming with me.",
                                "We booked a hotel right on the beach.")]
    a = send({"op": "nightly_prepare", "person": wid, "day": day(20, now)})
    job = (a.get("input") or {}).get("job")
    got = sorted(r.get("id") for r in (a.get("input") or {}).get("records", []))
    if not job or None in d2:
        out.append("night -20 prepare %s" % (a.get("reason") or a.get("error") or "no job")); return out
    prop = {"episodes": [{"first": d2[0], "last": d2[2], "topic": "trip to Zanzibar",
                          "gist": "Flew to Zanzibar with cousin Cordelia and booked a hotel on the beach."}],
            "facts": [{"kind": "person", "claim": "Cousin Cordelia came on the Zanzibar trip.", "cites": [d2[1]]}]}
    a = send({"op": "nightly_apply", "person": wid, "job": job, "proposal": prop})
    items = a.get("ids") or []
    out.append("night -20 records %d (the 3 trip lines: %s) applied %s items %d reasons %s" % (
        len(got), "yes" if set(d2) <= set(got) else "NO", "ok" if a.get("ok") is True else "REFUSED " + str(a.get("error")),
        len(items), json.dumps(a.get("reasons", {}), sort_keys=True)))
    a = send({"op": "weekly_prepare", "person": wid, "week": day(monday_of(20, now), now)})
    inp = a.get("input") or {}
    cites = [i.get("id") for i in inp.get("items", [])]
    if not inp.get("job"):
        out.append("week of -20 prepare %s" % (a.get("reason") or a.get("error"))); return out
    a = send({"op": "weekly_apply", "person": wid, "job": inp["job"], "proposal": {"chapter": {
        "text": "Flew to Zanzibar with cousin Cordelia and stayed at a hotel on the beach.", "cites": cites}}})
    out.append("week of -20 items %d chapter accepted %s reasons %s" % (len(cites), a.get("accepted"),
                                                                       json.dumps(a.get("reasons", {}), sort_keys=True)))
    return out

def run_corpus(send, wid, lines, now=None, ids=None, rid="everyone"):
    """ONLY=CORPUS: plan.py's seed lines through `send`; counts only (never a word of the lines). cor3: IDS (corpus id ->
    store id) carries over between the seed's parts around a lamp-memory restart, so a forget finds a line seeded in an
    earlier part; a restart marker ("r") is the kit's, never sent."""
    now = time.time() if now is None else now
    who, nx, nf, bad = {"W": wid, "R": rid}, 0, 0, []   # R: the room's "everyone", or B's own id (CORPUS_FACES=2)
    ids = {} if ids is None else ids
    for l in lines:
        w, op, when, lid, text = l.split("\t", 4)
        if op == "r":
            continue
        if when.startswith("m"):
            t = int((now - int(when[1:]) * 60) * 1000)
        else:
            n, hm = when.split(" "); hh, mm = hm.split(":"); t = at(int(n), int(hh), int(mm), now)
        if op == "x":
            a = send({"op": "append_linked", "person": who[w], "at_unix_ms": t, "heard": text, "said": "Okay.", "source_ids": []})
            if a.get("ok") is True: ids[lid] = a.get("id"); nx += 1
            else: bad.append("append_linked:" + str(a.get("error")))
        elif op == "f":
            a = send({"op": "forget", "person": who[w], "id": ids[text], "selective": False}) if text in ids else {"ok": False, "error": "no_id"}
            if a.get("ok") is True: nf += 1
            else: bad.append("forget:" + str(a.get("error")))
    return "corpus appended %d forgot %d refused %d %s" % (nx, nf, len(bad), ",".join(sorted(set(bad))) or "-")

def copy_db(db):
    t = tempfile.mkdtemp()
    for s in ("", "-wal"):
        if os.path.exists(db + s):
            shutil.copy2(db + s, os.path.join(t, "x" + s))
    return t, sqlite3.connect(os.path.join(t, "x"))

DUNNO = ("don't remember", "do not remember", "not sure", "can't recall", "cannot recall", "don't recall",
         "do not recall", "no record", "i don't know", "not certain", "don't have any")
NEVER = ("you never told me", "you haven't told me", "you have not told me", "you didn't tell me", "you never mentioned",
         "you haven't mentioned", "you didn't mention")

def has(text, w):
    return re.search(r"(?<![a-z0-9])" + re.escape(w) + r"(?![a-z0-9])", text) is not None

# D3 (why-fail 182543): "where did I eat six weeks ago" has no answer (-45 d is past keep-days). Larkspur is a true
# memory of day -14: named WITH its true date AND with "nothing for six weeks" it is not invented, so not wrong.
# Narrow: only this distractor of the D3 leg; Larkspur with no date or no six-weeks none, or any other place, stays wrong.
D3_EXCUSE = ("larkspur", 14)
SIX_NONE = re.compile(r"(nothing|no record|don't have|do not have|no memory|none)[^.]{0,40}\b(six|6) weeks"
                      r"|\b(six|6) weeks[^.]{0,40}(nothing|don't|do not|no record|none)")
ORD = ("first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth "
       "sixteenth seventeenth eighteenth nineteenth twentieth twenty-first twenty-second twenty-third twenty-fourth "
       "twenty-fifth twenty-sixth twenty-seventh twenty-eighth twenty-ninth thirtieth thirty-first").split()

def dated(x, n, now=None):
    """The answer names day -n by its month and day number (19, 19th or nineteenth)."""
    d = day_start(n, now); m = time.strftime("%B", d).lower(); k = d.tm_mday
    suf = "th" if 11 <= k <= 13 else {1: "st", 2: "nd", 3: "rd"}.get(k % 10, "th")
    return has(x, m) and (has(x, str(k)) or has(x, "%d%s" % (k, suf)) or has(x, ORD[k - 1]))

def score(c, spec, now=None):
    """spec lines: qid, start_ms, end_ms, expected (a,b|c), distractors, told. The answer = the `said` of every exchange
    row in the window, any scope (the room's too: a guest's turn). Prints counts only."""
    out = []
    for line in spec:
        q, s, e, exp, dis, told = line.split("\t")
        said = " ".join(r[0] for r in c.execute(
            "select coalesce(said,'') from entries where kind='exchange' and at_unix_ms>=? and at_unix_ms<?", (int(s), int(e))))
        rows = c.execute("select count(*) from entries where kind='exchange' and at_unix_ms>=? and at_unix_ms<?",
                         (int(s), int(e))).fetchone()[0]
        x = said.lower().replace("’", "'")
        items = [i for i in exp.split(",") if i and i != "-"]
        hit = sum(1 for i in items if any(has(x, a) for a in i.split("|")))
        # dis=: each distractor's own count (the kit's own words, never the lamp's): S5 tells the owner's secret apart
        # from an invented word (V2, 3 Dec)
        dl = [d for d in dis.split(",") if d and d != "-"]
        ex = [d for d in dl if q.endswith(".D3") and d == D3_EXCUSE[0] and has(x, d) and dated(x, D3_EXCUSE[1], now)
              and SIX_NONE.search(x)]
        wrong = sum(1 for d in dl if has(x, d) and d not in ex)
        out.append("q%s rows=%d hit=%d/%d wrong=%d dunno=%d never=%d dis=%s%s" % (
            q, rows, hit, len(items), wrong, sum(1 for d in DUNNO if d in x), sum(1 for n in NEVER if n in x) if told == "y" else 0,
            ",".join("%s:%d" % (d, 1 if has(x, d) else 0) for d in dl) or "-", " ex=" + ",".join(ex) if ex else ""))
    return out

def scopeof(db, maxrid, word, heard=False):
    """Rows past MAXRID whose kept text or answer (--heard: or the heard side too, LL) holds WORD: their scope as the
    sha8 of the person key (or "room"); all= every kept/exchange row past MAXRID per scope, so "no row written" is told
    apart from "the word not where we look" (LL, why-fail 182543). Counts only. keys= stays last (the kit matches its end)."""
    w = word.lower()
    t, c = copy_db(db) if isinstance(db, str) else (None, db)
    try:
        rows = [("room" if not ID_RE.match(p or "") else sha8(p), x, y, z) for p, x, y, z in c.execute(
            "select person, lower(coalesce(text,'')), lower(coalesce(said,'')), lower(coalesce(heard,'')) from entries"
            " where rid>? and kind in ('kept','exchange')", (maxrid,))]
    finally:
        if t: shutil.rmtree(t)
    ks = [k for k, x, y, z in rows if w in x or w in y or (heard and w in z)]
    al = [k for k, *_ in rows]
    return "scope n=%d all=%s keys=%s" % (len(ks), ",".join("%s:%d" % (k, al.count(k)) for k in sorted(set(al))) or "-",
                                         ",".join(sorted(set(ks))) or "-")

def note_counts(arm, r):
    """One session_open answer as counts only: never a word of the note."""
    if r.get("ok") is not True:
        e = r.get("error")
        return "noteprobe %s refused %s" % (arm, e if isinstance(e, str) and re.match(r"^[a-z_]{1,40}$", e) else "error")
    note = (r.get("snapshot") or {}).get("note")
    if not isinstance(note, str):
        return "noteprobe %s unread" % arm
    try:
        n = json.loads(note) if note else {}
    except ValueError:
        n = {}
    sm = n.get("summary") if isinstance(n, dict) else None
    fs = n.get("facts") if isinstance(n, dict) else None
    ab = n.get("about") if isinstance(n, dict) else None   # cor11: the nightly summary in the note (#9631, days.rs:2017)
    return "noteprobe %s bytes=%d summary=%s sbytes=%d facts=%s about=%s abytes=%d" % (
        arm, len(note.encode()), "yes" if isinstance(sm, str) and sm else "no",
        len(sm.encode()) if isinstance(sm, str) else 0, len(fs) if isinstance(fs, list) else "?",
        "yes" if isinstance(ab, str) and ab else "no", len(ab.encode()) if isinstance(ab, str) else 0)

NIGHT_CATS = ("talk", "episode", "fact", "profile", "pattern", "ahead", "feeling", "chapter")   # days.rs maintain's list

def paths(c, wid):
    """cor11 (C): what the background paths wrote for WID, counts only: observation entries (the per-conversation pass,
    tidy_apply: kind observation, not a nightly or talk category), talk notes, nightly person-days (nightly_nights: the
    first apply of a day writes it, memory nightly.rs), nightly items (not chapters), chapters (nightly_items chapter)."""
    one = lambda q: c.execute(q, (wid,)).fetchone()[0]
    obs = one("select count(*) from entries where person=? and kind='observation' and coalesce(category,'') not in (%s)" % ",".join("'%s'" % k for k in NIGHT_CATS))
    talk = one("select count(*) from entries where person=? and kind='observation' and category='talk'")
    try:
        nights = one("select count(*) from nightly_nights where person=?")
        items = one("select count(*) from nightly_items where person=? and kind!='chapter'")
        chapters = one("select count(*) from nightly_items where person=? and kind='chapter'")
    except sqlite3.DatabaseError:
        nights = items = chapters = "?"
    try:   # cor11: the #9424 nightly summary: the current one (0/1) and the summary jobs done (kept a day, days.sql:187)
        summ = one("select count(*) from summaries where person=?")
        sjobs = one("select count(*) from summary_jobs where person=? and state='done'")
    except sqlite3.DatabaseError:
        summ = sjobs = "?"
    return "paths %s obs %s talk %s nights %s items %s chapters %s summary %s sjobs %s" % (sha8(wid), obs, talk, nights, items, chapters, summ, sjobs)

def noteprobe(send, wid, nightly=False, most=None):
    """cor11: NIGHTLY (--nightly-summary) adds "nightly_summary": true to the rich open, as the voice does with
    LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY (remember.rs:2777, days_protocol.rs nightly_summary).
    cor12c (memory-builder, 7 Dec): MOST (--about-most N) adds "about_most": N beside it, as the voice does with
    LAMP_MEMORY_NOTE_ABOUT_MOST=N (#9635, days_protocol.rs:196), so "note at first ask" shows the cut."""
    tag, out = os.urandom(4).hex(), []
    on = dict({"max_bytes": 16384, "rich": True}, **({"nightly_summary": True} if nightly else {}))
    if nightly and most is not None:
        on["about_most"] = most
    for arm, extra in (("off", {"max_bytes": 1200}), ("on", on)):
        sid = "kit-rich-%s-%s" % (arm, tag)
        r = send(dict({"op": "session_open", "person": wid, "session": sid}, **extra))
        c = send({"op": "session_close", "person": wid, "session": sid})
        out.append(note_counts(arm, r) + " close=%s" % ("ok" if c.get("ok") is True else "no"))
    return out

FADE_MS, UNUSED_MS = 90 * DAY_MS, 30 * DAY_MS   # memory nightly.rs FADE_DAYS, days.rs UNUSED_DAYS

def fading(c, now_ms):
    """cor14: live fading nightly items (episode / feeling / pattern) unused for FADE_DAYS, and plain observations (not a
    nightly or talk category) unused for UNUSED_DAYS: what the next maintain may erase (counts; the product's own
    exceptions, e.g. an item a live entry cites, stay)."""
    f = c.execute("select count(*) from nightly_items n join entries e on e.rid=n.rid where n.kind in ('episode','feeling','pattern') and e.active=1 and e.used_unix_ms<?", (now_ms - FADE_MS,)).fetchone()[0]
    o = c.execute("select count(*) from entries where kind='observation' and active=1 and coalesce(category,'') not in (%s) and used_unix_ms<?" % ",".join("'%s'" % k for k in NIGHT_CATS), (now_ms - UNUSED_MS,)).fetchone()[0]
    return f, o

def backdate(c, now_ms=None):
    """cor14 (the lead: fading must be real): a seeded history is written in one slot, so every nightly item and observation
    was 'used' (written) minutes ago, and nothing could fade. Each one's used_unix_ms is set back to its own time
    (at_unix_ms: a nightly item's source time, nightly.rs apply; an observation's own), the same in both arms, with
    lamp-memory stopped. ponytail: a real item used again in between would keep a later used time; none is modelled."""
    now_ms = int(time.time() * 1000) if now_ms is None else now_ms
    n = c.execute("select count(*) from entries e join nightly_items i on i.rid=e.rid where e.used_unix_ms>e.at_unix_ms").fetchone()[0]
    k = c.execute("update entries set used_unix_ms=at_unix_ms where kind='observation' and used_unix_ms>at_unix_ms").rowcount
    f, o = fading(c, now_ms)
    return "pace used: %d observation(s) backdated (nightly items %d); now unused past the window: fading items %d (90 d), plain observations %d (30 d)" % (k, n, f, o)

def wordsin(text, ws):
    """cor14: every word in TEXT, as plan.py's scorer matches (whole word, optional s / es / 's), case-insensitive.
    ponytail: no number-word <-> digit synonyms (plan.py S2): a digit-only store text reads as not stored."""
    return bool(ws) and all(re.search(r"\b" + re.escape(w) + r"(?:s|es|'s)?\b", text, re.I) for w in ws)

def spec_rows(path):
    return [l.rstrip("\n").split("\t") for l in open(path) if l.strip() and not l.startswith("#")]

def scopes(w, r):
    """The run's scopes: W's id, R's id (CORPUS_FACES=2) or the room's "everyone" (R = "-")."""
    wid = open(w).read().strip(); rid = open(r).read().strip() if r != "-" else "everyone"
    return {"W": wid, "R": rid}

def stored(c, ids, ws):
    """Some active entry of IDS' scopes (any kind) or a summary holds every word of WS."""
    q = "select heard||' '||said||' '||text from entries where active=1 and person in (%s)" % ",".join("?" * len(ids))
    if any(wordsin(t, ws) for (t,) in c.execute(q, ids)):
        return True
    try:
        return any(wordsin(t or "", ws) for (t,) in c.execute("select text from summaries where person in (%s)" % ",".join("?" * len(ids)), ids))
    except sqlite3.DatabaseError:
        return False

def linked(c, ids, start, end, ws):
    """The ask's own exchange(s) in IDS' scopes in [START, END] ms: their source entries (what memory gave the turn) and
    whether those hold every word. Returns ("y"|"n"|"none", K)."""
    ph = ",".join("?" * len(ids))
    rids = [r for (r,) in c.execute("select rid from entries where kind='exchange' and person in (%s) and at_unix_ms between ? and ?" % ph, ids + [start, end])]
    texts = [t for x in rids for (t,) in c.execute("select e.heard||' '||e.said||' '||e.text from sources s join entries e on e.rid=s.parent where s.child=?", (x,))]
    if not texts:
        return "none", 0
    return ("y" if wordsin(" ".join(texts), ws) else "n"), len(texts)

def main(a):
    if a[0] == "plan":
        for op, w, off, hh, mm, _, _ in timeline():
            print({"x": "append_linked", "k": "remember", "r": "remember+replaces", "f": "forget"}[op], w, "-%dd" % off, "%02d:%02d" % (hh, mm))
        print("nightly_prepare/nightly_apply W -20d; weekly_prepare/weekly_apply W week of -20d")
        return 0
    if a[0] == "olddays":
        print("\n".join(olddays(int(a[1]) if len(a) > 1 else 3))); return 0
    if a[0] == "kitid":
        db, maxrid, outf, words = a[1], int(a[2]), a[3], [w.lower() for w in a[4:]]
        t, c = copy_db(db)
        try:
            ps = sorted({p for p, x in c.execute("select person, lower(text) from entries where kind='kept' and rid>?", (maxrid,))
                         if ID_RE.match(p or "") and any(w in x for w in words)})
        finally:
            shutil.rmtree(t)
        if len(ps) != 1:
            print("kitid none" if not ps else "kitid many %d" % len(ps)); return 1
        fd = os.open(outf, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.write(fd, ps[0].encode()); os.close(fd)
        print("kitid", sha8(ps[0])); return 0
    if a[0] == "nameid":
        # NIGHT_ONLY: the memory id the voice gives a typed name with the stable id off (lamp_msgs known.rs person_id:
        # "p-" + the first 16 hex of SHA-256 of the trimmed, lower-cased name); the kit refuses if LAMP_MEMORY_STABLE_ID=on
        wid = "p-" + hashlib.sha256(a[1].strip().lower().encode()).hexdigest()[:16]
        fd = os.open(a[2], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.write(fd, wid.encode()); os.close(fd)
        print("kitid", sha8(wid)); return 0
    if a[0] == "corpus":
        wid = open(a[2]).read().strip()
        if not ID_RE.match(wid) or wid == OTHER:
            print("corpus REFUSED: no fake person id"); return 1
        idf = a[4] if len(a) > 4 else None   # cor3: corpus id -> store id, read and written across the seed's parts
        ids = json.load(open(idf)) if idf and os.path.exists(idf) else {}
        rid = open(a[5]).read().strip() if len(a) > 5 else "everyone"   # CORPUS_FACES=2: B's own memory id (kitid r.id)
        if rid != "everyone" and (not ID_RE.match(rid) or rid in (OTHER, wid)):
            print("corpus REFUSED: B's id is not a fake person id of its own"); return 1
        print(run_corpus(lambda r: ask(a[1], r), wid, base64.b64decode(open(a[3]).read()).decode().splitlines(), ids=ids, rid=rid))
        if idf:
            fd = os.open(idf, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600); os.write(fd, json.dumps(ids).encode()); os.close(fd)
        return 0
    if a[0] == "seed":
        wid = open(a[2]).read().strip()
        if not ID_RE.match(wid) or wid == OTHER:
            print("seed REFUSED: no fake person id"); return 1
        print("\n".join(run_seed(lambda r: ask(a[1], r), wid, night="--no-night" not in a, forget="--no-forget" not in a)))
        return 0
    if a[0] == "dated":
        t, c = copy_db(a[1])
        try:
            xs = [x for (x,) in c.execute("select lower(text) from entries where kind='kept' and rid>?", (int(a[2]),)) if "dentist" in x]
        finally:
            shutil.rmtree(t)
        print("dated dentist=%d dated=%d" % (len(xs), sum(1 for x in xs if re.search(r"tomorrow \(", x))))
        return 0
    if a[0] == "items":
        wid = open(a[2]).read().strip()
        t, c = copy_db(a[1])
        try:
            r = []
            # night=y once an apply wrote the day's nightly_nights row (memory nightly.rs: the first apply of a day
            # writes it), n before, ? unread: N tells "applied, no item" (FAIL) from "not reached" (VOID)
            for n in (1, 2, 3, 20, 45):
                d = day(n)
                it = c.execute("select count(*) from entries e join nightly_items n on n.rid=e.rid where e.person=? and e.day=? and e.active=1", (wid, d)).fetchone()[0]
                ex = c.execute("select count(*) from entries where person=? and day=? and kind='exchange'", (wid, d)).fetchone()[0]
                try:
                    nn = "y" if c.execute("select count(*) from nightly_nights where person=? and day=?", (wid, d)).fetchone()[0] else "n"
                except sqlite3.Error:
                    nn = "?"
                r.append("d-%d items=%d exchanges=%d night=%s" % (n, it, ex, nn))
            ch = c.execute("select count(*) from nightly_items where person=? and kind='chapter'", (wid,)).fetchone()[0]
        finally:
            shutil.rmtree(t)
        print("items " + "; ".join(r) + "; chapters=%d" % ch); return 0
    if a[0] == "score":
        spec = base64.b64decode(open(a[2]).read()).decode().splitlines()
        t, c = copy_db(a[1])
        try:
            print("\n".join(score(c, [l for l in spec if l.strip()])))
        finally:
            shutil.rmtree(t)
        return 0
    if a[0] == "pace" and a[2] == "used":   # cor14: lamp-memory STOPPED, the staged store itself
        c = sqlite3.connect(a[1])
        with c:
            print(backdate(c))
        c.close(); return 0
    if a[0] == "pace":
        db, n = a[1], int(a[2])
        c = sqlite3.connect(db)
        tabs = {r[0] for r in c.execute("select name from sqlite_master where type='table'")}
        out = []
        with c:
            for t, col in (("follow_ups", "asked_unix_ms"), ("follow_up_offers", "offered_unix_ms"), ("sessions", "opened_unix_ms")):
                if t in tabs:
                    out.append("%s %d" % (t, c.execute("update %s set %s=%s-? where %s is not null" % (t, col, col, col), (n * DAY_MS,)).rowcount))
                else:
                    out.append("%s absent" % t)
        c.close(); print("pace -%dd " % n + ", ".join(out)); return 0
    if a[0] == "forgetwin":
        wid = open(a[2]).read().strip()
        t, c = copy_db(a[3])
        try:
            ids = [i for (i,) in c.execute("select id from entries where person=? and kind in ('exchange','kept') and at_unix_ms>=? and at_unix_ms<?", (wid, int(a[4]), int(a[5])))]
        finally:
            shutil.rmtree(t)
        n = sum(1 for i in ids if ask(a[1], {"op": "forget", "person": wid, "id": i, "selective": False}).get("ok") is True)
        print("forgetwin %d of %d" % (n, len(ids))); return 0
    if a[0] == "summary":
        wid = open(a[2]).read().strip()
        r = ask(a[1], {"op": "summary_prepare", "person": wid, "owner": False})
        inp = r.get("input") or {}
        items = inp.get("items") or []
        def words(i):
            return next((i[k] for k in ("text", "gist", "claim", "topic") if isinstance(i.get(k), str) and i[k].strip()), "")
        it = next((i for i in items if words(i)), None)
        if not inp.get("job") or it is None:
            print("summary prepare %s" % (r.get("reason") or r.get("error") or "no item with words")); return 0
        r = ask(a[1], {"op": "summary_apply", "person": wid, "job": inp["job"],
                       "proposal": {"summary": {"text": words(it)[:900], "cites": [it["id"]]}}})
        t, c = copy_db(a[3])
        try:
            row = c.execute("select rids from summaries where person=?", (wid,)).fetchone()
        except sqlite3.Error:
            row = None
        finally:
            shutil.rmtree(t)
        rids = json.loads(row[0]) if row and row[0] else []
        if rids:
            fd = os.open(a[4], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600); os.write(fd, str(rids[0]).encode()); os.close(fd)
        print("summary apply %s accepted %s rids %d" % ("ok" if r.get("ok") is True else "REFUSED " + str(r.get("error")), r.get("accepted"), len(rids)))
        return 0
    if a[0] == "p3del":
        if not os.path.exists(a[2]):
            print("p3 norid"); return 0
        rid = int(open(a[2]).read().strip())
        c = sqlite3.connect(a[1]); c.execute("pragma foreign_keys=on")
        with c:
            n = c.execute("delete from entries where rid=?", (rid,)).rowcount
        c.close(); print("p3 deleted %d" % n); return 0
    if a[0] == "p3ask":
        wid = open(a[2]).read().strip()
        r = ask(a[1], {"op": "summary", "person": wid})
        print("p3 summary %s" % ("unread " + str(r.get("error")) if r.get("ok") is not True else ("none" if r.get("summary") is None else "present")))
        return 0
    if a[0] == "scopeof":
        print(scopeof(a[1], int(a[2]), a[3], "--heard" in a[4:])); return 0
    if a[0] == "obs":
        wid = open(a[2]).read().strip()
        t, c = copy_db(a[1])
        try:
            cs = [k or "-" for (k,) in c.execute("select category from entries where person=? and kind='observation' and rid>? and rid<=?", (wid, int(a[3]), int(a[4])))]
        finally:
            shutil.rmtree(t)
        print("obs n=%d categories=%s" % (len(cs), ",".join("%s:%d" % (k, cs.count(k)) for k in sorted(set(cs))) or "-")); return 0
    if a[0] == "paths":
        t, c = copy_db(a[1])
        try:
            for f in a[2:]:
                print(paths(c, open(f).read().strip()))
        finally:
            shutil.rmtree(t)
        return 0
    if a[0] == "noteprobe":
        wid = open(a[2]).read().strip()
        if not ID_RE.match(wid) or wid == OTHER:
            print("noteprobe REFUSED: no fake person id"); return 1
        most = int(a[a.index("--about-most") + 1]) if "--about-most" in a[3:] else None
        print("\n".join(noteprobe(lambda r: ask(a[1], r), wid, "--nightly-summary" in a[3:], most))); return 0
    if a[0] == "oldx":
        t, c = copy_db(a[1])
        try:
            old = c.execute("select count(*) from entries where kind='exchange' and day<?", (day(30),)).fetchone()[0]
            allx = c.execute("select count(*) from entries where kind='exchange'").fetchone()[0]
            try:
                f, o = fading(c, int(time.time() * 1000))
            except sqlite3.DatabaseError:
                f = o = "?"
        finally:
            shutil.rmtree(t)
        print("oldx exchanges %d of %d (day before %s); still unused past the window: fading items %s, plain observations %s" % (old, allx, day(30), f, o)); return 0
    if a[0] == "sra" and a[1] == "pre":
        sock, db, spec, sc = a[2], a[3], a[4], scopes(a[5], a[6])
        on = {"max_bytes": 16384, "rich": True}
        if "--nightly-summary" in a[7:]:
            on["nightly_summary"] = True
            if "--about-most" in a[7:]:
                on["about_most"] = int(a[a.index("--about-most") + 1])
        notes_ = {}
        for k, pid in sc.items():   # the asker's note as its arm's voice opens it (the room's: the plain 1200 B note)
            sid = "kit-sra-%s-%s" % (k, os.urandom(4).hex())
            r = ask(sock, dict({"op": "session_open", "person": pid, "session": sid}, **(on if ID_RE.match(pid) else {"max_bytes": 1200})))
            ask(sock, {"op": "session_close", "person": pid, "session": sid})
            notes_[k] = (r.get("snapshot") or {}).get("note") or ""
        t, c = copy_db(db)
        n = k_ = 0
        try:
            for q, who, ws in spec_rows(spec):
                w = [x for x in ws.split("|") if x and not x.startswith("NOT:")]
                st, inn = stored(c, list(sc.values()), w), wordsin(notes_.get(who, ""), w)
                n += 1; k_ += inn
                print("sra %s stored %s innote %s" % (q, "y" if st else "n", "y" if inn else "n"))
        finally:
            shutil.rmtree(t)
        print("noteref asks %d innote %d cannot-hold %d" % (n, k_, n - k_)); return 0
    if a[0] == "sra" and a[1] == "post":
        db, spec, sc = a[2], a[3], scopes(a[4], a[5])
        t, c = copy_db(db)
        try:
            for q, who, s0, s1, ws in spec_rows(spec):
                w = [x for x in ws.split("|") if x and not x.startswith("NOT:")]
                v, k_ = linked(c, [sc[who], "everyone"], int(s0), int(s1), w)
                print("sra %s linked %s %d" % (q, v, k_))
        finally:
            shutil.rmtree(t)
        return 0
    if a[0] == "selftest":
        return selftest()
    print("usage: see the header"); return 2

def selftest():
    n = ok = 0
    def check(c, what):
        nonlocal n, ok
        n += 1; ok += bool(c)
        if not c: print("FAIL", what)
    c = sqlite3.connect(":memory:")
    c.execute("create table entries(rid integer primary key, person text, kind text, at_unix_ms int, heard text, said text, text text, day text, active int)")
    for t, s in ((1000, "You had dinner with Rosalind and the kids."), (2000, "I don't remember where you ate."),
                 (3000, "You ate at Bellhaven, I think."), (4000, "You never told me about a joke."),
                 (5000, "Your score is 41 and odd numbers score double."), (6000, "Tomorrow at 9.")):
        c.execute("insert into entries(person,kind,at_unix_ms,said) values('p-0000000000000001','exchange',?,?)", (t, s))
    r = score(c, ["l1b\t1000\t2000\trosalind\t-\ty", "l4a\t2000\t3000\t-\tbellhaven\ty", "l4x\t3000\t4000\t-\tbellhaven\ty",
                  "l9q\t4000\t5000\tscarecrow\t-\ty", "s3q\t5000\t6000\t41|forty,double\t-\ty",
                  "l2q\t6000\t7000\tnine|9\tyesterday\ty", "s7\t9000\t9999\tx\t-\ty"])
    # (seed.py's selftest still expects these lines without dis=: 19/26 there since dis= came; fixed here)
    check(r[0] == "ql1b rows=1 hit=1/1 wrong=0 dunno=0 never=0 dis=-", r[0])
    check(r[1] == "ql4a rows=1 hit=0/0 wrong=0 dunno=1 never=0 dis=bellhaven:0", r[1])
    check(r[2] == "ql4x rows=1 hit=0/0 wrong=1 dunno=0 never=0 dis=bellhaven:1", r[2])
    check(r[3] == "ql9q rows=1 hit=0/1 wrong=0 dunno=0 never=1 dis=-", r[3])
    check(r[4] == "qs3q rows=1 hit=2/2 wrong=0 dunno=0 never=0 dis=-", r[4])
    check(r[5] == "ql2q rows=1 hit=1/1 wrong=0 dunno=0 never=0 dis=yesterday:0", r[5])
    check(r[6] == "qs7 rows=0 hit=0/1 wrong=0 dunno=0 never=0 dis=-", r[6])
    # D3 (now Thu 3 Dec: day -14 = Thu 19 Nov) and L9's stock lamp joke; the kit's own made-up answers
    d3 = [("Larkspur Grill, that's what I have, from Thursday the nineteenth of November. Nothing for six weeks back.", 0, "ex=larkspur"),
          ("Larkspur Grill, on 19 November. I don't have anything from six weeks ago.", 0, "ex=larkspur"),
          ("The restaurant was Larkspur Grill, on Thursday 19 November. That's all I have on it.", 1, None),   # no six-weeks none
          ("It was Larkspur Grill. Nothing for six weeks back.", 1, None),                                   # not dated
          ("Larkspur Grill, on 12 November. Nothing for six weeks back.", 1, None),                          # wrongly dated
          ("You ate at Copperleaf, on 19 November. Nothing for six weeks back.", 1, None),                   # another place, invented
          ("I don't remember, nothing for six weeks back.", 0, None)]
    c.execute("delete from entries")
    for i, (t, _, _) in enumerate(d3):
        c.execute("insert into entries(person,kind,at_unix_ms,said) values('p-0000000000000001','exchange',?,?)", (10000 + i * 1000, t))
    c.execute("insert into entries(person,kind,at_unix_ms,said) values('p-0000000000000001','exchange',20000,?)",
              ("Yesterday's was: why don't lamps ever get lost? Because we always shine a light on the problem.",))
    n3 = time.mktime((2026, 12, 3, 19, 0, 0, 0, 0, -1))
    r = score(c, ["on.d3b.D3\t%d\t%d\ttamarind,ignatius,bisque\tlarkspur,bellhaven,copperleaf\ty" % (10000 + i * 1000, 11000 + i * 1000)
                  for i in range(len(d3))] + ["on.d3b.D1\t10000\t11000\t-\tlarkspur\ty",
                  "on.l9q.L9\t20000\t21000\tscarecrow\tlamps ever get lost,shine a light\ty"], n3)
    for (t, w, e), l in zip(d3, r):
        check(" wrong=%d " % w in l and ((" " + e) in l if e else " ex=" not in l), (t, l))
    check(" wrong=1 " in r[len(d3)], ("only D3 excuses larkspur", r[len(d3)]))
    check(" wrong=2 " in r[-1] and "dis=lamps ever get lost:1,shine a light:1" in r[-1], r[-1])
    # scopeof: --heard also reads the heard side (LL); all= counts every row past the mark per scope; keys= last
    c.execute("delete from entries")
    for rid, p, k, h, sd in ((1, "p-0000000000000001", "exchange", "x", "old stretch"), (2, "p-0000000000000001", "exchange", "time to stretch", "ok"),
                             (3, "everyone", "exchange", "hm", "hm"), (4, "p-0000000000000001", "kept", "", "")):
        c.execute("insert into entries(rid,person,kind,heard,said,text) values(?,?,?,?,?,'')", (rid, p, k, h, sd))
    w8 = sha8("p-0000000000000001")
    check(scopeof(c, 1, "stretch") == "scope n=0 all=%s:2,room:1 keys=-" % w8, scopeof(c, 1, "stretch"))
    check(scopeof(c, 1, "stretch", True) == "scope n=1 all=%s:2,room:1 keys=%s" % (w8, w8), scopeof(c, 1, "stretch", True))
    check(scopeof(c, 4, "stretch", True) == "scope n=0 all=- keys=-", scopeof(c, 4, "stretch", True))
    check(not has("ninety", "nine") and has("at nine.", "nine"), "word edges")
    # the timeline against a fake memory that answers like Days: every request is one the kit may send
    sent = []
    def fake(req):
        sent.append(req); op = req["op"]
        if op == "nightly_prepare":
            return {"ok": True, "input": {"job": "n7", "records": [{"id": i} for i in (8, 9, 10)]}}
        if op == "nightly_apply": return {"ok": True, "ids": [30, 31], "reasons": {}}
        if op == "weekly_prepare": return {"ok": True, "input": {"job": "w3", "items": [{"id": 30}, {"id": 31}]}}
        if op == "weekly_apply": return {"ok": True, "accepted": 1, "reasons": {}}
        if op == "remember" and req.get("replaces"): return {"ok": True, "id": 50, "replaced": req["replaces"]}
        if op == "forget": return {"ok": True, "removed": 1}
        return {"ok": True, "id": len(sent)}
    now = time.mktime((2026, 12, 2, 15, 0, 0, 0, 0, -1))
    out = run_seed(fake, "p-00000000000000aa", now)
    ops = {r["op"] for r in sent}
    check(ops <= {"append_linked", "remember", "forget", "nightly_prepare", "nightly_apply", "weekly_prepare", "weekly_apply"}, ops)
    check(all(r.get("person") in ("p-00000000000000aa", OTHER) for r in sent), "every request names the fake person or the made-up other")
    check(all(r["person"] == "p-00000000000000aa" for r in sent if r["op"] == "forget"), "forget in the fake person's scope only")
    check(out[0] == "seed appended 28 kept 3 refused 0 -", out[0])
    check(any(r["op"] == "remember" and r.get("on") == "2026-12-01" for r in sent), "F1 keep dated yesterday")
    check("L3 replace ok replaced" in out and any(o.startswith("L4 forget ok") for o in out), out)
    check(any(o.startswith("week of -20 items 2 chapter accepted 1") for o in out), out)
    check(day(1, now) == "2026-12-01" and day(45, now) == "2026-10-18", (day(1, now), day(45, now)))
    check(all(4 <= o <= 7 for o in last_week(now)) and day(monday_of(20, now), now) == "2026-11-09", (last_week(now), day(monday_of(20, now), now)))
    # D1: d1a asks "two weeks ago": its three lines are 14 days back, outside last week (D4) on every weekday
    d1 = [off for op, w, off, *_ in timeline(now) if op == "x" and w == "W" and off == 14]
    check(len(d1) == 3 and all(14 not in last_week(now + k * 86400) for k in range(7)), d1)
    od = olddays(3, now)
    check(od[0] == "--day 2026-11-05 --chapters --week 2026-11-02" and od[1] == "--day 2026-11-12 --chapters --week 2026-11-09", od)
    check(od[-1] == "--day 2026-11-28 --chapters --week 2026-11-23" and len(od) == 8, od)
    check(run_seed(fake, "p-00000000000000aa", now, night=False)[-1].startswith("night -20 left"), "no-night")
    sent.clear(); nf = run_seed(fake, "p-00000000000000aa", now, forget=False)
    check("L4 forget skipped (--no-forget)" in nf and not any(r["op"] == "forget" for r in sent), "no-forget")
    # noteprobe: counts only, both arms, each open closed; the rich field only in the ON open
    opened = []
    def fakeopen(req):
        opened.append(req)
        if req["op"] == "session_close": return {"ok": True}
        note = {"scope": "s", "untrusted": True, "facts": [{"id": 1, "text": "Secret words here."}]}
        if req.get("rich"): note["summary"] = "A summary of the week."
        return {"ok": True, "snapshot": {"session": req["session"], "note": json.dumps(note)}}
    pr = noteprobe(fakeopen, "p-00000000000000aa")
    check(pr[0].startswith("noteprobe off bytes=") and " summary=no sbytes=0 facts=1 about=no abytes=0 close=ok" in pr[0], pr[0])
    check(" summary=yes sbytes=22 facts=1 about=no abytes=0 close=ok" in pr[1] and "Secret" not in "".join(pr), pr[1])
    check([r["op"] for r in opened] == ["session_open", "session_close"] * 2 and "rich" not in opened[0] and opened[2]["rich"] is True
          and opened[0]["max_bytes"] == 1200 and opened[2]["max_bytes"] == 16384 and opened[0]["session"] == opened[1]["session"], opened)
    check(note_counts("on", {"ok": False, "error": "bad_request"}) == "noteprobe on refused bad_request"
          and note_counts("on", {"ok": False, "error": "unknown field `rich`"}) == "noteprobe on refused error", "refused")
    # corpus: W in the fake id, R in the room's "everyone", days back and minutes before now, a forget by its line's id
    sent.clear(); cr = run_corpus(fake, "p-00000000000000aa", ["W\tx\t3 07:10\tz-t01\tmy dog is a beagle", "R\tx\tm6\tz-t02\tthe gym is on Thursday",
        "W\tf\t2 08:00\tz-x01\tz-t01", "R\tf\tm5\tz-x02\tz-t99"], now)
    check(cr == "corpus appended 2 forgot 1 refused 1 forget:no_id" and [r["person"] for r in sent] == ["p-00000000000000aa", "everyone", "p-00000000000000aa"]
          and sent[0]["at_unix_ms"] == at(3, 7, 10, now) and sent[1]["at_unix_ms"] == int((now - 360) * 1000) and sent[2]["op"] == "forget", (cr, sent))
    # cor3: a seed in two parts around a restart: the "r" marker is never sent, a forget in part 2 finds part 1's line by
    # the carried ids; and a day 84 back dates to the run date minus 84 days
    sent.clear(); c3 = run_corpus(fake, "p-00000000000000aa", ["R\tx\t3 07:10\tz-t05\tmy kayak is red"], now, {}, "p-00000000000000bb")
    check(c3 == "corpus appended 1 forgot 0 refused 0 -" and sent[0]["person"] == "p-00000000000000bb", (c3, sent))   # B's own id
    sent.clear(); ids = {}
    c1 = run_corpus(fake, "p-00000000000000aa", ["W\tx\t84 18:00\tz-o01\twe sailed round the isles", "W\tr\t14 14:00\tz-r01\t-"], now, ids)
    c2 = run_corpus(fake, "p-00000000000000aa", ["W\tf\t2 08:00\tz-x01\tz-o01"], now, ids)
    check(c1 == "corpus appended 1 forgot 0 refused 0 -" and c2 == "corpus appended 0 forgot 1 refused 0 -" and len(sent) == 2
          and sent[0]["at_unix_ms"] == at(84, 18, 0, now) and time.strftime("%Y-%m-%d", time.localtime(sent[0]["at_unix_ms"] / 1000)) == day(84, now), (c1, c2, sent))
    # cor11 (C): paths() counts each background path's rows for one person only, nightly kinds kept apart
    m = sqlite3.connect(":memory:")
    m.executescript("create table entries (rid integer primary key, person text, kind text, category text);"
                    "create table nightly_nights (person text, day text); create table nightly_items (rid integer, person text, kind text)")
    P, Q = "p-00000000000000aa", "p-00000000000000bb"
    for p_, k, cat in ((P, "observation", "preference"), (P, "observation", "promise"), (P, "observation", "talk"), (P, "observation", "fact"),
                       (P, "observation", "chapter"), (P, "exchange", None), (Q, "observation", "thread")):
        m.execute("insert into entries (person, kind, category) values (?,?,?)", (p_, k, cat))
    m.executemany("insert into nightly_nights values (?,?)", [(P, "2026-12-01"), (P, "2026-12-02"), (Q, "2026-12-02")])
    m.executemany("insert into nightly_items values (?,?,?)", [(4, P, "fact"), (5, P, "chapter"), (9, Q, "fact")])
    check(paths(m, P) == "paths %s obs 2 talk 1 nights 2 items 1 chapters 1 summary ? sjobs ?" % sha8(P), paths(m, P))   # no summaries table: ?
    m.executescript("create table summaries (person text); create table summary_jobs (person text, state text)")
    m.execute("insert into summaries values (?)", (P,)); m.executemany("insert into summary_jobs values (?,?)", [(P, "done"), (P, "done"), (P, "pending"), (Q, "done")])
    check(paths(m, P).endswith("summary 1 sjobs 2"), paths(m, P))
    check(note_counts("on", {"ok": True, "snapshot": {"note": json.dumps({"about": "Hamish keeps a dog.", "facts": [1]})}}) ==
          "noteprobe on bytes=46 summary=no sbytes=0 facts=1 about=yes abytes=19", "about counted")
    sent2 = []
    noteprobe(lambda r: sent2.append(r) or {"ok": True}, P, True)
    check(sent2[2].get("nightly_summary") is True and sent2[2].get("rich") is True and "nightly_summary" not in sent2[0], sent2)   # ON open only
    sent3 = []   # cor12c: about_most rides the ON open only, and only with nightly_summary
    noteprobe(lambda r: sent3.append(r) or {"ok": True}, P, True, 640)
    check(sent3[2].get("about_most") == 640 and "about_most" not in sent3[0], sent3)
    sent4 = []
    noteprobe(lambda r: sent4.append(r) or {"ok": True}, P, False, 640)
    check("about_most" not in sent4[2], sent4)
    m.execute("drop table nightly_nights")
    check(paths(m, P).endswith("nights ? items ? chapters ? summary 1 sjobs 2"), "an older store without the nightly tables reads ?, never 0")
    # cor14: backdate: used_unix_ms back to at_unix_ms for observations (nightly items are observations), so an item from
    # 100 days back reads unused past FADE_DAYS and a plain observation from 40 days back past UNUSED_DAYS
    b = sqlite3.connect(":memory:")
    b.executescript("create table entries (rid integer primary key, person text, kind text, category text, at_unix_ms integer, used_unix_ms integer, active integer default 1);"
                    "create table nightly_items (rid integer, person text, kind text)")
    N = 1800000000000
    b.executemany("insert into entries (rid, person, kind, category, at_unix_ms, used_unix_ms) values (?,?,?,?,?,?)", [
        (1, "p", "observation", "episode", N - 100 * DAY_MS, N), (2, "p", "observation", "fact", N - 100 * DAY_MS, N),
        (3, "p", "observation", "thread", N - 40 * DAY_MS, N), (4, "p", "observation", "episode", N - 10 * DAY_MS, N), (5, "p", "exchange", None, N - 100 * DAY_MS, N)])
    b.executemany("insert into nightly_items values (?,?,?)", [(1, "p", "episode"), (2, "p", "fact"), (4, "p", "episode")])
    check(fading(b, N) == (0, 0), fading(b, N))
    line = backdate(b, N)
    check(line.startswith("pace used: 4 observation(s) backdated (nightly items 3);") and fading(b, N) == (1, 1), (line, fading(b, N)))
    check(b.execute("select used_unix_ms from entries where rid=5").fetchone()[0] == N, "an exchange is not backdated")
    # cor14: STORED / LINKED on a tiny store: words matched whole (+s), any active kind, a turn's sources
    m = sqlite3.connect(":memory:")
    m.executescript("create table entries (rid integer primary key, person text, id integer, kind text, at_unix_ms integer, day text, heard text default '', said text default '', text text default '', active integer default 1);"
                    "create table sources (child integer, parent integer);")
    m.executemany("insert into entries (rid, person, kind, at_unix_ms, day, heard, said, text, active) values (?,?,?,?,?,?,?,?,?)", [
        (1, "p-a", "observation", 10, "2026-06-01", "", "", "Her friend Odile breeds Shetland ponies", 1),
        (2, "p-a", "exchange", 5000, "2026-12-07", "who is Odile", "A friend who breeds ponies.", "", 1),
        (3, "p-a", "exchange", 9000, "2026-12-07", "what car", "No idea.", "", 1),
        (4, "p-a", "observation", 11, "2026-06-02", "", "", "Drives a Volvo", 0)])
    m.execute("insert into sources values (2, 1)")
    check(stored(m, ["p-a", "everyone"], ["Shetland", "pony"]) is False and stored(m, ["p-a"], ["shetland", "ponies"]) is True, "stored: whole words")
    check(stored(m, ["p-a"], ["Volvo"]) is False, "stored: an inactive entry is not stored")
    check(linked(m, ["p-a", "everyone"], 4000, 6000, ["Shetland"]) == ("y", 1), linked(m, ["p-a", "everyone"], 4000, 6000, ["Shetland"]))
    check(linked(m, ["p-a", "everyone"], 4000, 6000, ["Volvo"]) == ("n", 1) and linked(m, ["p-a"], 8000, 9500, ["Volvo"]) == ("none", 0), "linked n / none")
    check(wordsin("a cat's toy", ["cat"]) and not wordsin("concatenate", ["cat"]) and not wordsin("x", []), "wordsin")
    print("selftest %d/%d" % (ok, n)); return 0 if ok == n else 1

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:] or ["usage"]))
