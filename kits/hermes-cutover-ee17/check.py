"""The cutover kit's verdict: journal.jsonl (journalctl -o json of lamp-update-harness, lamp-hermes-gateway,
lamp-update and lamp-openclaw-gateway, from the saved cursor), samples.txt (the watch's polls) and final.txt.

The lines matched are the text lamp-update says (hermes_install.rs, hermes_install/cutover.rs, hermes_gateway.rs),
with UNIT, PLACE and ASIDE filled in. systemd's own job lines are read by MESSAGE_ID or JOB_TYPE/JOB_RESULT, else by
their first word, so the unit's Description does not matter.
"""
import json
import sys
from datetime import datetime

J, S, F = sys.argv[1:4]
GW, OC = "lamp-hermes-gateway.service", "lamp-openclaw-gateway.service"
ONESHOT, KEEPER = "lamp-update-harness.service", "lamp-update.service"
S_STOP = f"{GW} stopped for the swap: /var/lib/lampos-hermes is replaced by Hermes "
S_VERIFY = "Hermes 0.22.2 staged in /var/lib/lampos-hermes.new and verified: "
S_SWAP = "/var/lib/lampos-hermes swapped for the Hermes staged in /var/lib/lampos-hermes.new"
S_MERGED = "Hermes's settings merged by lamp-tasks in "
S_NOT_MERGED = "Hermes's settings not merged by lamp-tasks in "
OURS_MOST_S = 5
S_INSTALLED = " installed for lampos at /var/lib/lampos-hermes/.local/bin/hermes; "
S_FAILED = "Hermes is not installed: "
S_STARTED = f"{GW} started after the swap: it ran before it"
S_LEFT = f"{GW} left stopped"
S_NOT_STARTED = f"{GW} not started after the swap: "
S_OLD_REMOVED = "the Hermes moved aside to /var/lib/lampos-hermes.old removed"
S_PUT_BACK = "the install failed: the Hermes moved aside to /var/lib/lampos-hermes.old put back in /var/lib/lampos-hermes"
S_KEEPER = (f"{GW} started: Hermes is the lamp's agent", f"{GW} start asked: ", f"{GW} start skipped: ",
            f"{GW} failed: reset-failed")
IDS = {"7d4958e842da4a758f6c1cdc7b36dcc5": "starting", "39f53479d3a045ac8e11786248231fbf": "started",
       "de5b426a63be47a7b6ac3eaac82e2f6f": "stopping", "9d1aaa27d60140bd96365fd5d6a6c6e7": "stopped"}

ev, seen = [], set()
for line in open(J, errors="replace"):
    try:
        r = json.loads(line)
    except ValueError:
        continue
    c = r.get("__CURSOR")
    if c in seen:
        continue
    seen.add(c)
    msg = r.get("MESSAGE") or ""
    if isinstance(msg, list):
        msg = bytes(msg).decode("utf-8", "replace")
    ev.append(dict(ts=int(r.get("__REALTIME_TIMESTAMP", 0)), src=r.get("_SYSTEMD_UNIT", ""), unit=r.get("UNIT", ""),
                   job=(r.get("JOB_TYPE", ""), r.get("JOB_RESULT", "")), mid=r.get("MESSAGE_ID", ""), msg=msg))
ev.sort(key=lambda e: e["ts"])


def life(e, unit):
    """systemd's own line about `unit`: starting, started, stopping or stopped."""
    if e["unit"] != unit or e["src"] == unit:
        return None
    if e["mid"] in IDS:
        return IDS[e["mid"]]
    if e["job"] == ("start", "done"):
        return "started"
    if e["job"] == ("stop", "done"):
        return "stopped"
    for w in ("Starting", "Started", "Stopping", "Stopped"):
        if e["msg"].startswith(w + " "):
            return w.lower()
    return None


def said(text, src=None, after=0):
    return [e for e in ev if text in e["msg"] and (src is None or e["src"] == src) and e["ts"] >= after]


def first(xs):
    return xs[0] if xs else None


def hms(e):
    return datetime.fromtimestamp(e["ts"] / 1e6).strftime("%H:%M:%S.%f")[:-3] if e else "-"


final = {}
for line in open(F):
    p = line.split()
    if len(p) >= 3 and p[0] == "FINAL":
        final[p[1]] = p[2:]
samples = [l.split() for l in open(S) if l.strip()]

fails, notes = [], []
verify = first(said(S_VERIFY, ONESHOT))
stop = first(said(S_STOP, ONESHOT))
swap = first(said(S_SWAP, ONESHOT))
if not stop and not swap:
    out = said(S_FAILED, ONESHOT)
    print("NOTE no swap ran: " + (out[0]["msg"] if out else "no cutover line in the window"))
    print("VERDICT VOID: the swap never ran, so the cutover was not exercised")
    sys.exit(0)
end = first(said(S_INSTALLED, ONESHOT, stop["ts"] if stop else 0) + said(S_FAILED, ONESHOT, stop["ts"] if stop else 0))
began = first(said("Hermes may be installed now", KEEPER)) or verify or stop
gw = [(life(e, GW), e) for e in ev if life(e, GW)]
gw_stopped = [e for k, e in gw if k == "stopped" and stop and e["ts"] <= stop["ts"]]
cut_stop = gw_stopped[-1] if gw_stopped else None
after_stop = [(k, e) for k, e in gw if cut_stop and e["ts"] > cut_stop["ts"]]
started_after = [e for k, e in after_stop if k == "started"]
start_line = first(said(S_STARTED, ONESHOT))
merge = first(said(S_MERGED, ONESHOT) + said(S_NOT_MERGED, ONESHOT))
starting_after = [e for k, e in after_stop if k == "starting"]

print(f"LINE begin   {hms(began)} {began['msg'][:110] if began else '(no round line)'}")
print(f"LINE verify  {hms(verify)} {verify['msg'][:110] if verify else '(no staged-and-verified line)'}")
print(f"LINE stopped {hms(cut_stop)} systemd stopped {GW}")
print(f"LINE swap-1  {hms(stop)} {stop['msg'][:110] if stop else '(no stopped-for-the-swap line)'}")
print(f"LINE swap-2  {hms(swap)} {swap['msg'][:110] if swap else '(no swapped line)'}")
print(f"LINE merge   {hms(merge)} {merge['msg'][:110] if merge else '(no lamp-tasks merge line)'}")
print(f"LINE started {hms(first(started_after))} systemd started {GW}")
print(f"LINE swap-3  {hms(start_line)} {start_line['msg'][:110] if start_line else '(no started-after-the-swap line)'}")
print(f"LINE end     {hms(end)} {end['msg'][:110] if end else '(no installed/failed line)'}")

# (1) staged and verified while the gateway served, then stopped, swapped, lamp-tasks' merge waited for, and started.
# The code (steps, then cutover.rs Cut::stop, swap_in, await_merge, Cut::resume) says the verify line, then stops:
# systemd's Stopped comes after the verify line and before the stop line (said once `systemctl stop` returned), then
# the swap line, then the merge line, then the start.
why = []
if not verify:
    why.append("no 'staged ... and verified' line")
if not stop:
    why.append("no 'stopped for the swap' line")
if not cut_stop:
    why.append("no systemd stop of the gateway before that line")
else:
    if verify and cut_stop["ts"] < verify["ts"]:
        why.append("the gateway stopped before the staging verify line")
    if stop and (stop["ts"] - cut_stop["ts"]) > 30_000_000:
        why.append(f"the stop is {(stop['ts'] - cut_stop['ts']) / 1e6:.1f}s before its line (over 30 s: not the cutover's)")
if began and cut_stop and cut_stop["ts"] < began["ts"]:
    why.append("the gateway stopped before the install began")
if not swap:
    why.append("no 'swapped for the Hermes staged' line")
elif stop and swap["ts"] < stop["ts"]:
    why.append("the swap came before the stop line")
early = [k for k, e in gw if k in ("stopping", "stopped") and cut_stop and began and began["ts"] <= e["ts"] < cut_stop["ts"] - 30_000_000]
if early:
    why.append("another stop of the gateway before the cutover's")
if not started_after:
    why.append("no systemd start of the gateway after the stop")
elif swap and started_after[0]["ts"] < swap["ts"]:
    why.append("the gateway started again before the swap")
# lamp-tasks restarted and its merge in the new config before the gateway's start (the gateway reads its config.yaml
# at its start): the merged line, said before `systemctl start`.
if not merge:
    why.append("no lamp-tasks merge line (lamp-tasks not running?)")
elif S_NOT_MERGED in merge["msg"]:
    why.append("the gateway started without lamp-tasks' merge (" + merge["msg"][:80] + ")")
elif starting_after and starting_after[-1]["ts"] < merge["ts"]:
    why.append("the gateway's start came before lamp-tasks' merge line")
if not start_line:
    left = first(said(S_LEFT, ONESHOT) + said(S_NOT_STARTED, ONESHOT))
    why.append("no 'started after the swap' line" + (f" ({left['msg'][:90]})" if left else ""))
(fails if why else notes).append("(1) " + ("; ".join(why) if why else "staged and verified first, then stopped, swapped and started"))

# (2) active at the end, /health answers.
g, h = (final.get("gw") or ["?"])[0], (final.get("health") or ["?"])[0]
ok2 = g == "active" and h == "200"
(notes if ok2 else fails).append(f"(2) gateway {g} at the end, /health {h}")

# (3) OpenClaw's gateway never active in the window: no systemd start in the journal, no poll saw it up.
oc_j = [e for e in ev if life(e, OC) in ("starting", "started")]
oc_s = [s for s in samples if len(s) > 10 and s[10] in ("active", "activating", "reloading", "deactivating")]
ok3 = not oc_j and not oc_s
(notes if ok3 else fails).append(f"(3) {OC}: {len(oc_j)} start line(s), {len(oc_s)} poll(s) up" + ("" if ok3 else f", first at {hms(first(oc_j))}"))

# (4) no .old left. What the code does with it: removed once the new Hermes runs (remove_aside, said as
# S_OLD_REMOVED); after a failure that stopped the gateway, renamed back to PLACE (S_PUT_BACK); kept only after a
# failure with no gateway stopped, for the next try.
old = (final.get("old") or ["?"])[0]
o_said = "removed" if said(S_OLD_REMOVED, ONESHOT) else ("put back" if said(S_PUT_BACK, ONESHOT) else "neither said")
if old == "no":
    notes.append(f"(4) no /var/lib/lampos-hermes.old left ({o_said})")
else:
    fails.append(f"(4) /var/lib/lampos-hermes.old is {old} at the end ({o_said}); the code removes it once the new Hermes "
                 "runs and puts it back after a failure that stopped the gateway")

# (5) the keeper started nothing in the gap: no keeper start line, and no systemd start of the gateway but the
# cutover's own, between the cutover's stop and its started-after-the-swap line.
lo = cut_stop["ts"] if cut_stop else (stop["ts"] if stop else 0)
hi = start_line["ts"] if start_line else 1 << 62
keeper = [e for e in ev if e["src"] == KEEPER and any(t in e["msg"] for t in S_KEEPER) and lo <= e["ts"] < hi]
starting = [e for k, e in after_stop if k == "starting" and e["ts"] < hi]
ok5 = not keeper and len(starting) <= 1
(notes if ok5 else fails).append(f"(5) in the gap: {len(keeper)} keeper start line(s), {len(starting)} gateway start(s)"
                                 + ("" if ok5 else f", first at {hms(first(keeper + starting))}"))

# (6) our own downtime, systemd's Stopped of the gateway to its next Starting (the start issued): at most OURS_MOST_S.
# Hermes's own start, Starting to Started, and the whole stop->active, are said as info only.
starting_first = first(starting_after)
if cut_stop and starting_first:
    ours = (starting_first["ts"] - cut_stop["ts"]) / 1e6
    print(f"OURS stop->start issued {ours:.1f}s ({hms(cut_stop)} -> {hms(starting_first)})")
    (notes if ours <= OURS_MOST_S else fails).append(
        f"(6) our downtime {ours:.1f}s, " + ("within" if ours <= OURS_MOST_S else "over") + f" {OURS_MOST_S} s")
    if started_after:
        print(f"INFO Hermes's own start, start issued->active {(started_after[0]['ts'] - starting_first['ts']) / 1e6:.1f}s; "
              f"stop->active {(started_after[0]['ts'] - cut_stop['ts']) / 1e6:.1f}s")
    else:
        print("INFO the gateway did not reach active after the start was issued")
else:
    print("OURS stop->start issued unknown")
    fails.append("(6) our downtime unknown: no systemd stop and start of the gateway")
rec = final.get("rec") or ["?"]
print(f"INSTALL {rec[0]}" + (f" ({rec[1]})" if len(rec) > 1 and rec[1] != "-" else "") + f", HEAD {(final.get('head') or ['?'])[0]}")
for n in notes:
    print("OK   " + n)
for n in fails:
    print("FAIL " + n)
print("VERDICT " + ("PASS: (1)-(6) hold" if not fails else "FAIL: " + ", ".join(n.split(")")[0] + ")" for n in fails)))
