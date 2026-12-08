# lamp-dbda s0 reply timeline

**Target.** On lamp-dbda, the median time from the person's last sound to the first audible answer should be at most 1,500 ms by **Friday 11 December at 18:00 GMT+7**, with reply quality first. Report p90 alongside it. The per-reply s0 timeline is due Wednesday at 12:00. If the measurements put Friday's target out of reach, report an achievable p50 by Wednesday at 18:00. Build the largest supported cut and measure it on the host replay by Thursday at 18:00. [Owner’s revised schedule](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7521455867) · [Confirmed Friday lamp slot](https://github.com/autonomous-ai/lampOS/issues/8309#issuecomment-7521588908)

The holder booked lamp-dbda for Friday 06:30–08:00 GMT+7. The run requires the exact kit posted on #8309, a fresh Tests KIT READ-OK, the then-current build and a fresh room GO. The last new case starts by 07:40. Release the lamp by 08:00.

## Measured s0 results on build 18572

The first corrected full-window run measured **one of 31 answered verdicts** across 80 plays. Play 43 took **5,716.5 ms** from the last sound of the question to the first audible word. The 24 capture-gap exclusions prevent an estimate of typical room latency. Two non-calls were answered. The four other exclusions each have a reason in the per-reply table. [All 31 timelines and stage shares](s0-full-window.md) · [Joined numeric file](s0-full-window.json) · [Holder’s recording and coverage report](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7525963784)

| Measured play / request | Last question sound | Decision | Final words | Chat sent | First model words | Answer packet | Speaker write | First answer heard |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 43 / 43, complete question and direct opening | 0 | 390.9 | unknown | unknown | unknown | 5,539.9 | 5,545.5 | 5,716.5 ms |

Of this reply, **5,149.1 ms (90.1%)** elapsed from the decision to the answer packet. The provider’s own offsets give 410 ms to final words, 984 ms from words to the first model stream event, and **3,752 ms** from that event to its audio. The last interval includes phrase assembly and synthesis. The absolute first model word and request dispatch were unobserved. Final words arriving at +500 ms from the person’s last sound would already be after this reply’s decision. In host replay on these timings, early chat saved 0 ms and assuming an already confirmed transcript saved 410 ms.

Across all 31 answered verdicts the coordinator saw decision to first answer packet at **1,982.9 / 2,470.5 ms p50/p90**. The provider-relative intervals were **319 / 410 ms** from its line end to final words, **1,092 / 1,488 ms** from words to first stream event, and **474 / 718 ms** from first event to provider audio. These distributions include the two answered non-calls. The one acoustically measured reply had a particularly long final provider interval. The kept trace matched endpoints to 61 of 80 plays and contained 9,570 numeric session rows.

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

The largest stage and the saving attributed to its proposed cut will be reported against the measured s0 coverage. The 700 ms prepared-chat result and the 250 ms STT fixture are prior host results. [Prepared-chat replay](https://github.com/autonomous-ai/lampOS/pull/9216) · [Paired STT replay](https://github.com/autonomous-ai/lampOS/pull/9897)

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
