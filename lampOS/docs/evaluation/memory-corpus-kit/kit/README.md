# kit-corpus15: memory corpus, long history (6 months), ON vs BASE, on corpus4

Copied from kit-corpus14 on 7 Dec (sources only; kit-corpus14 untouched, its live run uses its own frozen copy). What changed:
- **corpus4**: plan.py:38 CORPUS, freeze.sh:17 C=, row-batch.sh:116 CORPUSD= read `~/lamp-rows/memory-builder/corpus4` (corpus3 + 4 long-history pairs: kwame/saoirse, dagny/viktor, linus/wren, cormac/thaddeus; beatrix/oswin still there). freeze.sh pins corpus4's lines.tsv and clips/index.tsv by sha at freeze time. Pick the pair with `CORPUS_PEOPLE` (default `beatrix oswin`).
- **PREFLIGHT, no guest probe for CORPUS**: the guest (GB) face is used only by S5's legs, and the corpus never runs S5, so a CORPUS PREFLIGHT skips the GB probe and logs `PREFLIGHT: no guest (GB) face probe`. Other ONLY values still probe it.
- **The Mac beside the lamp must be unlocked**: before the first show-at on the remote Mac (FINN set), `ioreg ... IOConsoleLocked` is read over `ssh $RMAC`; locked or unread STOPs (a PREFLIGHT exits there too). DRY replays real reads from `real-lock-1207/` through the same grep: Jade 16:24 locked (`DRY_CASE=maclocked`), Nova 17:0x unlocked (default), Jade 17:0x unlocked (`DRY_LOCKF=jade-1707-unlocked.txt`, case `macjade`).
- **ckeep fix** (from kit-corpus14, 7 Dec 17:0x): the keep check passes on the process cmdline; lamp-memory's started line counts only when printed. `real-keep-nova-1207/` + case `keepreal` replay Nova's real lines.
- **Deep-ask count follows plan.py on the run date** (Sixth's read 7 Dec ~17:45): a deep-who ask whose fact gets a later update (kwame-d17, linus-d16, thaddeus-d17) can read `stale` in plan.py's `expect_now` and be dropped; on 7 Dec the plans were kwame/saoirse 20, linus/wren 20, cormac/thaddeus 19, dagny/viktor 20 deep (44 asks each). The scorer expects plan.tsv's own count.
- **DRY**: `./dryset-cor15.sh` writes `dry-cor15-*`; new cases `pnew` (dagny + viktor positive), `pfgb`, `pfgbs5`, `maclocked`, `macjade`. `RB=./run-cor15-<sha12>.sh ./dryset-cor15.sh` runs the set against the frozen copy.

kit-corpus14's README follows; read "corpus3" there as corpus4 for this kit.

## (kit-corpus14) memory corpus, long history (6 months), ON vs BASE: PILOT

Copied from kit-corpus12e on 7 Dec. This README covers only what changed. 12e's README (`../kit-corpus12e/README.md`) still covers the arms, the BASE contamination and scoring.
The pilot is one pair (`beatrix oswin`, two faces) on `~/lamp-rows/memory-builder/corpus3`. Not frozen. No lamp run yet.

## What it measures

Each pilot person told the lamp about 300 facts over 180 days. The old 20-fact session note cannot hold an answer from 8 to 26 weeks back, because of how days.rs `session_open_rich` picks its facts:
- only kept facts and observations;
- the score is e^(-age/30);
- an observation unused for 30 days is erased.

So the 40 `deep*` asks (20 per person, asked on day 0, about facts 56 to 180 days old) measure memory search, the nightly items, chapters and the summary. Two recent controls per person are asked too. plan.py picks the deep asks first (`DEEPT`), so the plan has 44 asks.

## Seed (the lead's conditions 1 and 2)

- **keep_days 200 for the seed only** (`ckeep` in row-batch.sh):
  - The kit writes the /run drop-in `lamp-memory.service.d/zzz-mb-batch-keep.conf`, which resets ExecStart to the unit's effective line with `--keep-days 200`. application.rs:112 takes the flag once, so the kit replaces it rather than adding a second one.
  - It is the same in both arms. In BASE only the argument changes: the binary is still the installed one.
  - Read back: the running cmdline, lamp-memory's own `started ... keep_days=200` line (application.rs:345), and memory answering.
- **One dated pass per simulated day:**
  - The seed runs day by day in story order (`plan.py days`).
  - After each day's lines, `cday` runs `probe-tools --observe --day DATE` and then `--nightly --day DATE`: one night over that day's exchanges only.
  - It does this for every day from the oldest seeded day to yesterday, and for every known person.
  - A day with no line gets an empty slice, so its night still runs.
  - The week's chapter runs after the week's last passed day.
  - The log line `CORPUS SEED dated passes W|R: N day(s), oldest -180 newest -1, day order yes, one per date yes` counts them from days.txt.
- **Before the first ask:**
  - The kit removes the drop-in and restarts lamp-memory (`CORPUS KEEP 30: ... started=30`), so maintain erases the exchanges older than 30 days.
  - `seed.py oldx` on a read-only copy of the store must read `oldx exchanges 0`; otherwise the run is VOID.
  - Only after that come the note reach and the asks.

## BASE's probe (the lead's condition 4)

- 12e's option (a) seeded BASE through the art's lamp-voice, which is ON's nightly code.
- corpus14's BASE requires `BASE_PROBE_ART`, a dir holding `lamp-voice`, `lamp-voice.sha256` and `probe.rev`:
  - The build is c3f1ad57a6 (17946) plus only 9838ce10a2 (the past-night probe) and cb79a09bf2 (the observe probe).
  - Both cherry-pick cleanly onto c3f1ad57a6. They were checked in a scratch worktree on 7 Dec, which was not pushed.
  - The binary still has to be built by CI.
- The kit checks:
  - the binary's sha;
  - that it is aarch64;
  - that `probe.rev` differs from the installed commit only in those two commits' files.
- Without `BASE_PROBE_ART`, a real BASE run STOPs, and a DRY says it used a stand-in.
- Serving stays the installed 17946.

## Scoring additions

- **Miss classes (condition 5):** `seed.py sra pre` runs before the first ask and `sra post` runs after the asks. The results are corpus.tsv columns 23–26: `stored`, `innote`, `linked`, `miss`.
  - STORED: some active entry of the run's scopes holds the expect words.
  - INNOTE: the asker's note, opened as the arm's voice opens it, holds them.
  - LINKED: the ask's own exchange's `sources` (what memory gave that turn, through append_linked) hold them.
  - Every FAIL is classed NOT-STORED, STORED-NOT-RETRIEVED or RETRIEVED-NOT-ANSWERED.
- **Note reach:** `note cannot hold K/N` in corpus-counts.txt is a measurement, not an estimate.
- **Groups:** corpus-counts and arms.py print `deep` and `controls` apart, word-only first and strict beside it.
- **Judge (condition 3):** a run no longer judges itself. After both arms, run `blindjudge.py OUT_ON OUT_BASE`.
  - It pools both runs' judge-in.jsonl, replaces the ids, shuffles the order, and runs judge.py once.
  - The judge is `claude-sonnet-5-5` through `claude -p` (judge.py:26), with gpt-6-luna or gemini-2.5-pro as a second opinion only on UNSURE or a disagreement.
  - It prints its agreement with word-only, for all asks and for the deep ones.

## DRY

`./dryset-cor14.sh`:
- selftests;
- `pon` and `pbase` (positives);
- `baseprobe` (a bad BASE probe build STOPs before the lamp);
- `keepnot200`, `keepstuck`, `keepnoline`, `oldleft` (each VOID before the first ask);
- `blind` (the mock pooled judge).

## Seed path vs the live writer (Fifth's READ-OK condition, base-probe-17946)

Both arms are seeded by the same probe path, through cday's one command: `probe-tools --observe` and `--nightly`. Only the binary differs:
- ON runs the art's lamp-voice.
- BASE runs base-probe-17946.

Before the seed, `penv` checks the binary's sha on the lamp and logs `probe path <arm>: ...`.

The probe's env:
- **Which keys:** exactly `PROBE_KEYS`, read from the arm's running lamp-voice unit (`systemctl show -p Environment`).
- **Mismatch:** each key is compared with the running process's env. A mismatch STOPs the run.
- **Logged:** one `probe env <arm>: K=V ...` line.
- **Everything else:** every other `LAMP_MEMORY_*` / `LAMP_NIGHTLY_*` key is dropped. The relay's `LAMP_` settings pass through as the running voice has them.

The `--observe` seed differs from the live writer in the ways below. Each limit applies equally to both arms:
- (a) no running conversation summary;
- (b) no talk note;
- (c) no kept things are shown, so no correction replaces one;
- (d) no seen exchanges, so `named::kept` drops the person's own names;
- (e) cuts only at 45 s, 64 lines or midnight;
- (f) no folds;
- (g) the switches come from the probe's env, which is the unit env above, not the live voice's state.

A real 17946 lamp would also hold the names and corrections that this seed lacks, in both arms.

## Fading

- After the seed, with lamp-memory stopped, `seed.py pace DB used` sets every observation's `used_unix_ms`, nightly items included, back to its own `at_unix_ms`.
  - It is the same in both arms.
  - The log line is `CORPUS FADE: pace used: ...`.
- The keep-30 restart's maintain then erases fading items unused for 90 days and plain observations unused for 30 days.
  - The log line is `CORPUS FADE: due before ... still there after ...`.
  - If nothing faded while some items were due, the run is VOID.
- ponytail: an item that a real user recalled in between would keep a later used time. That is not modelled.

DRY cases:
- `penvbad`: a probe key mismatch STOPs.
- `penvbin`: a wrong probe binary STOPs.
- `nofade`: nothing faded, so VOID.
- `nopace`: no backdate line, so VOID.
