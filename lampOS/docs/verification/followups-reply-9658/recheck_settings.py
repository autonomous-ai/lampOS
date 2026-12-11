"""Recheck a three-arm run's per-block settings hashes (#9658, 11 Dec): did the arms
differ only in their own three keys and the voice's per-start sessions folder?

    python3.12 -I recheck_settings.py RUN ENVIRON CMDLINE [--set KEY=VALUE ...] [--unset KEY ...] [--argv0 PATH]

RUN is friday_run.py's output folder: ledger.jsonl and cases/NNN-before.json.
ENVIRON and CMDLINE are raw copies of one running voice's /proc/<pid>/environ and
/proc/<pid>/cmdline, kept on the Mac that holds them; nothing from them is printed.
--set adds or replaces a LAMP_ key before hashing (the run's drop-in gave every arm
LAMP_SECOND_PREPARED=on and LAMP_SECOND_STAGE_CLOCKS=on); --unset drops a key the
captured voice has and the run's didn't (a later profile's drop-in); --argv0 replaces the
program path (the stage's binary, if it ran from another path).

For each block (one voice invocation), the captured command line gets that block's
own sessions/<invocation> argument, and the hash is computed the way the run's
arm_settings did, before the sessions cut. A block matches when that hash is its
receipt's other_config_sha256. Every block matching means nothing else differed:
the arms ran on one configuration apart from their keys and the per-start folder.
Prints counts per arm only.
"""

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from pathlib import Path

VARYING = (b"LAMP_SECOND_PAUSE_CHAT", b"LAMP_SECOND_CHAT_HTTP_TAIL", b"LAMP_SECOND_EARLY_FINALIZE")
SESSIONS = re.compile(rb"^(/var/lib/lampOS/voice/sessions/)[0-9a-f]{32}$")


def old_hash(env, command):
    """arm_settings.settings's digest as the run computed it (no sessions cut)."""
    rest = [k + b"=" + v for k, v in sorted(env.items()) if k not in VARYING]
    digest = hashlib.sha256()
    for field in [*rest, command]:
        digest.update(len(field).to_bytes(8, "big"))
        digest.update(field)
    return digest.hexdigest()


def lamp_env(raw):
    env = {}
    for item in raw.split(b"\0"):
        if item.startswith(b"LAMP_"):
            key, sep, value = item.partition(b"=")
            if not sep or key in env:
                raise ValueError("ambiguous lamp environment")
            env[key] = value
    return env


def with_invocation(cmdline, invocation, argv0=None):
    args = cmdline.split(b"\0")
    hits = [i for i, a in enumerate(args) if SESSIONS.match(a)]
    if len(hits) != 1:
        raise ValueError("the command line has no single sessions/<invocation> argument")
    args[hits[0]] = SESSIONS.sub(rb"\g<1>" + invocation.encode(), args[hits[0]])
    if argv0 is not None:
        args[0] = argv0.encode()
    return b"\0".join(args)


def blocks(run):
    """(arm, invocation, other_config_sha256) per played block, in play order."""
    seen = {}
    for line in (run / "ledger.jsonl").read_text().splitlines():
        case = json.loads(line)
        if not case.get("played"):
            continue
        n = case["attempt"]
        receipt = json.loads((run / "cases" / f"{n:03d}-before.json").read_text())
        key = receipt["invocation"]
        row = (case["arm"], key, receipt["other_config_sha256"])
        if seen.setdefault(key, row) != row:
            raise ValueError("one invocation with two arms or two hashes")
    return list(seen.values())


def recheck(run, environ, cmdline, sets=(), argv0=None, unsets=()):
    env = lamp_env(environ)
    for key in unsets:
        env.pop(key.encode(), None)
    for item in sets:
        key, sep, value = item.encode().partition(b"=")
        if not sep or not key.startswith(b"LAMP_"):
            raise ValueError("--set takes LAMP_KEY=VALUE")
        env[key] = value
    total, matched = Counter(), Counter()
    for arm, invocation, want in blocks(run):
        total[arm] += 1
        if old_hash(env, with_invocation(cmdline, invocation, argv0)) == want:
            matched[arm] += 1
    return {arm: {"blocks": total[arm], "matched": matched[arm]} for arm in sorted(total)}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run", type=Path)
    parser.add_argument("environ", type=Path)
    parser.add_argument("cmdline", type=Path)
    parser.add_argument("--set", action="append", default=[], dest="sets")
    parser.add_argument("--unset", action="append", default=[], dest="unsets")
    parser.add_argument("--argv0")
    args = parser.parse_args(argv)
    result = recheck(args.run, args.environ.read_bytes(), args.cmdline.read_bytes(), args.sets, args.argv0, args.unsets)
    print(json.dumps(result, sort_keys=True))
    every = all(r["matched"] == r["blocks"] for r in result.values())
    print("ALL BLOCKS MATCH" if every else "NOT ALL BLOCKS MATCH")
    return 0 if every else 1


if __name__ == "__main__":
    sys.exit(main())
