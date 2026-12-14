# Caller comparison, 14 December 2026 · #10529

[TV-loop scores](tv.tsv) reconstruct [the 10–11 December estimate](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7605444103).
The hold landed later. These are counterfactual per-line decisions on fixed
chains, not a live replay of how answers would change the next window.

Leg 1 = w, 2 = w2. Within each chain use the first answered line as
anchor, replacing it on every recorded direct call. Exclude anchors.
All 171 remaining lines are outside the play log. Keep the 66 whose
recorded length was at least 1.50 seconds. Use the unordered (leg-request,
leg-anchor) pair's archived CAM++ cosine from raw mic2. Of the 48 below
0.30, 26 follow a played anchor and 22 a loop anchor. The other 105
shorter lines among the 171 are unscored. No text or audio is included.

For a strict threshold b count rows with cosine < b. Verify with
`awk -F '\t' 'NR>1 && $7<b {n++} END {print n+0}' b=0.30 tv.tsv`.
The source precision is four decimal places. The live journal rounds to
two. A printed 0.10 cannot establish which side of 0.10 the actual score
was on. [The five reported live scores](https://github.com/autonomous-ai/lampOS/issues/10529#issuecomment-7697552811)
are a selected incident, not an estimate of speaker accuracy.

| Strict bar | TV held of 48 previously held | Reported 5 admitted by this check |
|---|---:|---:|
| 0.30 | 48 | 0 |
| 0.26 | 42 | 4 |
| 0.10 | 11 | 4–5 |
| 0.09 | 10 | 5 |
| Off | 0 | 5 |

Source SHA-256 digests for the privately retained input tables

- calls.tsv `f0995bb21a415392d923f8d5ce066b94cbee30d968dde28a11a93de14a1ac87f`
- marked.tsv `432d2fdb138373df2a6de92a2688f4ac1bc594ec4fbcfccb654cb64021acd6ae`
- pairs.tsv `be5d230b3578a2b6c3dc9d6c5f5890828c6ca6a53b2f931ca9fd7b6fb0be25f5`

## Retained live window · 14 December, GMT+7

[All 36 distinct requests](live.tsv) from the supplied numeric journal
export. The source's 51 lines are one header, 49 records and one retention
footer. Group by voice process and request. Replace the two PIDs by
chronological epochs. For each of 13 held requests one additional
same-second held row has no score. Keep the scored row, count both in
source_rows. All other requests appear once. Times are HHMMSS. Empty
cosines are missing, never zero. Source SHA-256
`9b49e8bca79a0b57ecb702f8dc62eb94118091a5fe4e55175ab8b1d74cb7338f`.

The journal retained data only from 18:24:22. No scores survive in this
export from 16:07 until then. The first and last observations are 18:24:56
and 18:46:38. There were 21 scored requests (13 held, 8 passed this check)
and 15 without a score. Passing the check does not establish a reply.
Neither the speaker's identity nor the duration is in this export. No
claim of error rate by speaker or line length follows from these rows.
