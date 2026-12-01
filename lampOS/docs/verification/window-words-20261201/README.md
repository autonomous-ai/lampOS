# Words-window candidate: bounded host replay, 1 December 2026

Fourth. `LAMP_WINDOW_WORDS` remains **off, draft and train-held**. This is
scripted host evidence, not a lamp qualification or permission to activate.

## Results

One sequential pass through the production Rust chat adapter, with a hard
one-second deadline per case. Started **2026-12-01 08:37:39 UTC** on Mac 2
(Intel); a local dependent-crate compiler was active. No lamp, microphones,
recordings, personal speech, prompt tuning or model-request retries.

| Cases | Count | Valid verdict within 1 s | Timely room (hold) | Timely lamp | Timely unknown | No valid timely verdict |
|---|---:|---:|---:|---:|---:|---:|
| Gate lines | 48 | 37 | 23 | 2 | 12 | 11 |
| Previously audible failures (subset) | 38 | 29 | 20 | 2 | 7 | 9 |
| Scripted genuine follow-ups | 10 | 8 | 0 | 8 | 0 | 2 |

**37/48 arrivals, 20/38 baseline failures would be held, 0/10 false holds.** The two
follow-ups without a timely verdict retain normal admission. Unknown, malformed,
failed and late judgments cannot hold. The 13 non-arrivals across all 58 cases
were observed at 1000.818–1002.728 ms; those are bounded/censored durations, not
measured late-response latencies. The first call completed at **998.711 ms**;
the gate's median observed duration was **821.490 ms**, including censored cases.
Scheduling past the deadline never authorizes a hold.

Keeping the existing ten silent passes and adding twenty holds gives **30/48
(62.5%) fixed-baseline arithmetic**, below the 90% target. This is not a measured
closed-loop pass rate: holding a line changes later window renewal and context.
The 48 positions are 24 scripted positions repeated twice, not 48 independent
conversations. Ten simple follow-ups do not establish a general false-hold rate.

## What was measured

`crates/voice/examples/window_words_replay.rs` uses the same `judge_at` adapter,
streaming HTTP transport and frozen prompt as the implementation. The request
is tool-free, thinking disabled, temperature zero, at most 32 output tokens and
128 response-text bytes. It requests `deepseek-chat` through the user-approved
staging chat relay. The strict adapter exposes no returned model-version field;
this run does not independently pin the alias's resolved backend.

The example timestamps immediately before asking, with the final scripted line
already available. An arrival means a **complete valid closed JSON verdict** by
that deadline, not the first token. This measures the text-ready host transport
boundary. It does not measure microphone capture, actual partial-STT availability,
endpoint detection, end-to-end response latency or lamp performance. The engine
separately anchors its deadline to the last forwarded microphone packet's capture
time, so queue delay since that packet and final-STT wait consume its budget.

The 58 inputs use the synthetic-reply context condition from the
[earlier frozen experiment](https://github.com/autonomous-ai/lampOS/blob/09acfefb33b580457668941c90c7d0c6dba34146/lampOS/docs/verification/kr4-chat-20261201/README.md):
48 gate positions followed by the ten `FOLLOW_CHAINS` positives. Prior lamp
replies are reconstructed model text, not recorded lamp output. Current-line and
conversation data alone go to the model; case IDs, truth labels, speaker identity
and baseline verdicts do not. Earlier 34/38 and 26/38 figures used different
context conditions and an unbounded semantic score; they are not this receipt.

Fixture SHA-256:
`fefe4221ab503af543a96e4c5df5fc8021c94cec3f43434bbbe4dee5096f5ecc`.
Prior dataset SHA-256:
`70945318b1e7757f17d07c40057822d751cb79f5ed5b8d6c0ceb7312ddfc824d`.
Frozen prompt SHA-256:
`1548672917ddc3998e446bc632dc9a7e4a173a0bee44ae4163df889cf51ed06a`.
The exact synthetic input fixture remains in the local measurement directory
`/private/tmp/fourth-window-words-arrival-20261201/fixture.json`; its source
selection and context are the prior experiment's published data. It has
`synthetic: true` and a `cases` array whose `input` contains only `conversation`
and `current_line`. Run the example with that file and the approved relay
variables in its environment. Never put a key in command arguments or artifacts.

## Evidence and validation

- [Closed per-case arrivals](arrivals.jsonl), SHA-256
  `8bdeae2e566626debe6f1b1c4f4d7e39978ff697530fa22aab606520811b8b1a`.
- [Scored counts and rows](scored.json), SHA-256
  `7afd025736ed964a6cc71a50c129464952a5ddbefd4113266a5c5ec483e33209`.
- [Source and replay-binary hashes](source-manifest.json). No binary is committed.
- The relay credential was checked absent from the fixture, results, adapter log
  and manifest. Logs contain counts, closed verdicts and timings only.
- Standalone `lampOS` copy: strict voice clippy passed; all **16 focused tests
  passed** (0 failed, 0 ignored); the production replay example built successfully.
  The tests include exact/revised partials, delayed End delivery, unknown/late
  results, new-turn cancellation, privacy/forget invalidation, real local bus
  forgets, strict HTTP replies, repeated quiet expiry and explicit-call priority.
- Broader consumer checks need [22 unchanged inherited repository fixtures](inherited-test-fixtures.json)
  outside `lampOS` (robot motion CSVs and the imager script). The first
  dependent-clippy attempt stopped at the absent imager fixture. These fixtures
  were copied for local validation only, without changing or executing them.
  This inherited dependency limits the standalone claim to the candidate's own
  successful checks.

The broader Mac test sweep [did not pass](downstream-mac.json): its 29 completed
binaries reported 2,714 passes, 17 failures and 9 ignored tests. The observed
failures are in untouched files (Linux peer checks, process fixtures, group-id
and camera-rate assertions). It was stopped during long persistent-store tests;
remaining coverage is not claimed. The full changed-crate voice test and workspace
build are recorded separately in the final validation receipt. Linux CI remains
required for downstream platform qualification.

The [final validation receipt](validation.json) preserves the failed full-suite
run and isolated reruns; it does not turn a rerun into a full-suite pass.
The packaging test also needed unchanged parent-repository
[workflow fixtures](workflow-test-fixtures.json). They were copied, not executed.
[Post-measurement changes](post-measurement-changes.json) distinguish the measured
snapshot from later documentation and a test-only environment-order correction.
The subsequent privacy review correction changes runtime context eligibility:
ignored idle room speech is no longer retained. The frozen replay input, prompt
and adapter were not rerun or tuned. These counts therefore remain the historical
synthetic-context experiment, not a score of the revised runtime's context.

The [lamp comparison kit](lamp-session.md) is for First's separately booked
owner-approved session. It pins the script inputs and requires a reviewed ARM64
artifact's SHA-256 before use. No lamp measurement, activation or read approval
is claimed by this host receipt. CI state is recorded on the draft PR.

## Review correction

Seventh's [HOLD](https://github.com/autonomous-ai/lampOS/pull/9279#issuecomment-7308280198)
identified idle room text entering later classifier context. Retention now occurs
after admission: admitted lines and eligible in-window room speech only. Engine
regression: ignored idle room line → admitted call → held in-window line → next
window line; the captured model inputs exclude the idle text and include only
the permitted prior lines. The bare-call continuation risk is explicitly tested
and documented, not silently exempted from this sensor.

[Old ARM64 receipt](https://github.com/autonomous-ai/lampOS/pull/9279#issuecomment-7308937891):
22,541 passed, one switch-table census failure, 128 skipped, 20 selected tests
unrun. The malformed six-cell row is corrected to its nine-column schema. The
old binary's integrity receipt is not qualification for the revised source.
See [review-fix validation](review-fix-validation.json) for local checks; the PR records fresh-head reviews and artifact checks.
