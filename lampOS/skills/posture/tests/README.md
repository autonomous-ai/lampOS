# Posture's tests

**How they were made.** Not on a lamp, and not recorded: each case's
`.jsonl` files were written by a script in the format `lamp-bus record`
writes, as Sit back's were. `lamp-seen` checks the posture every 30 s from
0 s, and says `humans/posture` as its window says it
(`crates/seen/src/pose/window.rs`): from the second check (30 s into the
sitting), over the newest ten checks (`pose::window::MOST_SAMPLES`), with
`window_s` the oldest check's age and its 30 s, at most 300 (five
minutes, full from the tenth check at 4m30), `bad_share` the share of
those checks bad, `region` the region most often high among the bad ones
(`general` with none), and a 90 s lifespan. One face every 1.5 s through
the first 20 minutes (and from 33 to 36 in the half-hour case), else every
30 s (a second, smaller face to one side where a case says someone else
is in view; none once they have gone); and the voice resting unless a case
says they talk. Each case's local time is its `expect.toml`'s `clock`.
Re-recording a case on a lamp, with its owner's yes, replaces the written
one.

**Run** with `lamp-skills test lampOS/skills/posture` (or `cargo test -p
lamp-skills`, which runs every skill's cases). That it reads the posture
alone, one trigger a region, the owner's numbers and lines that give no
number and name no condition is
`posture_reads_the_posture_alone_and_names_a_region_never_a_condition` in
`crates/skills/tests/it/skills.rs`; that a line never heard comes again at
the next check is `an_unsaid_posture_line_comes_again_at_the_next_reading_while_still_bad`
there; `shared_cooldown` itself is `crates/skills/tests/it/shared_cooldown.rs`.
That a bad posture alone brings no word from Sit back is Sit back's
`a-bad-posture-alone-is-let-be`.

| Case | What it holds | Result (`lamp-skills test`) |
|---|---|---|
| `a-word-for-the-neck` | 11:00, every check bad from 0 s to 10 minutes, region `neck`, then sitting well | Pass: at 4m30, the window full (ten checks): turns to the face and says the neck's line, once |
| `a-word-for-the-back` | As the neck's, region `trunk` | Pass: the back's line at 4m30, once |
| `a-word-for-the-shoulders` | As the neck's, region `upper_arm` | Pass: the shoulders' line at 4m30, once |
| `a-word-for-the-forearms` | As the neck's, region `lower_arm` | Pass: the forearms' line at 4m30, once |
| `a-word-when-no-region-stands-out` | As the neck's, region `general` (bad by the RULA risk alone) | Pass: the `general` line, sit up tall with the shoulders relaxed (the owner, 27 Nov), at 4m30 |
| `a-word-at-seven-checks-of-ten-bad` | Seven of every ten checks bad, all through (`bad_share` 0.7) | Pass: the neck's line at 4m30, once (the owner, 30 Nov: "7/10 checks that bad is enough to trigger") |
| `let-be-at-six-checks-of-ten-bad` | Six of every ten checks bad, all through (`bad_share` 0.6) | Pass: nothing, under seven of ten |
| `let-be-before-the-window-is-full` | Nine checks bad (0 s to 4 minutes), then up and gone at 4m30 | Pass: nothing: the window never full (`window_s` 270 at most) |
| `no-word-without-lamp-seen` | `humans/posture` declared, never said | Pass: nothing |
| `a-word-with-someone-else-in-view` | Sitting well to 8m30, bad from 9 minutes, a second face in view from 9 to 14 | Pass: said at 12 minutes, the seventh bad check of ten, with them there (no others-in-view hold, the owner, 27 Nov) |
| `held-while-they-talk` | Sitting well to 8m30, bad from 9 minutes, a conversation from 11 to 14 | Pass: due at 12, held, said at 14m30, the voice resting 5 s and the lamp quiet 10 s |
| `a-word-late-at-night` | 22:00, bad neck to 10 minutes | Pass: the neck's line at 4m30 (no `[quiet]`, the owner, 27 Nov) |
| `off-when-asked` | `wellbeing_nudges(how = "off")` at 10 s, bad neck all through | Pass: nothing (`[stop]`; its kind, `posture`, is taken only where the function is shared, as on a product lamp) |
| `one-word-when-the-slump-moves` | Bad neck to 8 minutes, then bad back to 20, then sitting well to 50 | Pass: the neck's line at 4m30 and no word for the back: one 30-minute `shared_cooldown` for the five regions (the owner, 30 Nov: "they still need to sit straight, so it mean all 5 lines just the same to them") |
| `a-second-word-half-an-hour-on` | Bad neck for 40 minutes, then sitting well to 50 | Pass: the neck's line at 4m30 and again at 34m30, not before (the owner, 30 Nov: "cooldown is now 30m") |
