#!/usr/bin/env python3
"""Score make_skill_eval's JSON lines against each ask's EXPECT (#10046).

    score.py asks.txt run.jsonl [more.jsonl ...]

One line per ask and engine (PASS or MISS and why), then the four cells:
fast (f asks) and agent (s asks on both engines, o asks on OpenClaw alone),
each on Hermes and OpenClaw. o asks on Hermes go to the middle form by
design (no agent path for a web lookup there) and are listed outside the
cells. A later line for the same ask and engine replaces an earlier one, so
a re-run of some asks is scored by passing both files.

What is judged, from the make's own journal and the kept package:
- path: who made the kept skill (made.json's made_with: deepseek is the fast
  path, the middle form's watch included; hermes or openclaw the agent's);
- every EXPECT key skill.toml can show (trig, at, days, from, for, eq, asks,
  grant, step, the watch's mark, way and cooldown); asks1=WORD, a one-word
  phrase (Leo, 10 Dec): an ask of WORD and one more word, named in the made
  line ("When you say “party time”, ...");
- behaviour, as far as a host shows it: a skill with a script was tried by
  lamp-tasks' own judge and passed (a run step said a line). beh=clock1,
  runnow and phrase need a lamp and are counted as not seen, never a miss.

The agent's make itself is a stand-in on a host (make_skill_eval's top), so
each agent cell also gets its route alone: the share of its asks the voice
handed to that engine, which is the product's own decision.
"""
import json
import re
import sys
import tomllib

ENGINES = {"hermes": "Hermes", "openclaw": "OpenClaw"}
LEAST_WATCH_SECS = 90 * 60  # V/made_skill.rs LEAST_WATCH_SECS


def asks_of(path):
    asks = {}
    for line in open(path, encoding="utf-8"):
        if not line.strip() or line.startswith("#"):
            continue
        f = line.rstrip("\n").split("~")
        expect = dict(kv.split("=", 1) for kv in f[7].split(";") if "=" in kv)
        asks[f[0]] = {"words": f[4], "mark": f[6], "expect": expect}
    return asks


def secs(text):
    """'90m', '2h', '1h30m', '45s', a number of seconds -> seconds."""
    if isinstance(text, (int, float)):
        return float(text)
    total, found = 0.0, False
    for n, unit in re.findall(r"(\d+(?:\.\d+)?)\s*([smhd])", str(text)):
        total += float(n) * {"s": 1, "m": 60, "h": 3600, "d": 86400}[unit]
        found = True
    return total if found else None


def plain(text):
    return " ".join(re.sub(r"[^a-z0-9 ]", " ", str(text).lower()).split())


def numbers(text):
    """Every number in text, '40,000' and '40k' read as 40000."""
    out = []
    for n, k in re.findall(r"(\d[\d,]*(?:\.\d+)?)\s*(k\b)?", str(text).lower()):
        try:
            v = float(n.replace(",", ""))
        except ValueError:
            continue
        out.append(v * 1000 if k else v)
    return out


def skill_files(line):
    files = line.get("files") or {}
    toml_text = next((t for p, t in files.items() if p.endswith("/skill.toml")), None)
    scripts = {p: t for p, t in files.items() if "/scripts/" in p}
    return toml_text, scripts


def path_of(line):
    made = line.get("made")
    if not made:
        return "none"
    made_with = made.get("made_with")
    if made_with is None:  # the card's own mark
        card = next((t for p, t in (line.get("files") or {}).items() if p.endswith("/SKILL.md")), "")
        m = re.search(r"^made_with:\s*(\S+)", card, re.M)
        made_with = m.group(1) if m else "deepseek"
    return "fast" if made_with == "deepseek" else "agent"


def handed(line):
    """The agent the make was handed to by the voice's route, if any."""
    for j in line.get("journal", []):
        m = re.search(r"(straight|handed) to the agent \((\w+)\)", j)
        if m and "not handed" not in j:
            return m.group(2)
    return None


def steps(toml):
    return toml.get("do") or []


def step_kinds(toml):
    kinds = set()
    for s in steps(toml):
        for k in s:
            if k in ("light", "out", "show", "fade"):
                kinds.add("light")
            elif k in ("hum", "task", "run", "say"):
                kinds.add(k)
            elif k == "cue" and s[k] == "hum":
                kinds.add("hum")
    return kinds


def one_word_kept(asks, word, said):
    """Leo's ruling (10 Dec): a one-word phrase is kept as the person's word
    and one more ("party time"), and the made line names that phrase."""
    kept = [a for a in asks if plain(a).split() and len(plain(a).split()) == 2 and word in plain(a).split()]
    if not kept:
        return f"asks: {asks} (want {word!r} and one more word)"
    if not any(f"“{a}”" in said for a in kept):
        return f"said: {said[:80]!r} (want the phrase {kept[0]!r} named)"
    return None


DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
DAY_WORDS = {"weekdays": DAYS[:5], "weekend": DAYS[5:]}


def day_set(days):
    """A trigger's days as lamp-skills reads them (daily::Weekdays::parse):
    one name or a list of them, each a day (mon to sun), "weekdays" or
    "weekend"; None when any name is none of those, or none is given."""
    names = [days] if isinstance(days, str) else days
    if not isinstance(names, list) or not names:
        return None
    out = set()
    for name in names:
        if name in DAY_WORDS:
            out |= set(DAY_WORDS[name])
        elif name in DAYS:
            out.add(name)
        else:
            return None
    return out


def check_params(toml, scripts, expect, mark, asked="", said=""):
    """The EXPECT keys skill.toml breaks, each with what it holds."""
    bad = []
    trig = toml.get("trigger") or {}
    if isinstance(trig, list):
        trig = trig[0] if trig else {}
    topic = trig.get("topic")
    during = trig.get("during") or {}
    want = expect.get("trig")
    if want == "clock" and topic != "clock/local":
        bad.append(f"trig: {topic or 'none'} (want clock/local)")
    elif want == "asks":
        asked = [plain(a) for a in toml.get("asks") or []]
        if "asks1" in expect:
            why = one_word_kept(toml.get("asks") or [], plain(expect["asks1"]), said)
            if why:
                bad.append(why)
        elif plain(expect.get("asks", "")) not in asked:
            bad.append(f"asks: {toml.get('asks')} (want {expect.get('asks')!r})")
        if topic:
            bad.append(f"trig: {topic} beside its asks (want none)")
    elif want == "presence":
        eq = expect.get("eq") == "true"
        if topic == "room/presence":
            if trig.get("field") != "someone" or trig.get("equals") is not eq:
                bad.append(f"presence: field {trig.get('field')} equals {trig.get('equals')} (want someone {eq})")
        elif topic == "humans/faces/tracked":
            gone = "absent_for" in trig
            if gone == eq:
                bad.append(f"presence: faces {'absent_for' if gone else 'appears'} (want {'arrive' if eq else 'leave'})")
        else:
            bad.append(f"trig: {topic or 'none'} (want room/presence)")
    elif want in ("touch", "pet", "stood"):
        topics = {"touch": "controls/touch", "pet": "controls/pet", "stood": "room/stood_up"}
        if topic != topics[want]:
            bad.append(f"trig: {topic or 'none'} (want {topics[want]})")
    for key in ("at", "from"):
        if key in expect and during.get("from") != expect[key]:
            bad.append(f"{key}: during.from {during.get('from')} (want {expect[key]})")
    if "days" in expect:
        days = trig.get("days")
        ok = day_set(days) is not None and day_set(days) == day_set(expect["days"])
        if not ok:
            bad.append(f"days: {days} (want {expect['days']})")
    if "for" in expect and secs(trig.get("for")) != secs(expect["for"]):
        bad.append(f"for: {trig.get('for')} (want {expect['for']})")
    grants = toml.get("grants") or []
    for g in expect.get("grant", "").split("+"):
        if g and g not in grants:
            bad.append(f"grant: {grants} (want {g})")
    want_step = expect.get("step")
    if want_step and want_step not in step_kinds(toml):
        bad.append(f"step: {sorted(step_kinds(toml))} (want {want_step})")
    # A watch (a mark given): its mark, its way and a cooldown of 90 min or more.
    if mark:
        words = " ".join(str((s.get("task") or {}).get("task", "")) if isinstance(s.get("task"), dict) else ""
                         for s in steps(toml)) + " " + " ".join(scripts.values())
        value = float(mark.split(":")[1])
        # The middle form's task is the person's own words, the mark spoken
        # ("forty thousand"): kept whole, the mark is kept.
        if plain(asked) not in plain(words) and not any(abs(n - value) <= value * 1e-6 for n in numbers(words)):
            bad.append(f"mark: {value:g} not in its task or script")
        way = {"under": r"under|below|drops?|falls?|less|<", "over": r"above|over|rises?|climbs?|exceeds?|more|>"}
        if expect.get("dir") and not re.search(way[expect["dir"]], words.lower()):
            bad.append(f"dir: no word for {expect['dir']} in its task or script")
        cool = secs(trig.get("cooldown"))
        if cool is None or cool < LEAST_WATCH_SECS:
            bad.append(f"cooldown: {trig.get('cooldown')} (want >= 90m)")
    return bad


def behaviour(line, toml, scripts):
    """'ok', 'none' (nothing to try on a host) or why the host saw it fail."""
    if not scripts:
        return "none"
    tries = [t for t in line.get("tasks", []) if t.get("op") == "make_try"]
    if not tries:
        return "its script was never tried"
    last = tries[-1]["answer"]
    if last.get("passed") is not True:
        return f"its try: {last.get('why') or last}"
    if "run" in step_kinds(toml) and not last.get("said"):
        return "its run step said nothing"
    return "ok"


def judged(line, ask):
    expect = ask["expect"]
    want_path = expect.get("path")
    # A web lookup on Hermes is the middle form by design (no agent path):
    # one task step granted net.
    if line["engine"] == "hermes" and expect.get("eng") == "openclaw":
        want_path = "fast"
        expect = dict(expect, step="task")
    why = []
    if line.get("crashed"):
        return ["the eval's child crashed"], "none"
    got = path_of(line)
    if got == "none":
        told = line.get("told") or {}
        return [f"nothing kept: {str(told.get('error') or told)[:160]}"], got
    if got != want_path:
        why.append(f"path: {got} (want {want_path}; handed to {handed(line) or 'no agent'})")
    toml_text, scripts = skill_files(line)
    try:
        toml = tomllib.loads(toml_text or "")
    except tomllib.TOMLDecodeError as e:
        return why + [f"skill.toml unread: {e}"], got
    mark = ask["mark"] if expect.get("beh") == "clock1" else ""
    said = str((line.get("told") or {}).get("description") or "")
    why += check_params(toml, scripts, expect, mark, ask["words"], said)
    beh = behaviour(line, toml, scripts)
    if beh not in ("ok", "none"):
        why.append(f"behaviour: {beh}")
    return why, got


def routed(line, ask):
    """Whether the voice handed an agent-path ask to the lamp's agent: the
    route alone, real on a host whoever then writes the skill."""
    return handed(line) == ENGINES[line["engine"]]


def cell(ask_id, engine, expect):
    if ask_id.startswith("f"):
        return f"fast/{engine}"
    if expect.get("eng") == "openclaw" and engine != "openclaw":
        return None
    return f"agent/{engine}"


def main(argv):
    asks = asks_of(argv[1])
    lines = {}
    for path in argv[2:]:
        for raw in open(path, encoding="utf-8"):
            x = json.loads(raw)
            lines[(x["id"], x["engine"])] = x
    cells, routes, outside = {}, {}, []
    for (ask_id, engine), line in sorted(lines.items()):
        ask = asks[ask_id]
        why, got = judged(line, ask)
        verdict = "PASS" if not why else "MISS"
        c = cell(ask_id, engine, ask["expect"])
        print(f"{verdict} {ask_id} {engine:8} {got:5} {line.get('secs', '?'):>4}s  {ask['words']}")
        for w in why:
            print(f"       - {w}")
        if c:
            cells.setdefault(c, []).append(verdict)
            if c.startswith("agent/"):
                routes.setdefault(c, []).append(routed(line, ask))
        else:
            outside.append((ask_id, verdict))
    print()
    for c in ("fast/hermes", "fast/openclaw", "agent/hermes", "agent/openclaw"):
        v = cells.get(c, [])
        n = len(v)
        p = v.count("PASS")
        print(f"{c:15} {p}/{n} = {100 * p / n:.1f}%" if n else f"{c:15} no asks")
    # The agent's make on a host is a stand-in: its route is the real part.
    for c, r in sorted(routes.items()):
        print(f"{c:15} route to the agent {sum(r)}/{len(r)} = {100 * sum(r) / len(r):.1f}%")
    if outside:
        p = sum(1 for _, v in outside if v == "PASS")
        print(f"{'o on hermes':15} {p}/{len(outside)} (middle form by design; not a cell)")


if __name__ == "__main__":
    main(sys.argv)
