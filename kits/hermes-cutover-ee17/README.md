# Hermes gateway cutover kit (lamp-ee17)

A ROW for `lampOS/crates/update/src/hermes_install/cutover.rs` (branch `twelve/hermes-cutover`, on #9045): a Hermes
pin bump as the lamp sees one, while Hermes is the lamp's agent and `lamp-hermes-gateway.service` runs.

    KIT_ENV=<env with LAMP_HOST, LAMP_USER, LAMP_SUDO_PASS> KIT_LL=<lampOS/tools/lamp-lock.sh> ./run.sh
    KIT_DRY=1 DRY_SCENARIO=pass|keeper|openclaw|slow ./run.sh      # the mock: no ssh, no lamp

Steps (default all): `lock precheck save bump watch check putback release`. An exit trap runs `putback` when `bump`
ran and no `PUTBACK OK` is logged, then `release`; a putback that is not OK keeps the lock.

## The trigger

`bump` writes the checkout's `.git/HEAD` (`/var/lib/lampos-hermes/.hermes/hermes-agent/.git/HEAD`), as `lampos`,
to another commit: the checkout's `HEAD^` when it has one, else `0123456789abcdef0123456789abcdef01234567`.
`hermes_install::head()` reads only that file, so:

- `present()` is false (`head() != COMMIT`): the next `serve` round's `after_round_asking` writes `hermes-ask.json`,
  records `installing` and starts `lamp-update-harness.service`, as for any missing Hermes;
- in `steps()`, `pinned_there` is false and `aside_needed()` is true (`head != commit`): the pinned installer runs
  anew into `/var/lib/lampos-hermes.new` (bind-mounted on `/var/lib/lampos-hermes` in its own mount namespace) and
  the staged Hermes is verified there while the gateway serves; then `Cut::stop` stops the gateway, `swap_in` renames
  `/var/lib/lampos-hermes` to `.old` and `.new` to `/var/lib/lampos-hermes`, the entry points are written,
  lamp-tasks is try-restarted and its merge (`provider: "custom:lamp"` in the new `config.yaml`) waited for, 20 s
  at most (`await_merge`), `Cut::resume` starts the gateway, and `remove_aside` removes `.old`.

That is the code path a lampOS build with a new `COMMIT` takes on a lamp, without building or staging a lamp-update.
Nothing else is written. `TRIGGER=round` (default) waits for serve's own next round (`--every-s 900`, up to
`ROUND_WAIT=960` s); `TRIGGER=restart` restarts `lamp-update.service` once, whose serve runs a round at its start.

Put back: after a good install the checkout is new and at the pin (nothing to write); after a failure that put the
old Hermes back (`put_back`), HEAD still holds the kit's value and is written back to the saved bytes; a round never
come, the same. `.old` left aside, or HEAD neither value, is `PUTBACK NOT OK` (by hand). Putback touches nothing while
an ask, an `installing` record or the one-shot is there.

## Precheck (VOID unless)

lamp-tasks' `app_engine_default_state` says `hermes` (as lamp-update's keeper asks it, on `/run/lampos-tasks/app.sock`);
`lamp-hermes-gateway` and `lamp-tasks` active; `lamp-openclaw-gateway` and `lamp-update-harness` inactive or failed; both the one-shot's
`/opt/lampOS/update/current/lamp-update` and the running serve's binary hold ` and verified: ` (the staged
cutover's text); the record `installed` at the pin and HEAD the pin; no ask, no OpenClaw install under way, no
`.old`, no `.new`; Harness there; 4 GiB free
in `/var/lib`, 1 GiB MemAvailable (the install's own floors).

## Watch and check

`watch` polls every `POLL_S` (5) s: the record, the ask, the three units' `ActiveState`, and
`journalctl -u lamp-update-harness -u lamp-hermes-gateway -u lamp-update -u lamp-openclaw-gateway -o json` after the
cursor saved before the bump. It ends once the record left `installing`, the ask is gone and the one-shot ended (the
record says `installed` at the end of `steps()`, after `Cut::resume` started the gateway), at most `WATCH_MAX`
(900) s.

`check.py` matches the lines lamp-update says, with UNIT/PLACE filled in:

| line | said by |
|---|---|
| `lamp-hermes-gateway.service stopped for the swap: /var/lib/lampos-hermes is replaced by Hermes 0.22.2, so nothing runs from it meanwhile` | one-shot, `Cut::stop` |
| `Hermes 0.22.2 staged in /var/lib/lampos-hermes.new and verified: <hermes --version>` | one-shot, `steps` |
| `/var/lib/lampos-hermes swapped for the Hermes staged in /var/lib/lampos-hermes.new: the one before moved aside to /var/lib/lampos-hermes.old` | one-shot, `swap_in` |
| `Hermes 0.22.2 (<commit>) installed for lampos at /var/lib/lampos-hermes/.local/bin/hermes; ...` / `Hermes is not installed: ...` | one-shot, `steps` |
| `the Hermes moved aside to /var/lib/lampos-hermes.old removed` | one-shot, `remove_aside` |
| `the install failed: the Hermes moved aside to /var/lib/lampos-hermes.old put back in /var/lib/lampos-hermes, its entry points kept` | one-shot, `put_back` |
| `Hermes's settings merged by lamp-tasks in <ms> ms: ...` / `... not merged by lamp-tasks in 20 s: ...` | one-shot, `await_merge` |
| `lamp-hermes-gateway.service started after the swap: it ran before it` | one-shot, `start` |
| `lamp-hermes-gateway.service left stopped ...` / `... not started after the swap: ...` | one-shot, `finish`/`start` |
| `lamp-hermes-gateway.service started: Hermes is the lamp's agent` / `... start asked: ...` / `... start skipped: ...` (#9170) | keeper, `gateway_on` |

PASS only if: (1) the staged-and-verified line comes before systemd's stop of the gateway, which comes before the
stop line (at most 30 s; `Cut::stop` says it once `systemctl stop` returned), the swap line after the stop line, the
lamp-tasks merged line (not the not-merged one) after it and before the gateway's next systemd start, with the
started-after-the-swap line; (2) the gateway active at
the end and `/health` 200; (3) no start of `lamp-openclaw-gateway` in the journal and no poll that saw it up; (4) no
`.old` at the end (removed once the new Hermes runs, or renamed back after a failure after the swap); (5) no keeper
start line, and no systemd start of the gateway but the cutover's own, between the stop and the
started-after-the-swap line; (6) our own downtime, systemd's Stopped of the gateway to its next Starting (the start
issued), at most 5 s (the stop's tail, the state carried, two renames, the entry points, lamp-tasks' restart and
merge). Hermes's own start, Starting to Started (33.5 s on ee17), and the whole stop to active are printed as `INFO`,
not judged. The checks read `/health` only: a real task through the forwarder after the swap is left to the person.

## The mock

`KIT_DRY=1` swaps ssh for `mock/`: the command runs here with `mock/bin` (sudo, which checks the password came on
stdin, runuser, systemctl, journalctl, curl, git, df) first on PATH and `R` the fake root `mock/setup.sh` makes; each
poll is one tick of `mock/<scenario>/states.tsv`, laid on the fake root, and journalctl hands out
`mock/<scenario>/journal.jsonl` up to it. `pass` (2.8 s of ours, then Hermes's own 33.5 s start) must PASS; `keeper` (the keeper starts the gateway in
the gap), `openclaw` (OpenClaw's gateway goes active while Hermes stages) and `slow` (9.4 s of ours: a slow lamp-tasks merge) must FAIL.

## Only on the lamp

Whether the one-shot's sandbox lets `unshare --mount` and `mount --bind` run (root, no `RestrictNamespaces`; not yet
seen on a lamp), how long the staged install takes (the clone, venv and deps stages: `WATCH_MAX` may need raising), whether a round's
other work delays the ask, the real gap, the systemd job fields (`JOB_TYPE`/`MESSAGE_ID`) the lamp's journal carries,
and whether the installed lamp-update also has the keeper's hold (#9045's last commit says no line; the precheck can
only see the cutover's text).
