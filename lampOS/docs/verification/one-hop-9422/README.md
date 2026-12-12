# Reading the route used by a one-hop reply

`route_marks.py` reads native journal JSON from standard input and emits the observed one-hop counts for one boot and one voice-service invocation. Use the boot and invocation from the holder's own run receipt. For a source check, run `python3 -I test_route_marks.py`. An operator can feed the projector the matching journal in the authorized run environment and retain its projected JSON. Each row identifies the worker PID, request and first/last monotonic timestamp. Only identifiers, counts and fixed labels leave the projector.

| Label | Native evidence |
|---|---|
| `all_relay` | One claim and terminal tally, all numbered chat heads have a successful HTTP status, all numbered relay pieces are present, and the ordinary-piece count is zero. |
| `ordinary_speech` | The claimed turn's terminal tally reports ordinary speech and zero relay speech pieces. This includes a prepared chat accepted before socket claim when that ordering is observed. |
| `mixed_speech` | The terminal tally counts both relay and ordinary pieces. The first answer piece's route remains unresolved. |
| `no_line_socket` | The only native mark explicitly says that the request has no line socket. |
| `unresolved` | An unknown diagnostic, incomplete or conflicting sequence, repeated ordinal, unsuccessful round, or ambiguous native clock prevents attribution. |

These labels describe the worker's service path. The measuring ledger must also establish the same boot, invocation, request, worker and playback window. If routing evidence is missing, keep the assigned-arm attempt and report its route as unknown. An empty projection can occur on the ordinary arm or when monitoring is incomplete. The actual running switch comes from the separate arm receipt. An audible start still needs an independent room observation. Leave cues, tool rounds, fallbacks, missing replies and unverified questions visible in their corresponding coverage counts. [Native source and controls](https://github.com/autonomous-ai/lampOS/tree/5374c055b457b9b924024442057e66683851d278/lampOS/crates/voice/src/second_provider/one_hop)

Kết quả cho biết yêu cầu nào dùng máy chủ chuyển tiếp và yêu cầu nào dùng tuyến phát âm thanh thông thường. Ghép bản ghi với đúng lần khởi động, tiến trình, mã yêu cầu và khoảng thời gian phát câu hỏi. Nếu bằng chứng thiếu hoặc lẫn hai tuyến, giữ lượt thử trong nhóm đã định và ghi rõ phần chưa xác định. Giờ nghe thấy từ đầu tiên vẫn cần đo trong phòng.

## The Sat 12 Dec run: 17:20–20:20 on lamp-dbda (the PM, #9658 c7640336036 and its change)

The trial runs in today's 17:20–20:20 slot. **The measure, the pair rule, the bank, the order and `onehop_rule.py` are as set below, unchanged.** Only the times, the build and one settings fix differ from Friday's plan:
- **Times.** Blocks 1–4 begin after the setup, about 17:35. **No play of blocks 1–4 starts after 18:55** (`HARD_STOP`). **Block 5 plays from then to 20:05 at the latest** (`B5_END_BY`). The holder's back timer fires at **20:12**, retrying its gate until **20:20**, so TALK NIGHT 2 has the lamp at 20:30. Friday's lunch rule (nothing from 12:15) doesn't apply in the evening.
- **The build.** The one-hop stage is #9942 rebased onto lamp-voice `d283ea1723`: `second/9422-one-hop-rebase-1212` at `74017a13d2`, ARM64 run 48910347939, artifact 16589755443, lamp-voice SHA-256 `0019fe61b21fda6adf4893231fa4253feef441dfd29e813dd8281e2e612668f5` (ELF aarch64). Friday's ELF (`09837556`, from `d1cccd3824` of 8 Dec) isn't used: today's product unit no longer sets 56 switches that binary still reads, `LAMP_PERSON_SCOPE_SEEN` among them, so both arms would have run with those features off.
- **The settings check.** `arm_settings.py` (the holder's `KIT` copy, `07cce85d` → `1a799834`) hashes the voice's per-start `sessions/${INVOCATION_ID}` argument as its folder, so `block_settings.py`'s four-block check passes a fair run and still refuses a real difference (#9658 c7628427709).
- **The holder's guard** takes the resting test that holds on 19817's per-topic boot ids (#9697 c7623687683).

Thứ Bảy 12/12, 17:20–20:20: cùng cách đo, quy tắc cặp, bộ câu và thứ tự. Khác: giờ (khối 1–4 không bắt đầu sau 18:55, khối 5 đến 20:05, hẹn giờ trả lại 20:12), bản dựng mới trên lamp-voice hôm nay, và phép băm cấu hình bỏ qua thư mục phiên.

## The frozen bank v2 (Fri 11 Dec run)

The run on Fri 11 Dec uses **bank v2**, rendered once on Mac 2 on 9 Dec and
frozen. **Do not render it again.** The original 20 PCM identities stay the
2 December record. [Holder decision](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7540174387) · [v2 receipt](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7540799447)

| Frozen file | SHA-256 |
|---|---|
| v2 inventory (`scene_index`, `wav` A0.wav…A19.wav, `pcm_sha256`) | `a85941f74c8dc889c515dbffb53fe721ef1a181d0231682cf252044088808d8f` |
| v2 order (`scene_order.py` on that inventory) | `619985caf444fedcc0c6c02ea075c7bf90eec144c2081a7d5f179d4eef3c4a94` |

Before playback, on the holder, with the frozen WAVs:

```sh
python3.12 -I scene_order.py LOCAL_V2_BANK V2_INVENTORY_TSV a85941f74c8dc889c515dbffb53fe721ef1a181d0231682cf252044088808d8f > v2-order.json
echo '619985caf444fedcc0c6c02ea075c7bf90eec144c2081a7d5f179d4eef3c4a94  v2-order.json' | shasum -a 256 -c -
python3.12 -I verify_frozen_order.py V2_INVENTORY_TSV a85941f74c8dc889c515dbffb53fe721ef1a181d0231682cf252044088808d8f v2-order.json 619985caf444fedcc0c6c02ea075c7bf90eec144c2081a7d5f179d4eef3c4a94
```

The first command checks the actual WAV bytes. The last needs only the
inventory and order: it checks every scheduled arm, scene and matched pair
against the original frozen crossover, with consistent frame counts and PCM
hashes within v2. Each of the four blocks plays the same 20 files (block 5 a prefix of them); each of
the 40 pairs matches on scene, raw PCM hash and frame count, in the
original off/on/on/off order. Keep the v2 result apart from the 2 December
timings; its hashes differ from the historical ones by design.

Lần chạy thứ Sáu 11/12 dùng bộ v2 đã cố định (tạo một lần tại Mac 2 ngày 9/12). Không tạo lại. Kiểm tra hai mã băm ở bảng trên trước khi phát. Hai nhánh phát cùng tệp cho từng cặp. Kết quả v2 chỉ dùng cho phép so sánh này.

## Measure and decision rule (set before the run)

Set on 10 Dec, before any play, so the 40 pairs are not read after their
numbers are seen (Reviewer 1's HOLD, c7573725337).

- **Recorder.** The holder's v3 steps record `voice/turn`, `voice/timing` and
  `voice/playout` only (the first builder's yes, 10 Dec). No microphone audio
  is kept, so the first-word reader (`independent_word.py`) does not run on
  this trial.
- **Measure** (the first builder, 10 Dec 14:35: the same as the three-arm kit's). The
  speaker event to **the answer's own first sound, a wait sound skipped**, from the
  played question's last voiced frame; cued plays stay in, and the first reply sound
  with the cue counted is reported beside it. Read with `reply_time.py` from
  `second/9658-followups-reply` at `d9bed9571c` (Reviewer 1's READ-OK,
  c7579007492), which reads each voice run of the recording apart (the voice
  restarts between blocks). Its third argument, STAGES, is the voice's own
  `answer_stages` rows over the slot, numbers only: the first builder's
  stage-window read (`{"a": …}` lines) or `stage_records.py`'s lines (kind
  `answer_stages`). Not `case_stages.py`'s single `{"stages": […]}` line, which
  `stage_rows` would read as empty and leave every play `no_answer_stages`. Last
  voiced frames come from `last_voiced.py` (same branch) on the 20 frozen WAVs: the
  c baseline's rule, the end of the last 10 ms frame within 35 dB of the loudest and
  above −60 dBFS.
- **A counted pair.** Pair *k* is scene *k* in block 1 (off) and block 2 (on)
  for *k* ≤ 20, and in block 3 (on) and block 4 (off) for *k* > 20
  (`scene_order.py`). Scene *k* is the play id `A{k−1}` (A0 is scene 1, A19
  scene 20), the `id` column of the player's `plays-b1.tsv` … `plays-b4.tsv`.
  A clip played more than once in a block (a replay after an interruption)
  counts at its first play by play number; replays are reported, not used.
  It counts only if:
  - both plays are timed;
  - both blocks were served by one serving release and one speech
    configuration (Backend's receipts after the slot), each the same in the
    two blocks; a block with more than one, or none reported, gives no pairs;
  - neither block's voice invocation read a near route (blocks 2 and 3 share
    one invocation, counted once);
  - `route_marks.py` labels the on play `all_relay`, and the off play has
    no `route_marks.py` row or the label `no_line_socket` (`mixed_speech` or
    `unresolved` does not count).
- **Computed by** `onehop_rule.py` (`second/9658-followups-reply` at `78fc0ea603`), from the
  four blocks' (and block 5's) `reply_time.py` and `route_marks.py` outputs and the receipts.
- **Statistic.** For each counted pair, the saving *s* = ordinary − one hop
  and the slowdown *d* = one hop − ordinary. Both are read at the nearest
  rank (the lower of the two middle values for an even count), as in #9658's
  rule (c7546142006): the median on *s*, the 90th percentile on *d*. So with
  10 savings of 90 ms and 10 of 110 ms the median saving is 90 ms.
- **One hop is better** only if all of these hold:
  - at least 20 counted pairs;
  - the median saving *s* is 100 ms or more;
  - the 90th percentile of the slowdown *d* is +200 ms or less, the tail guard;
  - the one-hop arm answers no more than one fewer of its 40 plays than the
    ordinary arm.

  With fewer than 20 counted pairs the result is **inconclusive**, and is
  reported with every count. Otherwise ordinary stands.
- **Two cycles, if the slot allows it** (set on Sat 12 Dec 18:0x, before
  any play of Sunday's run; #9658 c7650262080). Saturday's tries showed the
  product holding a played call as never called about 1 time in 8, so 40
  pairs at a ~66% timed rate give about 13 counted, under the 20. With a slot
  of about 3 hours the run plays **blocks 1–8**: blocks 5–8 are a second
  off, on, on, off cycle of the same 20 clips, in place of the fifth block.
  Pairs 41–80 are scene *k*−40 in blocks 5 and 6, or 8 and 7, counted by the
  same conditions, within one release. **The rule is unchanged** except that
  'no more than one fewer of its 40 plays' becomes one fewer per cycle (two
  fewer of 80). Still at least 20 counted pairs, or inconclusive. A pair is
  judged within its own release: if the serving release changes between the
  cycles, each cycle's pairs count on their own release and pool toward the
  20 and the medians, as the four-block rule already allows between its
  halves, and each block's release is reported beside the verdict. The
  manifest says `"cycles": 2`; `onehop_rule.py` at `6bfc9240f5`
  (`second/9658-followups-reply`) reads it. On a shorter slot the run is
  four blocks, as above, and the rule as above.
- **Beside the verdict:** each block's `reply_time.py` bases (for example
  `unresolved_cue` or `no_answer_stages`), so a play that drops as `not_timed` shows why.
- **A fifth block, for the goal row's count only** (the first builder, 10 Dec 16:55;
  c7582106649). Blocks 1–4 end by 12:05. Then one more guarded restart into the one-hop
  arm, and the 20 clips again from A0 in order: no play starts after 12:13, and nothing
  plays from 12:15 (the weekday lunch has no played sound). The holder's back timer
  fires at 12:20 and retries its gate until 12:30; the put-back is silent. From 10:00
  at 54 s a play, blocks 1–4 end about 11:56, so about A0–A11 (some 52 one-hop plays,
  about 33 timed at Wednesday's 64%). Block 5 is never in a pair or in the rule above.
  It counts only in the one-hop arm's median, p90 and timed count (`onehop_rule.py`'s
  optional `b5`), and only if its release and speech configuration are known and equal
  block 3's and its invocation read no near route; then each of its plays only with an
  `all_relay` route. Otherwise `fifth_block` says why and it is left out. #9658's goal
  row reads that number with its 30-reply bar.
- **Also reported, outside the rule:** each arm's median, p90 and timed count
  over all its timed plays, and whether that reaches 30. Whether a one-hop
  median counts toward #9658's goal is the first builder's ruling.

Đo từ khung có tiếng cuối của câu hỏi đến âm thanh đầu tiên của câu trả lời (bỏ qua tiếng chờ; các lượt có tiếng chờ vẫn được tính). Khối thứ năm (một bước, kết thúc trước 12:15) chỉ được tính vào trung vị và số lượt đo của nhánh một bước, không vào các cặp. Một cặp được tính khi cả hai lượt đều đo được, cùng một phiên bản máy chủ, và tuyến của từng nhánh đúng như đã định. Một bước tốt hơn nếu có ít nhất 20 cặp, trung vị phần tiết kiệm (thường − một bước) ≥ 100 ms, phân vị 90 của phần chậm hơn (một bước − thường) ≤ +200 ms, và số câu được trả lời không ít hơn quá một. Dưới 20 cặp: chưa kết luận.

## Reconstruct the 2 December bank

The builder’s 2 December execution log recorded the SHA-256 of the original
80-play `direct-abba.json`. Rendering A0 through A19 again with the original
synthetic voices and conversion produced byte-identical JSON, including all 20
raw PCM digests and frame counts. Its SHA-256 is
`a45483430bf145971137a74f0d9c723a4d0255a8e26a81e2758c79efec145607`.
The same local clip appears in both orders, in four off/on/on/off blocks.
The original `pair` is the two-block repetition number (1 or 2).
The execution order from `scene_order.py` identifies each matched question
separately (1 through 40) and each attempt separately (1 through 80).
[Original receipt](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7346812056)

On the holder Mac, obtain `fixtures.py` and `scenes.json` from the
[original fixture source](https://github.com/autonomous-ai/lampOS/tree/f9309027fbb4ff8506897be3b4203f68058f91d6/lampOS/docs/verification/called-question-endpoint).
The renderer calls macOS `say -o` and FFmpeg and makes no audible playback.
The two files and original ledger are hash-checked before rendering. Every
rendered sample count and PCM digest must match before writing the new bank.
Run from the directory containing these verification tools.

```sh
python3.12 -I restore_scene_a.py ORIGINAL_FIXTURE_DIRECTORY NEW_BANK
python3.12 -I scene_order.py NEW_BANK scene-a-inventory.tsv ef760e525ce7d6cfb2f75db257904767d44acfb553aa3678a5b95f130ff3fded > order.json
echo '973619a7936ea017c419a90e48690306c556132dee3b792af76bad2dd2a0cf4a  order.json' | shasum -a 256 -c -
```

An existing bank can use the second command directly. The inventory gives
the scene index, relative WAV filename and raw PCM SHA-256. The command
checks mono 16 kHz signed 16-bit samples, frame lengths, uniqueness and
the inventory digest. If the voice on the holder renders differently, record
the differing scene index and hold its input. Publish the order digest before
playing and bind the actual played file hashes to its rows.

Trên máy giữ bản ghi, tạo lại đúng 20 câu tổng hợp A0–A19 mà không phát loa.
Danh sách gốc được xác nhận bằng mã SHA-256 từ ngày 2 tháng 12. Công cụ kiểm
tra số mẫu và mã băm PCM của từng câu trước khi ghi các tệp WAV. Bốn lượt
tắt, bật, bật, tắt tạo 40 cặp đối chiếu. Chỉ gửi số thứ tự và mã băm.

## Prove the running setting

The requested experiment compares ordinary routing against one hop on the same
reviewed voice executable, in a separate holder-booked slot. The staged switch
is `LAMP_VOICE_ONE_HOP`. The ordinary arm unsets it and the candidate sets
it to `on`. Simple-call is on and pause-chat is unset in both arms.
Keep listening endpoint, speech voice/model, volume, playback level,
microphone position, and relay settings the same. Backend3 verified speech on
`staging-d067ab6` on 9 December. Staging can change before or during the
run. Record the actual serving release and speech configuration for each
arm from the holder and backend receipts. Compare matched questions served
by the same release and configuration. Retain cross-release and unknown
pairs in assigned-arm coverage and show their counts. A changed or unknown
serving release or speech configuration leaves the planned single-release
comparison inconclusive. Report any verified within-release subset separately.
If the regular route
has only a time-window deployment record, use it only when it identifies
one serving release throughout the request.

**Near routes (10 Dec).** Since 08:51 on 10 Dec the relay names near chat,
near speech and near listening for lamp-dbda (#9658 c7572343122). The
ordinary arm's clients follow them; the one-hop socket opens under the
configured listening base (`Net::one_hop_parts`), the normal relay. The arms
then differ in relay as well as in route (c7573445410). **The first
builder chose (10 Dec, 10:16): Backend answers normal routes for lamp-dbda
Fri 10:00–12:15**, so both arms use the normal relay and the rule above
applies as written. The voice reads its routes at start and every
`ttl_seconds`: the voice must start after 10:00 (the holder's install does
it), so every block begins on the normal answer. A block whose voice invocation read a near route
at any time (`routes: chat near` or `, speech near` in that invocation's
journal, one read-only count after the slot) gives no pairs, and the count
is reported.

The running setting's receipt names the relay each arm used. [Backend release reporting](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7539851321)

Use `arm_settings.py` from the sibling `friday-acoustic-pairs-9658` directory
with `--one-hop`. The observer reads the active voice digest, boot,
invocation and lamp clock and hashes the other environment settings and
command line without publishing their contents. It observes the running
parent process. The exact runtime source separately establishes that the
one-hop option reaches the second-route worker.

1. On the holder, take `python3 -I arm_settings.py --one-hop observe` immediately
   before and after each of the four blocks, and of block 5. Check the Mac-clock
   playback ledger against the lamp-minus-Mac offset for the same capture.
   Each complete played attempt must fit inside its before/after bracket.
2. From this directory, run the four-block check on the holder. `block_settings.py`
   checks blocks 1–4. Block 5's two snapshots must show the same voice SHA-256,
   boot and common configuration digest as block 3's, the arm on, and an invocation
   of its own. The holder checks that; if it fails, block 5 is left out of
   `onehop_rule.py`'s manifest (which reads no settings), and the post says so. Supply
   the same voice SHA-256 and each pair of snapshots in playback order.
   The output contains the common configuration digest and four lamp-wall
   brackets in nanoseconds. Keep every missed, interrupted or unverified
   attempt in its assigned arm.

   ```sh
   python3 -I block_settings.py VOICE_SHA BEFORE_1 AFTER_1 BEFORE_2 AFTER_2 BEFORE_3 AFTER_3 BEFORE_4 AFTER_4
   ```

3. Join each route projection to its native boot, invocation, worker, request
   and play window. Check the relay's request/round/piece counts where present.
   Record unanswered, ordinary, mixed and unverified paths separately.
   Multiple plausible joins leave the route unresolved. Keep direct questions
   separate from tool rounds. Grade correctness independently from the timings.

Ghi trạng thái trước và sau từng khối bằng tùy chọn `--one-hop`. Hai nhánh
dùng cùng bản chạy, giọng và máy chủ. Đối chiếu cả mã yêu cầu và cửa sổ phát
để biết lượt nào thực sự dùng one-hop. Các lượt thiếu hoặc bị ngắt vẫn tính
vào tổng số lượt đã định.
Ghi phiên bản máy chủ thực sự phục vụ từng lượt ở cả hai nhánh. Chỉ so
sánh các cặp cùng phiên bản và cấu hình. Nếu phiên bản hoặc cấu hình đổi
hay chưa xác minh được, phép so sánh chính chưa đủ căn cứ. Chạy
`block_settings.py` với tám bản ghi theo thứ tự thời gian để kiểm tra
cùng lần khởi động và cùng cấu hình trong suốt phép đo.

## Observe the ordinary speech path

Run `python3 -I ordinary_speech.py BOOT INVOCATION` on the same native
voice journal JSON as `route_marks.py`. The two arguments are the native
journal's 32-digit hexadecimal IDs. Each output row identifies a worker
and request. For the configured ElevenLabs route it checks every ordinary
piece's ordinal and reconciles its byte-event timing, character count and
connection use against the worker's terminal tally. Pieces can become ready
in a different order from their text. The output reports the byte event for
ordinary piece **1**, whether it used HTTP or a separate speech socket,
and the elapsed times from heard words to its send and from send to byte.
The journal timestamp is when the worker logged its first body read. It
does not establish that the speaker played a full sample or that a person
heard an answer. [Native producer](https://github.com/autonomous-ai/lampOS/blob/d1cccd38244a33ee98c9e239ba974d77db35c1cb/lampOS/crates/voice/src/second_provider/net/tts.rs#L1330-L1404)

Read this alongside the running switch, play attribution, one-hop projection
and serving-release evidence. It can corroborate ordinary speech on a
switch-off request. By itself, an ordinary first piece cannot distinguish
an all-ordinary answer from a mixed one-hop reply, determine which chat
route was used, or supply a missing answer. If the terminal tally is absent
or inconsistent, the row retains its unresolved status. An empty table
establishes no positive route. Run the synthetic controls with
`python3 -I test_ordinary_speech.py`.

Dùng `ordinary_speech.py` với nhật ký gốc để xác định yêu cầu và đường
truyền của phần phát âm thông thường đầu tiên. Thời điểm đọc dữ liệu đầu
tiên ở tiến trình khác với thời điểm nghe thấy câu trả lời. Giữ riêng các
lượt thiếu bằng chứng, lẫn hai tuyến hoặc thiếu bản ghi đối chiếu.
