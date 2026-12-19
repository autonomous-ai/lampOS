# Gọi dịch vụ trên bus

[English](../bus-services.md)

Trong một bản phát hành, cả hai phía của dịch vụ và tác vụ đều nhận
`lamp_msgs/Name` và `pai_msgs/Name`. Hai cách viết dùng chung khai báo
`pai_msgs`, kể cả trạng thái tác vụ. Quy tắc kiểm tra bên gọi và nội dung
tin nhắn vẫn giữ nguyên.

Dùng `pai_bus::service` cho yêu cầu ngắn có một câu trả lời. Ví dụ,
`memory/recall` với tên kiểu gốc `pai_msgs/Recall` khai báo hai sự kiện
phiên bản 1, `memory/recall/request` kiểu `pai_msgs/RecallRequest` và
`memory/recall/reply` kiểu `pai_msgs/RecallReply`. Mỗi gói gồm cả phần đầu
tối đa 60.000 byte. Tham chiếu ảnh hoặc âm thanh bằng chủ đề và seq.

Tên dịch vụ phải có ít nhất hai thành phần, ví dụ `part/verb` hoặc
`voice/say/goal`. Kiểu gốc phải nằm trực tiếp trong gói `pai_msgs`.

- Dùng `Server::bind` một lần với danh sách `Writer::new(unit, user)`.
  Linux cung cấp pid và uid của bên gửi cho từng yêu cầu. Máy chủ lấy tên
  đơn vị từ cgroup. Cả tên và uid phải khớp trước khi xử lý hoặc gửi lại
  kết quả. Khi kiểm thử trên máy phát triển, dùng `bind_for_test` với tính
  năng `test-seam` chỉ bật trong phụ thuộc kiểm thử.
- Theo dõi máy chủ qua `AsFd`. Mỗi lần `recv(Duration::ZERO)` đọc tối đa
  một gói. Với yêu cầu bị từ chối, đã trả lời, hết hạn hoặc không hợp lệ,
  hàm trả về `None`. Giữ yêu cầu đến khi gọi `reply(request, result)` trên
  cùng máy chủ.
- Tạo máy khách bằng `Client::new`, gọi `call(call_id, &body, limit)`.
  Dùng số mili giây nguyên. Thiếu máy chủ trả về `NotConnected`. Khi hàng
  đợi đầy, thử lại ba lần sau 1, 2 và 4 ms trong thời hạn rồi trả về
  `WouldBlock`. Hết thời hạn thì chưa biết kết quả. Khi thử ghi lại, dùng
  cùng mã khác rỗng. Trường `to` khớp source, boot và seq của yêu cầu.
- Máy chủ giữ 128 kết quả gần nhất theo đơn vị, uid và call_id trong bộ
  nhớ. Khởi động lại hoặc loại kết quả cũ sẽ mất bảo vệ chống ghi lặp.
  Nếu cần bảo vệ lâu hơn, lưu mã cùng dữ liệu. Tối đa 64 yêu cầu đang xử lý.
  Bốn địa chỉ chờ gần nhất của mỗi yêu cầu nhận được kết quả.

## Dữ liệu riêng tư

Dùng `Server::bind_private` cùng `Client::new_private` cho dữ liệu cá nhân.
Máy chủ phải sở hữu thư mục `subs` của chủ đề yêu cầu và đặt quyền 0750,
giữ bit setgid. Nhóm có thể gửi đến `service.sock`. Bên quan sát không nhận
yêu cầu. Máy chủ kết nối đến socket trả lời theo pid do nhân cung cấp và
boot của yêu cầu, rồi kiểm tra uid chủ socket. Chỉ `<name>/done` phát công
khai tên dịch vụ, đơn vị, trạng thái, kích thước dữ liệu và thời gian tính
bằng micro giây. Cần tin cậy quản trị viên thư mục bus và các tiến trình dùng
chung tài khoản dịch vụ. Có thể quan sát dịch vụ thông thường.

Máy chủ riêng tư có thể chạy bằng root mà không có quyền đặc biệt nào, như
trình hỗ trợ camera của mắt với `camera/reauthorize` (#10152). Hãy chạy unit
của nó trong nhóm của bus (`Group=pai`): kết nối đến socket trả lời của bên
gọi (0660, thuộc bên gọi) cần quyền ghi của nhóm, mà root không có
`CAP_DAC_OVERRIDE` chỉ có qua nhóm. Hãy nêu unit đó chạy bằng root trong
`Client::new_private_from` của bên gọi, để bên gọi chỉ gửi đến socket dịch
vụ thuộc root và chỉ nhận câu trả lời từ unit đó.

Sau khi xóa ký ức thành công qua bất kỳ kênh nào, gọi `clear_replies()`
trên máy chủ recall trước khi nhận việc tiếp theo. Hàm xóa kết quả đã lưu
và vô hiệu hóa yêu cầu đang xử lý. Câu trả lời đã gửi không thể thu hồi.
Giữ nguyên cơ chế chống ghi lặp của remember và forget.
