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

# art-memstack-1208b

Built on art-memstack-1208 376a8b9ded (the 30-day run's art). Not a PR, not
for merge. Merged with `git merge --no-ff`, in order:
#9626 5f8438ba24, #9633 66928a7d6e (carries #9628), #9631 1184bfa847,
#9635 0790b67441, 9681-recall-fused 96026b5dd6, 9682-nightly-settle
f4212f3b31, #9705 d4ab343bb6.
9682-nightly-settle is based on lamp-voice e00e352ee3, so its merge also
brings lamp-voice from e448501aa1 to e00e352ee3 (91 first-parent commits,
#9395's final version among them); the product unit is unchanged.

Conflicts, each resolved keeping both sides:
- #9626, crates/memory/src/days.rs find_more: #9706's `pick`/`find` closure
  with #9626's `not_ids` bound; the stem prefix fallback first, then
  day_lines' no-word fallback.
- #9626, crates/voice/src/process.rs env lists: #9718's HITS_WITHIN_MS and
  #9626's RECALL_STEM both. docs/switches.md: the RECALL_STEM row, and
  DONE_YES_AGAIN as the art's on-in-product row.
- #9633, days.rs Wider and days_protocol.rs search/recall fields, their
  destructuring and accepted-field list: `day_lines` and `alias` both.
- #9633, crates/voice/src/remember.rs: #9718's hits_within() kept;
  #9628's HITS_TOLD_SEARCH_WITHIN dropped, its one use now
  `Some(hits_within())` (each told search still its own bound, now set by
  LAMP_MEMORY_HITS_WITHIN_MS); dont_know.rs, memory.md and switches.md name
  hits_within in its place. switches.md: the LOOKUP_FOCUS row added.
- #9631, remember.rs session note: #9623's `recall_rule` and #9631's
  `about_rule` both. switches.md: HITS_WITHIN_MS and NOTE_NIGHTLY_SUMMARY
  rows both.
- #9635, process.rs test env values: HITS_WITHIN_MS "150" and
  NOTE_ABOUT_MOST "640" both.
- 9681, days.rs search_wider_more: its meaning ids, then find_more_fused,
  then the art's `mark_used`. find_more_fused: #9626/#9633's find closure
  and fallbacks, then 9681's fusion (keyword limit 50 when fused); its
  name scan also leaves out `not_ids`. search.rs: alias_names and
  names/names_in/fused both. process.rs, remember.rs: DAY_LINES_NO_WORD and
  RECALL_FUSED both (the sorted all-on list: FUSED before STEM).
- 9682, crates/memory/src/summaries.rs (add/add with lamp-voice's #9395)
  and docs/memory-days.md: the art's #9631 text (a summary in the note as
  "about" when asked) and its two tests. nightly.rs: SETTLE_ENVIRONMENT and
  its start line added. memory.md: the art's summary text, Meaning search
  and Recall fused sections, with 9682's "Nightly settle" under Nightly
  summaries. switches.md: the art's NIGHTLY_SUMMARY row plus the
  NIGHTLY_SETTLE row and plain line.
- #9705, process.rs env lists: STEM, FOCUS, HITS_WITHIN_MS and sole_owner
  all. remember.rs session note: recall_rule, about_rule and #9705's
  unplaced_rule (SOLE_OWNER_ROOM_RULE or UNPLACED_ROOM_RULE) together.

Art fix (Mac notes check, .github/tools/lampos-promote tests/notes.rs):
- lampOS/docs/switches.md "In plain words": #9705's
  LAMP_MEMORY_UNPLACED_SOLE_OWNER line was 145 characters, over the 110
  most; cut to 105 with the same meaning. #9705's own branch needs the same.

Two more, merged after the seven: #9728 3b60fc2a93, #9730 80458f3029.
- #9728, remember.rs hits_with_journal_told/journal_told: #9728's told ids
  (journal_told's third field, ToldIds) through the art's per-search
  hits_within() bound, cut count and #9633's focus lines (`found` carries
  the id too). switches.md: #9728's LOOKUP_DEBUG row. Art fix: three
  #9626/#9633 tests take journal_told's third field.
- #9730, process.rs env lists and the all-on list: both. remember.rs: the
  focus note first, else #9730's told_lines_note (said-day or not).
  memory.md, switches.md: the art's rows and paragraphs, plus #9730's
  TOLD_SAID_DAY row, plain line and sentence. Art fix: #9730's test now
  holds the off notes to HITS_TOLD_NOTE / HITS_JOURNAL_NOTE (the art's
  #9628 wording), not #9730's older literal. Open: HITS_TOLD_SAID_DAY_NOTE
  is #9730's text, without #9628's "before you say you don't remember".
