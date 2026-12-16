#!/usr/bin/env python3
"""Do the voice's own signs that a line was said to the lamp separate room
talk from follow-ups in the going-on window? (#9697 goal 2, the lever after
item 4, c7584948381: published device-directed detection adds the sound to
the words; ours declines on the words alone.)

Word-free by construction: it reads the bus through item2_counts.read_bus,
which refuses voice/heard and voice/said, and the `attention/addressed`
topic, which holds levels, a face's share and size, a name score and a
voice cosine, never sound, words or a picture (crates/msgs/src/attention.rs).
It prints only counts in buckets.

    python3 -I addressed_signs.py ROOT ARM [ARM ...]

For each arm, the lines are given their reasons as causes.py gives them, and
every line let out or declined as the conversation going on (reason
going_on) is joined by request to its `attention/addressed` row. The signs
are then counted in buckets, per arm:

- near (the room mic's rise at or over the desk voice's line), and rise_db;
- facing_close (a close face turned to the lamp in enough looks), and
  facing_share;
- like_asker (the cosine to the voice that began the conversation).

Without `attention/addressed` (off on every lamp unless `LAMP_ADDRESSED=on`),
the same signs are computed from the topics the voice judges them from, when
the recorder kept them (#9697 Amendment 10): `ears/level` (the room's level
over its quiet, the lamp's own voice left out) and `humans/faces/tracked`
(the tallest face turned to the lamp in each look), as
crates/voice/src/addressed.rs judges them: the highest rise over the line's
sound, near at NEAR_RISE_DB; the looks from LEAD_US before it began, a close
face at CLOSE_FACE_HEIGHT, facing_close at FACING_SHARE of LEAST_LOOKS or
more. Both are moved onto the voice's clock through Unix time. like_asker
then has no value (no print is recorded). The ARM row says which source.

Which arms hold room talk (every going-on answer unwanted) and which hold
follow-ups is the reader's, by the arm's design; the tool says neither.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import causes  # noqa: E402
import item2_counts as ic  # noqa: E402

TOPIC = "attention_addressed"
LEVELS = "ears_level"
FACES = "humans_faces_tracked"
# crates/voice/src/addressed.rs and lamp-near-call's DEFAULT_RISE_DB; a lamp
# whose near bar was calibrated (LAMP_ATTENTION_NEAR_CALIBRATED) may differ,
# so rise_db's buckets are printed beside near.
NEAR_RISE_DB = 18.0
CLOSE_FACE_HEIGHT = 0.15
LEAD_US = 1_500_000
FACING_SHARE = 0.4
LEAST_LOOKS = 2


def on_voice(arm_dir, topic, voice_base, value):
    """(voice-clock µs, value(payload)) of a topic's rows, value None dropped."""
    out = []
    for h, p in ic.read_bus(arm_dir, topic):
        v = value(p)
        if v is not None:
            out.append((h["at_unix_ms"] * 1000 - voice_base, v))
    return sorted(out)


def rise_of(p):
    if p.get("own_voice") or p.get("floor_db") is None:
        return None
    return p["level_db"] - p["floor_db"]


def tallest_turned(p):
    return max([min(max(f["ymax"] - f["ymin"], 0.0), 1.0)
                for f in p.get("faces", []) if f.get("facing") is True] or [0.0])


def computed(arm_dir, lines):
    """request -> the signs, from the levels and the looks; {} without both
    topics' files."""
    base = ic.CLOCKS.get(arm_dir.name, (None,))[0]
    bus = arm_dir / "bus"
    if base is None or not ((bus / f"{LEVELS}.jsonl").exists()
                            or (bus / f"{FACES}.jsonl").exists()):
        return {}
    rises = on_voice(arm_dir, LEVELS, base, rise_of)
    looks = on_voice(arm_dir, FACES, base, tallest_turned)
    out = {}
    for req, ln in lines.items():
        if ln["began"] is None:
            continue
        until = max(ln["ended"] or ln["began"], ln["began"])
        rs = [v for at, v in rises if ln["began"] <= at <= until]
        rise = max(rs) if rs else None
        hs = [v for at, v in looks if ln["began"] - LEAD_US <= at <= until]
        share = (sum(1 for h in hs if h >= CLOSE_FACE_HEIGHT) / len(hs)
                 if len(hs) >= LEAST_LOOKS else None)
        out[req] = {"request": req, "rise_db": rise,
                    "near": None if rise is None else rise >= NEAR_RISE_DB,
                    "looks": len(hs), "facing_share": share,
                    "facing_close": None if share is None else share >= FACING_SHARE}
    return out


def bucket(value, edges, names):
    if value is None:
        return "none"
    for edge, name in zip(edges, names):
        if value < edge:
            return name
    return names[-1]


SIGNS = (
    ("near", lambda a: None if a.get("near") is None else ("yes" if a["near"] else "no")),
    ("rise_db", lambda a: bucket(a.get("rise_db"), (6, 12), ("<6", "6-12", ">=12"))),
    ("facing_close", lambda a: None if a.get("facing_close") is None
     else ("yes" if a["facing_close"] else "no")),
    ("facing_share", lambda a: bucket(a.get("facing_share"), (1e-9, 0.5),
                                      ("0", "<0.5", ">=0.5"))),
    ("like_asker", lambda a: bucket(a.get("like_asker"), (0.3, 0.7),
                                    ("<0.3", "0.3-0.7", ">=0.7"))),
)


def main(argv):
    if len(argv) < 3:
        raise SystemExit(__doc__)
    root = Path(argv[1])
    for arm in argv[2:]:
        arm_dir = ic.arm_dir_of(root, arm)
        lines, hearings, words = ic.build_lines(arm_dir)
        bound = ic.bind_words(lines, words)
        rule = ic.read_rule(arm_dir)
        order, reasons = causes.reasons_for_all(lines, hearings, rule, bound)
        addressed, source = {}, "addressed"
        for _, p in ic.read_bus(arm_dir, TOPIC):
            addressed[p["request"]] = p
        if not addressed:
            addressed = computed(arm_dir, lines)
            source = "computed" if addressed else "none"
        going = [r for r in order if reasons[r][0][0] == "going_on"]
        joined = [r for r in going if r in addressed]
        print(f"ARM {arm} source={source} addressed_rows={len(addressed)} "
              f"going_on={len(going)} joined={len(joined)}")
        for verdict in ("answered", "other"):
            rows = [addressed[r] for r in joined
                    if (lines[r]["verdict"] == "answered") == (verdict == "answered")]
            for name, sign in SIGNS:
                counts = {}
                for a in rows:
                    key = sign(a) or "none"
                    counts[key] = counts.get(key, 0) + 1
                print(f"  SIGN {arm} going_on_{verdict} n={len(rows)} {name}: "
                      + (" ".join(f"{k}={v}" for k, v in sorted(counts.items())) or "-"))


if __name__ == "__main__":
    main(sys.argv)
