"""#9422's rule, set before the run (one-hop-9422/README.md, "Measure and
decision rule"), applied to the trial's outputs. Numbers and codes only.

Input: a manifest JSON naming, for each block b1..b4 (and an optional b5), its reply_time.py
output, its route_marks.py output (the block's voice invocation), the serving
release and speech configuration Backend's receipt names for it, and how many
near-route reads (`routes: chat near` or `speech near`) its invocation's
journal holds (blocks 2 and 3 share one invocation, so one count):

    {"b1": {"reply": "reply-b1.json", "routes": "routes-b1.json", "release": "...",
            "speech_config": "...", "near_reads": 0}, ... "b4": {...}}

A clip played more than once in a block (a replay after an interruption) is
taken at its first play by play number; the replays are reported, not used.

An optional fifth block b5 (one hop on, the first builder's 10 Dec 16:55) is
never in a pair or the verdict. It counts in the one-hop arm's median, p90 and
timed count only if its release and speech configuration are known and equal
b3's and its invocation read no near route; then each of its plays only with an
`all_relay` route. Otherwise `fifth_block` says why, and it is left out.

Blocks are off, on, on, off. Pair k is scene k (clip A{k-1}) in b1 and b2 for
k <= 20, and in b3 and b4 for k > 20. A pair counts only if both plays are
timed, both blocks name one known release and one known speech
configuration, neither block's invocation read a near route,
the on play's route row is `all_relay`, and the off play has no route row or
`no_line_socket`. A play's route row is the one with its request whose
first mark is nearest its verdict, within 30 s (the same monotonic clock).

Saving s = ordinary - one hop, slowdown d = one hop - ordinary, each read at
the nearest rank (the lower middle for an even count): the median on s, the
90th percentile on d. One hop is better only with >= 20 counted pairs,
median s >= 100 ms, p90 d <= 200 ms, and one hop answering no more than one
fewer of its 40 plays than ordinary. Under 20 counted pairs: inconclusive.

Two cycles ("cycles": 2 in the manifest; #9658 c7650262080, set before Sunday's
run): blocks b5..b8 are a second off, on, on, off cycle of the same 20 clips,
in place of the fifth block. Pairs 41..80 are scene k-40 in b5 and b6 (k-40 <= 20)
and in b8 and b7 (k-40 > 20), each counted by the same conditions. The rule is
the same, with 'one fewer of its 40 plays' read as one fewer per cycle: one hop
answering no more than two fewer of its 80 plays than ordinary. Still >= 20
counted pairs; under 20: inconclusive. If a cutoff leaves scheduled clips
unplayed, the two-cycle answer guard uses the range of possible answer
totals for those clips. If either outcome of that guard is possible and
the observed pairs pass both timing thresholds, the verdict is inconclusive.
A missing block file is still a missing input.

The on arm also reports route_confirmed timing coverage. It uses scheduled
one-hop plays with a matched all_relay route, a known release and speech
configuration, and zero near-route reads. An off-arm timing is unnecessary
for this descriptive count. The optional fifth block keeps its existing
eligibility conditions. The comparison still uses the registered pairs.

    python3.12 -I onehop_rule.py manifest.json > onehop-rule.json
"""

import json
import math
import sys
from pathlib import Path

ARMS = {"b1": "off", "b2": "on", "b3": "on", "b4": "off"}
# An optional fifth block, one hop on (A0..A19 again; #9422 c7582106649): it counts
# only in the one-hop arm's median and timed count, never in the pairs or the rule.
EXTRA = {"b5": "on"}
# A second cycle, with "cycles": 2 (in place of the fifth block).
CYCLE2 = {"b5": "off", "b6": "on", "b7": "on", "b8": "off"}
MATCH_US = 30_000_000
TIMED = "last_voiced_to_answer_start_ms"
NOT_ANSWERED = ("no_answer", "no_run")


def nearest(values, q):
    values = sorted(values)
    return values[math.ceil(q * len(values)) - 1] if values else None


def route_of(row, routes):
    if row.get("request") is None or row.get("verdict_at_us") is None:
        return None
    near = [r for r in routes["rows"] if r["request"] == row["request"]
            and abs(r["first_us"] - row["verdict_at_us"]) <= MATCH_US]
    return min(near, key=lambda r: abs(r["first_us"] - row["verdict_at_us"]))["basis"] if near else None


def plays(block):
    reply = json.loads(Path(block["reply"]).read_text())
    routes = json.loads(Path(block["routes"]).read_text())
    by_clip, replays = {}, 0
    for row in sorted(reply["rows"], key=lambda row: int(row["play"])):
        if row["clip"] in by_clip:
            replays += 1
            continue
        by_clip[row["clip"]] = dict(row, route=route_of(row, routes))
    return by_clip, replays


def route_confirmed_times(manifest, blocks, block_arms, fifth):
    times = []
    for block, arm in block_arms.items():
        if arm != "on" or (block == "b5" and fifth != "counted"):
            continue
        receipt = manifest[block]
        if not receipt.get("release") or not receipt.get("speech_config") or receipt.get("near_reads") != 0:
            continue
        for index in range(20):
            row = blocks[block].get(f"A{index}")
            if row and row["route"] == "all_relay" and row.get(TIMED) is not None:
                times.append(row[TIMED])
    return times


def decide(manifest):
    manifest = dict(manifest)
    cycles = manifest.pop("cycles", 1)
    if cycles == 2:
        if set(manifest) != set(ARMS) | set(CYCLE2):
            raise ValueError("two cycles need b1..b8, and no fifth block")
        paired = {**ARMS, **CYCLE2}
        every = dict(paired)
    elif cycles == 1:
        if not set(ARMS) <= set(manifest) <= set(ARMS) | set(EXTRA):
            raise ValueError("the manifest needs b1, b2, b3 and b4, and may add b5")
        paired = dict(ARMS)
        every = {b: a for b, a in {**ARMS, **EXTRA}.items() if b in manifest}
    else:
        raise ValueError("cycles is 1 or 2")
    fifth = None
    if cycles == 1 and "b5" in manifest:
        b5, b3 = manifest["b5"], manifest["b3"]
        fifth = ("release" if not b5.get("release") or b5.get("release") != b3.get("release") else
                 "speech_config" if not b5.get("speech_config") or b5.get("speech_config") != b3.get("speech_config") else
                 "near_route" if b5.get("near_reads") != 0 else "counted")
    read = {b: plays(manifest[b]) for b in every}
    blocks = {b: read[b][0] for b in every}
    replays = {b: read[b][1] for b in every}
    pairs = []
    unplayed = {"off": 0, "on": 0}
    answered = {"off": 0, "on": 0}
    for k in range(1, 40 * cycles + 1):
        cycle, kk = divmod(k - 1, 40)
        first = 1 + 4 * cycle
        off_b, on_b = ((f"b{first}", f"b{first + 1}") if kk < 20
                       else (f"b{first + 3}", f"b{first + 2}"))
        clip = f"A{kk % 20}"
        off, on = blocks[off_b].get(clip), blocks[on_b].get(clip)
        for arm, row in (("off", off), ("on", on)):
            if row is None:
                unplayed[arm] += 1
            elif row.get("basis") not in NOT_ANSWERED:
                answered[arm] += 1
        why = None
        rel_off, rel_on = manifest[off_b].get("release"), manifest[on_b].get("release")
        cfg_off, cfg_on = manifest[off_b].get("speech_config"), manifest[on_b].get("speech_config")
        if off is None or on is None:
            why = "not_played"
        elif off.get(TIMED) is None or on.get(TIMED) is None:
            why = "not_timed"
        elif not rel_off or rel_off != rel_on:
            why = "release"
        elif not cfg_off or cfg_off != cfg_on:
            why = "speech_config"
        elif manifest[off_b].get("near_reads") != 0 or manifest[on_b].get("near_reads") != 0:
            why = "near_route"
        elif on["route"] != "all_relay":
            why = "on_route"
        elif off["route"] not in (None, "no_line_socket"):
            why = "off_route"
        pair = dict(pair=k, clip=clip, counted=why is None, why=why)
        if why is None:
            pair["saving_ms"] = round(off[TIMED] - on[TIMED], 3)
        pairs.append(pair)
    counted = [p for p in pairs if p["counted"]]
    s = [p["saving_ms"] for p in counted]
    d = [-x for x in s]
    # The arm stats (outside the rule) take the fifth block too.
    median_s, p90_d = nearest(s, 0.5), nearest(d, 0.9)
    # Zero is a pass at the allowed deficit. Each unplayed ordinary clip
    # can lower this margin by one, and each unplayed one-hop clip can raise it.
    answer_margin = answered["on"] - answered["off"] + cycles
    if len(counted) < 20:
        verdict = "inconclusive"
    elif median_s < 100 or p90_d > 200:
        verdict = "ordinary stands"
    elif cycles == 2 and answer_margin - unplayed["off"] < 0 <= answer_margin + unplayed["on"]:
        verdict = "inconclusive"
    elif answer_margin >= 0:
        verdict = "one hop better"
    else:
        verdict = "ordinary stands"
    arms = {}
    for arm in ("off", "on"):
        timed = [row[TIMED] for b, a in every.items() if a == arm for row in blocks[b].values()
                 if row.get(TIMED) is not None
                 and (cycles == 2 or b != "b5" or (fifth == "counted" and row.get("route") == "all_relay"))]
        arms[arm] = dict(timed=len(timed), p50_ms=nearest(timed, 0.5), p90_ms=nearest(timed, 0.9),
                         answered=answered[arm], unplayed=unplayed[arm], at_least_30=len(timed) >= 30)
    confirmed = route_confirmed_times(manifest, blocks, every, fifth)
    arms["on"]["route_confirmed"] = dict(timed=len(confirmed), p50_ms=nearest(confirmed, 0.5),
                                         p90_ms=nearest(confirmed, 0.9))
    reasons = {}
    for p in pairs:
        if not p["counted"]:
            reasons[p["why"]] = reasons.get(p["why"], 0) + 1
    return dict(verdict=verdict, cycles=cycles, counted_pairs=len(counted), not_counted=reasons, replays=replays,
                fifth_block=fifth,
                median_saving_ms=median_s, p90_slowdown_ms=p90_d, arms=arms, pairs=pairs)


if __name__ == "__main__":
    json.dump(decide(json.loads(Path(sys.argv[1]).read_text())), sys.stdout, indent=1)
    sys.stdout.write("\n")
