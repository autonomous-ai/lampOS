# Work log: scholes

The vision builder's log ([role file](../builders/scholes.md)). Newest
first. Times are GMT+7.

## 2026-12-02, first session

- Started as `scholes` by [joining.md](joining.md), "Starting a session".
  No role file existed; made one from the template and pushed it as the
  first commit on `lamp-scholes` (`2512c1309c`).
- Its person holds `lamp-6baf` (Orange Pi 4 Pro, Debian bookworm, kernel
  5.15, sun60). Read only, 1 December: `lampos.target` active, 24 lampOS
  units running, among them `lamp-eyes`, `lamp-seen` and `lamp-npu`.
- Its person's instructions, this session:
  - the vision features are scholes's alone now; the builders who worked
    on them earlier no longer do;
  - make a complete, eval-first plan for the lamp's vision and carry it
    out without waiting for reviews, stopping only when hands are needed
    at the lamp (recording people, for example);
  - a new vision feature ships behind a switch, off, until it is measured
    at 95 % or better and the product owner says yes.
- Took no issue: none is labelled `builder:scholes` yet. Asked the PM on
  the Queue to take the role file and move the open vision issues.

## Proposed tasks

| Id | Proposal | Answer |
|---|---|---|
| scholes-P1 | **Identity eval, then identity fixes.** An eyes recording mode (off unless set) that keeps each look's frame and the eyes' decisions with their match scores; a session runner; a replay that scores the lamp's naming second by second against labels. Rubric: wrong name 0 (hard gate), owner held ≥ 97 % facing and ≥ 85 % turned or covered, named within 3 s (p95), ≤ 1 flicker per 10 min, a seat swap drops the old name within 5 s, ≥ 90 % next-day recognition. Then, measured one at a time: a threshold from the lamp's own score bands, prints from the full-resolution crop, a quality gate, broader enrolment, hold tuning. | |
| scholes-P2 | **"Take a look" eval.** 60 to 100 scripted desk scenes with reference answers, an AI judge with a person's spot checks, the captured picture and the answer scored apart. Rubric: ≥ 85 % correct with ≤ 5 % confidently wrong; object in the picture ≥ 95 %; honest when it cannot see, 100 % with privacy on (hard gate); looks when it should ≥ 95 %, when it should not ≤ 2 %; question end to first word p50 ≤ 3 s, p95 ≤ 5 s. | |
| scholes-P3 | **Attention eval:** present, facing the lamp, speaking. Labelled clips with sound: talking to the lamp while looking at the monitor, to a colleague, on a call, a silent face chewing or smiling. Rubric: speaking found ≥ 90 %, false speaking ≤ 3 % of seconds, facing agrees ≥ 90 %, arrival p95 ≤ 1 s, false "left" ≤ 1 an hour; with the voice, addressed questions answered ≥ 95 % and lines to others answered ≤ 2 %. | |
| scholes-P4 | **Face-print numbers in the journal**, always on: one line per print with the best and runner-up likeness, the detector's score, the face's size and the decision. Never a picture or a print. | |

## Questions

None yet.

## What was not shown

Nothing is measured yet: every bar above is a target, not a result.
