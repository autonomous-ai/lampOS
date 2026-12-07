# Host check · 7 December 2026

`node --test lampOS/tools/reply-eval/*.test.mjs`: 26 tests pass.
`node --check lampOS/tools/reply-eval/form.js`: passes.
The corpus test reproduces the request freeze, checks the author's unchanged
bytes and confirms development/held-out separation. Other tests cover invalid
records, failure denominators, independent judges, per-lamp thresholds, blind
field filtering, human/proxy separation, panel coverage and HTTP persistence.

Synthetic Node fetch on this Mac's loopback interface measured the interval
from request start through full response body, including disk write on a save:

| Operation | Milliseconds |
|---|---:|
| First page response | 25.97 |
| First session response | 6.82 |
| First save | 8.27 |
| Save p95, 30 sequential saves | 2.64 |
| Save maximum | 8.27 |

The local save target is 500 ms. The page marks a choice immediately, disables
submission while saving, advances only after success, and retains the choice
on a failed save. These checks do not measure browser rendering, a slow office
network, a real phone, reading time or a person's 30-pair completion time.
Computer-use browser access was unavailable. The PM checked the first version
at 390×844 and 360×640: no horizontal overflow, 48 px buttons, 150 ms page load
and 27 ms Start-to-pairs. The Save control fell below the fold. The revision
hides the introduction, fixes choices/Save at the bottom, uses near-black text,
44 px checkbox rows and individual rater links. The PM confirmed those changes at both widths. A final compact revision uses
one row of A/B/Same/Neither, moves identity disclosure below the replies, and
shows disabled Save as a dashed outline labelled "Choose a reply first". That
last compact revision has not been rendered by this agent; a person must do the timed pilot before claiming ten minutes. Synthetic test votes were discarded and are never study evidence.

No lamp was contacted. Zero baseline replies, zero independent judgments and
zero human panel votes were collected by this host check. The relay smoke probe
is separate access evidence, not a baseline. No credentials enter the repository.
