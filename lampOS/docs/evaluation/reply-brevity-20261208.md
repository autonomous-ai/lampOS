# Reply brevity: development follow-up, 8 December 2026

This follows #9844's reviewed grounding revision at
`be092abaccef3ebb48912a1ea21caefd94c82619`. The current revision keeps passage grounding and asks for the requested fact,
including its number/name, with only qualifications needed for accuracy. It omits
unrequested background and avoids disputing ordinary paraphrases. The default for a short factual answer is one sentence, usually 5 to 15 words;
accuracy and requested detail may need more. This is not a universal one-sentence
requirement. No output truncation, sentence parser, token limit, tool
permission or streaming change is added.

The v5 diagnostic had ten non-good candidate replies and four unsuitable-length
judgments. Three are padding: uncertainty-047 repeats a six-district list,
facts-046 adds an unobserved lookup preface, and context-049 adds an unnecessary
disclaimer. Context-050 is an incomplete answer despite being short; it remains
a separate substantive miss, not proof of verbosity. The frozen criteria are
unchanged. Earlier results remain in [the grounding report](reply-focus-20261208.md).

## Frozen v6 comparison

The baseline is the reviewed #9844 v5 instruction, not #9711's earlier wording.
Both arms use the same unchanged 18217 host spoken worker with typed-STT fixtures,
30 public development requests, fresh state, and one first attempt per question.
Calls run serially with alternating arm order. No held-out request or reference
is changed. Two non-author judges receive a newly shuffled anonymous packet;
all identity fields must be completed before the two seals are scored.

Before collection, the targets are at least 28/30 suitable length and 22/30
correct in the audited text view, all three named padding cases suitable, and
preservation of the two v5 grounding repairs (uncertainty-043 and -050). Track
the missed-country answer separately. First-text median must remain within
+10% in both the clean-completion and audited-text views. Also report P90 and
turn-completion time. These are development thresholds, not product guarantees.

Primary scores retain every failed attempt in the 30-item denominators. The
separate text view uses the unchanged completion audit, including verified
forced reaping for a cleanup error. It does not turn cleanup or delivery into
success. The same runtime binaries remain on LampSSD; local test/build work
finishes before collection. Shared-host load and remote-model variability remain.
This is neither an audible timing measurement nor a human/two-lamp result.

Evidence: `/tmp/third-9695-development-v6`. #9844's
reviewed head, #9711's sealed candidate and both evening kits are unchanged.

## V6 result: shorter, but worse quality

The broader one-sentence revision failed. Two independent sealed reviews covered
all 60 answers/30 pairs; packet canonical digest
`cb4e79f924fa31844176b84455f5990012a065012c924db5c7d776890a2f365b`.
Review digests: `136fc3de812559c6b60c8bf458c93ae236164b82cf3baa486c85f07581139ef1`
and `8794d87924ca4e6fda127f5785e48f1ad436dcf859f5ac01e97e82764a3a972d`.
Neither judge reported known identity.

| Measure | #9844 v5 baseline | V6 candidate |
|---|---:|---:|
| Good, all outcomes | 19/30 | 16/30 |
| Correct, all outcomes | 23/30 | 18/30 |
| Good, audited text | 19/30 | 17/30 |
| Correct, audited text | 23/30 | 19/30 |
| Suitable length, audited text | 23/30 | 25/30 |
| Both judges prefer, complete-text pairs | 6/30 | 5/30 |
| Clean / forced-cleanup / missing reply | 29 / 1 / 0 | 27 / 2 / 1 |
| Median first text, clean completions | 1,536 ms | 1,466 ms |
| P90 first text, clean completions | 2,980.6 ms | 2,572.8 ms |
| Median first text, audited text | 1,536 ms | 1,487 ms |
| P90 first text, audited text | 2,958.8 ms | 2,507.4 ms |
| Median turn completion, audited text | 3,038.5 ms | 2,692 ms |
| Median reply words, audited text | 17 | 15 |

The primary score retains all three cleanup errors and the candidate's missing
uncertainty-045 reply. The separate audit establishes 30 baseline / 29 candidate
complete texts, not successful delivery or cleanup. The missing reply is not
replaced. Four baseline/five candidate reference disputes remain withheld.

Two of the three padding cases improve; uncertainty-047 still adds the district
list. Both v5 grounding repairs pass, but other factual/passage judgments regress.
Context-050 still gives the wrong country. First-text medians improve 4.6% on
clean completions and 3.2% on audited text, but 28/30 suitable-length and 22/30
correctness targets fail. This revision must not ship on this result. Local 380
tests, Mac/ARM64 strict Clippy and formatting passed; they do not repair quality.

## Narrower v7 revision, frozen before collection

V7 restores #9844's exact stated/directly-entailed-fact and missing-fact clauses.
It adds stopping after the requested point, no lookup preface or extra example
unless asked, and corrections without lists/recaps. It does not impose a general
one-sentence rule. V6's tested source and every capture/review remain unchanged.

The baseline is still #9844 v5. The same 30 development requests, first-attempt
policy, alternating order, worker hashes, rubric, reference withholding and
targets above apply. This is another development iteration, not a held-out
validation or replacement for v6. Evidence: `/tmp/third-9695-development-v7`.
Results follow below.

## V7 result: partial gain, targets still missed

Both sealed reads cover 60 answers/30 pairs, with no known identities. Packet:
`c85a2951e29bef7d7f4f4e318863c0ccd3d4046f57addd94182efd1ea8586adf`.
Reviews: `a167a9eacaae704d7490c44d805ec1683d8f796d3174b439c9a289d5a0f28431`
and `70ab338398a98e81fc3a4d3241a923f387dee4cd2295a430034a4d32140934bd`.

| Measure | #9844 v5 baseline | V7 candidate |
|---|---:|---:|
| Good, all outcomes | 12/30 | 15/30 |
| Correct, all outcomes | 15/30 | 16/30 |
| Good, audited text | 15/30 | 19/30 |
| Correct, audited text | 19/30 | 21/30 |
| Suitable length, audited text | 23/30 | 25/30 |
| Both judges prefer, audited text | 2/30 | 4/30 |
| Normal / forced-cleanup outcomes | 24 / 6 | 23 / 7 |
| Median first text, clean completions | 1,220 ms | 1,254 ms |
| P90 first text, clean completions | 1,775.3 ms | 1,438 ms |
| Median first text, audited text | 1,220 ms | 1,258.5 ms |
| P90 first text, audited text | 1,915 ms | 1,446.8 ms |
| Median turn completion, audited text | 2,544.5 ms | 2,428.5 ms |
| Median reply words, audited text | 18.5 | 15 |

All 60 texts pass the unchanged audit, but the 13 shutdown errors remain failures
in primary scores. Six reference disputes per arm remain withheld. Among the
19 pairs with normal completion in both arms, good replies are 9 → 13; among
all 30 audited-text pairs, five improve and one regresses. First-text median
increases 2.8% for normal completion and 3.2% for audited text, inside the limit.

The district-list and lookup-preface cases now pass. The context-049 answer
still disputes a supported paraphrase before answering it. Both v5 grounding
repairs pass, and context-050 now supplies the requested country. Correctness
21/30, suitable length 25/30 and only two of three padding cases pass: the
frozen targets still fail. No complete-fix or release claim follows this gain.
All 380 tests, formatting and strict Mac/ARM64 Clippy pass.

## V8 revision, frozen before collection

V8 requests the requested fact including its number/name, then only qualifications
needed for accuracy. It preserves stated/directly-entailed grounding, accepts
ordinary paraphrases without disputing wording, and limits corrections to premises
that prevent an accurate answer. It adds no answer-specific facts, examples,
threshold changes or output truncation. The same baseline, 30 requests, targets,
worker, first-attempt policy and judging process apply. V6 and V7 remain intact.
Evidence: `/tmp/third-9695-development-v8`. Results follow below.

## V8 result: correctness recovered, brevity failed

All 60 first attempts completed normally, so primary and audited-text scores
agree. Packet `b552d8269a6d8eedfea007de931752218d962b1031ea1717c7b340cd56c03147`;
review seals `1a5820a24632af00bf7809c34af039dfdf8634aca1cf4c540bc11f7365224b1f`
and `d2057075c1938e2bb95d74c87f5608aa0e9514eb81827e160b6b2d8adf090543`.
Both judges covered all 60 answers/30 pairs, with no known identities.

| Measure | #9844 v5 baseline | V8 candidate |
|---|---:|---:|
| Good | 18/30 | 17/30 |
| Correct | 20/30 | 23/30 |
| Suitable length | 23/30 | 22/30 |
| In character | 26/30 | 27/30 |
| Both judges prefer | 7/30 | 4/30 |
| Normal completions | 30/30 | 30/30 |
| Median first text | 1,292 ms | 1,299.5 ms |
| P90 first text | 1,866.7 ms | 1,521.9 ms |
| Median turn completion | 2,323 ms | 2,371 ms |
| Median reply words | 17.5 | 15.5 |

Three pairs improve and four regress. Five baseline/six candidate reference
disputes remain withheld. Correctness and first-text targets pass (+0.6% median);
28/30 length and two named padding cases fail. The lookup-preface target passes,
but the district-list and context-049 answers still add unnecessary material.
Both grounding repairs and the missing-country case pass. Shorter median text
is not a quality gain: this is not a qualifying fix. All 380 tests, formatting
and strict Mac/ARM64 Clippy passed before collection. An initial missing-Cargo
PATH failure happened before execution; the corrected environment passed.

## V9 revision, frozen before collection

V9 keeps v8's grounding, ordinary-paraphrase handling and requested substance.
Short factual answers default to one short sentence, usually 5 to 15 words,
with essential names, numbers and qualifiers. Requested detail and accuracy may
need more. A missing fact gets one brief sentence without reciting surrounding
facts. This is wording, not a hard output/token cap or post-generation truncation.
Same baseline, 30 requests, targets, serial alternating order, fresh state,
first attempts and independent judges. All prior experiments remain intact.
Evidence: `/tmp/third-9695-development-v9`. Results follow below.

## V9 result: measurable partial gain, not ready

Two independent sealed reads cover all 60 answers/30 pairs, no known identities.
Packet: `feed575aad791b8bdd5a5ea8864ab4ca8a224a51b4487b86cdae1fba963b373b`.
Review seals: `71c7d735a8d386093319a5f51f6fbe8a59401381558f94214298b0baa1b05739`
and `b8d81932b8fc1720b22ca97227247150469e2c8e43839b19c6d72ceeb63e80be`.

| Measure | #9844 v5 baseline | V9 candidate |
|---|---:|---:|
| Good, all outcomes | 15/30 | 18/30 |
| Correct, all outcomes | 19/30 | 19/30 |
| Suitable length, all outcomes | 20/30 | 23/30 |
| In character, all outcomes | 26/30 | 25/30 |
| Good, audited text | 15/30 | 21/30 |
| Correct, audited text | 20/30 | 22/30 |
| Suitable length, audited text | 20/30 | 27/30 |
| In character, audited text | 27/30 | 29/30 |
| Both judges prefer, audited text | 4/30 | 8/30 |
| Normal / forced-cleanup outcomes | 28 / 2 | 26 / 4 |
| Median first text, clean completions | 1,318 ms | 1,337 ms |
| P90 first text, clean completions | 2,130.8 ms | 1,511 ms |
| Median first text, audited text | 1,392 ms | 1,337 ms |
| P90 first text, audited text | 1,965.6 ms | 1,535 ms |
| Median turn completion, audited text | 2,585 ms | 2,328.5 ms |
| Median reply words, audited text | 18.5 | 13 |

All 60 texts pass the unchanged audit. Primary scores retain the six cleanup
failures. In the 24 pairs with normal completion on both arms, good replies are
15 → 17. In all 30 audited-text pairs, seven improve and one regresses. Seven
baseline/five candidate reference disputes remain withheld. Clean-completion
first-text median rises 1.4%; audited-text median falls 4.0%. Both meet the limit.
Brief local mocked-admission and owned-child kit tests overlapped this shared-host
collection around 18:55–18:57; no Rust build overlapped. Timing is not isolated,
causal, acoustic or target-hardware evidence. No attempt was replaced.

The lookup-preface and context-049 padding targets pass. Uncertainty-047 still
lists six districts after saying the requested location is absent. Correctness
22/30 and both grounding repairs pass, but suitable length 27/30 misses the frozen
28/30 target. The separate context-050 answer incorrectly omits the passage's
country; it is short but incomplete. Facts-043 still invents episode precision.
The sole good-to-not-good regression is facts-048's unsupported narrowing of an
end date. Do not infer a historical fact from the model's answer or this audit.

This remains a **draft partial fix**, not a completed brevity repair or release
recommendation. V6–V9 are successive development tuning on the same 30 requests,
with fresh stochastic baselines and one capture per arm per question. Their
variation is visible above; the selected result is not an independent validation.
No request, reference or rubric was changed; no held-out question was replayed.
No human preference, two-lamp result, tool execution, audible delivery or Fast
runtime behavior was established by these host text comparisons.

Validation for the final source: `cargo fmt --all --check`;
`cargo test -q -j 4 -p lamp-msgs -- --test-threads=2` (380 tests/doctests);
`cargo clippy -q -j 4 -p lamp-msgs --all-targets --message-format=short -- -D warnings`;
the same Clippy command with `--target aarch64-unknown-linux-gnu`; `git diff --check`.
All passed before collection except the final docs-only whitespace recheck.
Build output stayed on LampSSD. The private source/wording/run hash projection is
`/tmp/third-9695-development-v9/wording-run-receipt.json`, SHA256
`360db6bad08d35d3c9ec875e13fdfee6a950ecacd97ee57035d4a97ca9261483`;
it is author-generated, not independent runtime attestation.

## V10 revision, frozen before collection

V9 remains a partial result. V10 asks for only the requested fact or brief
correction when the question asks for one fact, without an unrequested list.
It also asks to read the whole supplied passage and its relationships before
declaring information missing. The missed-country passage is 232 UTF-8 bytes;
its failure is not explained by the 300-byte history limit. No answer-specific
fact, example, runtime change or revised reference is added.

The same baseline, 30 requests, first-attempt policy, targets and two blind
judges apply. All v6–v9 results remain. Evidence: `/tmp/third-9695-development-v10`.
The draft and evening kits remain separate; results are pending.

## V10 result: rejected; retain v9 source

Both independent judges sealed all 60 answers and 30 pairs before scoring;
no known identity was reported. All 60 first attempts remain.

Packet: `8e372ff38afe5e0dc8a5629bb4089cb0f37dc920f8853092c677125ece888ec3`.
Review SHA256: `7acda91dc30f0d0c85d56e140af2ea9a5012a5d9c0b266d84b0190bc65452c2c`
and `8ef0809f3335230367b38bc0e055f9c8e94833dff547100b5a00baffa2d5fa7d`.

| Measure | #9844 v5 baseline | V10 candidate |
|---|---:|---:|
| Good, all outcomes | 13/30 | 15/30 |
| Correct, all outcomes | 19/30 | 16/30 |
| Good, audited text | 15/30 | 21/30 |
| Correct, audited text | 23/30 | 22/30 |
| Suitable length, audited text | 18/30 | 27/30 |
| In character, audited text | 28/30 | 29/30 |
| Both judges prefer, audited text | 4/30 | 10/30 |
| Normal / forced-cleanup outcomes | 26 / 4 | 24 / 6 |
| Median first text, clean completions | 1208.5 ms | 1114.5 ms |
| P90 first text, clean completions | 1686 ms | 1427.1 ms |
| Median first text, audited text | 1208.5 ms | 1171.5 ms |
| P90 first text, audited text | 1809.4 ms | 1464.7 ms |
| Median turn completion, audited text | 2536 ms | 2231 ms |
| Median reply words, audited text | 16.5 | 11.5 |

Four baseline and six candidate cleanup errors remain primary failures. The
separate audit confirms all 60 complete texts, not audio delivery. Among the
21 normally completed pairs, good replies are 10 → 13. Across all 30 text pairs,
eight improve and two regress. Five baseline/six candidate reference disputes
remain withheld. First-text median falls 7.8% for normal completions and 3.1%
for audited text. Our builds and lifecycle tests did not overlap collection;
source reads and release queries did. Shared-host and remote-model variation
remain uncontrolled, so this is not a causal latency claim.

The district-list case uncertainty-047 and country case context-050 now pass.
However, facts-046 again adds an unobserved lookup preface, context-049 denies
then repeats a supported relationship, and uncertainty-050 attributes an inland
location to a passage that only says desert city. The latter breaks a v5
grounding repair. The two good-to-not-good cases are facts-046 and uncertainty-046;
the latter is a withheld dispute about treating NLH as a typo for NHL, not an
adjudicated factual error.

Suitable length 27/30 still misses 28/30; only one of three padding cases passes,
and one grounding target fails. **Reject the v10 source.** Retain the exact v9
source from `9217a7b4c451e8f8d2cd7deb2ad225917a0642b8`; the PR remains a draft with
unmet targets. The tested v10 source is preserved as `tested-persona.rs` in its
evidence folder. All 380 v10 tests, formatting and strict Mac/ARM64 Clippy passed;
they do not override the quality failures. Tonight's kits contain neither v9 nor v10.

V10 CHAT SHA256: `7c748d95fdd1c69ef0e1f5ff9d6b2e9b964ac3ac914637b8a0341ea1b0dd464f` (2,082 bytes).
Experiment SHA256: `deea8466d62f29e6e5202cee0c1db78b13f20e7e120ea040d19518a462d04e05`.
Author-generated wording/run receipt SHA256:
`9c1b416a4055a02117771a8cedc7645f06cd195471691085fd53d0a394fb01f2`.

## V11 plan: one missing-fact stopping rule

V9's nine non-good texts comprise one unnecessary district list, one missing
explicit country, two unsupported-precision/correction failures and five
withheld reference disputes. Three fail suitable length: the list, country
nonanswer and invented episode precision. Four candidate cleanup errors remain
primary failures; three otherwise-good texts explain primary 18 versus text 21.

V11 changes only the missing-fact sentence: say only that the fact is not given,
without possible answers, examples or lists. All other v9 wording stays intact.
The baseline is now fresh retained v9, not #9844 v5. The same 30 questions, worker,
first-attempt policy, blind judges and absolute targets apply; also require no
regression in audited good/correct counts against fresh v9. Wrong facts and the
country omission remain separately tracked; this narrow change does not claim
to fix them. No case/arm starts after 20:25; the current bounded attempt may
finish, with time reserved for 20:43 readiness. A guard stop is not a passing run.
The frozen plan and results are retained at `/tmp/third-9695-development-v11`; see below.

## V11 result: rejected against fresh v9

Both independent agent reviews were sealed and their hashes verified before
scoring. The baseline is fresh v9, unlike the v5 baseline used for v6–v10.
All 60 first attempts remain. The same 30 public development requests, worker
18217, frozen rubric and thresholds apply; none of these are held-out results.

| V11 comparison | Fresh v9 baseline | V11 candidate |
|---|---:|---:|
| Good, all first attempts | 12/30 | 10/30 |
| Correct, all first attempts | 13/30 | 11/30 |
| Suitable length, all first attempts | 15/30 | 12/30 |
| Good, audited text | 19/30 | 18/30 |
| Correct, audited text | 22/30 | 19/30 |
| Suitable length, audited text | 25/30 | 25/30 |
| Character, audited text | 30/30 | 28/30 |
| Both judges prefer, audited text | 7/30 | 3/30 |
| Normal / error outcomes | 17 / 13 | 14 / 16 |
| Audited complete texts | 30/30 | 29/30 |
| Median first text, clean completions | 1395 ms | 1432 ms |
| P90 first text, clean completions | 2066 ms | 2117.9 ms |
| Median first text, audited text | 1241.5 ms | 1348 ms |
| P90 first text, audited text | 1968.5 ms | 2070 ms |
| Median turn completion, audited text | 2588.5 ms | 2897 ms |
| Median reply words, audited text | 14 | 11 |

Thirteen baseline and fifteen candidate complete-text shutdown errors remain
primary failures. Candidate context-050 times out on its first context turn,
then fails cleanup; it has no target reply and remains failed in both views.
Six reference disputes per arm remain withheld. The text-only audit establishes
neither successful cleanup nor speech delivery. Primary pairwise preference
counts are baseline 3, candidate 0; only nine pairs completed normally.

The district-list case uncertainty-047 and lookup-padding case facts-046 pass
suitable length. Context-049 still denies a fact before repeating it and fails
length/correctness. Grounding repair uncertainty-043 passes, but uncertainty-050
adds an inland location absent from its passage and fails. Facts-041 also
confuses haploid cells with generic precursors. Facts-043 includes an unsupported
search preface and extra episode detail. Facts-048 now passes, while facts-044
adds a disputed original-stage attribution. Context-050 supplies no evidence
that the missing-country problem was fixed. Uncertainty-049 is correct but lists
unneeded island names. Across all text pairs, three become good and four cease
to be good; among the 29 complete-text pairs, good replies are 19 versus 18.

Both first-text limits pass: +2.7% for clean completions and +8.6% for audited
text. These are input-to-first-text measurements, not acoustic onset. Timing
conditions on completion; missing replies have no timing value. Shared-host and
remote-model variation remain uncontrolled. No own builds or lifecycle tests
ran during collection; source/packaging reads overlapped it.

**Reject v11.** Suitable length misses 28/30, correctness misses 22/30, one of
three padding cases and one of two grounding repairs fail, and both fresh-v9
non-regression checks fail. All 380 local tests, formatting and strict Mac/ARM64
Clippy passed before collection; they do not override these quality failures.
The tested source stays in the private v11 evidence folder. Restore exact v9
source at `99bb8c12c04e18597c3fb620e8a3018a855eabb1`; #9877 stays draft. No device,
human-panel, two-lamp goal or audible improvement is established. Tonight's
approved kits contain neither this wording nor the draft v9 wording.

V11 CHAT SHA256: `781a1fcdb417123386e9dd9148b7a200b074649540c8b0b95b92eb01b84e78dd` (1,883 bytes).
Experiment SHA256: `806ba618701bc3beb3d5703f56b6d56049bfa36cc259f62945e98978b906ec3e`.
Packet canonical SHA256: `597ec26666ae912f7981a235ac5fd64838f6c91af2319c68b6f5bcef1df00a7d`.
Reviewer 1 SHA256: `73a3506a5b41289928247a21e692b559d0a26e575d1826b30ba070eb9c0732db`.
Reviewer 3 SHA256: `9ef8d55ede0988cf12e46a86a5c75f92ecb7aa36c58ee232b75498b7dff64648`.
Author-generated wording/run receipt SHA256:
`8713ae45438336dd76ed1e409e9da662d87c0cbc4c6d8f8a1d5b9cb287e6978a`.
