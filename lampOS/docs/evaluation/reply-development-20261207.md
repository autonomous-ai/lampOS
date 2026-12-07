# Reply brevity: development comparison, 7 December 2026

Issue #9695's host diagnostic found unnecessary detail, repetition, preambles or
closing offers in 88 completed replies. Two further length failures missed the
requested verse form. These overlapping reason groups were coded from the two
independent judges' existing explanations, not a new held-out run. Reference
disputes and incomplete source masking keep that diagnostic provisional.

The first change makes the shared built-in instruction explicit about answering
simple questions directly, leaving out unhelpful additions and following the
requested form. It preserves useful qualifications, warmth and requested detail.
No rubric, model, token budget, tool, response cut or timeout changes.

## Frozen comparison

Only the 30 previously separated public development requests are used: ten
facts, ten supplied-context questions and ten uncertainty questions. The 200
held-out requests are not replayed. The development set contains no social,
physical-action or available-tool scenarios, so it cannot establish those gains.

Each arm uses the same stable 18217 spoken worker on one Mac, DeepSeek Flash,
product switches, a fresh disposable state directory and the existing typed-STT
adapter. Both arms load an instruction file; baseline bytes equal the original
built-in instruction. Candidate bytes equal this change's built-in instruction.
All other configuration is identical. Calls are serial, alternating which arm
goes first by request index. Every first attempt, including failures, is retained.
Worker concurrency is capped at four and the collector runs at nice 10.

| Instruction | SHA-256 |
| --- | --- |
| Baseline | `613cc9ccd67c7d15bec6a90fc32bac932a96855fa83b84d90bd9f2fb9f720cd9` |
| Candidate | `0ae45017a6f9418420a414cddf561becd0fbd9e5b556b564c8a3fb9d82332cf7` |

The pre-run experiment digest is
`cc4f39f0111775108a335c7849117e13353e3ab6253e89d297bf57daa9000293`.
Private captures and the protocol are under `/tmp/third-9695-development-v2` on the
collecting Mac; no replies or credentials are committed.

Input submission to first response text and to turn completion are measured
separately. The pre-run latency target is no more than a 10% median first-text
regression. This wording change adds no blocking I/O or asynchronous work.
Speech HTTP 401 means audible onset, delivery and physical responsiveness remain
unmeasured. Text timing must not be presented as speech latency.

## Results

Both independent non-author judges read all 60 anonymous answers and 30 pairs.
Pair order and a balanced 15/15 side assignment were independently shuffled.
Packet digest: `fb56df0ed34766c4d2e4ac64778195b687036d51d30561c871c83bcc624707e3`.
Good requires both judges to pass correctness, suitable length and character.
Failures remain in each 30-item denominator.

| Measure | Baseline | Candidate |
| --- | ---: | ---: |
| Good replies | 7/30 (23.3%) | 14/30 (46.7%) |
| Correct | 19/30 | 17/30 |
| Suitable length | 8/30 | 17/30 |
| In character | 22/30 | 20/30 |
| Completed attempts | 29/30 | 25/30 |
| Both agents prefer this version | 2/30 | 11/30 |
| Median completed-reply words | 29 | 16 |
| Median input-to-first-text | 1,441 ms | 1,424 ms |
| 90th percentile input-to-first-text | 2,430 ms | 2,752 ms |
| Median input-to-turn-completion | 2,700 ms | 2,642 ms |

Six errors followed complete text and failed per-request shutdown: one baseline,
five candidate. They were neither retried nor upgraded. On the **24 pairs
completed by both**, good replies were **6/24 versus 14/24**, correctness 16
versus 17, suitable length seven versus 16 and character 20 versus 19. This
separate comparison exposes the cleanup imbalance; the full denominators above
remain primary. On all 30, eight pairs improved in good-reply status, one
regressed, six passed both and 15 passed neither.

The median first-text target passed (1.2% lower), while the tail was slower.
Timing and word summaries condition on completion, and one stochastic sample
per arm does not establish a general latency or quality effect. The observed
gain is development-only: no held-out, two-lamp or human-preference gain is
claimed. The 95% and human 50% goals remain untested by this comparison.

This is provisional. Failed arms prevent full source masking; no judge reported
known identity. Reviewer 3 withheld disputed correctness on five pairs; Reviewer
1 also flagged disputes. Nothing was relabeled after scoring. The two sealed
review hashes are `012b03f3064695602ef7b8b6a1c8100d07582bb00d24e114511ee4bd32f75be9`
and `f767ee1a4a5d4325a7485cc18614deb8e32d38b7ea464d4d379b6bd12f149cf6`.
The complete report is `judged-development-score.json` under the private
experiment directory. Its per-ID rows retain all statuses and criterion votes.

## First candidate, retained

The first wording candidate asked for one short sentence on a simple question,
then allowed detail needed for accuracy or requested. Its 60 first attempts and
two blind reviews are preserved under `/tmp/third-9695-development`. Experiment
digest `9ae8b660ebf40ee5efc67a4dac2b4493eceb6d381f86a7a6d89cdc6b48f5a5ff`;
candidate instruction `0cf6c18adb0d91e0b2ff68627b1b099d0959a39815ae1da19ca12a0230441b62`;
packet `cec48c0b38b2e90e8ad86aa1ec2bb4f94e0a6631ea1d1916e8b0d1874e682ad6`.

It did not establish a quality gain: good replies went from 10/30 to 11/30,
but both arms scored 10/27 on pairs completed by both. Correctness went from
20/30 to 18/30; suitable length improved from 11/30 to 15/30. Median completed
reply length fell from 25 to 18 words. Baseline had three errors, candidate one;
all four followed completed text and failed per-request shutdown. They stayed
failures, with no replacement attempt. Reference disputes stayed explicit.

The second wording removes the general one-sentence instruction and instead
asks the model to stop after the requested answer, omitting unrequested additions
while retaining qualifications and requested detail. It receives a fresh paired
development comparison, with the same requests and alternating arm order.
This is iteration on the development set, never a held-out gain estimate.

## Local checks

`cargo fmt --all --check` passed. `cargo test -q -j 4 -p lamp-msgs --
--test-threads=4` passed 281 unit tests, 95 integration tests and three doctests.
Strict `cargo clippy -q -j 4 -p lamp-msgs --all-targets --message-format=short --
-D warnings` passed on the Mac and with `--target aarch64-unknown-linux-gnu`.
All Cargo commands ran at nice 10.
After the second wording change, `rustfmt --check --edition 2024
crates/msgs/src/persona.rs`, the same four-thread test suite and both clippy
targets passed again (`/tmp/third-9695-short-v2-*.log`).

The initial default-thread test run had one existing real-bus fixture failure:
`action_evidence::tests::real_bus_old_and_new_publishers_coexist_without_fabricated_command_receipts`
reported a missing temporary topic. Its exact isolated rerun passed, then the
whole suite passed with four test threads. No fixture or assertion was changed.
Logs are `/tmp/third-9695-short-{msgs-test,msgs-repro,msgs-test-four,clippy-mac,clippy-linux,fmt}.log`.
