# Think slow: giao việc cho agent từ bộ công cụ phát triển

Kiểm chứng cục bộ ngày 3 tháng 12 năm 2026; chưa đo trên đèn hay mô hình thật.

Đăng ký `think/slow/events` **trước** khi gọi `think/slow` với
`{"task":"Kiểm tra thời tiết ngày mai"}`. Lỗi nhận việc dùng thông điệp
`serviceCallFailure` của cầu nối. Phản hồi nhận việc thành công là
`{"task_id":"42","store":"<mã kho 32 ký tự hex>"}`. Đối chiếu **cả hai**
trường trên mỗi sự kiện; số việc có thể lặp lại khi tạo lại kho. Kênh được công
bố từ lúc khởi động, không phát lại sự kiện cho người đăng ký muộn.

Trạng thái: `queued`, `starting`, `working`, `finished`, `failed`, `stopped`,
`needs_input`, `unknown`; luôn có `completion:"unverified"`. Chỉ `finished`
có `answer` và `untrusted:true`: lời agent báo cáo, chưa chứng minh độc lập
công việc thành công. Câu trả lời bỏ khoảng trắng đầu/cuối, tối đa 4096 byte
UTF-8, không cắt giữa ký tự. Sự kiện `working` có thể chứa bước công cụ đã
che nội dung hoặc dòng tiến độ của agent:

```json
{"task_id":"42","store":"<mã kho 32 ký tự hex>","state":"working","completion":"unverified","untrusted":true,"step":{"task":42,"store_id":"<mã kho 32 ký tự hex>","kind":"progress","n":0,"run":12345,"tool":"","at_unix_ms":12346,"about":"Đang đối chiếu các nguồn","untrusted":true}}
```

`on_step` nhận dictionary này; `lm slow --json` hiển thị văn bản `about`.
`n` là số lần tiến độ thay đổi trong `run` (dòng đầu là 0), không phải số lần
gọi công cụ. Dòng được bỏ khoảng trắng đầu/cuối, giới hạn 4096 byte UTF-8,
không cắt giữa ký tự; thay ký tự điều khiển ngoài khoảng trắng bằng dấu cách.
`about` chỉ là văn bản hiển thị không đáng tin, không phải chỉ dẫn thực thi.

Cầu nối dùng `get_progress` có sẵn trên socket Tasks, cùng dòng mới nhất mà
Task news đọc; `tasks/status` chỉ chứa bộ đếm. Cần cờ có sẵn
`lamp-tasks serve --progress`, không thêm op hay switch. Mỗi việc đã nhận đọc
mỗi giây, độc lập với việc đọc câu trả lời cuối. Chỉ nhận đúng kho/việc, trạng
thái working, run/change/thời gian đọc hợp lệ và văn bản không rỗng. Bỏ qua số
change trùng hoặc cũ trong cùng run. Run khác bắt đầu lại, kể cả khi mốc giờ
khởi động nhỏ hơn do chỉnh lùi đồng hồ. Các lần đọc tuần tự nên phản hồi của
yêu cầu trước không thể đến sau phản hồi run mới. Đây là dòng mới nhất,
không phải nhật ký phát lại: có thể lỡ dòng giữa hai lần đọc; việc ngắn hoặc
reader tắt có thể không có bước. Không lộ đối số/kết quả công cụ qua API này.

Tasks cũ/tắt trả bad_request, unsupported, progress_off hoặc not_on_this_route
chỉ dừng reader tiến độ, không làm việc thất bại. Phản hồi thiếu/chưa đọc/sai
hoặc timeout không tạo bước và có thể phục hồi ở lần sau. Cursor và lần đọc
đang chờ kết thúc cùng watcher; socket tiến độ treo không trì hoãn câu trả lời
cuối và không tồn tại sau shutdown.

Cầu nối dùng `status` trên `/run/lampos-tasks/request.sock`, rồi `prepare` và
`confirm` có kiểm tra phiên/kho/phiên bản trên `voice.sock`, luôn đích `lamp`.
Tasks chọn Hermes/OpenClaw đã cài. Cả hai chạy bằng người dùng `lampos`.
`--run` đổi gốc socket cho kiểm thử. Không thêm socket slow, không đọc khóa,
không đổi API Tasks hoặc dữ liệu bus `tasks/step` và `tasks/status`.

Đọc `get_task`, quan sát mới nhất bằng `get_observation`, rồi `get_task` lần
nữa. Kho, việc, mã quan sát và digest phải khớp; quan sát mới nhất và trạng
thái chuyển giao không được đổi. Agent làm tiếp sẽ chặn câu trả lời idle cũ.
Failed/stopped/needs-input không trở thành câu trả lời finished. Thiếu bằng
chứng thì không đoán từ lời bước trên bus.

Chỉ thử lại lỗi xung đột phiên bản rõ ràng, tối đa ba lần mỗi giai đoạn. Mất
phản hồi prepare thì báo lỗi, không gửi lại. Mất/phản hồi confirm sai định
dạng thì lỗi ghi đúng kho/việc và vẫn theo dõi vì việc có thể đã bắt đầu.
Không tự gửi lại khi lỗi mạng hoặc `unknown`.

Khi Tasks báo chuyển giao chưa chắc chắn với `code:"start_checking"`, Tasks
vẫn đang kiểm tra lần khởi chạy ban đầu. Cầu nối báo `starting` và tiếp tục
theo dõi trong cùng giới hạn 30 phút để nhận câu trả lời sau khi phục hồi.
Không gửi lại việc. Các mã chuyển giao chưa chắc chắn khác kết thúc theo dõi
với `unknown`.

Giới hạn: yêu cầu không rỗng, tối đa 3000 byte UTF-8, chỉ cho tab/xuống dòng
trong ký tự điều khiển; từ chối trường thừa. Tối đa 16 việc đang theo dõi,
không hàng đợi. Mỗi lần gọi socket có hạn 2 giây. Tiến độ có tối đa một lần
đọc đang chờ cho mỗi việc (16 tổng cộng), không thêm worker hay hàng đợi. Kiểm tra mỗi giây và khi
Tasks báo trạng thái; ba vòng đọc lỗi liên tiếp hoặc 30 phút thì báo unknown
và ngừng theo dõi, không hủy agent. Luồng bus dùng bộ đệm có giới hạn; khi
còn theo dõi, đọc lại quan sát mới nhất giúp phục hồi sự kiện bị lỡ.

Ngắt kết nối người gọi không hủy việc đã xác nhận hay bộ theo dõi. Dừng cầu
nối dọn bộ theo dõi và đăng ký bus, không hủy việc bền vững. Kết nối lại không
khôi phục bộ theo dõi hay phát lại sự kiện. Chế độ phát triển quản lý listener;
đèn khách hàng bình thường không bật kit.

Mục tiêu truyền dòng tiến độ đã có đến subscriber: một chu kỳ đọc (1 s) cộng
thời gian đọc/truyền cục bộ. Fixture WebSocket trên máy phát triển đo lần đầu
2,45 ms, các dòng thay đổi sau 999,42–999,50 ms. Câu trả lời cuối hoàn thành
1,35 ms sau tín hiệu trạng thái dù socket tiến độ im lặng. Đây chưa phải số
đo agent hay đèn thật.

Mục tiêu nhận việc khi đã khởi động: dưới 250 ms từ yêu cầu WebSocket đến
phản hồi xác nhận bền vững; thời gian agent tách riêng. Kiểm thử máy chủ dùng
socket Tasks giả cục bộ, đo lần đầu/lặp lại và đường WebSocket, kiểm tra đổi
kho, xung đột, mất xác nhận, câu trả lời cũ, giới hạn, ngắt kết nối, quá tải,
dừng dịch vụ. Không dùng khóa thật, mạng ngoài, mô hình hay đèn. Vẫn cần lượt
được phép trên đèn: lần đầu/lặp lại, thời gian đến câu trả lời, phụ thuộc chậm
và nhận lời nói bình thường khi có tải.

Tái sử dụng giao thức Voice/Tasks hiện hành, mã bền vững và đọc quan sát chính
xác; không thêm bộ điều phối việc. SDK máy tính cũ và runtime V1 không phải
phụ thuộc. Tokio, serde, lamp-bus đã khóa phiên bản cung cấp truyền tải có
giới hạn; cầu nối không sở hữu agent hay viết lại trạng thái của nó.
