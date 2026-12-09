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
