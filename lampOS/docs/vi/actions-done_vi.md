# Biên nhận lời gọi trực tiếp: actions/done

[#9145](https://github.com/autonomous-ai/lampOS/issues/9145) bổ sung quan sát
tùy chọn tại sáu socket lệnh. Cách thực thi, kiểm tra quyền và trả lời không
đổi. `done` nghĩa là máy chủ đã nhận/trả lời thành công theo giao thức hiện có;
không chứng minh động cơ đã chuyển động, lời nói đã nghe được, công việc ủy
quyền đã hoàn tất hay kết quả đúng. [English](../actions-done.md).

First builder phụ trách cầu nối dashboard và mũi tên Executive → Actions
[ngoài thay đổi này](https://github.com/autonomous-ai/lampOS/issues/9145#issuecomment-7282279040).

## Socket và công tắc

Chỉ `LAMP_ACTIONS_DONE=on` bật báo cáo. Không đặt, `off`, `ON` hoặc giá trị
khác đều tắt. Không sửa unit sản phẩm. Mỗi socket tạo một bộ báo cáo bên ngoài
vòng xử lý lệnh, dùng chung cho các luồng phục vụ hiện có. Khi tắt, không tạo
publisher, luồng hay hàng đợi và không tra cứu thêm danh tính tiến trình.

| Máy chủ | Socket | Mốc kết thúc đo |
|---|---|---|
| `actions` | `lampos-actions/call.sock` | Lần ghi phản hồi cuối cùng |
| `body_mood` | `lampos-body/mood.sock` | Quyết định nhận datagram, gồm phân xử ưu tiên |
| `body_gaze` | `lampos-body/gaze.sock` | Quyết định nhận datagram, gồm kiểm tra bên gọi |
| `tasks` | `lampos-tasks/request.sock` | Lần ghi phản hồi cuối, không phải khi tác vụ ủy quyền hoàn tất |
| `say` | `lampos-say/say.sock` | Phản hồi kết thúc; thông báo `begun` không tạo thêm biên nhận |
| `control` | `lampos-control/control.sock` | Lần gửi phản hồi WebSocket cuối, kể cả phản hồi bất đồng bộ |

Datagram Body không có trả lời trực tiếp. Yêu cầu đã nhận vẫn có thể bị thay
thế hoặc chặn sau đó bởi cơ chế an toàn chuyển động. Phạm vi Control ban đầu
chỉ gồm socket cho lượt chạy đã xác thực; các cửa network, agent, app, admin
không thuộc sáu socket này. Các route Tasks khác (Voice tin cậy, app/update)
và máy chủ khác để bước sau. Lời gọi nội bộ
không đi qua socket không được tính thành lời gọi socket.

## Hợp đồng công khai

[`ActionDone`](../../crates/msgs/src/action_done.rs) khai báo `actions/done`,
kiểu `lamp_msgs/ActionDone`, phiên bản 1, JSON, `Kind::Event`, tối đa 512 byte
payload. Không giữ giá trị mới nhất, không cam kết tần suất.
`action_done_topics()` và `declaration_of()` tìm được chủ đề; danh mục chủ đề
ban đầu không đổi.

| Trường | Ý nghĩa |
|---|---|
| `server` | Một trong sáu mã máy chủ ở trên; cũng là source trong header bus |
| `caller` | Mã thành phần/loại cố định, không phải tên người hay tên skill |
| `operation` | Mã thuộc danh mục v1 của máy chủ; đầu vào không nhận diện thành `unknown` |
| `outcome` | `done`, `refused`, `failed` |
| `reason` | Không có khi `done`; nếu không thì một mã cố định bên dưới |
| `elapsed_us` | Microsecond đồng hồ đơn điệu từ lúc nhận đến mốc trên |
| `request_id` | Số dương do máy chủ cấp, có phạm vi theo source và boot của header |

Các mã caller: `voice`, `skills`, `control`, `tasks`, `expression`, `eyes`,
`cloud`, `actions`, `addons`, `policy`, `setup`, `body`, `root_helper`, `skill`,
`computer`, `unknown`. Các reason: `bad_request`, `unknown_operation`,
`not_allowed`, `unavailable`, `busy`, `expired`, `interrupted`, `conflict`,
`limit`, `io`, `internal`, `uncertain`. Ánh xạ lỗi cố ý khái quát; không đưa
thông báo lỗi lên topic. Ghi phản hồi thất bại không chứng minh lệnh chưa đổi
trạng thái.

Chỉ dùng `not_allowed` khi có mã cố định xác nhận từ chối quyền hoặc chính
sách. Lỗi `storage` của Tasks thành `failed/uncertain`, vì dữ liệu lưu có thể
đã đổi. Mã `refused` khái quát của Control, từ chối khái quát của Say (cũng
gồm mất kênh owner và lỗi I/O), cùng mã từ chối chưa phân loại dùng
`refused/uncertain`; không đọc nội dung lỗi riêng để đoán nguyên nhân.
Ghi phản hồi cuối thất bại luôn được ưu tiên và vẫn là `failed/io`.

```json
{"server":"actions","caller":"voice","operation":"volume_to","outcome":"done","elapsed_us":410,"request_id":1}
```

Không sao chép tham số, nội dung kết quả, prompt, lời nói, ảnh, danh tính người,
tên skill, nhãn máy tính, source do bên gọi tự khai hay ID chuỗi tùy ý.
ID mới không đổi giao thức riêng. Thứ tự hoàn thành có thể khác thứ tự cấp ID;
luôn giữ bộ `(source, boot, request_id)`, không coi là ID toàn hệ thống.

`lamp-voice-eval export` đếm các bản tin `actions/done` bị bỏ qua theo tên
topic cố định trong `left-out.json`. Không xuất trường payload nào và không
tạo replay biên nhận, kể cả khi bản ghi có trường bổ sung.

`ActionServer::operation` là danh mục hữu hạn dùng chung.
Với Tasks, danh mục có `remote_default` và `remote_default_clear`: các mã yêu
cầu đã nhận diện nhưng owner từ chối trên tuyến công khai `request.sock` bằng
`untrusted`, được ghi nhận là `refused/not_allowed` sau lần thử ghi phản hồi
cuối. Hai tên cố định này không thêm nội dung yêu cầu hay quyền; các tuyến
Voice tin cậy, app và update vẫn không phát biên nhận. Lỗi ghi phản hồi cuối
vẫn được ưu tiên thành `failed/io`. Bộ kiểm tra nghiệm thu cũ có thể từ chối
an toàn các tên mới nhận diện này là không hợp lệ; khi nghiệm thu, dùng bộ
kiểm tra được biên dịch từ head đã duyệt, không nới lỏng kiểm tra.
`ActionDone::check` từ chối cặp máy chủ/thao tác không biết và cặp outcome/reason
sai. `from_message` còn kiểm tra type, topic, kind, encoding, kích thước và
source. Không đoán giá trị enum mới. Bộ đọc runtime bỏ qua trường bổ sung để
tương thích; bộ kiểm tra nghiệm thu bên dưới từ chối mọi trường bổ sung.

Caller chỉ là nhãn chẩn đoán, không cấp quyền. Chỉ ánh xạ bằng chứng kernel
sang tên unit đã biết. Socket stream lấy peer bằng syscall; luồng báo cáo tra
unit sau phản hồi. Peer đã thoát có thể thành `unknown`; đây không phải cơ
chế xác thực. Body chỉ dùng thông tin caller-caps đã lấy sẵn; khi tắt caller-caps,
caller là `unknown`, không thêm I/O file vào vòng servo. Control dùng `skill`
cho lượt chạy đã xác thực, không xuất tên skill.

## Hàng đợi, lỗi và thời gian

[`Reporter`](../../crates/ipc/src/actions_done.rs) có hàng đợi **64** biên nhận
và một luồng cho mỗi socket bật báo cáo. Hoàn thành chỉ thử `try_send`;
serialize, tìm subscriber, tra unit và I/O bus chạy ở luồng riêng. Hàng đợi đầy,
publisher mất hoặc chậm làm mất quan sát và tăng bộ đếm; không làm lệnh thất
bại hay chờ phản hồi. Không thêm luồng publish theo từng lệnh, hàng đợi retry
hay map riêng cho lệnh chờ. Ticket Control đi cùng outbox hiện có, vẫn không
có giới hạn; mức 64 chỉ áp dụng cho biên nhận đã hoàn tất chờ publish.
Hủy reporter không đợi join. Ticket không clone được, chỉ gửi một lần;
ticket chưa hoàn tất báo `failed/interrupted`, không đoán thành công.

Event là best effort, không phải nhật ký giao dịch bền vững. Kill/crash,
hàng đợi đầy, bus mất hoặc subscriber chậm đều có thể làm mất biên nhận.
Chẩn đoán mất chỉ chứa mã cố định và số. Stream rỗng không chứng minh không
có lệnh; thiếu dữ liệu không cho phép dựng kết quả.

Mục tiêu host cho thao tác đưa vào hàng đợi là **p99 dưới 100 µs**. Test thời
gian riêng gồm lần đầu, lặp lại và hàng đợi publisher đầy. Đây không phải độ
trễ toàn lệnh, âm học, động cơ hay số đo trên bo mạch đèn. First builder đo
CPU và đọc stream thực tế trước khi duyệt.

## Kiểm tra một giờ và CPU của người giữ đèn

First builder chạy trên lamp-dbda sau khi dựng đúng head đã được đọc và bật
công tắc cho năm tiến trình sở hữu. Builder này không cài, restart, SSH hay
thao tác thiết bị. README cục bộ ghi head, hash binary, build, switch và tải;
giữ file gốc cùng SHA-256 cục bộ, không đưa dữ liệu riêng lên GitHub.

Dựng auditor chỉ đọc trên máy Linux ARM64 từ đúng head:

```sh
cd lampOS
cargo build --locked --release -p lamp-msgs --example action_receipts
sha256sum target/release/examples/action_receipts
```

Người giữ đèn đưa binary đó vào kit ứng viên. Nó chỉ subscribe, không gửi lệnh,
không in payload, giá trị lạ hay nội dung lỗi parser. Khi ứng viên được phép
đã chạy, dùng thư mục bằng chứng riêng mới:

```sh
(
umask 077
evidence=$(mktemp -d /tmp/actions-done-9145.XXXXXX) || exit 2
command -v pidstat > /dev/null || { printf 'cpu_unmeasured=pidstat_missing\n' > "$evidence/status.txt"; exit 2; }
systemctl show -p Id -p MainPID lamp-actions lamp-body lamp-tasks lamp-voice lamp-control > "$evidence/pids-before.txt"
pids=$(sed -n 's/^MainPID=//p' "$evidence/pids-before.txt" | awk '$1 > 0' | paste -sd, -)
test "$(printf '%s\n' "$pids" | awk -F, '{print NF}')" = 5 || { printf 'coverage_incomplete=service_missing\n' > "$evidence/status.txt"; exit 2; }
lamp-bus info actions/done > "$evidence/topic-before.txt"
lamp-bus drops actions/done > "$evidence/drops-before.txt"
pidstat -u -t -p "$pids" 1 3600 > "$evidence/cpu.txt" &
cpu_job=$!
/path/to/reviewed/action_receipts --seconds 3600 > "$evidence/audit.json"
audit_status=$?
wait "$cpu_job"
cpu_status=$?
lamp-bus drops actions/done > "$evidence/drops-after.txt"
systemctl show -p Id -p MainPID lamp-actions lamp-body lamp-tasks lamp-voice lamp-control > "$evidence/pids-after.txt"
printf 'audit_exit=%s cpu_exit=%s\n' "$audit_status" "$cpu_status" > "$evidence/status.txt"
sha256sum "$evidence"/*.txt "$evidence/audit.json" > "$evidence/SHA256SUMS"
printf 'Evidence: %s\n' "$evidence"
)
```

Không dùng `set -e`: vẫn phải giữ trạng thái và kết quả cuối nếu audit thất bại.
`pidstat` thuộc sysstat; nếu thiếu, ghi CPU chưa đo và lấy công cụ đo được người
giữ đèn cho phép, không tự cài. So PID trước và sau; restart làm mất giá
trị so sánh CPU. Auditor chỉ giữ bộ đếm hữu hạn, không giữ lịch sử payload.
Nó cũng ghi số bản tin sai định dạng, sai kiểu, hết hạn hoặc lặp mà subscriber
đã bỏ. Exit 0 chỉ khi đã thấy đủ sáu socket, không có event sai, bản tin bị
bỏ hoặc gap sequence;
1 là chưa đạt các điều kiện đó, 2 là không chạy được. Không chứng minh mọi
lệnh đều có biên nhận hoặc hành động vật lý thành công.

Mỗi lần nhận dùng cùng hạn chót theo đồng hồ đơn điệu qua
`Subscriber::recv_with_deadline`. Bản tin bị từ chối liên tục không thể kéo
dài vòng đọc quá hạn chót. Datagram chưa kiểm tra vẫn nằm trong hàng đợi
hoặc được giữ cho lần nhận sau và chưa được đếm; bước hạch toán đã bắt đầu
thì hoàn tất. Hạn chót không ngắt system call hay độ trễ lập lịch, nên thời
gian thực tế được báo có thể dài hơn thời lượng yêu cầu. Bên gọi `recv` thông
thường giữ nguyên hành vi, kể cả đọc hết hàng đợi khi timeout bằng không.

Trong giờ đó, dùng hoạt động bình thường có đủ sáu socket và trường hợp thành
công/từ chối; không ép chuyển động mới chỉ để đủ số. Ghi rõ phần chưa có dữ
liệu. Đọc chẩn đoán cố định `actions/done:` trong khoảng đo và so bộ đếm drop;
nếu mất tăng, không tuyên bố đủ coverage dù các event đã thấy đều hợp lệ.
Nếu cần capture thô riêng thì chỉ giữ nội dung test tổng hợp.

Báo CPU theo `% một core`: cộng các luồng `actions-done` trong pidstat và ghi
riêng tổng của các tiến trình sở hữu. CPU worker gồm publish và tra unit,
không gồm chi phí enqueue trên server. Muốn biết tổng overhead, đo khoảng tắt
và bật cùng tải, cùng thời lượng, giữ cả hai rồi ghi chênh lệch. Không gọi
chênh lệch CPU dưới tải khác nhau là overhead báo cáo. EVAL ghi số lượng,
coverage, event sai/mất, CPU trung bình/đỉnh và restart. Test host không cung
cấp số đo trên đèn.


## Quan sát từ thành phần sở hữu và độ phủ v2

Phần v2 mặc định tắt được xếp trên v1 ở #9168. Biên nhận lệnh v1 giữ nguyên
cấu trúc và ý nghĩa. Một bản ghi có nhãn riêng trên `actions/done` mô tả
quan sát của thành phần sở hữu tác động; không tạo lời gọi socket giả cho
đầu vào vật lý, thay đổi giới hạn âm lượng tự động hay khôi phục lúc khởi động.
Khai báo topic vẫn là `lamp_msgs/ActionDone` v1 để publisher cũ/mới cùng tồn
tại. `ActionDoneV2` đọc cấu trúc `record`/`v2`; bộ đọc `ActionDone` cũ từ chối
an toàn cấu trúc mới, còn bộ đọc mới vẫn nhận biên nhận cũ. Giới hạn payload
**512 byte**, Event không giữ giá trị mới nhất vẫn như trước.

```json
{"record":"observation","server":"actions","v2":{"observation_seq":7,"observed_us":123456789,"origin":"automatic","effect_kind":"volume","effect_result":"no_change","volume_direction":"unchanged","speaker_mute":"unchanged","speech_context":"unknown","stop_phase":"unknown"}}
```

Định nghĩa ở [action_evidence.rs](../../crates/msgs/src/action_evidence.rs).
Chỉ có enum cố định, số có giới hạn và định danh publisher; không có giá trị
âm lượng thô, tham số lệnh, lời nói, tên người, ID client hay nội dung lỗi.
Bộ đọc có kiểu bỏ qua trường bổ sung và không ghi lại chúng; giải mã thành
công không chứng nhận gói thô từ peer bất kỳ. Nhãn source không xác thực peer.

| Bằng chứng | Hợp đồng |
|---|---|
| `observation_seq` | Số dương cấp trước hàng đợi có thể mất dữ liệu, theo `(source, boot)` của header quan sát; khác số request v1 và số lần phát bus |
| `observed_us` | Thời điểm thành phần sở hữu quan sát, cũng là `at_us` trong header; publisher quan sát và độ phủ đều đóng dấu định danh `clock` đơn điệu của host |
| `origin` | `physical`, `voice`, `app`, `skill`, `computer`, `automatic`, `unknown`; nhãn đường đi cố định, không nhận diện người |
| `effect_kind` | `volume`, `microphone_mute`, `microphone_unmute`, `privacy_close`, `privacy_open`, `tap`, `playback_tap`, `touch`, `button_stop`, `strip_slide`, `stop` |
| `effect_result` | `applied`, `no_change`, `unknown`; độc lập với outcome của biên nhận lệnh |
| `volume_direction` | `up`, `down`, `unchanged`, `unknown`, từ cặp đọc mixer thô mới, không suy từ yêu cầu hay phần trăm hiển thị |
| `speaker_mute` | `muted`, `unmuted`, `unchanged`, `unknown`, từ chuyển đổi giá trị thô 0/khác 0 |
| `speech_context` | `speaking`, `ended_within_30s`, `outside_window`, `unknown`; chỉ Voice được khẳng định ngữ cảnh phát đã biết |
| `stop_phase` | `recognized`, `cancellation_accepted`, `output_stopped`, `unknown`; nhận hủy không chứng minh đầu ra đã dừng hoặc không còn âm thanh |

### Thành phần sở hữu và chống đếm trùng

- Chỉ **Actions** phát `volume`, gồm không đổi và thay đổi tự động. Control
  chuyển tiếp `volume` vẫn có biên nhận lệnh v1 riêng nhưng không có bản ghi
  tác động mixer thứ hai. Chỉ đếm quan sát Actions một lần; không gộp các lệnh
  hợp lệ bằng ID riêng, nội dung giống nhau hay khoảng thời gian gần nhau.
- **Controls** báo nhận diện đầu vào vật lý đã chấp nhận: cử chỉ nút, Touch/Tap
  trên đầu, cử chỉ dải chạm và chuyển trạng thái thanh riêng tư, với từng phạm
  vi capability riêng. Heartbeat, phát lại trạng thái giữ lại, mẫu riêng tư đầu
  tiên hay mẫu phục hồi không phải chuyển động mới. `button_stop` là nhận diện,
  không phải Voice đã hủy hoặc microphone được phép hoạt động.
- **Voice** sở hữu `stop` và bản ghi ngữ cảnh riêng `playback_tap`, cùng quan
  sát mute microphone nếu đường đó được hỗ trợ. `tap` vật lý và `playback_tap`
  của Voice là hai giai đoạn khác nhau, không cộng thành hai lần chạm. Touch
  rồi Tap của cùng tiếp xúc không được tạo hai lần nhận hủy. Phần này chỉ
  phát quan sát dừng vật lý và chạm đầu. Chưa bao phủ dừng bằng lời nói,
  socket Control, đường mute microphone hay thời gian chờ khi mute. Enum
  của schema rộng hơn các đường phát đã triển khai.

Voice chỉ ghi `speaking` khi speaker xác nhận nhận PCM hợp lệ, không phải
thời điểm âm thanh thực sự bắt đầu. `ended_within_30s` bao gồm đúng
30.000.000 microsecond sau mốc quan sát một đoạn lời nói đã phát hết.
Kết thúc toàn bộ phản hồi không dời mốc đoạn đó; nhận một đoạn PCM mới thì
trở lại speaking. Khởi động, thiếu/sai biên nhận, lỗi clock và playback bị
vô hiệu hóa giữ unknown. Cắt để nói lời cuối (kể cả câu ngủ khi giữ nút) và
cắt do điều kiện khuôn mặt bắt buộc (mặt gắn với lượt nói vắng mặt hoặc
luồng bị chặn)
vô hiệu hóa ngữ cảnh ngay, trước bước hủy hoặc phát quyền có thể lỗi: chạm
và nhận hủy dừng sau mốc cắt đều là `unknown` dù chưa có biên nhận bỏ âm,
reset hay cue. Đường cắt lời cuối còn xử lý đoạn đã phát hết được giữ lại
khi không còn phản hồi. Nhận diện ghi trước mốc cắt giữ ngữ cảnh trước đó;
hủy vật lý thông thường khi chưa có mốc cắt cũng vậy. Vô hiệu hóa có hiệu
lực suốt chu kỳ được giám sát: biên nhận đến sau
hay thời gian trôi qua không khôi phục ngữ cảnh đã biết. Chu kỳ được giám
sát mới bắt đầu ở unknown và cần bằng chứng PCM mới đã kiểm tra.
Hủy vật lý báo `cancellation_accepted`, không chứng
minh âm thanh đã ngừng. Voice khai báo capability `playback_stop` và
`speech_context` nhưng luôn giữ `source_known=false`: kể cả đóng chuỗi sạch
cũng không đủ xác nhận khoảng Voice hoàn chỉnh. Chỉ dùng các quan sát này
cho số đếm có bằng chứng; thiếu sự kiện không chứng minh không có dừng/chạm.

Bằng chứng mixer vẫn được giữ khi bước gửi phản hồi sau đó lỗi: lệnh lỗi
không chứng minh chưa có thay đổi. Setter tuyệt đối và khôi phục khởi động
cần giá trị nền mới nếu chưa có lần đọc sẵn. Chỉ khi bật báo cáo, probe nền
`amixer` chẩn đoán có **timeout 20 ms**; khởi tạo tiến trình, lịch chạy và thu
hồi tiến trình có thể cộng thêm thời gian. Probe lỗi cho bằng chứng unknown,
không làm lệnh gốc lỗi hoặc thử lại. Thay đổi tương đối dùng lại lần đọc sẵn.
Giới hạn có thể khiến yêu cầu tăng thực tế làm âm lượng thô giảm; báo đúng
kết quả đọc. Cache cũ hay giá trị đã lọc theo quyền không thay thế cặp trước/sau.
Tắt công tắc thì không có probe bổ sung. Probe khởi động tùy chọn cộng tối đa
20 ms chờ theo cấu hình vào giới hạn khôi phục cũ năm giây (tổng 5,02 giây),
chưa tính khởi tạo tiến trình, lịch chạy và thu hồi. Chi phí trên bo mạch
chưa đo.

### Đóng độ phủ mà không tạo mẫu số giả

`actions/coverage` là `lamp_msgs/ActionCoverage` v1 tùy chọn, JSON Event,
không giữ giá trị, tối đa **768 byte**. `version=2` trong payload chỉ hợp đồng
quan sát này. Mỗi reporter sở hữu có hàng đợi **64 mục** và một worker phát
quan sát/độ phủ; không thêm I/O bus/filesystem vào bên gọi. Worker thử phát
checkpoint khoảng mỗi giây và sau khi đọc hết hàng đợi lúc reporter kết thúc
đúng thứ tự; bên gọi không đợi worker.

Checkpoint gồm `server`, `capabilities`, `producer_boot` của publisher quan
sát (khác boot header độ phủ), `start_us`, `end_us`, `terminal_sequence`, các
bộ đếm cộng dồn `published`, `queue_dropped`, `publish_failed`, `rejected`,
`coverage_failed`, cùng `source_known` và `unknown_intervals`. Mã capability:
`volume`, `button_gestures`, `head_gestures`, `strip_gestures`, `privacy_slide`,
`playback_stop`, `speech_context`, `microphone_mute`; chỉ đúng owner được khai báo.

Một tiền tố đã đóng phải thỏa:

```
terminal_sequence = published + queue_dropped + publish_failed + rejected
```

Ticket chưa hoàn tất và mục chưa đọc khỏi hàng đợi ngăn đẳng thức này, nên
không tạo watermark đóng sai. Ticket bị bỏ tính là rejected. Checkpoint khi
im lặng về sau đóng cả phần đuôi sau sự kiện cuối đã nhận. Lỗi phát, mất hàng
đợi, quan sát bị từ chối và mất quan sát nguồn là các bộ đếm riêng. Nguồn bắt
đầu ở unknown; mất nguồn đã biết tăng `unknown_intervals`, kể cả khi phục hồi
trước lúc phát. Trạng thái nguồn và thế hệ mất nguồn tăng đơn điệu nằm chung
trong một từ nguyên tử; bước đóng đọc cùng từ đó trước và sau `end_us`, rồi
từ chối nếu có thay đổi. Vì vậy, mất nguồn bị tạm dừng qua mốc kết thúc, hoặc
mất rồi phục hồi trước lần kiểm tra lại, không thể phát tiền tố đã biết và
không mất dữ liệu của trạng thái cũ. Cập nhật nguồn thử compare/exchange tối
đa **8 lần**, không khóa, không I/O và không đợi worker. Tranh chấp vượt giới
hạn đó hoặc chạm thế hệ mất nguồn dành riêng **2^63 - 1** sẽ vô hiệu hóa đóng
độ phủ vĩnh viễn cho reporter đó; phục hồi, kể cả cập nhật đang chờ hoàn tất,
không thể xóa trạng thái này. Hết miền bộ đếm khác cũng ngăn đóng tiếp, không
quay vòng định danh. Báo cáo quan sát tiếp tục với các giới hạn hiện có.

Collector cần capability tương thích, clock/epoch liên tục, lịch sử nhận và
chống trùng của chính nó, cùng checkpoint đóng hết đuôi khoảng. Nó so chênh
lệch bộ đếm cộng dồn giữa các mốc. Đăng ký muộn, mất/từ chối dữ liệu truyền,
thiếu mốc đóng, khởi động lại, capability không hỗ trợ, mất nguồn hoặc clock
sai giữ khoảng bị ảnh hưởng ở unknown. Topic khỏe không đủ chứng minh. ID
chỉ ở cục bộ, không xuất ra. Độ phủ chỉ xét đường của owner được nêu, không
bao gồm thay đổi actuator ngoài luồng hay đầu vào không nhận diện.

Phần này cung cấp **độ phủ, chưa cung cấp mẫu số exposure đủ điều kiện**.
Uptime, độ trễ lệnh và `end_us - start_us` đều không phải exposure. Consumer
phải giữ `durationSeconds: null` và các hàng tỷ lệ ở unknown đến khi owner
riêng cung cấp khoảng/số cơ hội hợp lệ. Thiếu v2 là unknown, không phải false
hay 0. Không tạo reward hoặc huấn luyện.

Mục tiêu host cho ghi sổ giới hạn và đưa vào hàng đợi vẫn là p99 dưới **100
microsecond**. Probe mixer tùy chọn là biên độ trễ riêng; kiểm tra host không
chứng minh âm học, chuyển động, CPU bo mạch hay độ trễ đầu-cuối. Công cụ v1
`action_receipts` bên dưới cố ý từ chối bản ghi v2, nên không nghiệm thu được
phần này. Consumer #9184 của Tests phụ trách tích hợp chỉ có số đếm và xác minh
các khoảng.

`lamp-voice-eval export` đếm cả `actions/done` và `actions/coverage` là topic
bị bỏ; không xuất payload, ID quan sát, định danh độ phủ, trường bổ sung hay
tệp replay. Ghi bus thô là tùy chọn cục bộ riêng và giữ nguyên gói thô.
