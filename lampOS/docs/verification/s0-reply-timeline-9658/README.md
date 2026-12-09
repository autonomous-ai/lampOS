# lamp-dbda s0 reply timeline

## Word-onset qualification update, Wednesday 11:52 GMT+7

**Zero retained s0 or c replies currently have an independently qualified first-word mark from this scorer.** Two s0 and two c rows have numerical acoustic outputs from the original exporter. A synthetic pre-word sound received an early timestamp even when the answer words were recognized. The author reproduced 34/40 early assignments and Reviewer 1 reproduced 30/40 in two independent runs. The frequency and timing error on the retained recordings are unknown. Preserve the original ledgers as historical evidence. Treat the acoustic percentiles, strict counts and acoustic-to-event calibration below as historical scorer results until the word edge is repaired and independently requalified. The native speaker-event baseline (107 timed c questions) and the verdict-to-first-phrase stage (26 s0 replies) use different clocks and retain their measured coverage. [Reviewer’s dependency audit](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540738222) · [Independent repeated replay](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540530318)

Các con số âm thanh trong bảng cũ vẫn được lưu để đối chiếu. Hiện có 0 lượt s0 hoặc c đủ điều kiện xác nhận từ đầu tiên bằng bộ chấm này. Mốc phát ra loa và mốc cụm từ đầu tiên vẫn dùng được theo đúng định nghĩa của từng mốc.

The same false timestamp can also change a recovery category. In a synthetic control, an early tone moved a row across the 5,020 ms remaining-context threshold, from `complete_answer_prefix` to `continuous_prefix`. The native gap locations and counts remain available. Adding a second recognizer in two microphone windows still accepted 5/100 perturbed variants early. Both experiments used synthetic samples. [Recovery-category control](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540987687) · [Two-recognizer replay](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540959225)

## Wednesday noon checkpoint

The owner’s Friday goal is **2,200 ms median or less from the end of the
question to the lamp’s first word, measured on at least 30 lamp-dbda
replies by 11 December at 18:00 GMT+7**, with quality first. The earlier
1,500 ms acoustic threshold remains a stretch target in the historical
tables below. Friday’s booked run is **05:00–08:00 GMT+7**. The holder
runs the original 74 attempts, then the 20 predeclared candidate-only
reserve attempts if fewer than 30 qualify. No new case starts after
07:45. The lamp returns to product state by 08:00.
[Current owner goal](https://github.com/autonomous-ai/lampOS/issues/9927) · [Friday booking and reserve](https://github.com/autonomous-ai/lampOS/issues/8309#issuecomment-7537304160)

**The booked End-only arm forecasts a miss.** The 17 matched, eligible,
cue-free s0 questions in each host voice/order group project to **2,480–2,520
ms p50 and 4,230–4,240 ms p90**, from the last voiced question frame to
the speaker event. The projection is 280–320 ms above the owner target.
The larger retained c baseline on lamp-dbda measured **3,233 ms p50 and
4,751 ms p90** on the same event definition, with 107/119 answered and
107/163 eligible questions timed. The s0 timeline retains all 31 answered
rows, including two historical acoustic outputs of 2,508.5 and
5,716.5 ms. Two c answers also had historical acoustic outputs. All four
await independent word-edge qualification.
[Booked-arm forecast](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7539653321) · [Measured c baseline](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537206502) · [All s0 rows and interval shares](s0-components.md)

| Change | Paired p50 evidence | Quality and next measurement |
|---|---:|---|
| Prepare chat at the existing turn end, then recheck final words and scope | 321–329 ms saved to the first chat event on native host replay | The selected request and spoken pieces matched the control. Friday tests this change alone. [End-only source and replay](https://github.com/autonomous-ai/lampOS/pull/9918) |
| Reuse the HTTP chat connection | 112 ms saved to first content on 50 silent lamp pairs | On-arm first-content p90 was 1,123 ms versus 1,231 ms off. The p90 of the paired on-minus-off differences was +209 ms. The separate room comparison awaits its adapter and booking. [Holder’s 50 pairs](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7539150565) |
| Route a turn through one relay connection | Whole-path saving unmeasured | Stage source and executable passed review. The holder booked Thursday 14:00–16:00 for a separate 40-pair comparison using local bank v2. [Runtime read](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7540095430) · [Paired bank](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7540184207) |
| Prepare the speech transport before the first piece | No scored pairs in either silent trial | TLS finished in 136.8 ms in the second trial. The relay sent HTTP 101, but the client timed out awaiting the upgrade. The dialogue experiment is parked. [Matched client and relay records](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540218318) |

The observed answered-verdict to first-output-phrase stage took **1,235.9 / 1,606.8 ms p50 / p90** on 26 of 31 s0 replies. Against the already-booked End-only policy, acting on stable interim words saved **130–150 ms p50 and 810–922 ms p90** on the 17 eligible host profiles in each voice/order group. It preserved the selected messages and spoken phrases but increased chat requests from 18–19 to 65–66 per 17 plays. Finalizing a second recognizer after a short pause saved **2–5 ms p50**. Neither change qualifies for the additional 300 ms cut. Transferring historical regional latency improvements into the host replay would save 305–402 ms p50. December has no measured alternate-route comparison to support that forecast. [Paired native host results and quality](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540898736)

Trong 26 lượt s0 có đủ mốc, thời gian từ quyết định trả lời đến cụm từ đầu là 1.235,9 ms ở p50 và 1.606,8 ms ở p90. Trên máy thử, dùng sớm bản chép lời tạm giảm thêm 130–150 ms ở p50 nhưng số yêu cầu chat tăng hơn ba lần. Dự báo cho thứ Sáu giữ nguyên.

The reversible STT flush saved **0 ms at the finished-human median** on
the frozen replay (214 distinct recordings, 272 turns). Earlier endpoint
decisions also had no qualified median saving. The p99 model's more
permissive threshold improved intact finishes by 600 ms from 39/70 to
40/70, at the cost of an additional human split and four late-qualifier
splits. Its conservative threshold matched stock. Scicom's A76 median
inference took 226.053 ms against the 190 ms remaining in its deadline.
The two ARM models' wall times and their offline quality results answer
different questions. [Flush review](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7520863948) · [Frozen endpoint qualification](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7519160631)

The largest measured stage on s0 is the answered verdict to the coordinator’s
first recorded output phrase, **1,235.9 ms p50 and 1,606.8 ms p90** on 26/31
answered rows. Its median share is 66.0% of the decision-to-answer-packet
interval on those same rows. The original trace does not expose the provider’s
first token. Provider packet arrival, speaker output and the heard word have
their own columns. In synthetic controls the first-word scorer sometimes
assigned a tone 75–150 ms before the answer to the answer’s opening word.
Its occurrence on real turns is unknown. [Per-reply clocks](s0-components.md#answered-verdict-within-the-decision-to-packet-interval) · [Acoustic controls](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540366295)

## Historical s0 scorer results on build 18572

The retained s0 recording yielded **two timed replies among 31 answered verdicts** from 80 plays. The original scorer intervals were **2,508.5 ms** on play 15 and **5,716.5 ms** on play 43. Only play 43 met the complete-question and verified-direct-opening criteria. The two-row nearest-rank acoustic p50/p90 are 2,508.5/5,716.5 ms. The strict group has one observation and zero replies within 1,500 ms. Typical lamp latency remains unestablished with this coverage. [All 31 timelines and stage shares](s0-prefix.md) · [Joined numeric file](s0-prefix.json) · [Holder’s recording and coverage report](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526258393)

The coordinator recorded its first output phrase on **26/31** replies, including all **19/19** that received the complete question. On those 19, the decision-to-phrase interval was **1,584.4 / 1,994.7 ms p50/p90**, followed by **302.4 / 451.9 ms** from phrase to packet. Eleven of the 19 had already spent 1,500 ms by the phrase timestamp alone. On play 43, **4,814.4 ms** elapsed before the phrase and **334.7 ms** afterward. This places most of that reply’s delay before the coordinator saw a speech piece. Model dispatch and the first model token still lack timestamps. [Component timings by reply](s0-components.md) · [Holder’s numeric output](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526766714)

The independent question-edge reader added **0/31 input marks**. Fourteen windows contained a mic gap, six were ineligible, six had a weak question tail, four had poor question cancellation and one had an unverified tail. The weak-tail group includes plays 15 and 43. Their original full-scorer marks remain the source of their acoustic totals. The component table keeps each reader’s result alongside each play. Recreate it with `python3 component_table.py` in this directory. [Holder’s input result](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526897555) · [Independent reader review](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526860253)

The separate answered-verdict reader matched **26/31** replies to a unique typed verdict in the original bus window. The five unresolved identities have no stage time. From that verdict to the coordinator’s first output phrase took **1,235.9 / 1,606.8 ms p50/p90**, or **66.0% / 73.3%** of decision-to-packet time. Even on the 24 exchanges listing zero calls, that interval took 1,235.9 / 1,495.0 ms. On play 43 it took **4,403.1 ms**, 77.0% of the measured 5,716.5 ms acoustic reply. Its exchange listed one call. The record gives no timing for the call itself. Play 15 took 1,392.4 ms over the same interval and listed zero calls. [Per-reply intervals and shares](s0-components.md#answered-verdict-within-the-decision-to-packet-interval) · [Holder’s numeric result](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529027194) · [Reader review](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529002359)

On 20 host questions fitted to both the first phrase and the packet, replacing the chat stream with the local model while preserving the observed pre-phrase wait gave **1,843 / 3,338 ms** and **1,808 / 3,135 ms** from played last word to first packet, across the two orders. The unresolved wait is the difference between field phrase time and the earliest release in that replay. Removing that wait as well gave 1,575 / 3,080 and 1,442 / 2,933 ms, respectively. These simulations preserve the spoken pieces on all 20 answers, including 11 that previously passed both judges. The 1,500 ms room target still needs a measured reduction in this interval followed by an acoustic run. [Host replay and per-play comparisons](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7528981442)

| Play / request | Recording basis | Last question sound | Decision | Final words | Chat sent | First model words | Answer packet | Speaker write | First answer heard |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 15 / 17, complete question, unverified direct opening | Continuous prefix, clip 0123 | 0 | 384.7 | unknown | unknown | unknown | 2,429.3 | 2,441.1 | 2,508.5 ms |
| 43 / 43, complete question and direct opening | Original full window | 0 | 390.9 | unknown | unknown | unknown | 5,539.9 | 5,545.5 | 5,716.5 ms |

Play 15 had an uninterrupted recording through both sound marks, the full answer search and decoder context. Its later source skip was outside that prefix. The exporter and joiner used recorded PCM throughout. The earlier full-window-only run measured play 43. Comparing the two exports, play 15 is the sole changed reply. The remaining exclusions are 23 capture gaps, two answered non-calls and one each with competing verdicts, an ambiguous onset or cue, unattributed playout, and poor question cancellation. [Full-window-only tables](s0-full-window.md) · [Original numeric file](s0-full-window.json) · [Independent prefix review](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526197944)

On play 15 the decision-to-packet interval accounted for **2,044.6 ms (81.5%)**. Its provider intervals were 358 ms from line end to final words, 1,082 ms from words to the first event, and 600 ms from the first event to audio.

On play 43, **5,149.1 ms (90.1%)** elapsed from the decision to the answer packet. The provider’s own offsets give 410 ms to final words, 984 ms from words to the first model stream event, and **3,752 ms** from that event to its audio. The last interval includes phrase assembly and synthesis. The absolute first model word and request dispatch were unobserved. Final words arriving at +500 ms from the person’s last sound would already be after this reply’s decision. In host replay on these timings, early chat saved 0 ms and assuming an already confirmed transcript saved 410 ms.

Across all 31 answered verdicts the coordinator saw decision to first answer packet at **1,982.9 / 2,470.5 ms p50/p90**. The provider-relative intervals were **319 / 410 ms** from its line end to final words, **1,092 / 1,488 ms** from words to first stream event, and **474 / 718 ms** from first event to provider audio. These distributions include the two answered non-calls. Play 43 had a particularly long final provider interval. The kept trace matched endpoints to 61 of 80 plays and contained 9,570 numeric session rows.

On the 22 compatible question profiles, even a correct +500 ms early transcript and successful STT reuse on every turn produced **2,131 / 2,467 ms p50/p90 to the packet**, with 0/22 within 1,500 ms. Earlier dispatch alone saved 0 ms at paired median. Across the larger 23-profile cohort, eliminating the entire final-words-to-first-event interval would leave 1,485 ms to the median packet before any sound is heard. This identifies the stage to investigate without treating a theoretical removal as an achievable cut. [Host replay, coverage and stage budgets](https://github.com/autonomous-ai/lampOS/tree/3895af36a10b6c78dc5fee2f31d751d53b84ede6/lampOS/docs/verification/s0-provider-replay-9658)

Earlier room exports compared publisher IDs across different bus topics. The corrected exporter validates each topic independently over the play and checks the microphone’s own continuity. The room ledger’s boot column identifies the turn-topic publisher. [Exact exporter and read](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7525861805)

## Reading the table

Each acoustically measured row uses milliseconds from the person's last sound on mic1. The operator's export matches the played reference to the room signal and checks the audible opening against the attributed reply. A cue, click or an answer packet alone cannot establish when the answer was heard. A reply with a missing mark stays in the ledger with the reason. Raw audio, user words and reply text stay with the holder. [Room-mark exporter and pinned scorer](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7521000784)

| Measurement | Required evidence |
|---|---|
| Last input and first answer heard | Two sample positions on the same room track. The signed difference is the acoustic reply time. |
| Turn end and final words | The matched local decision and the STT final. An elapsed STT stamp needs the provider's own line-end origin before it can be placed on the room timeline. |
| Chat sent and first model words | A dispatch and first nonempty answer text belonging to the same request and model round. The first stream event can carry a tool call. |
| First audio out | The first answer packet and the first attributable speaker write are separate marks. A wait cue can precede both. |

For a positive acoustic interval, progress through the marks in the table's order. Charge each stage only for the time after the latest preceding mark, stopping at the first answer heard. Work already finished during an earlier stage contributes zero additional time. Across missing internal marks, report the measured combined interval as unresolved. Report each stage’s p50 and p90 duration and share of its own reply, with its contributing count. Marginal stage percentiles can come from different replies. Negative acoustic gaps stay visible as overlaps and have no percentage breakdown.

The longest measured interval was decision to first output phrase. On 18 complete questions, shortening that interval alone would require a uniform 945 ms saving to bring detector-to-packet p50 to 1,500 ms. One tested change adds ordinary-End interim preparation to #9216. When all outstanding interims matched the final words, it saved 318 ms at paired median across 22 host profiles. Packet p50/p90 moved from 2,498 / 3,768 to 2,146 / 3,450 ms. When those interims changed, the extra work saved zero and added 20 chats. Every paired final reply had identical speech pieces. [Replay, cut and time budget](https://github.com/autonomous-ai/lampOS/tree/3b526eef65fb42d5844921ee92ca14c59af8963f/lampOS/docs/verification/s0-provider-replay-9658)

**Friday planning estimate.** On the 13 synthetic answers accepted by both judges, the packet times and two observed room-to-replay differences give a p50 sensitivity of 2.2–2.8 s. Only play 43 belongs to both groups. The actual lamp result needs a larger acoustic sample and a measured interim keep rate. The holder’s complete-answer-prefix rerun recovered zero further plays and reproduced the prior joined report. [Friday assumptions](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7527534806) · [Final s0 coverage check](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7527362406)

## Reproduce the join

Run from the `lampOS/` directory with Node 20 or later. Use the holder’s `s0-endpoints.tsv` and `s0-kinds.tsv` directly. At the trace pull, a dash selects trace-only mode. After the 04:00 scoring run, supply the room marks JSON to add the acoustic intervals. Add `--json` before `--holder-tsv` for unrounded values.

```sh
node tools/experience-eval/join-timeline.mjs --holder-tsv - s0-endpoints.tsv s0-kinds.tsv
node tools/experience-eval/join-timeline.mjs --holder-tsv s0-room-marks.json s0-endpoints.tsv s0-kinds.tsv > s0-timeline.md
```

Endpoint TSV rows repeat a play window for every listed endpoint. The `k` column is an ordinal. The join preserves interior, match, ambiguous, later and missing rows, including a placeholder alongside genuine endpoints. The producer’s annotated ambiguous flags appear as `ambiguous`. Each attributed session/turn pair links K events to its play. A unique reference match supplies the endpoint time when no competing same-turn timestamp exists. Multiple times for the same turn stay visible in the candidate table. A keyed coordinator decision can independently identify the reply’s endpoint. K rows match that identity first. A wall-clock fallback uses the interval from one played start to the next, checks the available session and turn, and rejects conflicting owners. The final window stops at its recorded end when a turn match is unavailable. Event columns use monotonic microseconds throughout. The boot field comes from the turn publisher in the room ledger. Trace-only rows can therefore have a blank boot. A session prefix resolving to multiple invocations or boots stays unresolved. The report gives counts for both match methods and unresolved records. [TSV adapter](../../../tools/experience-eval/holder-timeline.mjs)

For previously normalized JSON or JSONL, the command is `node tools/experience-eval/join-timeline.mjs ROOM.json|- TRACE.jsonl [EXCHANGE.jsonl]`. The optional last input is a numeric exchange export.

- Room input is the pinned exporter's s0 ledger. It includes every answered verdict, exclusion reasons and any attributed `voice/exchange` offsets. The report counts played and unplayed cases and distinct plays with answered verdicts. If a request has several unscored verdicts, each keeps its bus sequence and exclusion reason. Their shared timing remains unresolved. Repeated copies of the same bus sequence are rejected. Qualified totals require a complete question and a verified direct opening.
- Trace input accepts flat JSONL, a JSON array, or events inside session or play envelopes. Supply `boot`, `play`, `session` (or `session_id`), and `request` (or `turn`) on the records or inherited play/session context. An event without a play needs a unique matching boot, session and request. Conflicting or ambiguous records are reported. Only timing fields and coded outcomes enter the tables.
- Stock marks include `local_endpoint.at_us`, `answer_stages.decided_at_us`, `answer_first_audio.at_us` and `speaker_first_write.at_us`. An ordinary speaker write needs evidence that there was no cue and that the answer packet had already arrived. `answer_stages.at_us` timestamps the summary's emission. Relative `words_ms` needs the provider's own line-end mark. `chat_first_ms` can describe a tool or empty event.
- Where source evidence identifies an additional mark, use its monotonic `at_us` with `route_line_end`, `final_stt_words`, `chat_sent`, `first_answer_text` or `answer_speaker_write`. Chat marks must belong to the answer-producing round. Missing marks leave a combined interval. Use the shared boundaries across qualified replies to compare intervals with equal coverage. A combined interval bounds several stages and on its own cannot establish the saving from a particular cut.
- The target table counts scored, complete questions with a verified direct opening at or below 1,500 ms. If fewer than half qualify on time, it lists the shortest individual reductions that would move the median for that fixed group. An actual saving requires a measured comparison. The report also counts ledger replies without sound marks, timed replies outside the quality group, signed overlaps and extra trace-only replies.
- All p50/p90 values use nearest rank. Every duration and share has its own count. Acoustic totals include signed overlaps. Stage shares use positive, consistently ordered acoustic intervals.

### Fixture check

```sh
node --test tools/experience-eval/join-timeline.test.mjs
fixture=tools/experience-eval/fixtures/s0-timeline
node tools/experience-eval/join-timeline.mjs "$fixture/room.json" "$fixture/trace.json"
```

The synthetic room recording yields a 1,135 ms gap in the pinned scorer. Paired with the constructed trace, exclusive intervals are 340, 252, 9, 270, 195, 19 and 50 ms. Their sum matches the room gap. This fixture supplies no lamp-dbda performance estimate. [Joiner](../../../tools/experience-eval/join-timeline.mjs) · [Tests](../../../tools/experience-eval/join-timeline.test.mjs) · [Fixture inputs](../../../tools/experience-eval/fixtures/s0-timeline)
