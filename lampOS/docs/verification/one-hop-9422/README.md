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

## Thursday's Mac 2 bank

The 10 December crossover uses local **bank v2**. The original 20 PCM
identities survive on the builder Mac. Mac 2 could not reproduce A0 on
its current renderer, and the two machines have no approved transfer path.
The original manifest below remains the 2 December record.
[Holder decision](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7540174387)

On Mac 2 use the original `fixtures.py` and `scenes.json` from
`f9309027fbb4ff8506897be3b4203f68058f91d6`. Render A0 through A19
using their original text, voice and order. Record the source SHA-256
values, local renderer versions, and the local PCM lengths and SHA-256
values before the read. The existing `scene_order.py` accepts the new
inventory. Its columns are `scene_index` (1 for A0 through 20 for A19),
`wav` and `pcm_sha256`. Pass the new inventory's SHA-256.

```sh
python3.12 -I scene_order.py LOCAL_V2_BANK V2_INVENTORY_TSV V2_INVENTORY_SHA256 > v2-order.json
shasum -a 256 V2_INVENTORY_TSV v2-order.json
python3.12 -I verify_frozen_order.py V2_INVENTORY_TSV V2_INVENTORY_SHA256 v2-order.json V2_ORDER_SHA256
```

Post the v2 inventory and order digests on #9422 before playback. Each
of the four blocks uses the same local 20 files. Each of the 40 pairs
must match on scene, raw PCM hash and frame count, in the original
off/on/on/off order. Keep the v2 result separate from the 2 December
timings. The new hashes are expected to differ from the historical ones.
The last command needs only the inventory and order. It checks every
scheduled arm, scene and matched pair against the original frozen
crossover, along with consistent frame counts and PCM hashes within v2.
The preceding command on the holder checks the actual WAV bytes.

Thử nghiệm ngày 10 tháng 12 dùng bộ v2 tạo tại Mac 2. Ghi mã băm, số mẫu
và thứ tự trước khi đọc bộ thử. Hai nhánh phát cùng tệp cho từng cặp.
Kết quả v2 chỉ dùng cho phép so sánh này.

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
one serving release throughout the request. [Backend release reporting](https://github.com/autonomous-ai/lampOS/issues/9422#issuecomment-7539851321)

Use `arm_settings.py` from the sibling `friday-acoustic-pairs-9658` directory
with `--one-hop`. The observer reads the active voice digest, boot,
invocation and lamp clock and hashes the other environment settings and
command line without publishing their contents. It observes the running
parent process. The exact runtime source separately establishes that the
one-hop option reaches the second-route worker.

1. On the holder, take `python3 -I arm_settings.py --one-hop observe` immediately
   before and after each of the four blocks. Check the Mac-clock
   playback ledger against the lamp-minus-Mac offset for the same capture.
   Each complete played attempt must fit inside its before/after bracket.
2. From this directory, run the four-block check on the holder. Supply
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
