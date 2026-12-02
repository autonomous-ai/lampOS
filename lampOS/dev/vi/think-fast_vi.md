# Endpoint think/fast dành cho nhà phát triển

`lamp-tasks serve` chỉ mở `/run/lampos-tasks/think.sock` khi Tasks được bật và
bộ kiểm tra chung `lamp_msgs::kit::on()` chấp nhận `/etc/lampOS/kit/on`: tệp
thường thuộc root, quyền 0644, nội dung chính xác `on\n`, trong thư mục kit
thuộc root với quyền 0755. Cờ thiếu hoặc không hợp lệ giữ tính năng tắt:
không đọc token, tạo HTTP client, luồng runtime, thư mục hay socket. Biến môi
trường cũ `LAMP_TASKS_THINK` không còn bật đường chạy này. Vòng đời kit độc
lập quản lý cờ và khởi động lại Tasks; Connect SDK là lựa chọn riêng. Module
này không sửa unit hay cấu hình sản phẩm.

Socket Unix stream thuộc người dùng dịch vụ Tasks (`lampos`), quyền 0600
trong thư mục runtime riêng quyền 0700. Bridge phát triển chạy cùng người
dùng. Dùng kiểm tra bind có sẵn của Tasks: giữ nguyên file của bên khác,
socket đang hoạt động và file thay thế; chỉ thu hồi socket cũ thuộc người
dùng dưới khóa binding. Lỗi khởi động chỉ làm endpoint này không khả dụng.
Guard hủy tác vụ và join worker ở mọi đường thoát, kể cả lỗi khởi động;
chỉ xóa đúng inode socket đã tạo. File `.lock` nhỏ được giữ lại như các
socket khác của Tasks.

Bản chuyển về product 17414 này chỉ thay chương trình Tasks. Cloud đang cài ở
`88c2bbca99` vẫn bỏ qua dấu `x-lamp-think-fast`; chưa xác nhận tắt suy nghĩ
hay đạt mục tiêu độ trễ một giây trên tổ hợp phiên bản này.

## Giao thức

Mỗi kết nối mới gửi một dòng JSON UTF-8 kết thúc bằng LF:

```json
{"prompt":"Trả lời câu hỏi ngắn này.","system":"Hãy trả lời ngắn gọn."}
```

`prompt` bắt buộc là chuỗi không trắng; `system` tùy chọn. `persona` là boolean
tùy chọn, mặc định `true`; từ chối null, chuỗi và số. Khi bật, thứ tự message là
persona của đèn, system tùy chọn của người gọi, rồi prompt. Dùng
`{"prompt":"…","persona":false}` để chỉ gửi system/prompt của người gọi.
Bridge chuyển nguyên trường này. Trường lạ hoặc trùng tên bị từ chối. Server
trả đúng một dòng rồi đóng kết nối, không xử lý những dòng tiếp theo:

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
và các message persona/system/user đã kết hợp. Không có công cụ hay lịch sử hội
thoại. Client không được chọn địa chỉ, model, key hoặc tham số model khác.
Proxy, redirect và retry HTTP đều tắt.

Tasks đánh dấu yêu cầu fast bằng header nội bộ `x-lamp-think-fast: 1`.
Sau khi chọn tuyến thực tế, lamp-cloud chỉ gửi `thinking: {"type":"disabled"}`
cho DeepSeek (kể cả khi chuyển về relay). Model own-key trên tuyến khác không
nhận phần mở rộng thinking; yêu cầu agent thông thường giữ nguyên. Header
này không được gửi đến nhà cung cấp. Forwarder cũ bỏ qua header, nên cần cập
nhật cả Tasks và lamp-cloud để tắt thinking của DeepSeek.

Persona mặc định dùng chung nguồn mô tả nhân vật với Voice
(`crates/msgs/src/persona.rs`); prompt Voice tích hợp giữ nguyên từng byte.
Fast bỏ hướng dẫn hội thoại trực tiếp, function, camera, chuyển giao và care;
kết thúc bằng “You answer in words only and can't act here.” Dùng ngôn ngữ và
tính cách chủ đã chọn. Không đọc hoặc thêm tên chủ đã nhập, kể cả khi đã cấu
hình tên: chương trình kit nhận nhân vật của đèn, không nhận danh tính chủ.
Không thêm credential tên hoặc file runtime để chuyển tên. File
`instruction_file` riêng của Voice là prompt phiên trực tiếp đầy đủ, không
nhập vào đường chỉ trả lời bằng chữ này.

Mỗi yêu cầu bật persona đọc lại hai file cục bộ nhỏ
`/etc/lampOS/setup/language` và `/etc/lampOS/setup/character`. Đường dẫn
`LAMP_LANGUAGE_FILE` có sẵn có thể thay file đầu; bỏ qua đường dẫn tương đối.
Chỉ đọc file thường, không theo symlink, tối đa 1024 byte mỗi file; giá trị
thiếu, sai hoặc không đọc được bị bỏ qua/dùng mặc định theo kiểm tra chung.
Không cache persona. `persona:false` không đọc hai file này. Switch phát triển
vẫn kiểm soát toàn bộ endpoint.

Tasks cũ không hiểu trường `persona` được gửi rõ và có thể trả
`invalid_request`; không gửi trường trên bản cũ giữ hành vi bare trước đây.
Không tự retry âm thầm làm đổi ý nghĩa persona đã yêu cầu.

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

Think fast dùng chung giới hạn forwarder với agent: 4 yêu cầu đồng thời và
60 lần bắt đầu mỗi phút. Vì vậy fast có thể trả `backend_error` khi think slow
đang chạy, dù giới hạn client riêng vẫn còn chỗ.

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
an toàn, thứ tự message default/bare, loại trừ tên chủ đã cấu hình, đọc setup an toàn có
giới hạn, payload cùng Bearer/thinking marker hợp lệ, lỗi/từ chối cố định,
timeout, quá tải,
hủy, quyền socket và cleanup bảo toàn file thay thế. Test in thời gian từ
Unix connect đến phản hồi đầy đủ của lần đầu và các lần sau, cùng thời
gian xử lý đầu vào độc lập khi stub chậm. Đây là số đo stub trên máy phát
triển, không phải độ trễ lamp vật lý hay model thật. Khoảng một giây là mục
tiêu cần kiểm chứng trên thiết bị, chưa phải kết quả đã đạt.

Không dùng model thật, token thật, lamp hay triển khai. Tích hợp census
switch/product/unit thuộc thay đổi vòng đời công cụ phát triển. Endpoint
không thêm bus topic hay trường giao thức Tasks hiện có.
