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

## Reconstruct the crossover on the recording holder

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
