# A read copy of the experience-eval kit (#9199), for #9784

The first builder's working kit as it stood on its Mac on 8 Dec 2026: scenes, players, scorers, the interleaved A/B
drivers, the lamp-side scripts (`lamp/`) and their tests. It is here to be read and reviewed, on a branch, and is
not wired into CI. The six files one folder up are the part Tests landed on 1 Dec; this copy may differ from them.

What was changed for the copy, and nothing else:
- the lamp is picked by `LAMP=lamp-xxxx` from the team's lamp table `~/lamp-rows/v2/lamps.tsv` (`lamphost.sh`, used by
  `run.sh`, `collect.sh`, `row-9784.sh`; `run.py` reads the `LAMP_SSH_TARGET` they export); none is kept in the repo;
- home paths are written from `~`;
- left out: results, journals, recordings, the local speech model and its Python environment, and dated backups.

What is known to be wrong or unfinished (see #9784):
- it has never produced a full number: the 1 Dec night failed on clock sync, then on the build guard;
- (fixed on seventh/experience-eval, #9784) `bad_moments.py` counted one unit for each full second an answer was
  later than 1.5 s. Now a late answer is one whose first sound comes more than 5.0 s after the question ends, and it
  counts once; the seconds past 1.5 s are reported as `late_seconds_past_1_5`, outside the score;
- (fixed on seventh/experience-eval, #9784) `evaluation.py` read no `lamp-voice provider:` verdicts, and a request
  with none of the four conditional start lines was unknown; now the heard line starts it (see README.md);
- answer capture through the host's microphone needs a host whose microphone an agent may open.

`hillclimb.md` is the method; `README.md` is how a night is run.

## The team kit (#9784): `row-9784.sh`

One baseline night run on a team lamp: scenes A-E on the installed build, nothing overridden (`--no-day-zone`, no
`--judge-answers`: the Mac's microphone is never opened, answer correctness stays unknown), played with `say` from the
Mac beside the lamp at volume 70; with `EMPTY_ROOM=1` also `diagnostics.py`'s blocks (no microphone).

`AB=1` (for Wed 9 Dec) runs the interleaved A/B instead: blocks A, B, A, B ... (`PAIRS`, default 2) of scenes A-E, one
`run.py` run each, on one lamp in one session. Arm A is the installed build as is; arm B adds the `AB_B` config at the
top of `row-9784.sh` (pinned in the kit sha): one line a unit, `<unit> <artifact binary sha256 or -> [KEY=value ...]`.
Today it is #9820 only: lamp-body from the PR's ARM64 artifact (`AB_RUN`, `AB_ART_ID`, zip digest `ART_PIN`, read with
`gh api` and checked by sha) and `LAMP_BODY_CALL_NEEDS_LINE=on`. Staging (once): the dead-man (`systemd-run` timer
running the put-back) first, lamp-update held at `--apply off`, the binary in `/var/lib/ee9784-ab` (a `cp -as` of its
current); each arm switch moves the kit's own `zzzz-ee9784-ab.conf` drop-in in or out, restarts the units and reads back
`/proc/<pid>/exe` sha256 and the environ values (a mismatch is STOPPED). `ab_report.py` scores the blocks per arm (bad
moments, scenes, Implicit, first audio, perk-up = heard its name -> gesture called; on the B arm the ms #9820 (c80b650f4f) journals each call held for its line; stable holds none, so A is "at once by code") and runs `bad_moments.compare`.
Kai is refused for AB (its memory would keep the scenes).

```
LAMP=lamp-52e6 ./row-9784.sh sha                   # the kit's sha12: line 1 of V2's YES file
LAMP=lamp-52e6 PREFLIGHT_ONLY=1 ./row-9784.sh      # every read and guard, nothing changed
LAMP=lamp-52e6 [EMPTY_ROOM=1] ./row-9784.sh        # live, 22:00-07:00
LAMP=lamp-361f AB=1 [PAIRS=2] ./row-9784.sh        # the interleaved A/B, same YES/turn/lock/night rules
./dry-9784.sh                                      # stubs only (dry/): writes dry-9784.txt
```

Kept in `~/lamp-rows/seventh-9784/` (`KIT_HOME`), never in a repo: the frozen copy `frozen/<sha12>/` (mode 0555; the
sha12 covers every `.py`/`.sh` of the kit but the tests and the DRY's), V2's `KIT9784-YES-<hex>` (line 1 = the sha12),
`posts.txt` (START/END lines) and `out-*` (log, results, state before/after). The turn line is
`~/lamp-rows/<hex>-next` (written when empty, refused when another's, our line 1 cleared at the end); the lock is
`~/seventh-watch/lamp-lock.sh` (try, renew, release; kept when the put-back fails). The put-back runs `lamp/restore.sh`
again and diffs `lamp/state.sh` before and after (build, running exe sha256 of the six units, every file under
`/run/systemd/system`, Speaker, live mute): any difference is STOPPED with the lock kept. Lamp-side scripts reach
lamp-actions through `lamp/call.sh`, sent inline, so nothing is written on the lamp but `/run/lampos-eval`.
