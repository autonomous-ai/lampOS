# Retained-input replay result

[Posted checkpoint](https://github.com/autonomous-ai/lampOS/issues/9660#issuecomment-7506941296),
8 December. These are offline admissions, not spoken replies.

| Matched score windows | Denominator | OFF | ON |
|---|---:|---:|---:|
| Classification-B non-call clips | 387 | 19 | 11 |
| Quiet played meeting lines | 79 | 1 | 0 |
| Desk played meeting lines | 222 | 3 | 0 |

Non-call transitions: 12 suppressed, 7 retained, 4 added, 364 neither.
Added retained IDs: `0128`, `0542`, `0595`, `0787`. ON uses ten line paths
and one sure path. Every non-call remains in the denominator.

ON is the unmodified `name_rule.rs` at
`7c9b0e9fde2bdcaad0c341d35c7c73d976b2036e`, current defaults
`0.999,0.1,0.5,0.3,off,off` with near off. The example imports that local
module for standalone Rust execution; its algorithm is unchanged. OFF is
heylamp-7 at 0.9 on the same score windows. Twenty product tests pass.

Clip windows are [0, 2.5] seconds from the retained clip's onset. No pre-play
scores are available in those cuts. Meeting windows use the retained line's
onset minus 0.3 through onset plus 2.5 seconds, retaining preceding scores
for segment identity. The replay uses retained probe classifications, not a
fresh model call. Missing product lines cannot admit through a retained read.

Whole-clip OFF gives 20 rather than 19 non-calls: `0412` is outside the matched
window. Each complete meeting is 1,786.848 seconds (0.496347 hours); whole
recordings have one quiet and five desk OFF detector hearings. Two desk
hearings lie outside all retained line windows. Neither meeting reaches the
sure threshold anywhere; no retained meeting line opens under ON. The optional
quiet path and conversation carry are not simulated. Do not compare six
detector hearings to zero spoken answers.

Ten non-calls have no overlapping product line; another 17 have less than
half-line coverage. Blocking only absent lines, using the half-coverage proxy
for all admission, or applying it only to segment reads all give 11 non-call
admissions. An unconstrained bench gives 12 because it admits a second read
where no product line existed. Exact request windows, asynchronous read
availability and live STT remain unverified. Retained scores have four decimal
places and 80 ms timestamps; hidden precision is unavailable. Perturbing scores
by ±0.000049 did not change the no-line-gated clip admissions.

The secondary wake guard is 310/413 OFF and 349/413 ON on matched windows:
26 previously admitted calls are lost and 65 gained. The stricter half-coverage
proxy gives 336 ON. These are sensitivity variants, not confidence bounds.
Follow-ups are unmeasured. Neither the guard nor the 97% goal passes here.

The parent independently verified the table digests, exact Git source bytes,
the three executable replay outputs, transition totals and meeting maxima.
No inference, playback or device access occurred. Source data was not changed.

Local report SHA-256:
`340693d305c64c6a972fff88d7fafe992db73f2f9581d8f782077e5235720b8d`.
Rule source SHA-256:
`dd304128ea12b1d69440e5ff5bdf52564b96701c2cdf75630fc0188f0c6d385e`.
The separate local replay receipt retains input, audio, model, source and output
digests and all paired rows. Model hashes identify available assets, not proof
of the historical scoring command. No raw file or private path is published.
