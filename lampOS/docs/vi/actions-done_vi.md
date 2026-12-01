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
