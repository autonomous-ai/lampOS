# Request freeze v1 · 7 December 2026

The historical freeze has 200 requests, originally held out: 100 per lamp slot,
with 20 facts, context, uncertainty,
tools and social requests in each. `requests-v1.json` seals `corpus.json` and
`../RUBRIC.md`; its `sha256` is the canonical content digest, not the file digest.
The request freeze leaves the comparator unbound. `frozen-v1.json` subsequently
binds the successfully probed model in `comparator-v1.json`, retaining the request
freeze digest. No baseline replies or scores are here.

The 120 public items come from Natural Questions (40) and SQuAD 2.0 (80).
The other 80 were independently authored by Tests; neither assigned judge wrote
these questions. `lamp-only-prompts.json` preserves the author's original bytes.
The author manifest and notes record source pins, limits and collection needs.
The old Reviewer 3 draft was never imported.

`public-development.json` retains the original 30 disjoint public questions.
On 8 December, [the expanded-development instruction](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7520857673)
authorized adding 10 tools and 10 social requests from the lamp-only corpus.
`development-50.json` preserves those 30 rows, then appends 20 unchanged authored
rows selected by a fixed SHA-256 ranking, five per category and original slot.
`development-50-provenance.json` records source hashes, the selection rule and
every newly exposed ID. Future comparisons use all five kinds, 10 requests each.

These specific 20 rows are now development-exposed. The historical 200-request
master, its freeze and earlier scores remain unchanged; future fixes cannot
claim all 200 are held out. The other 180 rows are merely unselected by this
extension, not a newly certified held-out denominator. Do not tune on other
master rows under this authorization or subtract rows to manufacture a passing
result. See the [50-request protocol](../../../docs/evaluation/development-50-20261208.md)
for per-kind reporting, acceptance gates and host limits.

Before physical capture, the holder must freeze the visual props, disposable
app, test memory identity and observed-state protocol. These questions alone
do not supply or authorize a scene, service operation or device access.

## Attribution and licences

Natural Questions / NQ-Open: Google Research; Kwiatkowski et al. (2019), Lee
et al. (2019). Selected questions and reference answers, and adaptations of
those items, are provided under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/).
[Dataset and licence](https://github.com/google-research-datasets/natural-questions/tree/master/nq_open).

SQuAD 2.0: Pranav Rajpurkar, Robin Jia and Percy Liang (2018), with passages from
Wikipedia. Selected questions, passages, annotations and adaptations of those
items are provided under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
[Dataset and licence](https://rajpurkar.github.io/SQuAD-explorer/).

The source licences continue to apply to their respective portions in the
combined corpus and request freeze. These notices do not relicense the upstream
sources under the repository's licence. Changes: fixed SHA-256 rank selection,
added spoken passage wrapper, judge criteria, category and slot metadata.
`public-sources.json` records download URLs, full source hashes, filters and seed.
Questions and passage text are otherwise unchanged. No source author endorses
this study. Historical reference answers still need scope checks by judges.
