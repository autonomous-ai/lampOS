# Nhân vật của robot khi trò chuyện

> Trình cập nhật `lamp-update` giữ nguyên tên chương trình, đường dẫn và các biến riêng.


Khi khởi động, `pai-voice` đọc `/etc/pai/robot.toml` và
`/etc/pai/ROBOT.md`. Cần cài cả hai tệp cùng nhau. Nếu chỉ có một
tệp hoặc nội dung không hợp lệ, hệ thống dừng tải cấu hình.

Cả hai đường xử lý giọng nói đều dùng lời chỉ dẫn trong `ROBOT.md`.
Hệ thống tạo danh sách bộ phận từ các bảng trong `robot.toml` theo
thứ tự của bộ đọc và thay đoạn cuối “See robot.toml for my parts.”
bằng danh sách đó. Nếu tệp dùng cách dẫn chiếu khác, hệ thống thêm
danh sách vào cuối. Đường dẫn thiết bị và giới hạn số không được
đưa vào chỉ dẫn.

Với lời chỉ dẫn gốc và đủ bộ phận của đèn, hệ thống giữ nguyên từng
byte của chỉ dẫn theo chế độ camera. Đèn cũ chưa có cả hai tệp cũng
hoạt động như vậy. Trong hai trường hợp này, cấu hình riêng
`instruction_file` vẫn được ưu tiên. Nếu lời chỉ dẫn hoặc danh sách
bộ phận thay đổi, hệ thống dùng chỉ dẫn mới ngay cả khi `id` là `lamp`.

Ngôn ngữ, tùy chọn cá nhân và hướng dẫn hỗ trợ khi gặp nguy hiểm
vẫn được áp dụng. Sau khi người dùng yêu cầu quên, hệ thống tạo lại
chỉ dẫn và bỏ tên chủ sở hữu. Tên dùng để gọi robot được đọc riêng
từ `robot.toml`.

[Bản tiếng Anh](../character.md)
