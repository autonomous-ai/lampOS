# Sunday gate card: offline review core

This is a source-only review package for #9697. It contains no WAVs, room records, credentials, collected speech, lamp transport, arm switch or deployment entry point. `core/player.py live` always exits 3. Nothing here runs in the lamp runtime. Builder 4 owns the experimental card; this branch is for Quiet and Reviewer 3 to read the same code from different Macs.

## Reproduce

Python 3.12 or newer; standard library only. From this directory:

```sh
(cd inputs && shasum -a 256 -c SHA256SUMS)
cd core
python3 -B -m unittest -v test_adapter
python3 -B offline.py rehearse rehearsal-review
python3 -B offline.py export rehearsal-review/P1 reexport-review
python3 -I -B ../inputs/reference/quiet/bars9012.py reexport-review/TRIALS.tsv reexport-review/LINES.tsv
python3 -B player.py live  # expected exit 3
```

Use fresh rehearsal/export directory names. Tests generate two synthetic timing JSON files; those and generated logs/results are ignored by Git. No recorded or synthesized audio is generated or played. All fixture messages and inventories are authored metadata. They do not assert that a live device provides complete evidence.

## Behavior and provenance

The frozen plan has 168 trials in P1/G1/G2/P2 order, 42 per half (9 O, 9 S and 24 F). Each build sees each of the 84 planned trials once. Within a half, W20 precedes F, preserving each seeded sequence. O is other-voice room talk; S is same-caller room talk; F is a same-voice follow-up. The paired source choice is separately registered on #9697: G at `730e41b3391080e0982caf9e4ba9c53b725d9f94`, P at its pre-#10372 base `ac561a5d181298357e3d8885e37e517c81c4c3f2`, labelled experimental no-print control. Neither is labelled installed product, and neither includes #10382 or #10384.

The plan comes from Quiet's #10370 head `3b206e02ff4c85b6c1c984eab6dfb68c234b85bf`. The scorer includes Quiet's F-credit correction and exact outcome/kind validation, exactly matching #10434 head `7c9e1a75ff4007da84ab23a5729744b049f25289` (SHA256 `08cf8dd1f91908d64b789e940791aa15571edcddbacf0a27fc6630ea4071eeb5`). `inputs/SHA256SUMS` pins the frozen block plan and `bars9012.py`. The plan itself is generated from W20 seed 1212 and F48 seed 1213; blocks split each kind's seeded sequence into equal halves. The controller and exporter verify the relevant input hashes before reading/scoring.

The payload/formatter references inspected at G's source head were `voice/timing`, `voice/playout`, `voice/turn`, the follower's twelve fields, line-confirmation metadata, same-caller diagnostics and print success/busy diagnostics. Machine clock identity, voice session identity, request, block, build, trial and attempt stay distinct. A record header's boot token identifies its publisher; it is not the machine boot ID. Voice-turn records require an explicit publisher/service binding.

The controller waits for an answered call's final observed committed playout interval and terminal event, then dispatches the room/follow-up clip at 2, 6, 12 or 18 seconds. It checks the observed inert sink start against a 0–100 ms lateness budget; early or late starts refuse the trial. Readiness, complete evidence, cancellation and deadlines remain checked throughout. An unanswered call gets one retry at its half's tail; partial speech evidence is never recast as unanswered. Answer-begin wait is 20 seconds, answer-end and chain-drain bounds are 90 seconds each. New trials require their full bounded trial budget before admission.

Quiet is **25 seconds after the later of room audio end and the last committed reply**, conservatively satisfying W20's c7640709843. The initial local version inherited FU's 20 seconds. A synthetic reply starting at room-end +22 seconds demonstrates that the shorter drain can close before a later chain. This package retains that reply and waits another 25 seconds after its final interval. Compared with the 20-second implementation, the no-chain case adds five seconds per trial; the real slot budget must include it.

The exporter requires confirmed cut starts, print evidence, terminal evidence, actual playout and service binding. The complete-cut inventory is an explicit local fixture contract, not an invented lamp API. Missing/contradictory evidence refuses output before writing scores. Earliest terminal timestamps must be at or after every committed interval's end, including when importing a file bundle rather than using the controller. For every complete attempt, export independently requires 25 seconds after the later of room end and its last committed reply, with continuous timing coverage through that endpoint. A controller receipt that closes early cannot be scored. Outcome-only answered verdicts do not prove speech. Sound without an answered verdict remains ORPHAN and receives no F credit. F credit requires both an answered verdict and positive-level playout; an answered verdict with silent intervals receives none. O/S orphan speech remains a cost. Fatal G `no_prints` stops/refuses the block; individually unprinted lines still count.

Every half is scored separately, then integer counts can be summed: the frozen scorer leaves the final room trial's chain open-ended, so combining separated halves would risk cross-block attribution. Exports retain no-cut F trials, ORPHANs and unanswered attempts separately. O's threshold is 90% left alone; F's is 95% answered; S is reported without a threshold. This package does not turn partial cards into a complete paired verdict.

Cleanup attempts both the owned sink and owned collector even if either fails. A trial's original error takes precedence; without a trial error, the first cleanup error is reported. No PID search, broad kill or foreign unit operation is implemented.

## Review corrections and validation

Reviewer 3's c7653977903 found two issues in the earlier local package. File export accepted a terminal timestamp preceding the final committed playout end; cleanup could skip the collector if sink cleanup raised. Both regressions fail on the prior code (two test methods, three failures and one error). That correction passed all 28 tests, including file-to-export refusal for both a call and its follow-up, and cleanup failure with and without an original trial error.

Quiet's c7654554864 found that independent file export could accept a shortened quiet drain even though the normal controller waited 25 seconds. The exporter now checks the registered interval for each complete attempt. A file re-export regression fails on both a one-second room drain and a late reply's drain shortened by one microsecond; it accepts the exact 25-second boundary and refuses missing timing coverage. All 29 tests pass.

The frozen scorer's F branch previously credited orphan speech. The corrected scorer and manifest now require `answered`, which the adapter emits only with an answered verdict and positive-level playout. An 18-case adapter matrix covers F/O/S, answered/silent/orphan outcomes, and printed/unprinted lines. Against the previous scorer it fails only the two F orphan cases; the existing orphan-denominator test also fails. O/S orphan costs, no-cut F denominators and separate orphan counts remain intact. All 30 tests passed after that correction. The subsequent input-validation delta rejects unknown scorer outcomes/kinds before any CLI verdict; the adapter also rejects unknown planned kinds before direct tallying. Nine frozen-CLI invalid-code cases and a matching-but-invalid adapter kind fail against the prior revision (six failures, four errors). All 32 tests pass with the vocabulary correction. The adapter decoder already restricts verdicts and constructs outcomes from evidence, so no arbitrary outcome string enters its tally path.

The tests cover the full 168-trial path; all four gaps; first use, repeated use and a slow response dependency; one/two unanswered attempts; missing playout, terminal, follower, print and cut evidence; deadline and cancellation; unending/late chains; ORPHAN and no-cut denominators; service/request reuse; and fatal versus individual printer cases. Real-clock tests measure synthetic event end to an inert sink start, with no audio. They use a shortened 100 ms quiet drain; default 25-second drain behavior uses the virtual clock. Measurements are local test evidence, never hardware latency or a live-slot fit.

## Live blockers

A live adapter is deliberately absent. W20 c7640709843 registers playout end on the bus. The intended boundary is the last observed bus-projected playout end for the completed reply, with scoped collection, a terminal event at or after that end, and readiness. The stream forecasts intervals and can omit an interval whose end is less than 25 ms ahead; this condition concerns remaining forecast time, not piece duration. It supplies no general physical timing error bound. A measured clock mapping and stimulus-start receipt must put the full uncertainty interval inside this adapter’s 0–100 ms lateness budget. No final-DAC or acoustic-edge claim is made or required by the registered bus boundary. Such a physical claim would need a separate measurement. Line-confirmation shadow records are not a complete-cut census; an extractor must establish completeness and scoped publisher/service bindings.

The 42 W20/F48 assets have been accepted in Pipeline review-v3 (bundle SHA256 `4575d0abf44a160859009a4a686eee6bb6375f5414d3e346972f00d2898d2199`; Reviewer 3 c7663586823). The restore helper kit-arm-v5c has a separate drill receipt c7662305876. Still required: effective settings/model/binary pins, as-found product receipt, reviewed route/recovery implementation, full card review and real card-specific safety-net drill. Builder 4's gate-card read is due 11:00 and FU read 11:30. Asset acceptance and the shared helper drill do not establish live readiness. Neither this package nor its tests authorizes a lamp action.
