# Historical privacy recording

`lamp-bus record-privacy DIR --seconds S [--max-mb N]` is an explicit, recording-only command. It subscribes only to `voice/privacy` as `privacy_record`, expecting `lamp_msgs/MicrophonePrivacy`. Ordinary `record`, live `recv` and `recv_with_deadline` keep their expiry policy. Historical rows never grant or extend live microphone permission.

`S` is a required integer from 1 to 21600. `N` is an integer from 1 to 2048, default 64, in MiB. `DIR` must not exist; its parent must exist. Files use mode0600 and directory0700. No append, replay, audio or journal capture is involved. The command exits0 only with a locally complete final receipt; malformed/unknown evidence, actual gaps, output cap and errors fail. This is not an arm-qualification verdict.

Use the reviewed recorder artifact from the published release carrying this change, with release manifest/source/executable pins. This recorder release can differ from the product release running the lamp. Do not substitute an old unpinned recorder or hold a goal run waiting for this optional diagnostic. Staging, device execution and qualification require their own authorization and review.

## Files and handshake

- `records.jsonl`: one metadata-only JSON row per accepted historical frame. Structurally valid expired frames are retained. Invalid payloads are counted, never written.
- `readiness.json`: written atomically only after the first clean validated row is written. The immutable `ready_at` clock sample is taken after that row is written. It uses the receipt schema below with `final=false`, `complete=false`, `stop_reason="running"`; first/last bind the first witness. Its prefix hash refers to that snapshot, not to later rows.
- `checkpoint.json`: atomically replaced at most once a second after writing records, same receipt schema and running status. Memory is bounded; only this latest checkpoint is retained. Readiness/checkpoints use write+rename without durability sync on the receive path; they are provisional, never a durable completion claim. Only the final receipt follows mandatory record/file/directory sync.
- `STOP`: the operator creates an empty regular file after the intended tail/census. The recorder opens it with no-follow/nonblocking flags, reads no content, records `stop_requested_at` once, and waits at most two seconds for a clean same-epoch row whose publication `at_us` is strictly greater than the stop clock (equality is not a post witness). Duration remains the outer limit. Without that post witness the result is incomplete (`stop_timeout`). A symlink, nonempty/nonregular file or open failure is refused.
- `receipt.json`: final only. Records are synced and closed; the subscriber is dropped; bounded reads rehash the actual records file and current executable before atomically publishing this receipt. TERM, crash, missing final receipt, sync/rehash I/O failure or partial output is unknown. The records cap excludes the bounded receipt/checkpoint files.

Start before the play. A separate operator protocol must observe readiness before actual play, issue STOP only after the play+tail and final census, and bind these actions to the arm and exact readiness/receipt hashes. A qualifier must check uninterrupted sequence coverage with a pre-readiness witness and a post-STOP witness. Approximate SSH/wall offsets are not exact monotonic play boundaries. Natural-duration completion can be locally clean but supplies no STOP handshake. No permission is inferred across a missing sequence.

## Row schema

Exact top-level keys, schema `lamp-privacy-history-row/1`:

```
schema, header, payload_b64, received, origin, clock_status,
expired, gap, publisher_restarted
```

`header` is the parsed bus header, not unchecked input text. `payload_b64` contains the original strictly parsed MicrophonePrivacy v1 JSON: at most4096 payload bytes; only stamp, session_id, controller_boot, microphone_generation, observed_us, expires_at_us, permitted, physical_muted and optional no_slide. Unknown/duplicate fields, arbitrary text, invalid UUID clock/hex identifiers, absent required physical_muted (null is permitted), header topic/type/source/kind/encoding or non50ms header lease, lease structure and header/payload boot/sequence/at_us mismatches are rejected. This bus-level projection is not a substitute for the qualifier's independent privacy/controller validation.

`received` is `{monotonic_us,unix_ms,clock_id}` sampled at subscriber validation. It is not a kernel timestamp and not a publication timestamp. The nullable reader `clock_id` comes from the bus clock. `origin` is `datagram` or `latest`; latest is a single retained snapshot, never recovered history. `clock_status` describes the header: `same_boot`, `other_boot`, `unclocked`, or `reader_unknown`. An absent header clock is normal for current privacy publishers: it is accepted only when payload.stamp.clock_id equals the known reader clock. A foreign payload clock, explicit foreign header clock, missing reader clock, publication time moving backward, or publication even one microsecond ahead of its monotonic receipt makes the capture incomplete. Preserve `unclocked`; do not relabel it as a header monotonic stamp.

`expired` records the original bus expiry result at validation, including its50ms grace. An unclocked header uses wall expiry; a clocked header uses the existing bus clock rules. This flag never changes the original payload lease. `gap` and `publisher_restarted` retain subscriber sequence accounting. The qualifier separately checks every original privacy lease and event time.

## Shared receipt schema

Readiness, checkpoint and final share exact keys, schema `lamp-privacy-history-receipt/1`:

```
schema, final, complete, stop_reason, records_sha256, bytes, rows,
counters, start, end, subscriber, first, last, executable_sha256,
process_id, ready_at, stop_requested_at
```

`start` and `end` use the receive-clock shape. `ready_at` and `stop_requested_at` are null until set, then immutable. `subscriber` is the exact socket basename `privacy_record.<pid>.<counter>.sock` from this subscriber instance. `process_id` is the recorder PID. The actual current executable is hashed before subscription and after recording (128MiB bound); a change fails completeness. Consumers must bind this self-hash to the independently verified release artifact and staging receipt. `first`/`last` are null or `{source,boot,seq,at_us}`; they identify the retained range, not proof of an unseen prefix/tail. Hashes are lowercase SHA256 of exact bytes, including JSONL newlines.

Counter keys:

```
raw_datagrams, admitted_datagrams, received, expired, wrong_type,
malformed, repeated, gaps, latest, invalid_payload, unknown_clock,
restarts, write_errors, cap_reached
```

All are unsigned integers from the same subscriber/output instance. `raw_datagrams` counts successful socket reads, including a frame held at a deadline. `admitted_datagrams` counts correctly typed, unexpired datagrams (the ordinary live policy); `received` counts correctly typed historical frames handed to the recorder, including expired and latest frames. `expired` includes retained expired frames from either origin; it excludes wrong-type frames, which count as wrong_type. `latest` counts correctly typed frames handed over from the latest file. A repeated/reordered datagram counts as repeated; unreadable/malformed latest data also marks malformed in this mode. Gaps are subscriber sequence gaps. Invalid payload/clock/restart/writer/cap counters are additional recorder failures, not dropped source text. There is no application writer queue; synchronous writes cannot silently overflow one. Socket loss remains possible and sequence coverage must expose it.

For complete captures: `rows == received == raw_datagrams + latest`, `expired <= received`, `admitted_datagrams <= raw_datagrams`; all wrong_type/malformed/repeated/gaps/invalid_payload/unknown_clock/restarts/write_errors/cap_reached are zero. Expiry itself is allowed because valid historical frames were retained. `complete` additionally requires final=true, a nonempty capture, clean duration or STOP, actual file/hash consistency and unchanged executable. It does not assert arm coverage, publisher/source attestation, controller continuity, permission or a causal join.

Fixed stop reasons: `running`, `duration`, `stop`, `stop_timeout`, `invalid_stop`, `stop_io`, `receive_error`, `invalid_payload`, `cap`, `write_error`, `integrity`, `rehash_mismatch`, `executable_changed`. Some fatal I/O failures cannot write a final receipt at all; absence is incomplete, never success.

## Bounds and verification

The recorder blocks on receive for at most100ms per iteration, uses the existing absolute receive deadline, and performs durability sync only after the capture interval closes. Provisional readiness/checkpoints do not block reception on fsync. Each bounded metadata receipt is serialized in memory, including its newline, then passed to one file `write_all` operation; it does not write individual JSON fragments to disk. Partial writes can still require multiple syscalls. Creation permissions, atomic rename and final file/directory sync are unchanged. It does not change publisher cadence, socket buffers, privacy leases or product consumers. STOP observation target is100ms plus scheduling/I/O, then at most2s for a witness; readiness should be available within the operator's bounded5s startup gate. Filesystem calls/hashing are not preemptible and no hard realtime guarantee is claimed.

Focused tests cover expired-middle retention versus unchanged live filtering, true gaps, wrong type/foreign clock, latest provenance/restart/malformed input, output cap/write failure, payload text rejection, fresh-directory and argument bounds, readiness/STOP/hash identity, missing post witness, no-follow STOP, interruption, and a10s synthetic nonblocking local100Hz process run, plus an explicitly ignored75-minute host load gate. This short host run is not a full-arm stress test or device rehearsal. The load sender never waits for recorder capacity: failed sends are counted while sequence/schedule advance and refuse success. A longest-arm representative-load run and operator-authorized device checks remain separate deployment gates.

Vietnamese: [Ghi lịch sử privacy](vi/bus-privacy-recording_vi.md).

The two10s timing gates run normally in release builds and are explicitly ignored in debug builds; all semantic cases remain enabled. Frozen debug runs safely ended `stop_timeout` with retained receipts, so debug performance is not qualified. Frozen release tests separately exercise scheduled100Hz catch-up stress and no-catch-up actual cadence, report achieved rate/producer lateness/bursts, and enforce5s readiness/4s finalization. A private mode0500 executable copy prevents concurrent builds replacing the running test artifact. Test validation streams rows/hash instead of retaining a whole long recording. Release host gates are not device qualification.

The exact STOP proof requires `STOP < publication <= received` within the same known kernel clock. Publication equal to receipt is valid; equal to STOP is not post evidence. Any future publication marks unknown_clock, cannot establish readiness, and prevents a complete final receipt, for both unclocked and explicitly clocked headers. The bus 50ms expiry grace still determines the archived expired flag and normal live subscriber behavior; it is not a timestamp uncertainty allowance for this boundary.
