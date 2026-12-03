# Endpoint think/fast dành cho nhà phát triển

`lamp-tasks serve` chỉ mở `/run/lampos-tasks/think.sock` khi
`LAMP_TASKS_THINK=on` chính xác. Nếu không đặt hoặc dùng `off`, `true`, `1`
hay giá trị khác, tính năng tắt: không đọc token, tạo HTTP client, luồng
runtime, thư mục hay socket. Đây không phải mặc định của sản phẩm. Vòng đời
công cụ phát triển chịu trách nhiệm thêm/xóa drop-in bật tính năng và khởi
động lại Tasks; module này không sửa unit hay cấu hình sản phẩm.

Socket Unix stream thuộc người dùng dịch vụ Tasks (`lampos`), quyền 0600
trong thư mục runtime riêng quyền 0700. Bridge phát triển chạy cùng người
dùng. Dùng kiểm tra bind có sẵn của Tasks: giữ nguyên file của bên khác,
socket đang hoạt động và file thay thế; chỉ thu hồi socket cũ thuộc người
dùng dưới khóa binding. Lỗi khởi động chỉ làm endpoint này không khả dụng.
Guard hủy tác vụ và join worker ở mọi đường thoát, kể cả lỗi khởi động;
chỉ xóa đúng inode socket đã tạo. File `.lock` nhỏ được giữ lại như các
socket khác của Tasks.

## Giao thức

Mỗi kết nối mới gửi một dòng JSON UTF-8 kết thúc bằng LF:

```json
{"prompt":"Trả lời câu hỏi ngắn này.","system":"Hãy trả lời ngắn gọn."}
```

`prompt` bắt buộc là chuỗi không trắng; `system` tùy chọn. Trường lạ hoặc
trùng tên bị từ chối. Server trả đúng một dòng rồi đóng kết nối, không xử lý
những dòng tiếp theo:

```json
{"text":"Câu trả lời."}
```

Lỗi chỉ có mã cố định, không chứa đầu vào, token, nội dung lỗi của nhà cung
cấp hay lỗi truyền tải thô:

```json
{"error":"backend_timeout"}
```

Các mã: `invalid_request`, `request_too_large`, `read_timeout`, `busy`,
`backend_unavailable`, `backend_timeout`, `backend_error`,
`backend_invalid_reply`, `backend_empty_reply`, `backend_refused`,
`backend_reply_too_large`. Khi quá tải, server thử ghi `busy` không chặn rồi
đóng kết nối. Mất kết nối, dừng dịch vụ hoặc hết hạn ghi/toàn bộ thao tác có
thể đóng kết nối mà không có phản hồi đầy đủ.

## Model và thông tin xác thực cố định

Tasks POST đến `http://127.0.0.1:7741/v1/deepseek/chat/completions` với
`model: "deepseek-flash"` (mặc định chung của voice/agent), `stream: false`
và các message system/user đã cung cấp. Không có công cụ hay lịch sử hội
thoại. Client không được chọn địa chỉ, model, key hoặc tham số model khác.
Proxy, redirect và retry HTTP đều tắt.

Chỉ khi bật, Tasks đọc token forwarder cục bộ lúc khởi động từ
`hermes_config::TOKEN_PATH` (`/var/lib/lampos-cloud/hermes-token`): đọc có
giới hạn, không theo symlink, chỉ nhận file thường, dùng bộ kiểm tra token
plain hiện có. FIFO thay thế không thể làm open bị treo. Tasks chỉ thêm
Bearer token trên đường gọi này; không đọc credential của nhà cung cấp.
lamp-cloud giữ nguyên xác thực token, định tuyến relay/own-key và xác thực
nhà cung cấp. Khi thay token cục bộ, khởi động lại endpoint sau khi
lamp-cloud cấp token. Không tự retry sau khi gửi; timeout không có nghĩa
nhà cung cấp chưa thực hiện yêu cầu.

## Giới hạn và hủy

| Tài nguyên | Giới hạn |
| --- | --- |
| Byte UTF-8 prompt / system | 8.192 / 4.096 |
| Dòng JSON đầu vào, gồm LF | 16 KiB |
| HTTP body gửi / nhận | 64 KiB mỗi chiều |
| Văn bản trả về | 16 KiB |
| Phản hồi JSON, gồm LF | 100 KiB |
| Client đồng thời | 4, không có hàng đợi ứng dụng |
| Đọc toàn bộ dòng | 300 ms |
| Kết nối HTTP | 300 ms |
| Toàn bộ yêu cầu HTTP và body phản hồi | 8 s |
| Ghi toàn bộ phản hồi socket | 300 ms |
| Toàn bộ thao tác client | 9 s |
| Chu kỳ kiểm tra dừng | 10 ms |

Byte escape JSON được tính vào giới hạn truyền. Vòng accept, HTTP và I/O
client chạy trên một Tokio runtime current-thread riêng; chờ model không
chiếm luồng tiếp nhận/engine của Tasks. Thu hồi job đã xong; khi dừng, hủy
và thu hồi tất cả future trước khi join. Không có luồng client bị tách rời,
kênh không giới hạn hay network I/O chặn.

## Phạm vi kiểm chứng

`cargo test --locked --offline -p lamp-tasks --lib think::tests -- --nocapture`
chỉ dùng HTTP stub localhost và token giả. Kiểm tra trạng thái tắt chính
xác, giới hạn đầu vào/phản hồi, đầu vào lỗi/chưa đầy đủ, token thiếu/không
an toàn, payload và Bearer hợp lệ, lỗi/từ chối cố định, timeout, quá tải,
hủy, quyền socket và cleanup bảo toàn file thay thế. Test in thời gian từ
Unix connect đến phản hồi đầy đủ của lần đầu và các lần sau, cùng thời
gian xử lý đầu vào độc lập khi stub chậm. Đây là số đo stub trên máy phát
triển, không phải độ trễ lamp vật lý hay model thật. Khoảng một giây là mục
tiêu cần kiểm chứng trên thiết bị, chưa phải kết quả đã đạt.

Không dùng model thật, token thật, lamp hay triển khai. Tích hợp census
switch/product/unit thuộc thay đổi vòng đời công cụ phát triển. Endpoint
không thêm bus topic hay trường giao thức Tasks hiện có.
