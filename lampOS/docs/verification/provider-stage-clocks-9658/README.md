# Measuring the first chat request on a spoken reply

The s0 baseline on lamp-dbda included 26 matched answered verdicts with a median of 1,236 ms from verdict to the coordinator’s first phrase. The existing first-event clock can point to a function call and includes time before the HTTP request. The optional clocks below divide the interval on a future run of the second route. [s0 timing table](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529077683)

When the second voice worker receives `LAMP_SECOND_STAGE_CLOCKS=on`, its existing `answer_stages` event can include a `provider_clocks` object. All times are absolute device monotonic microseconds. Join to the same voice session and request. A missing timestamp is unknown. Older records and ordinary switch-off records omit the object.

| Field | Boundary |
|---|---|
| `stt_final_ready_us` | The spoken listener’s finalization future returned successfully, before the engine drains interim words or decides what to do. Written requests and failures omit it. |
| `http_posts` | Number of first-round HTTP chat POST futures first polled in the selected request stream. A fixed response or a service outside this HTTP observation path can give zero. |
| `post_poll_us` | Immediately before the first poll of the local chat POST future. Connection establishment, transit and server receipt may follow. |
| `success_headers_us` | The chat client accepted the HTTP response after the successful status check. |
| `first_text_delta_us` | The chat client decoded the first nonblank text delta. Role markers, reasoning and function calls alone do not qualify. The coordinator’s first phrase and the first audible answer have their own later observations. |

Read POST-to-headers and headers-to-first-text durations only when `http_posts` equals one and the relevant timestamps exist. A retained prepared chat keeps its original clocks, which can precede final words. A replaced prepared chat contributes none of its clocks to the committed answer. If two HTTP tries occur in the selected first round, including a resend after the network comes back, only their count and any STT timestamp survive. Later tool rounds fall outside this measurement. The counter describes calls made by the voice client and cannot identify transport-internal retries.

For a timeline, sort independently observed boundaries on the same monotonic clock. When preparation began early, time before the final transcript overlapped recognition. Count that elapsed interval once. Use the existing room marks for both acoustic edges and the existing answer-packet and speaker-write stamps for output. Neither the response headers nor a raw text delta establishes that an answer was heard.

Run the loopback and shared-metadata controls from the lampOS workspace.

```sh
cargo test --locked -p lamp-voice --lib provider_stage_clocks
cargo test --locked -p lamp-voice --lib a_started_worker_gets_its_roles_switches_and_nothing_else
```

## Read the numeric trace after a played comparison

The reviewed v2.1 trace exporter emits nested numeric K fields using dotted paths. The existing holder joiner at `6f886487d7` copies the legacy `answer_stages` fields into its report. A synthetic K row with all four `provider_clocks.*` values retained its ordinary offsets and lost all four new values in that projection. The holder can keep the original K TSV beside the ordinary joined room JSON.

`python3.12 -I read_clocks.py KINDS.tsv JOINED.json` reads those two files offline and writes numeric per-verdict observations and coverage to stdout. The per-reply output contains play, request and verdict sequence. The lookup requires an explicit turn on one stages row, a unique session-prefix and boot binding in the ledger, and agreement with the joined decision timestamp. Repeated snapshots, duplicate request bindings, missing sessions, and incompatible clock order remain unresolved. Rows with zero or multiple observed HTTP attempts can still supply an STT mark. Each interval has its own count and nearest-rank p50/p90.

The signed `post_minus_final_us` and `text_minus_final_us` show how far preparation led or lagged final recognition. A single POST with complete marks also reports three mutually exclusive waits after recognition, through dispatch, response headers and first nonblank text. Their sum is the elapsed time from final recognition to text still outstanding at that point. Text already received before recognition finishes gives zero for all three waits. Field coverage and end-to-end acoustic timing stay in the original room report.

From this directory, `python3.12 test_read_clocks.py` exercises normal and overlapping dispatch, all-text-before-final, missing marks, retries, malformed envelopes, collisions, repeated snapshots and the isolated command. The current evidence is synthetic. Friday’s trace and fresh room recording supply the field rows.
