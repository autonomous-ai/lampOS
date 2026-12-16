# Kiểm tra cấu hình phần cứng của robot

Sau khi robot khởi động và đang thức, chạy lệnh sau.

```sh
lamp-selftest --check-parts --bus-root /run/lampos-bus
```

Chế độ này chỉ in một kết quả. Robot không di chuyển, không phát âm thanh,
không ghi đè báo cáo và không gửi lên `lamp/selftest`. Quy trình tự kiểm tra
thông thường vẫn giữ nguyên.

- [Bộ đọc cấu hình](../robot-file.md) cần cả `/etc/lampOS/robot.toml` và
  `/etc/lampOS/ROBOT.md`. Bản tin
  `lamp/health` mới nhất từ `health` phải còn hạn. Từng bộ phận đã khai báo
  phải có báo cáo. Kiểm tra thất bại nếu thiếu báo cáo, báo cáo bị đánh dấu
  đã cũ hoặc đã đủ năm giây khi tổng hợp. Cảnh báo hay lỗi mới vẫn được tính
  là có báo cáo. Dùng `lamp-health show` để xem lỗi.
- Đèn dùng chung dịch vụ giọng nói. Cần cả báo cáo của `voice` và bản tin
  `light/state` hợp lệ không quá ba giây. Khi ngủ, đèn có thể ngừng gửi
  trạng thái. Hãy kiểm tra lại khi robot thức.
- Nếu `lamp-<part>.service` của bộ phận không khai báo đang chạy thì kiểm
  tra thất bại. Lệnh cũng kiểm tra dịch vụ hỗ trợ cổng động cơ, đồng hồ
  cảm biến không khí và các phiên dịch vụ camera. Truy vấn systemctl chỉ
  đọc, có ba giây để chạy và thêm một giây để thoát.

Mã thoát 0 là đạt, 1 là không khớp, 2 là sai tham số hoặc không mở được
bus, 3 là thiếu dữ liệu để kiểm tra, kể cả bản cũ chưa có tệp cấu hình.

Trong thư mục `lampOS` của kho mã đầy đủ, chạy
`cargo test --locked -p lamp-robot-file` và
`cargo test --locked -p lamp-selftest --test robots --bin lamp-selftest`.
CI dùng bộ đọc của sản phẩm cho mọi `robots/*/robot.toml` cùng `ROBOT.md`
trong cùng thư mục và so sánh từng byte của cả hai tệp với bản đèn độc lập.
Hướng dẫn trong `ROBOT.md` phải nhắc đến `robot.toml` và không vượt quá
4096 byte UTF-8 kể cả khoảng trắng. Tệp TOML có `id` trùng tên thư mục và
`name`. Mỗi bảng bộ phận khai báo sự hiện diện của bộ phận đó.
Mọi robot đều cần `[voice]`. Đèn có đủ tám bộ phận. Reachy Mini có
giọng nói, tai, mắt và cơ thể. Unitree Go2-W chỉ có giọng nói trong khi
chờ thiết kế phần cứng.
