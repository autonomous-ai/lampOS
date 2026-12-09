# Can earlier words shorten the wait after an answered verdict?

The host engine sampled the real answered-verdict callback and the first nonempty output transcript received by its consumer, on one monotonic clock. Both arms used ordinary End, the same final words, the same selected request, the fixed simple-call note, identical service waits for that play and the same token cadence. The control prepared at End. The candidate could start private chat when three words held for 60 ms, after at least 300 ms of voiced frames. Each correction withdrew the current offer. Each turn could make up to six offers. Final admission still chose which reply could speak or use a tool.

Each reading has 21 replayable questions, of which 17 belong to the predeclared complete, eligible speaker-event cohort. Ascending plays ran control first and descending plays ran candidate first. The table gives milliseconds at p50 / p90 by nearest rank. Savings are computed within each play. The 84 pairs are two readings and two orders of the same 21 questions.

| Reading, order | Eligible | End-only | Earlier chat | Paired saving | Chats, End-only → earlier | Both judges passed in both arms |
|---|---:|---:|---:|---:|---:|---:|
| Daniel, ascending | 17 | 697.4 / 1,147.9 | 457.5 / 1,030.3 | 133.6 / 810.1 | 19 → 66 | 10 |
| Daniel, descending | 17 | 695.5 / 1,147.2 | 462.1 / 1,042.0 | 130.2 / 809.8 | 19 → 66 | 10 |
| Samantha, ascending | 17 | 744.2 / 1,136.7 | 462.7 / 1,023.6 | 148.5 / 916.9 | 18 → 65 | 8 |
| Samantha, descending | 17 | 740.4 / 1,137.2 | 462.7 / 1,021.2 | 149.7 / 921.6 | 18 → 65 | 8 |

The marginal medians of the two arms can belong to different plays. Across all 21 plays per reading and order, the candidate saved 203–247 ms at paired p50 and 810–922 ms at p90. All 84 comparisons preserved the selected messages and every spoken piece. Both archived whole-answer judges passed 11/21 Daniel and 9/21 Samantha replies. Every refusal, uncertainty, and filler judgment carries over as well. The fixture charged the recorded per-play service delay to each request. In-service contention and billing from the extra requests remain unmeasured. [Paired host rows](clock-replay/interim-run.txt) · [Archived judgments](quality.json)

A second comparison used advance knowledge of the final words. It offered them the first time they appeared in the same streaming recognizer, with the usual End and admission handling. This favorable timing saved 196.7–205.2 ms at paired p50 and 867.2–980.1 ms at paired p90 on the 17 eligible profiles. It required knowing retrospectively which transcript would survive. Earlier dispatch from these ordinary interim updates alone falls short of the additional 300 ms needed on Friday. [Retrospective replay](clock-replay/interim-oracle.txt)

A third paired comparison finalized an independent local speech recognizer at 100 ms of detector quiet after at least 300 ms of speech. A turn could use two such previews. Both lightweight recognizers received the actual PCM up to that point. Local elapsed time charged creation, decoding and finalization. A resumed voice canceled the guess, and both arms still used the ordinary STT final and the frozen End preview for admission. Across the same 17 eligible profiles, Daniel saved **1.7 / 283.9 ms** (ascending) and **2.8 / 283.6 ms** (descending) at paired p50 / p90. Samantha saved **4.9 / 662.8 ms** and **3.9 / 673.6 ms**. All 84 pairs preserved their final selected messages and spoken phrases. Extra chat requests were 11 per eligible Daniel group and seven per Samantha group. Neither speculative policy qualifies as a 300 ms Friday cut. [Paired early-final rows](clock-replay/interim-flush.txt)

The 1,235.9 ms noon measurement uses 26 observed s0 verdicts. The host control already uses End-only preparation on a smaller cohort and substitutes a frozen synthetic reply for live generation. Its stage duration and the field median have different baselines. The host compares private preparations under fixed service clocks. An answer-packet or acoustic result on lamp-dbda still requires a separate measurement.

## Reproduce

Generate the ordinary paced case file as described in the [End-only packet comparison](README.md#paced-first-packet-with-end-only-and-the-ordinary-prepared-control). Use the same 44 pinned synthetic recordings and VAD inputs from the [frozen recognizer fixture](https://github.com/autonomous-ai/lampOS/tree/85282cd13a29fa92dffa0c6a9555e96632e8f45a/lampOS/docs/verification/s0-provider-replay-9658), the Vosk 0.3.44 small English model, and the holder's numeric s0 prefix and eligible-question index. The model archive SHA-256 is `30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498`. Local decoder availability includes its measured processing time. Exact wall times may vary across hosts.

From the Cargo workspace:

```sh
d=docs/verification/pause-chat-9658
python3 "$d/interim_edits.py" "$FIXTURES" "$WAV_DIR" "$MODEL" "$CASES" > earlier.jsonl
LAMP_INTERIM_EDITS_CASES="$PWD/earlier.jsonl" cargo test --locked -j 2 -p lamp-voice --lib \
  interim_edits_to_first_output_phrase -- --ignored --nocapture --test-threads=1 > paired.log 2>&1
python3 "$d/interim_edits_report.py" paired.log "$HOLDER" "$QUESTION_PLAYS"
```

Add `--oracle` to the capture command to repeat the retrospective comparison. For the independent early-final experiment, replace `interim_edits.py` with `shadow_final.py` in the first command. The same reporter also reads the three committed logs.

Trên 17 lượt đủ điều kiện, cho chat chạy sớm theo phần lời tạm thời giảm 130–150 ms ở p50 và 810–922 ms ở p90. Hai giọng tổng hợp và hai thứ tự chạy đều giữ nguyên lời đáp, nhưng số yêu cầu chat tăng hơn ba lần. Hai giám khảo cùng chấp nhận 10/17 câu của Daniel và 8/17 câu của Samantha ở cả hai nhánh. Nếu biết trước bản chép lời cuối, mức giảm p50 vẫn chỉ đạt 197–205 ms. Đây là số đo trên máy thử, từ quyết định trả lời tới cụm từ đầu tiên.

Chốt riêng bản chép lời sau 100 ms im lặng chỉ giảm 1,7–4,9 ms ở p50 trên cùng 17 lượt đủ điều kiện. Cả 84 cặp giữ nguyên nội dung đã được chấm.

## Same-model regional routing sensitivity

An October office crossover measured normal versus near relay with the same key and DeepSeek model. Its median paired first-content saving was 306 ms on small kept requests and 401 ms on 21 KB kept requests. Wednesday's standalone fixture is about 9.6 KB. The two October results are separate historical conditions. A December relay measurement is needed to establish a saving at that request size. [Original office crossover and correction](https://github.com/autonomous-ai/lampOS/issues/2133#issuecomment-6357911772)

On the host, the production engine ran the 84 End-only profiles three times each. The first-content wait stayed at its field value or decreased by 306 or 401 ms, floored at zero. The order of the three conditions reversed between the two play orders. All 168 comparisons selected identical final messages, made identical numbers of requests and spoke identical phrases. All four eligible groups retained the same two-judge grades. The intervals below report the range across those four groups, each with 17 eligible profiles.

| Assumed first-content advance | Paired verdict-to-phrase savings, p50 | Paired savings, p90 | Resulting host stage, p50 / p90 |
|---|---:|---:|---:|
| 306 ms | 304.5–306.4 ms | 308.0–308.4 ms | 388.0–435.9 / 826.8–840.9 ms |
| 401 ms | 399.7–401.6 ms | 402.1–403.4 ms | 292.4–341.5 / 730.6–747.8 ms |

The engine can transmit a gain of this size to its first phrase. Production feasibility remains open. All four Wednesday standalone blocks explicitly selected normal routing. The paired operator sets `LAMP_RELAY_ROUTES=off` in both arms, while the product unit allows routing. Backend found one serving route for the 104 standalone requests and nearby ordinary turns and no current regional A/B. The relay measured 308 / 369 ms p50 / p90 to first content for those 104, including four warm-ups. Subtracting these percentiles from either scored client arm would mix coverage and request identity. The row-level clocks and a qualified alternate route are necessary to assign the remaining time. [Paired replay](clock-replay/region-phrase.txt) · [Four actual block headers](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540759053) · [Backend’s records](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540827480)

To reproduce the sensitivity, supply the pinned ordinary cadence as `LAMP_END_PACKET_CASES` and run the ignored Rust test `near_relay_first_phrase_sensitivity`. Use `interim_edits_report.py LOG HOLDER QUESTION_PLAYS --series 306` and repeat with `--series 401`.

Đổi độ trễ giả định của cùng mô hình 306 hoặc 401 ms cho thấy mức giảm gần tương ứng tại cụm từ đầu. Chưa có phép đo hai tuyến trên lamp-dbda hiện tại. Kết quả giả định chưa được cộng vào dự báo thứ Sáu.

## What an actual shorter DeepSeek request bought on the lamp

The October lamp-4ace probe varied the declared functions or cut the character instructions in half. It rotated the request order across ten runs, opened a fresh connection per request, and kept the same relay, DeepSeek model and disabled thinking. The probe's first words clock is its first content or tool-call data. It used neither the December retained audio nor the prepared End policy. [Lamp measurements](https://github.com/autonomous-ai/lampOS/issues/2135#issuecomment-6289743593) · [Exact probe implementation](https://github.com/autonomous-ai/lampOS/blob/0f1c27641/lampOS/crates/voice/src/second_provider/probe/wire.rs)

| Request | Bytes | First event p50 / p90 | First words p50 / p90 |
|---|---:|---:|---:|
| Full | 20,866 | 679 / 866 ms | 1,259 / 1,376 ms |
| Fewer functions | 18,629 | 674 / 744 ms | 1,261 / 1,928 ms |
| Half the character instructions | 15,325 | 672 / 847 ms | 1,189 / 1,433 ms |

The source subtracts each arm’s median when reporting a difference. The 70 ms difference between the full and half first-words medians therefore cannot stand in for a paired median. The ten-run summaries also bound what pairing could show **if all ten runs have both timing observations**. At most one full request exceeds 1,376 ms. At most four half-character requests are below 1,189 ms. In any pairing, at least five savings are at most 187 ms. The fifth ordered saving, the probe’s nearest-rank p50, is therefore at most **187 ms**. The corresponding ceiling for fewer functions is **115 ms**. The published table omits per-run identities and completeness counts. Exact paired p50 and p90 remain unavailable. These ceilings describe this historical sample, conditional on completeness. They supply no December latency or reply-quality credit. [Nearest-rank implementation](https://github.com/autonomous-ai/lampOS/blob/0f1c27641/lampOS/crates/voice/src/second_provider/probe.rs)

Trên lamp-4ace, cắt một nửa chỉ dẫn làm p50 xuất hiện từ đầu giảm từ 1.259 xuống 1.189 ms, còn p90 tăng từ 1.376 lên 1.433 ms. Đây là số của từng nhánh. Nếu đủ cả mười cặp, mức giảm p50 theo cặp tối đa là 187 ms. Chưa có số theo cặp hay kiểm tra chất lượng cho yêu cầu ngắn hơn trên lamp-dbda.
