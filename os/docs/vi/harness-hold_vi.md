# Cập nhật Harness

`lamp-update` giữ nguyên tên và đọc `--channel-url` trong `ExecStart` của
`lamp-update.service`. Cả hai nguồn đều dùng `--channel lamp-voice`, nên
tên kênh không quyết định việc cho phép Harness tự cập nhật.

Chỉ đèn thử nghiệm dùng đúng một trong hai địa chỉ sau mới cho phép
Harness tự cập nhật.

- `https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice/`
- `https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/`

Đèn dùng kênh ổn định trên CDN hay GitHub, bản đánh số, thư mục cục bộ
hoặc địa chỉ không đọc được vẫn giữ phiên bản đã ghim.
