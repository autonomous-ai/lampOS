# Ghi lịch sử privacy

Lệnh tùy chọn `lamp-bus record-privacy DIR --seconds S [--max-mb N]` chỉ đăng ký `voice/privacy`, tên `privacy_record`, kiểu `lamp_msgs/MicrophonePrivacy`. Không đổi `record`, `recv`, `recv_with_deadline` thông thường hay chính sách hết hạn của consumer thật. Bản ghi lịch sử không cấp hoặc gia hạn quyền dùng microphone.

`S` là số nguyên bắt buộc1..21600; `N` là số nguyên1..2048 MiB, mặc định64. `DIR` chưa được tồn tại, thư mục cha phải có. Quyền thư mục0700, file0600; không append, không thu audio/journal. Exit0 chỉ có nghĩa receipt cuối hoàn chỉnh cục bộ, không phải xác nhận một arm đủ điều kiện.

Dùng đúng binary đã được đọc của bản phát hành có thay đổi recorder này, ghim manifest/commit/SHA executable. Bản phát hành recorder có thể khác bản product trên lamp. Không dùng lại recorder không rõ nguồn, không trì hoãn goal để đợi diagnostic tùy chọn. Staging và chạy thiết bị cần quyền riêng.

## File và handshake

- `records.jsonl`: mỗi frame lịch sử hợp lệ một dòng; giữ frame đúng kiểu dù đã hết hạn. Payload sai chỉ tăng counter, không được lưu.
- `readiness.json`: chỉ xuất bản nguyên tử sau dòng hợp lệ sạch đầu tiên đã ghi; `ready_at` lấy sau khi ghi dòng đó. Cùng schema receipt, `final=false`, `complete=false`, `stop_reason=running`; hash là prefix ở thời điểm đó.
- `checkpoint.json`: thay thế nguyên tử không quá một lần/giây sau ghi; chỉ giữ checkpoint mới nhất, bộ nhớ có giới hạn. Readiness/checkpoint chỉ write+rename, không fsync trên đường receive; là bản tạm, không khẳng định bền vững. Chỉ final mới cần sync records/file/directory.
- `STOP`: operator tạo file thường rỗng sau play+tail+census. Mở no-follow/nonblocking, không đọc nội dung. Lấy `stop_requested_at` một lần rồi đợi tối đa2s một dòng sạch cùng epoch có thời điểm publish lớn hơn hẳn stop (bằng nhau không phải chứng cứ sau stop). Duration là giới hạn ngoài. Không có chứng cứ sau stop thì `stop_timeout`, chưa hoàn chỉnh; từ chối symlink/file không thường/không rỗng/lỗi mở.
- `receipt.json`: chỉ bản cuối. Sync/đóng records, đóng subscriber, đọc giới hạn để kiểm lại hash records và executable rồi xuất bản nguyên tử. TERM/crash, thiếu final, lỗi sync/rehash hay dữ liệu dở dang đều unknown. Giới hạn dung lượng records không gồm các receipt nhỏ có giới hạn.

Protocol operator riêng phải thấy readiness trước play thực, STOP sau tail và census, ghim các hành động với arm và hash. Qualifier kiểm sequence liên tục từ chứng cứ trước ready đến chứng cứ sau STOP. Offset SSH/wall gần đúng không phải mốc monotonic chính xác. Kết thúc duration sạch không cung cấp handshake STOP. Không suy quyền qua sequence thiếu.

## Schema

Row `lamp-privacy-history-row/1` có đúng khóa:

```
schema, header, payload_b64, received, origin, clock_status,
expired, gap, publisher_restarted
```

Header được parse. Payload tối đa4096 byte, chỉ cho MicrophonePrivacy v1: stamp, session_id, controller_boot, microphone_generation, observed_us, expires_at_us, permitted, physical_muted, no_slide tùy chọn. Từ chối khóa lạ/trùng, text tùy ý, UUID clock/hex sai, thiếu physical_muted (null được phép), header topic/type/source/kind/encoding hay lease khác50ms, cấu trúc lease sai, hoặc boot/seq/at_us không khớp header. Qualifier vẫn phải kiểm độc lập privacy/controller.

`received={monotonic_us,unix_ms,clock_id}` lấy khi subscriber kiểm frame, không phải timestamp kernel hay publish. `origin=datagram|latest`; latest là snapshot, không khôi phục lịch sử. `clock_status=same_boot|other_boot|unclocked|reader_unknown` mô tả header. Header không có clock là bình thường: chỉ chấp nhận nếu payload.stamp.clock_id khớp clock reader đã biết. Payload/header khác boot, thiếu reader clock, publish lùi thời gian, hoặc publish vượt receipt monotonic dù chỉ1 microsecond làm capture chưa hoàn chỉnh. Không đổi nhãn unclocked thành monotonic.

`expired` giữ kết quả hết hạn gốc cùng grace50ms: header unclocked dùng wall, clocked dùng quy tắc bus. Không thay đổi lease gốc. `gap` và `publisher_restarted` giữ accounting sequence. Qualifier kiểm lease tại thời điểm event riêng.

Readiness/checkpoint/final dùng `lamp-privacy-history-receipt/1`, đúng khóa:

```
schema, final, complete, stop_reason, records_sha256, bytes, rows,
counters, start, end, subscriber, first, last, executable_sha256,
process_id, ready_at, stop_requested_at
```

Start/end cùng dạng received. Ready/stop là null cho tới khi có, sau đó bất biến. Subscriber là basename socket thật `privacy_record.<pid>.<counter>.sock`; process_id là PID thật. Hash executable đang chạy trước/sau capture, giới hạn128MiB; thay đổi là lỗi. Consumer ghép hash này với artifact release đã xác minh độc lập. First/last là null hoặc `{source,boot,seq,at_us}`; không chứng minh prefix/tail chưa thấy. SHA256 chữ thường tính trên byte chính xác gồm newline.

Counter đúng khóa:

```
raw_datagrams, admitted_datagrams, received, expired, wrong_type,
malformed, repeated, gaps, latest, invalid_payload, unknown_clock,
restarts, write_errors, cap_reached
```

Tất cả là số nguyên không dấu từ cùng subscriber/output. Raw đếm socket read thành công, kể cả frame giữ lại lúc deadline. Admitted là datagram đúng kiểu chưa hết hạn; received gồm frame lịch sử đúng kiểu, kể cả expired/latest. Expired gồm cả hai origin nhưng không gồm wrong_type. Latest đếm frame đúng kiểu từ file. Datagram trùng/đảo thứ tự là repeated; file latest lỗi/sai cũng tăng malformed trong chế độ này. Không có queue writer ứng dụng; vẫn có thể mất ở socket.

Capture complete yêu cầu `rows==received==raw_datagrams+latest`, `expired<=received`, `admitted_datagrams<=raw_datagrams`, tất cả wrong_type/malformed/repeated/gaps/invalid_payload/unknown_clock/restarts/write_errors/cap_reached bằng0. Expired được phép vì đã giữ frame lịch sử. Còn phải có final, ít nhất một row, kết thúc duration/STOP sạch, hash/file khớp và executable không đổi. Complete không xác nhận arm, attestation nguồn, controller, quyền hay causal join.

Stop reason cố định: running, duration, stop, stop_timeout, invalid_stop, stop_io, receive_error, invalid_payload, cap, write_error, integrity, rehash_mismatch, executable_changed. Lỗi I/O nghiêm trọng có thể không ghi được final: thiếu là incomplete.

Receive chờ tối đa100ms mỗi vòng với deadline tuyệt đối; chỉ sync bền vững sau khi đóng khoảng capture; readiness/checkpoint không fsync trên đường receive. Mỗi receipt metadata có giới hạn được serialize trong bộ nhớ cùng newline, rồi ghi bằng một thao tác file `write_all`, không ghi từng mảnh JSON xuống đĩa. Partial write vẫn có thể cần nhiều syscall. Quyền khi tạo file, rename nguyên tử và sync file/directory cuối không đổi. Mục tiêu thấy STOP là100ms cộng scheduling/I/O, thêm tối đa2s đợi witness; gate readiness operator tối đa5s. Filesystem/hash không bị ngắt cứng nên không hứa realtime. Không đổi cadence, buffer, lease hay product consumer.

Tests có expired-middle/live không đổi, mất thật, sai kiểu/clock, latest/restart/malformed, cap/write, từ chối text, directory/args, ready/STOP/hash, thiếu post witness, no-follow, interruption và process synthetic nonblocking10s100Hz trên máy cục bộ và test host75 phút ignored rõ ràng. Sender không chờ recorder có chỗ: đếm send lỗi nhưng sequence/lịch vẫn tiến; lỗi không được pass. Đây không phải stress cả arm hay rehearsal thiết bị; các gate đó vẫn riêng.

[Contract tiếng Anh](../bus-privacy-recording.md).

Hai gate thời gian10s chạy bình thường ở release và được ignored rõ ràng ở debug; mọi test ngữ nghĩa vẫn bật. Các lần chạy debug với binary cố định đã từ chối an toàn bằng `stop_timeout`, giữ receipt làm bằng chứng; không xác nhận hiệu năng debug. Release kiểm riêng stress lịch100Hz có catch-up và cadence thực không catch-up, báo tốc độ thực/lateness/burst, giữ giới hạn readiness5s và final4s. Mỗi test dùng bản executable riêng mode0500 để build đồng thời không thay binary đang chạy; kiểm rows/hash theo luồng, không giữ cả bản ghi dài trong RAM. Gate host release không xác nhận thiết bị.

Chứng cứ STOP chính xác cần `STOP < publication <= received` trong cùng kernel clock đã biết. Publish bằng receipt hợp lệ; bằng STOP không phải chứng cứ sau stop. Bất kỳ publish ở tương lai nào đều tăng unknown_clock, không thể tạo readiness và làm final complete=false, cho cả header unclocked và clocked. Grace hết hạn 50ms của bus vẫn quyết định cờ expired và hành vi live cũ; không phải khoảng bất định timestamp cho mốc này.

### Khi dữ liệu công tắc riêng tư đến muộn (#9142)

Nếu quyền đã hết hạn và không thể tiếp tục chờ, tiến trình đọc công tắc
báo `privacy_late`. Giọng nói đóng micrô và khởi động lại tiến trình đọc.
Khi cho phép chờ gián đoạn, dữ liệu cũ trên thiết bị không có nút trượt
cũng không cấp quyền thu âm. Chỉ mở lại khi có dữ liệu mới, ổn định và
cho phép thu âm. Các kiểm tra nguồn phát, đồng hồ, phiên và thứ tự vẫn
giữ nguyên. Không cần cấu hình riêng cho việc báo trễ.
