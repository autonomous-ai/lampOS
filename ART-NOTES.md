# art-memstack-1208

Draft art for the long-history memory corpus ON arm. Not a PR, not for merge.

Base: origin/lamp-voice e448501aa1 (train 1434 / build 18217).
Merged with `git merge --no-ff`, in order:
#9623 c740403cc7, #9632 058e5950a0, #9630 4779df9618, #9424 974fee829e,
#9640 32267448c0, #9382 60948117d0, #9676 42eec08633, #9675 11a54167a5,
#9656 9c2bd77fba, #9333 23f8200340.

Left out:
- #9626 b34ca6bb32 and #9628 154e485eaf: both stack on an older #9623 (not
  on c740403cc7); merging #9626 gave 57 conflict hunks in 8 files
  (remember.rs alone 32), all from the old #9623 copies. Needs a rebase of
  each onto #9623's current head first.
- #9629: closed; carried on train 1434, already in the base.

Conflicts, each resolved keeping both sides (lines as in this tree):
- #9676, lampOS/docs/switches.md:247-248: #9382's LAMP_MEMORY_LOOKUP_DEBUG row
  and #9676's LAMP_MEMORY_DONT_KNOW_RECALL_TOOL row, both kept.
- #9675, lampOS/docs/switches.md:439-441: #9675's on-in-product text for
  LAMP_DESK_OWNER_HOLD / LAMP_LAMP_LINES_OWNER, plus #9382's sentence on
  LAMP_DESK_OWNER_HOLD (at_desk::saw/now/owner_away) and its
  LAMP_OWNER_AWAY_KEEP row.
- #9675, lampOS/docs/switches.md:488-489: #9675's LAMP_KEEP_DATES row, #9630's
  LAMP_TOLD_DATES row.
- #9675, lampOS/docs/switches.md:530-533: #9675's on-in-product rows for
  LAMP_MEMORY_HITS_ROOM_NOT_ASKER / LAMP_MEMORY_DONE_YES_AGAIN; #9623's
  LAMP_MEMORY_HITS_JOURNAL / LAMP_MEMORY_HITS_TOLD rows as they were (off;
  #9675's unit does not turn them on).
- #9675, lampOS/docs/memory.md:4524: #9623's text (unplaced self-ask) with
  #9675's "on in the product since the memory stack's switch-on, #9390".
- #9656, lampOS/docs/memory.md:1847 and 1873: #9424's "Nightly summaries"
  section, then #9656's "Meaning search" section.
- #9656, lampOS/crates/voice/src/remember.rs:10672: #9623's unplaced guard in
  kept_hits, then #9656's "never asks by meaning" comment before the kept read.
- #9656, lampOS/crates/voice/src/remember.rs:33896-34247: #9676's three
  don't-know recall tests, then #9656's meaning_memory and its two tests
  (git had interleaved them).
- #9656, lampOS/deploy/package-binaries.json:22: lamp-voice's
  lamp-vision-eval, lamp-eyes-replay and #9656's lamp-memory-semantic-probe.

Art fix after CI run 47821389937 (red, shard 3/3):
- lampOS/crates/sim/src/real_voice.rs:467-469: the sim's memory switches gain
  #9675's LAMP_MEMORY_OBSERVE_FOLDS, LAMP_MEMORY_DONE_YES_AGAIN and
  LAMP_MEMORY_HITS_ROOM_NOT_ASKER, in the unit's order, as lamp-voice's
  e448501aa1 test (`the_memory_switches_are_the_product_units_lines`) wants;
  #9675 was rebased before that test landed. (Attempt 1's other red,
  lamp-addons judge.rs:672 "asked", is a 5 s recv timeout in a crate the art
  does not touch; it passed on attempt 2.)
