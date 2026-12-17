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
- `call_while(call_id, &body, limit, keep)` bỏ yêu cầu khi `keep` trả về
  false, đọc mỗi 20 ms (`KEEP_EVERY`): trả về `Interrupted`, và máy khách
  rảnh ngay. Máy chủ không được báo; lần gọi sau bỏ qua câu trả lời muộn.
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

Sau khi xóa ký ức thành công qua bất kỳ kênh nào, gọi `clear_replies()`
trên máy chủ recall trước khi nhận việc tiếp theo. Hàm xóa kết quả đã lưu
và vô hiệu hóa yêu cầu đang xử lý. Câu trả lời đã gửi không thể thu hồi.
Giữ nguyên cơ chế chống ghi lặp của remember và forget.

Dịch vụ đọc giữ một số yêu cầu để trả lời sau (chờ một thay đổi) thì gọi
`forget_kept()`. Hàm xóa kết quả đã lưu nhưng giữ yêu cầu đang chờ còn hiệu
lực. `eyes/who` của mắt gọi hàm này sau mỗi vòng trả lời.

## Root gõ tay

`Writer::by_hand()` trong danh sách của máy chủ cho phép root trong một phiên
đăng nhập, tức shell root của một người (`sudo` qua ssh). Nhân cho biết người
gọi là root, không thuộc đơn vị nào, và cgroup của nó, đọc khi lời gọi đến,
đúng là `/user.slice/user-N.slice/session-M.scope` (`caller::login_session`).
Nó dành cho công cụ chạy tay, như `eyes/who` của mắt. Danh sách người ghi của
một bên đăng ký không bao giờ nhận nó. Bài kiểm tra đặt tên người gọi như vậy
bằng đơn vị `service::TEST_BY_HAND`.

## Chính người dùng của nhà phát triển

`Writer::same_user()` cho phép mọi tiến trình của người dùng mà máy chủ đang
chạy, bất kể đơn vị nào: chỉ dành cho bản thay thế của nhà phát triển, như mắt
giả lập của trình mô phỏng, không bao giờ cho một dịch vụ sản phẩm. Trên Linux,
nhân cho biết uid. Ngoài Linux, nơi nhân không cho biết ai, máy chủ riêng có
liệt kê nó nhận người gọi mà socket trả lời của nó chỉ ra, do cùng người dùng
sở hữu: chỉ được biên dịch ngoài Linux (`service::GUESSES_SAME_USER_CALLERS`,
bus.md "On a developer's machine").
