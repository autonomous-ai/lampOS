# Request freeze v1 · 7 December 2026

200 held-out requests: 100 per lamp slot, with 20 facts, context, uncertainty,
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

`public-development.json` contains 30 disjoint public questions. These are the
only supplied tuning questions; they do not cover tools or social conversation.
Never tune on the held-out 200. Before capture, the holder must freeze the visual
props, disposable app, test memory identity and observed-state protocol; these
questions alone do not supply or authorise a scene.

## Request freeze v2 · 12 December 2026

A lamp is heard, not read, and nobody reads it a passage before asking. So v2
drops v1's 80 reading-passage requests (context, uncertainty) for 80 everyday
spoken asks, in two kinds: `quick` (word meanings and sums) and `howto` (cooking
how-tos). Each is an utterance a person really said to a voice assistant,
from Amazon MASSIVE 1.1 (en-US, test and dev partitions), picked by a seeded rank
with its filters set before selection (`../sample-everyday.mjs`;
`everyday-sources.json` records the seed, filters and every exclusion, including
six asks named unscorable by hand, each with its reason). Keys are the curator's,
written after selection and before any reply (`everyday-keys.json`).
`facts-key-rulings-v2.json` applies the judges' rulings on disputed facts keys:
two corrected to the Tests audit's acceptance, one replaced by the next question
by v1's own rule. Facts, tools and social are otherwise v1's byte for byte.
`node ../build-corpus-v2.mjs --check` rebuilds `corpus-v2.json` and
`requests-v2.json` and fails on any difference. `everyday-development.json` has
20 disjoint asks for tuning.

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

MASSIVE: FitzGerald et al. (2022), Amazon. Selected utterances are provided under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); the keys are ours.
[Dataset](https://github.com/alexa/massive).
