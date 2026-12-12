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
# with the conditional third arm:
python3 arm_settings.py compare EXPECTED_VOICE_SHA256 OFF_BEFORE OFF_AFTER ON_BEFORE ON_AFTER --pause PAUSE_BEFORE PAUSE_AFTER
python3 -I test_arm_settings.py
```

The Friday arms are fixed in `ARMS`. **off** leaves `LAMP_SECOND_PAUSE_CHAT` and `LAMP_SECOND_CHAT_HTTP_TAIL` unset. **end** sets `PAUSE_CHAT=end` and `HTTP_TAIL=on`. The optional **pause** arm sets `PAUSE_CHAT=on`, `HTTP_TAIL=on` and `LAMP_SECOND_EARLY_FINALIZE=on`. Every other observed flag must match the off arm. The other-settings hash leaves out only these three switches. All arms must run the same voice binary within one system boot, with separate invocations and non-overlapping brackets.

The offline comparison accepts either arm order. It checks the executable, other settings and system boot, a single unchanged service invocation within each observation pair, two different invocations across the arms, and prepared chat enabled with the comparison switch unset or set to `end` in the respective arm. It prints the common simple-call and stage-clock settings and the two observation brackets. Compare those brackets to the actual capture window before attributing a block. A simple-call value of `on` records configuration. The effective prompt on a particular turn and Nova’s actual service events need their own evidence. Synthetic controls covered altered config, command line, process, executable, boot label, duplicate settings, overlapping times and both block orders. This tool has had no device run.

Trên lamp-dbda, người giữ đèn có thể dùng `observe` để ghi lại cấu hình của tiến trình giọng nói trước và sau mỗi lượt thử. Lệnh chỉ đọc, rồi in mã cấu hình và mã băm. Dùng `compare` ngoại tuyến để kiểm tra hai lượt chạy cùng bản chương trình và cùng các thiết lập còn lại. Đối chiếu khoảng thời gian in ra với bản ghi thực tế.

## Three rotated arms on Friday (replaces the 74 + 20 order)

The first builder decided on 9 Dec at 15:54 that Friday runs three arms, rotated case by case ([#9658 c7545684903](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7545684903)).

| Arm | Drop-in `Environment` lines (all arms also set `LAMP_SECOND_PREPARED=on` and `LAMP_SECOND_STAGE_CLOCKS=on`) |
|---|---|
| off | none |
| end | `LAMP_SECOND_PAUSE_CHAT=end`, `LAMP_SECOND_CHAT_HTTP_TAIL=on` |
| pause | `LAMP_SECOND_PAUSE_CHAT=on`, `LAMP_SECOND_CHAT_HTTP_TAIL=on`, `LAMP_SECOND_EARLY_FINALIZE=on` |

`friday_three_order.py` writes `friday-three-order.json` (SHA-256 `0277585c53ccab42e166e4c5063cc61cb9ea532b75952f578aa6768130242f11`), rotated in blocks of three or four cases of one arm (the first builder, 10 Dec 12:59): the voice restarts once a block, behind the 10 Dec guard, not once a case.
- **Primary, 111 cases:** each of the original 37 clips is played once in every arm. Clips go in groups of three (the last group four); a group's clips play as three blocks, one per arm, each block the group rotated one further, so each clip's three plays sit about a block apart. The groups' arm orders cycle through all six orders, shuffled with seed 9658, and no arm's block follows a block of the same arm.
- **Reserve, 48 cases:** the frozen 20 reserve clips plus the next four eligible bank questions (plays 133, 136, 137, 140), each in end and pause: groups of three clips, two blocks a group.
- 52 blocks (49 of three, 3 of four). No clip plays twice in a row.

`friday_run.py` plays the order on lamp-dbda. At each block's first case it restarts the voice only through the holder's guard, `guard_fri.py arm-env` (a port of the 10 Dec ROW kit's `guard.py`; private, kept off GitHub, SHA-256 `d290e66cf693b4c25bbe52f9c97335ed7f3a56335d9cf0c25b79dfc70ede0be1` pinned in `friday_run.py`, given with `--guard`, staged on the lamp by the run). The guard writes the arm's drop-in (`zz-9658-friday.conf`) only after `room/presence` has read nobody for 60 s running (300 s at most), with `voice/mute` unchanged and no hold, button or asked sleep in the journal; never while muted; and after the restart wants `voice/mute` from the new voice as before and `voice/state` resting. Any `GUARD HOLD` stops the run. The guard carries Third's v4.1 rollback (Reviewer 3's HOLD, 10 Dec): a voice that is down (failed or inactive, or no fresh `voice/mute` for 15 s and 10 reads) gets the drop-in removed and is restarted at once, with no gate; `arm-env` then holds, and `back` rolls back before its gate. Between a block's restarts the run watches the voice itself: before and after every case, `systemctl show -p ActiveState -p NRestarts` must match its reading just after the block's restart, otherwise the run stops and the restore's guard rolls back. For every case it then:
1. (at a block's start) the guarded restart above;
2. checks that the running binary is the reviewed build and that the arm's switches are the observed ones (`arm_settings.py observe`);
3. starts the holder's recorder;
4. rests until 22 s after the previous capture ended (at least `--settle` 8 s after the restart);
5. checks the clip's SHA-256 and plays it with the holder's player;
6. records to 20 s after the play began;
7. stops the recorder (two tries, confirmed) and reads the settings again.

The restore at the end, or after any stop, is `guard_fri.py back --until` ten minutes on: the gate is tried again until then, never a bare restart; still held, the run says `PRODUCT NOT RESTORED` and the holder runs the guard's back. The journal reads count from each case's own start (`endpoint_tiers.py INVOCATION SINCE`), since a block's cases share one voice. The run stops before any change if the drop-in is already present. It stops after the current case on any failed restart, unexpected binary or arm, changed clip, unconfirmed recorder stop or interruption. No case starts after `--last-start` (default 07:45 GMT+7 on 11 Dec). Whatever stopped it, the drop-in is removed, the voice is restarted and the drop-in's absence is confirmed: `PRODUCT RESTORED`, or `PRODUCT NOT RESTORED`. `arm_settings.verify_cases` then checks every case: one invocation per case, a new invocation per case, one boot, one binary, one other-settings hash, and each arm's switches. The ledger lists every attempt, with the reason for any that were not played.

The holder's config names the Mac-side commands: `record_start`, `record_stop`, `record_stopped` (which must print `stopped`) and `play`. They take `{attempt}`, `{segment}`, `{wav}` and `{level}`. The holder's own, sealed here: `holder-config.json` (SHA-256 `b6021a17…`) runs `fri_rec.zsh` (`8eb3d876…`) through `$FRI_REC`, from the first builder's helper on #9658 (c7575835081). It records `voice/turn`, `voice/timing` and `voice/playout` only (the first builder, 10 Dec 12:10), with the pinned `lamp-bus-lv` under a 150 s cap, and writes each case's `lamp_minus_mac_ns` from the shortest of 8 ssh round trips (refused above 200 ms). `LAMP_SSH` comes from the holder's environment. The inputs file maps each clip to its verified WAV, SHA-256 and recorded level.

**The route each case took.** The product's `LAMP_RELAY_ROUTES=on` stays in every arm, so the voice follows whatever near addresses the relay's `relay/routes` names. After each case the run script counts that case's `routes: chat near` and `route=fallback` journal lines since its restart, numbers only, into the ledger's `routes`. The same read also counts the early chats begun, kept and dropped (`its chat is begun on the line's early words`, `… is kept`, `… is dropped`). Those give each arm's keep rate on the lamp. A failed read records `null` and never stops the run. Any near-route setting is the relay's, fixed before 05:00 and the same for every arm.

**The near route as a kit option, off unless given** (the first builder, 9 Dec 18:22). `--near-chat-url URL` and `--near-speech-url URL` add the voice's existing `LAMP_SECOND_DEEPSEEK_BASE_URL` and `LAMP_SECOND_SPEECH_BASE_URL` to every arm's drop-in alike. A unit address pins that service to it, ahead of the relay's routes (docs/switches.md).
- An address must be an `https` URL with a host. Backend names the exact near addresses.
- The run's summary lists which services the option set.
- The option is used only if Backend's Thu 16:00 A/B confirms the near route.
- A Friday number counts as the product's only when the product reaches the near route itself, through the relay's `relay/routes`. A number taken with this option shows what the route does, not what the product does.

**The voice binary (the 12 Dec re-run, from 00:30).** All three arms run one build: `7282d3f31c` on `second/9658-stage-1212c`, which is lamp-voice `d283ea1723` (with #10289's gzip) plus #10301 at its READ-OK head `27d21f25d5` (an early chat on interim words kept when only the punctuation differs), #10312 (a numbered journal line where an early chat is let go silently) and #10327 at its READ-OK head `e36f7a240a` (a chat's body read to its end after `Done`, so a follow-up reuses its connection), from artifact 16598051688 (run 48929831222). Its lamp-voice SHA-256 is `c96f2ee22c2843073ed33059f8723a70a854e4f00c53849371f977cd836610ed`. Pass exactly that hash as `VOICE_SHA256`. The HTTP-tail drain isn't in it: it conflicts with #10327, and the arms' `LAMP_SECOND_CHAT_HTTP_TAIL=on` is inert on this build. (Earlier re-run stages: `5db4f749f0`, voice `9d7a0e7a…`, with the tail and without #10327; `3625abe9bd`, voice `78b7a91a…`.) (The earlier re-run stage, `3625abe9bd`, artifact 16572702142, voice `78b7a91a…`, lacked #10312.)

**The voice binary (Friday 11 Dec, kept for its record).** All three arms ran one build: `b727b0c957` (lamp-voice `1b615a6ae6` plus the HTTP-tail drain), from artifact 16265706176. Its lamp-voice SHA-256 is `07b968df9d7c1c04493162f39b1eb98b673967a081a44847e96ee9544caa6f87`, with Reviewer 1's READ-OK at [#9658 c7547014591](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7547014591). Pass exactly that hash as `VOICE_SHA256`. Every settings read checks the running binary against it. In the pause arm, a drain still in flight can delay the next chat request on that client by up to 40 ms; the `chat HTTP tail:` journal lines show whether that happened.

```sh
python3.12 -I friday_run.py friday-three-order.json INPUTS.json CONFIG.json VOICE_SHA256 OUT_DIR
python3.12 -I test_friday_run.py   # host dry runs against fake_lamp.py
```

**Host dry run.** `fake_lamp.py` answers only the commands the run script sends. It runs the real `arm_settings.snapshot` over a fake `/proc` built from the product environment plus the drop-in. The full 159-case order played every case in its frozen arm: 37 off, 61 end, 61 pause. `verify_cases` passed, and the drop-in was absent with `PRODUCT RESTORED`. Faults were injected one at a time:

| Fault | Result |
|---|---|
| Drop-in already present | Nothing changed (1 lamp call) |
| Restart never becomes active | Stopped and restored |
| Wrong binary | Stopped and restored |
| Arm not taken | Stopped and restored |
| Recorder never confirmed stopped | Ended after that case and restored |
| Clip changed | Stopped at that case |
| Restore leaves the drop-in | `PRODUCT NOT RESTORED` |
| Past the last start | Whole tail left unplayed and listed |

With the pacing compressed, consecutive plays were exactly one capture plus one rest apart. The fake lamp exercises the script's logic only. It does not show lamp-dbda's restart time, recorder or player.

**Answer stages are read twice (12 Dec).** Each case's `answer_stages` is read seconds after the case, as before. The voice's session files are buffered, though, so on 11 Dec 158 of 159 came back empty. Once the restore's restart has written them, `friday_run` reads each block's stages again, before the stage folder goes, into `stages-after.jsonl`. `friday_cases` takes those over the per-case read, and each case keeps only its own record (its request, its line-end decision at most 5 s before the bus verdict: on lamp-dbda on 11 Dec that decision came 0.27–1.72 s before the verdict, so the earlier 2 ms window timed 1 of 159).

**Slot arithmetic.** Within a block a case takes about 45 s: the 22 s rest from the previous capture's end, the 20 s capture and the recorder stop. A block's first case waits for the guard instead: `someone` stays true until about 20 s after the last played voice, then the gate needs 60 s of nobody, then the restart, the new voice's mute and resting checks and the 8 s settle, about 60 s more than a plain case. So 159 cases in 52 blocks take about 159 × 45 s + 52 × 60 s ≈ 2.85 h. From 05:00 with about 10 min of setup the last case would start about 07:55, so `--last-start` 07:45 leaves about the last 15 reserve cases unplayed: the primary 111 and most of the reserve are played. Someone in the room holds the gate (up to 300 s) and costs that much more; a gate not clear within 300 s stops the run.

Thứ Sáu chạy ba nhánh, đổi nhánh theo từng lượt (A B C, B C A, C A B). Mỗi lượt: ghi drop-in, khởi động lại giọng nói, kiểm tra bản dựng và công tắc, ghi âm, phát câu hỏi, đọc lại cấu hình. Dù dừng vì lý do gì, script cũng gỡ drop-in, khởi động lại và xác nhận đèn trở về trạng thái sản phẩm.

### Reading Friday's cases by arm

Because the voice restarts before every case, each case has its own publisher boot and request numbering. `friday_cases.py RUN_DIR` therefore reads each case's segment as a one-play kit, using the reviewed `native_groups` and `event_questions.measure`. It reports, per arm:
- scheduled, played, eligible and answered counts, with every eligible case's reason;
- the first answer playout from the played question's last voiced frame, which is the c baseline's 3.23 s definition, as median, p90 and count within 2.2 s;
- whether the arm reached 30 timed replies.

It also reports paired differences on clips timed in both arms: off − end, off − pause and end − pause. The ledger must list every frozen attempt exactly as frozen. A case without its segment stays listed as `missing_segment`. Speaker events are not first words; the independent first-word reader reports those separately.

**Recorder contract.** The holder's `record_start` and `record_stop` commands receive `{segment}` = `RUN_DIR/segments/NNN`. By the end of the case, that folder must hold:
- `bus/voice_turn.jsonl`, `bus/voice_timing.jsonl` and `bus/voice_playout.jsonl`, in the recorder's usual envelope with its declaration line;
- with the holder's yes only, as they carry words: `bus/voice_exchange.jsonl` and `bus/voice_said.jsonl`, and `audio1/mic1_audio.jsonl` (the ears' mic1 frames). Without `voice_exchange`, `friday_cases.py` times each case to **the answer's own first sound, a wait sound ("cue") skipped** (the first builder, 10 Dec 13:34: the goal measures to the answer, and cued cases stay in). The reviewed `pick_output` gets the cue and answer offsets from the case's own `answer_stages` record, which `friday_run.py` reads after each case with the staged `case_stages.py` (numbers only: turn, decision time, `cue_ms`, `first_answer_audio_ms`). A case without its record is `no_answer_stages`, untimed for the goal. Beside the goal's median the report gives the first reply sound with a cue counted, and each arm's cued count. `friday_run.py` also counts each case's journal line "made a sound while its chat had not begun" (`routes.cued`). Without `voice_said`, `voice_exchange` or the mic, `friday_words.py` reads no first word (`no_word_topics` or `missing_segment`), and the report then decides on the speaker event and says so;
- `lamp_minus_mac_ns`, a signed integer measured for that case.

```sh
python3.12 -I friday_cases.py RUN_DIR > friday-cases.json
python3.12 -I friday_words.py RUN_DIR "$LOCAL_VOSK_MODEL" > friday-words.json   # arm64 reader environment
python3.12 -I test_friday_cases.py
python3.12 test_friday_words.py
```

`friday_words.py` applies the independent first-word reader (`retained_word.anchor`, `collect` and `locate`, unchanged) to each case's segment. It reports, per arm: aligned count, median, p90, count within 2.2 s, whether 30 were reached and the reason codes, plus the paired differences by clip. The reader decodes with dither off (`bbfc0de389`), so its rows are identical on arm64 and on x86_64 under Rosetta (Reviewer 1, c7552210109).
