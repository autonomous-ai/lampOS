# Nhân vật của robot khi trò chuyện

Khi tải cấu hình nhà cung cấp, `lamp-voice` đọc `/etc/lampOS/robot.toml`.
Nếu không có tệp này hoặc `id` là `lamp`, hệ thống giữ nguyên chỉ dẫn
tích hợp theo chế độ camera hoặc dùng tệp `instruction_file` đã cấu hình
riêng cho đèn.

Với robot khác, hệ thống dùng chỉ dẫn tích hợp của v2 ngay cả khi nhà
cung cấp có cấu hình `instruction_file`. Giá trị `name` thay tên ở đầu
chỉ dẫn. Giá trị `describe` thay đoạn mô tả thân đèn bàn. Cả hai đường
xử lý giọng nói giữ nguyên quy tắc dùng công cụ, camera và trò chuyện.
Ngôn ngữ và tùy chọn cá nhân vẫn được áp dụng. Sau khi người dùng yêu
cầu quên, hệ thống tạo lại chỉ dẫn cho cùng robot và bỏ tên chủ sở hữu.
Việc thay tên nhân vật không đổi câu gọi robot.

[Bản tiếng Anh](../character.md)
