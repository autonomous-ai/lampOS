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

## Connection reuse with pause-gated offers, Wednesday 15:35 GMT+7

On this host replay the stage is almost entirely the provider's first-content wait after the verdict. Across the eligible replay profiles of one reading, first content minus STT final is **660 / 1,099 ms p50/p90**. Assembling the first phrase from its tokens takes **16 ms p50**. An earlier first phrase alone therefore has almost nothing to remove here. A cut of 300 ms has to come from sending chat earlier or from earlier first content.

`first_gain_with_bounded_offers` runs the unchanged End-only control against a candidate in each of the 84 plays. In the candidate, every chat request reaches first content `LAMP_FIRST_GAIN_MS` sooner, and it may also make the bounded early offers in the row. The 112 ms gain is the median paired first-content saving that connection reuse achieved on 50 silent lamp-dbda pairs. The reuse figure is transferred to the host as a constant. The lamp's paired on-minus-off p90 was +209 ms, so the p90 columns here do not represent the lamp's tail. The pause-gated schedule is `interim_edits.py --quiet 10 --cap 2`: an interim of at least three words must hold for 60 ms, and an offer also needs 100 ms of detector quiet. Resumed voice or changed words withdraw the offer, and a turn can make at most two offers. With default options the schedule still reproduces all 84 committed offer sequences.

Values are milliseconds over the 17 eligible profiles in each group, as the range across the four voice/order groups, by nearest rank.

| Candidate | End-only stage p50 / p90 | Candidate stage p50 / p90 | Paired saving p50 / p90 | Chat requests per 17, control → candidate |
|---|---:|---:|---:|---:|
| Connection reuse (112 ms) only | 692.9–741.3 / 1,134.5–1,147.5 | 582.2–633.7 / 1,023.7–1,035.1 | 111.1–112.2 / 113.1–115.2 | 18–19 → 18–19 |
| Pause-gated offers only | 693.8–742.8 / 1,135.1–1,146.4 | 462.7–488.4 / 1,022.9–1,039.8 | 115.2–121.6 / 800.3–921.3 | 18–19 → 35 |
| Reuse + pause-gated offers | 693.2–743.1 / 1,135.1–1,147.0 | 354.6–378.1 / 910.4–930.2 | **204.1–220.3** / 909.9–980.5 | 18–19 → 35 |
| Reuse + pause-gated offers, 100 ms hold | 694.8–741.3 / 1,133.8–1,149.0 | 358.2–377.7 / 910.9–953.5 | 189.4–195.5 / 870.0–981.4 | 18–19 → 35 |
| Earlier ungated offers, for reference | 695.5–744.2 / 1,136.7–1,147.9 | 457.5–462.7 / 1,021.2–1,042.0 | 130.2–149.7 / 809.8–921.6 | 18–19 → 65–66 |

Every one of the 336 new pairs kept the selected request and the spoken pieces of its control. The archived judgments therefore carry over unchanged: both judges passed 10/17 Daniel and 8/17 Samantha answers in both arms. **The best combination misses 300 ms by 80–96 ms at p50 and nearly doubles chat requests.** The pause gate keeps about 85% of the ungated schedule's p50 saving with about a third of its extra requests. The oracle that offered the known final transcript saved at most 205 ms, so no schedule using this recognizer's interims reaches 300 ms without faster first content.

[Reuse only](clock-replay/reuse112.txt) · [Pause-gated offers only](clock-replay/quiet-offers.txt) · [Combined](clock-replay/reuse112-quiet-offers.txt) · [Combined, 100 ms hold](clock-replay/reuse112-quiet-offers-hold100.txt)

To reproduce, generate the schedule with `interim_edits.py ... --quiet 10 --cap 2` (add `--hold 100` for the last row). Then run the ignored test with `LAMP_INTERIM_EDITS_CASES` and `LAMP_FIRST_GAIN_MS=112` (or `0`), and read the log with `interim_edits_report.py LOG HOLDER QUESTION_PLAYS`. A row with no offers runs the candidate as End-only with the faster first content.

### Projected to the speaker event, and a schedule closer to the product

The product's `LAMP_SECOND_PAUSE_CHAT=on` makes its offers at the early-finalize pause. That pause comes at 150 ms of coordinator quiet, it needs `LAMP_SECOND_EARLY_FINALIZE=on`, and it allows two offers. So the replay was repeated with `--quiet 15 --hold 0 --cap 2`. The host's Vosk interims stand in for Nova's. `bounded_forecast.py` adds each pair's candidate-minus-control packet difference to that play's End-only speaker-event projection from `event_forecast.py`. Its reuse-only rows reproduce the committed `http-tail112` medians within 4 ms.

| Arm (17 eligible per group) | Speaker-event p50 | p90 | Within 2.2 s | Chat requests per 17 |
|---|---:|---:|---:|---:|
| End-only, as booked | 2,480.2–2,520.4 | 4,231.9–4,237.9 | 4 | 18–19 |
| End-only + reuse | 2,366.2–2,410.4 | 4,121.9–4,125.9 | 4–5 | 18–19 |
| 150 ms pause offers | 2,328.2–2,341.2 | 3,220.6–4,238.9 | 7 | 33–36 |
| 150 ms pause offers + reuse | 2,245.2–2,259.3 | 3,216.6–4,117.9 | 7 | 33–36 |
| 100 ms quiet offers + reuse | 2,165.2–2,255.3 | 3,220.6–3,250.6 | 8–9 | 35 |

With the 150 ms schedule, the stage saving with reuse was 269.4–273.9 ms p50 for Daniel but only 129.2–134.8 ms for Samantha: her interims more often differed from the final words at the pause. Every pair again kept its control's request and spoken pieces. These projections end at the attributable speaker event. The first word is heard later, and that offset is not measured. [150 ms pause](clock-replay/pause150.txt) · [150 ms pause + reuse](clock-replay/reuse112-pause150.txt)

```sh
python3 bounded_forecast.py S0_EVENTS HOLDER clock-replay/reuse112-pause150.txt
```

### How much faster first content closes 2.2 s on each Friday arm

This uses the same paired test with `LAMP_FIRST_GAIN_MS` applied to every chat request of the candidate, and no synthesis change. It is the near route's effect if the route delivers that gain. October's same-model office A/B measured 306 ms on small bodies and 401 ms at 21 KB. Projected to the speaker event, 17 eligible per group, per group in Daniel asc, Daniel desc, Samantha asc, Samantha desc order:

| Arm | First content sooner by | p50 by group | Chat requests per 17 |
|---|---:|---|---:|
| End-only | 140 ms | 2,342–2,379 | 18–19 |
| End-only | 306 ms | 2,231–2,236 | 18–19 |
| End-only | 400 ms | 2,137–2,143 | 18–19 |
| 150 ms pause offers | 140 ms | 2,219–2,259 | 33–36 |
| 150 ms pause offers | 180 ms | 2,182 / 2,175 / 2,258 / 2,254 | 33–36 |
| 150 ms pause offers | 220 ms | 2,139 / 2,133 / 2,255 / 2,255 | 33–36 |
| 150 ms pause offers | 306 ms | 2,049–2,176 | 33–36 |

So the pause arm reaches 2.2 s in all four groups with a gain between 220 and 306 ms. Samantha's groups are the last to move, because fewer of her pause offers match. End-only needs between 306 and 400 ms. Every pair kept its control's selected request and spoken pieces.

[route140](clock-replay/route140.txt) · [route306](clock-replay/route306.txt) · [route400](clock-replay/route400.txt) · [pause+140](clock-replay/pause150-route140.txt) · [pause+180](clock-replay/pause150-route180.txt) · [pause+220](clock-replay/pause150-route220.txt) · [pause+306](clock-replay/pause150-route306.txt)

### If first audio came sooner: the synthesis lever

`LAMP_SYNTHESIS_CUT_US` shortens the candidate's synthesis wait in the same paired test. The control keeps its field wait, and reuse is off (`LAMP_FIRST_GAIN_MS=0`) because it is expected to give about 0 ms at Friday's pacing. Projected to the speaker event, with 17 eligible per group:

| Arm | Synthesis cut | p50 | p90 | Within 2.2 s | Chat requests per 17 |
|---|---:|---:|---:|---:|---:|
| End-only | 150 ms | 2,328.2–2,370.4 | 4,082.9–4,091.9 | 5–6 | 18–19 |
| End-only | 300 ms | 2,189.3–2,241.7 | 3,930.9–3,940.9 | 8–9 | 18–19 |
| 150 ms pause offers | 150 ms | 2,181.2–2,189.2 | 3,068.6–4,088.9 | 9 | 33–36 |
| 150 ms pause offers | 300 ms | 2,031.2–2,035.2 | 2,916.6–3,936.9 | 10 | 33–36 |

A first-audio gain passes through almost one-for-one. The source of such a gain is open:
- The 21 Oct lamp-4ace A/B found `eleven_flash_v2_5` no faster than `eleven_v4_turbo` (both about 300 ms to the first byte, [#1712 c6309431099](https://github.com/autonomous-ai/lampOS/issues/1712#issuecomment-6309431099)).
- The start horizon is already 100 ms in the product (`LAMP_SECOND_PLAYOUT_START_MS=100`).
- The speech socket opened ahead is parked after its upgrade timeouts.

[End-only 150](clock-replay/synthesis150.txt) · [End-only 300](clock-replay/synthesis300.txt) · [Pause 150](clock-replay/pause150-synthesis150.txt) · [Pause 300](clock-replay/pause150-synthesis300.txt)

Trên máy thử, giai đoạn này gần như chỉ là thời gian chờ nội dung đầu tiên từ nhà cung cấp (660 ms p50); ghép cụm từ đầu chỉ mất 16 ms. Kết hợp dùng lại kết nối (112 ms đo trên lamp) với yêu cầu sớm chỉ khi người nói đã ngừng 100 ms giảm 204–220 ms ở p50, thiếu 80–96 ms so với mục tiêu 300 ms. Số yêu cầu chat tăng từ 18–19 lên 35 trên 17 lượt. Lời đáp và điểm chấm giữ nguyên trên cả 336 cặp.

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
