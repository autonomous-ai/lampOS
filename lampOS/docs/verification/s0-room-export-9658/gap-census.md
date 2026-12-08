# What the retained recording can tell us about the gaps

The full room window failed its continuity check on 24 of the 31 answered s0 verdicts. One reply had a full-window acoustic measurement. The reviewed prefix method recovered one more. The joined ledger currently has 23 rows labeled `capture_gap`. On the shorter question-only measurement window, 14 of those 23 also had a gap. The other nine had four weak question tails, four poor echo-cancellation fits and one unverified question tail. These counts come from joining on play, request and verdict sequence. [Room ledger](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-prefix.json) · [Question-only ledger](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-input-component.json)

The optional census groups all original full-window `capture_gap` results. It records where each eligible uninterrupted prefix ended and the result of applying the existing scorer to that prefix. The aggregate includes earlier successful prefix recoveries, so these can be reconciled with the published full-window and final counts. Ordinary two-argument invocation produces the original room ledger.

- `last_good_wall` places the wall timestamp of the last complete native block before the first eligible skip relative to the scheduled clip playback. The block timestamp can precede the skip. It does not locate the person’s last sound.
- `search_coverage` compares original PCM extent on the native monotonic clock with the scorer’s search from 300 ms before the attributed first-audio stamp to 1,600 ms after. The first and final samples must cover the entire search for `covers_search`. The search is a permitted interval for an onset, not an observation of speech.
- `prefix_result` gives the checked-in scorer’s reason or one of the two previously qualified recovery bases. `search_incomplete` means the prefix ended too early to complete the onset search. `word_context_incomplete_or_unconfirmed` means there was less than the standard five-second word context and the complete-short-answer checks did not pass. `no_compatible_prefix` leaves both timing bands unknown. If a field label such as `unverified_answer_words` survives on a complete search, preserving more mic blocks alone does not establish the missing word evidence.

The holder can run the following command locally with the same decoder environment and model as the reviewed exporter. Use the original scorer directory from 5657c4f81. The census verifies all four script hashes. Its JSON contains only fixed labels and aggregate counts.

```sh
python3.12 -IB room_marks.py --gap-census SCORER_DIR KIT_DIR
```

To reproduce the synthetic controls, use the existing ten native room fixtures and a Python 3.12 environment with NumPy and SciPy. Supply the same local word reader and model via `ANSWER_VENV` and `ANSWER_MODEL`.

```sh
git show 53967c1f6a:lampOS/docs/verification/s0-room-export-9658/room_marks.py > /tmp/original-room-marks-9658.py
python3.12 -IB verify_gap_census.py SCORER_DIR /tmp/original-room-marks-9658.py
```
