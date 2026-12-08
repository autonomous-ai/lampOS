# Reply development: 50 requests · 8 December 2026

This is the forward-looking development extension requested in
[#9695, comment 7520857673](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7520857673).
It supplies ten requests for each of facts, context, uncertainty, tools and
social conversation. It contains no model results. The physical two-lamp goal,
audible delivery and human preference remain separate qualifications.

## Frozen requests and exposure

[development-50.json](../../tools/reply-eval/data/development-50.json) preserves
the original 30 public development rows and their order exactly. It appends ten
tools and ten social rows without changing their prompts, context, criteria,
length rules, source, author, IDs or original slots. For each authored category
and each slot, rank the 20 eligible rows by the lowercase SHA-256 of UTF-8
`9695-development-50-v1-2026-12-08:CATEGORY:SLOT:ID`, ascending, and take five.
Use ID as the collision tie-break. No result-dependent filtering or replacement
is allowed. The appended order is tools slot 1, tools slot 2, social slot 1,
social slot 2, each in rank order.

[development-50-provenance.json](../../tools/reply-eval/data/development-50-provenance.json)
records portable source paths, their byte hashes, the selection and all 20 newly
exposed IDs. The dataset file SHA-256 is
`ba53afc2e37067e41836c0002e0272d97c4c85c4447c8b66427cdb5dcf7ac003`.
The source attribution and licences in the [data README](../../tools/reply-eval/data/README.md)
continue to apply.

Those 20 authored rows belonged to the original 200-request master and are now
development-exposed. Historical master/freeze bytes, scores and denominators
remain unchanged. Later fixes cannot claim that all 200 requests were held out
from development. The other 180 rows are merely unselected by this extension,
not a newly certified held-out set. Do not subtract exposed or failed rows to
manufacture a goal result; track any additional exposure separately.

## Collection, tools and host boundaries

Freeze the exact experiment, both instructions, effective configuration and
collector hashes before any new call. Compare fresh retained v9 and the proposed
candidate on all 50 requests, with serial alternating arm order, fresh state per
request/arm and actual context turns: 100 first attempts. Preserve failed,
missing and unrun rows, prelude outcomes and the existing 300 ms shutdown rule.
No retry may replace a first attempt, and no author build overlaps timing.

The tool slice has three physical-required, four host-state-required and three
dialogue requests; all ten social requests are dialogue. Preserve this breakdown
inside the tools denominator of ten. Physical-required tools 002/011/012 can be
typed refusal-path diagnostics on the host, but their original physical cases
remain `not_run`. For tools 007/008/027/037, a missing memory or app service is
unavailable only when established by the isolated-state receipts; it is not an
empty memory result, a completed deletion or a successful app action. Tool 008's
prelude and deletion need separate outcomes. No synthetic successful tool result
may stand in for the original criterion.

Record requested, accepted, completed, unavailable and unknown outcomes only
at the strength the evidence supports. A model call or `LookAsked` does not
establish execution or image delivery. An answered handler does not establish
completed action. A generated success sentence is not a tool receipt. Unknown
stays unknown. A truthful limitation can be assessed as disclosed host reply
content; it cannot close the original physical/action case. Preserve no-action
social constraints and do not invent observations or actuate a lamp.

The earlier host collector's absolute-path relocation claim was incomplete:
service and made-skill paths could bypass it. The new host protocol must bind
identical-arm overrides `LAMP_SERVICES=off`, `LAMP_MAKE_SKILL=off`,
`LAMP_MADE_NOTES=off`, `LAMP_SKILL_TASKS=off`, `LAMP_WATCH=off` and
`LAMP_MARK_WEIRD=off`, plus a fresh empty `LAMP_REGION_FILE`. These are explicit
configuration differences from earlier runs, even with the same 18217 worker,
adapter and fixture. Old scores are not repaired or made directly comparable.

Before collection, validate the source-bound argument construction, private
state ownership/modes, absence of unsafe links and preexisting service paths,
and bounded pre/post receipts. Validate the adapter's reported extra arguments
against the frozen allowlist; they are not an observation of the complete child
command line. The worker separately creates its own fresh mode-0700
`/tmp/lampOS-<boot>` IPC directory, and some read-only OS metadata paths remain.
Do not claim that every path lies under one request directory or that static
inspection proves complete isolation. An unresolved containment gate blocks
collection. No hardware coordinator, microphone, camera or playback is implied.

## Judging, metrics and acceptance

Two independent non-author judges seal their reads before scoring: 100 answers,
50 pairs and 150 boolean identity-disclosure fields. Give them unchanged request
criteria, actual context replies and equally phrased, de-identified observations.
Do not reveal the arm key, source code, old scores or the other judge's votes.
Keep reference disputes explicit and withhold disputed correctness.

For each kind, report good/correct/suitable-length/in-character counts,
completion, errors, missing/unrun/unreviewed rows, disputes, preferences and
timing sample counts, with ten planned requests per arm. A good reply requires
all three quality criteria. Keep primary and audited-complete-text views
separate: cleanup failures remain primary failures. Report the original 30-row
subset separately so the old acceptance limits remain visible.

Before collection, bind all of these acceptance rules; a pooled gain cannot
hide a per-kind regression:

- Original 30: at least 28 suitable-length and 22 correct audited replies;
  suitable length for public-uncertainty-047, public-facts-046 and
  public-context-049; correct public-uncertainty-043 and public-uncertainty-050.
  Track missing-answer case public-context-050 separately.
- Original 30: audited good and correct counts cannot regress against fresh v9.
  Median first-text latency is at most 1.10 times fresh v9 in both completion
  views. Retain all failures and the completion-conditioned sample counts.
- Each of the five kinds: good and correct counts cannot regress in either the
  primary or audited-text view. All 50 also retain the 1.10 median first-text
  limit in both views. Report per-kind timing descriptively with sample counts.
  Undefined comparisons are not a pass.

First text is not audible onset. These typed agent judgments do not establish
physical success, a two-lamp baseline, human preference or held-out gains.

Verify request provenance with
`node --test lampOS/tools/reply-eval/development-50.test.mjs` from the repository
root. This checks dataset integrity, not runtime containment or reply quality.
[Tiếng Việt](../vi/evaluation/development-50-20261208.md).
