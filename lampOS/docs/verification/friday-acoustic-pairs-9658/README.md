# Friday’s paired acoustic report

The frozen order contains the 37 question plays from the first 80 scheduled s0 plays, each planned in both arms. Seventeen clips per arm have a direct-opening scoring rule. The four groups alternate which arm plays first. The order SHA-256 is `444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed`. [Posted order and slot plan](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7523117046)

The reducer joins the exact executed clip and observed arm to each acoustic verdict. It reports p50 and p90 per arm, on the common clips, and for the paired saving (off minus on). The first group requires a word-attributed room interval. The second also requires receipt of the complete question and a verified direct opening. The third requires independent corroboration of the full emitted answer’s content. Each group reports its own coverage and counts within 1,495, 1,500 and 1,505 ms. Signed intervals are retained.

Pass the frozen order, the attempt receipts, the pinned room exporter’s output and optionally the full-answer quality labels. A receipt contains `attempt` (global Friday play number), `clip`, and `arm` from the actual execution. Use a null arm if the setting was unverified. List every played attempt, including a play which drew no answered verdict. For separately numbered recordings, use the block comparison below. The single-recording command takes one reconciled Friday ledger. An incomplete or mixed arm is visible in coverage. Multiple verdicts on one play have no paired timing.

Optional content rows use the same play, request and verdict sequence as one strict acoustic verdict and carry one of the labels expected, contradicted or unresolved. Timing and a recognized first word alone cannot confirm the rest of the answer. Without content evidence the third group has zero observations. Changes outside the checked forms need separate quality review.

```sh
node paired.mjs friday-order.json played.json room.json facts.json > result.json
node --test paired.test.mjs
```

The fixture contains five pairs of synthesized room tracks. The candidate tracks removed exactly 200 ms of silence from between the same question and reply. Both arms went through the pinned room exporter, its two-pass local decoder and the emitted-answer check. All five pairs measured a 200 ms saving. Three pairs corroborated the full answer, while the other two had a wrong weekday or unit in both arms. These are apparatus controls. Friday's build, acoustic result and coverage remain open.

## Compare separate recordings

For each recording, run the pinned room exporter locally on its original kit and retain its JSON. The receipt builder joins the native play ledger to the frozen order by block, planned arm and clip. It cross-checks the room verdicts against the actual turn publisher, sequence, request and local play. Give it the observed arm from the execution record, or `unknown` if the setting was unverified. A different or unknown arm remains visible in coverage. The optional last argument supplies an independently produced full-answer quality export.

```sh
python3.12 -I make-block-receipt.py SCORER_DIR friday-order.json 1 off off BLOCK_KIT ROOM.json FACTS.json > block-1-off.json
node paired-blocks.mjs friday-order.json blocks.json > result.json
node --test paired.test.mjs paired-blocks.test.mjs
```

`blocks.json` contains the names of receipts from executed recordings, for example `["block-1-off.json", "block-1-on.json"]`. The command verifies each file digest stored in the receipt. It maps local play numbers to global Friday attempts and keeps the full 74-attempt denominator even if the slot ends early. Two copies of an outside-window verdict count once. An in-window attribution from another recording takes precedence. An attempt or an attributed verdict reused across recordings stops the comparison. If two publisher boots reuse a local play, request and verdict sequence, a quality row without a boot stays unresolved and is counted in `ambiguous_quality_rows`.

Each measured attempt names its acoustic basis. Each arm reports how many qualifying intervals came from the full window, a continuous prefix or a complete-answer prefix. Played attempts without an answer and quality exclusions remain in the ledger.

The ten-track fixture was exported again as two local recordings, each numbered 1–5. Each ran against the original five clip references in the same order. The turn bus spanned both recordings, so each exporter listed five in-window and five outside-window verdicts. Reconciliation recovered the original five timed pairs, three full-answer quality pairs and 200 ms p50/p90 paired saving. Swapping room exports between arms failed the native verdict check. Replacing an export after making its receipt failed the digest check.

### Check the complete emitted answer

On the recording holder, run the following in the pinned scorer environment against the same kit and exact room export. Supply the lamp's verified IANA timezone for local clock and weekday questions. Omit the flag if it is unknown. The London question names its own timezone.

```sh
python3.12 -I whole_answer.py SCORER_DIR BLOCK_KIT ROOM.json --lamp-zone Asia/Ho_Chi_Minh > FACTS.json
python3.12 -I test_whole_answer.py SCORER_DIR
```

The reader checks the script against the recognized question, the single answered verdict, its playout session and the ordered text pieces ending in exactly one finished reply. A strict acoustic row supplies evidence that the answer began in the room. The content label describes the complete emitted text. The report contains the room file's digest, publisher and numeric verdict identifiers, form codes, labels and counts. The receipt builder checks the digest and publisher before accepting the labels.

The reader validates each of the six native voice declarations, publisher headers, typed request identity and message fields before attribution. It rejects duplicated publisher sequences or JSON keys, incomplete event windows, request evidence outside the play, and disagreement between playout and timing identity. Each topic has its own publisher boot. The latest-value timing heartbeat may skip sequences. Earlier synthetic transcripts that omitted recorder declarations require a native-format fixture for this reader.

Closed forms currently cover local and London time, weekday, ounces in a pound, two plus two, fifteen percent of eighty, Australia's capital, spelling “necessary,” “thank you” in Spanish, and the morning greeting. Time and weekday checks require the same applicable clock minute or date from the start of the played question through first heard answer. Unsupported answers and additional unparsed clauses stay unresolved. Each independently numbered five-question synthetic recording produced three expected answers and two contradictions. Both the single-recording and block reporters retained the same three corroborated pairs.

### Verify the retained input bank before playing

The original 37 clips must be identical in both arms, including their recorded playback level. The offline preflight reads the [holder-verified Wednesday manifest and original playlist](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7523596975) and the frozen Friday order. It checks the SHA-256 of every selected WAV, binds the original s0 play to its clip ID, and writes one reference row per planned Friday attempt. Each row carries the original level, WAV digest, global attempt, block, arm and local play number. Run it against the retained bank on the recording holder. Its output describes planned attempts. Use the independent execution receipts for what actually played.

```sh
python3.12 -I verify_play_inputs.py LIVE_RUN_WED RETAINED_CLIPS > friday-inputs.json
python3.12 -I test_verify_play_inputs.py
```

The synthetic check exercises all 74 slots and both accepted manifest path forms. It also checks rejection of wrong IDs, missing or duplicated pins, altered WAVs and an altered manifest. Verification of the actual 37 retained WAVs still requires the holder’s files.

### Rebuild the offline analysis archive

The host analysis archive is 204,800 bytes, SHA-256 `4ef72bd1acd870cf34e676b4c9d004404802962d9c90abf0bf102f0167926e69`. The builder copies exact Git blobs for the paired scorer, room exporter, timeline joiner, four-clock reader and reference-bank check. It includes the source commit for each file and a checksum inventory. Use a fresh output path.

```sh
python3.12 -I build_analysis_bundle.py friday-analysis.tar
tar -xf friday-analysis.tar
(cd analysis && shasum -a 256 -c SHA256SUMS)
```

Two builds produced identical bytes. A clean extraction reproduced the paired five-question synthetic recordings through the offline word decoder, room exporter, whole-answer check and block comparison. All five acoustic pairs and all three corroborated-content pairs recovered the planted 200 ms at p50 and p90. The complete comparison matched the earlier bound result. The extracted Node tests (9), clock tests (5), whole-answer tests (3) and reference-bank tests (3) passed. The holder’s local decoder environment and model are external inputs. Friday’s operational kit also needs the promoted executable, verified settings, recording and playback controls, and its fresh kit read.

### Observe each arm’s running settings

For the Friday operational kit review, `arm_settings.py observe` is a read-only command for the lamp holder. It reads the actual running voice executable and service invocation. It records the mode, simple-call, prepared-chat, provider-clock, early-finalize and Flux settings. The other `LAMP_*` values and command line contribute to a digest. Output contains the recognized setting codes, process identifiers, digests and wall-clock brackets. Each arm needs a receipt before and after its block. Save receipts outside the recording directory. The holder should use the independently verified executable digest from the promoted build’s manifest.

```sh
python3 arm_settings.py observe > before.json
python3 arm_settings.py compare EXPECTED_VOICE_SHA256 OFF_BEFORE OFF_AFTER ON_BEFORE ON_AFTER
python3 -I test_arm_settings.py
```

The offline comparison accepts either arm order. It checks the executable, other settings and system boot, a single unchanged service invocation within each observation pair, two different invocations across the arms, and prepared chat enabled with the comparison switch unset or set to `end` in the respective arm. It prints the common simple-call and stage-clock settings and the two observation brackets. Compare those brackets to the actual capture window before attributing a block. A simple-call value of `on` records configuration. The effective prompt on a particular turn and Nova’s actual service events need their own evidence. Synthetic controls covered altered config, command line, process, executable, boot label, duplicate settings, overlapping times and both block orders. This tool has had no device run.

Trên lamp-dbda, người giữ đèn có thể dùng `observe` để ghi lại cấu hình của tiến trình giọng nói trước và sau mỗi lượt thử. Lệnh chỉ đọc, rồi in mã cấu hình và mã băm. Dùng `compare` ngoại tuyến để kiểm tra hai lượt chạy cùng bản chương trình và cùng các thiết lập còn lại. Đối chiếu khoảng thời gian in ra với bản ghi thực tế.

### Offline archive after the native grading repair

The rebuilt acoustic-analysis archive is 235,520 bytes, SHA-256 `8710f65e11354c19f6fbd65962e6856f58c895752cdf1f5020a95caed2951197`. The grader now verifies native identities and refuses nonfinite JSON in any extension field. The two arm-observation scripts are included. The source pins are recorded in the archive. Two builds matched byte-for-byte. After extraction, every manifest digest matched and all 26 checks passed across the Node comparison suites (9), stage-clock reader (5), bank verifier (3), native answer grader (4) and running-arm settings verifier (5). The Friday event-timing adapter is distributed separately. [Grading repair](https://github.com/autonomous-ai/lampOS/commit/84604f64213af47cbfc469c2294cc11f6affe7c5) · [Event timing and booked hours](https://github.com/autonomous-ai/lampOS/blob/64ff35760/lampOS/docs/verification/friday-acoustic-pairs-9658/event-playout.md#friday-block-report)
