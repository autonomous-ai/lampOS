# Builder 4 voice handover · 14 December 2026 · #10529

Archive only. These are independent snapshots of old worktrees, never a
series or a candidate for installation. No product files changed. Use a
clean disposable checkout of the exact base in each row. From its root,
use git apply --check --unidiff-zero with the corresponding archived patch
before applying it. Zero-context patches depend on exact line numbers.
The checks here verify reconstruction only. None establishes runtime safety.

| Patch | Original base | Status |
|---|---|---|
| 10108-one-face | e96bae21a22fa48356aaacec1eda424d6f07cf90 | Set aside. A face in view does not prove a common speaker. |
| direct-comparison | 72e839f1831f1398ff2116857da69ea369056f88 | Unfinished observation of direct calls before caller replacement. Missing comparisons remain unknown. |
| gate-evidence | 80148bf9dffd491ec59e34c9a4652b148049a319 | Unfinished detector timing and scoring notes. Detector start alone gives no acoustic onset or complete trial census. |
| stop-20165 | 17058a2d39b18453dd1fa43a2a9641377a6fa320 | Historical failing tests on 20165. Use the landed fix from #10456 for current code. |

The local dropped-answer smoke rigs use a temporary loopback override and
remain outside the product. Their product fix is #10260. The separate
playlist, stop player and receipts stay with the test holder and Builder 4.
