# Thêm robot mới vào lampOS

Sao chép hai tệp trong [mẫu chỉ có giọng nói](https://github.com/autonomous-ai/lampOS/tree/lamp-voice/robots/_template)
vào thư mục mới theo [hướng dẫn chuyển nền tảng](../porting.md#2-write-both-files).
Trong `robot.toml`, đặt `id` trùng tên thư mục và giữ bảng `[voice]`.
Tên bắt đầu bằng chữ thường ASCII hoặc chữ số. Chỉ mẫu có mã `_template`
được bắt đầu bằng dấu gạch dưới.

Đặt `name` khớp với lời giới thiệu trong `ROBOT.md`. Tệp này dùng UTF-8,
tối đa 4.096 byte và kết thúc bằng `See robot.toml for my parts.`
Từ thư mục gốc của kho mã, chạy kiểm tra trước khi cài đặt.

```sh
(cd lampOS && cargo test --locked -p lamp-selftest --test robots --bin lamp-selftest)
```
