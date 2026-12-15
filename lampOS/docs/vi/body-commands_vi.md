# Lệnh hướng nhìn và tư thế trên bus

Thân đèn nhận thêm hai luồng mục tiêu. Các chương trình hiện có vẫn gửi
qua socket. Bên phát dùng phiên bản 1, loại `latest`, JSON tối đa 512 byte
và thời hạn 250 ms. Thân đèn bỏ qua bản tin thiếu thời hạn, bằng 0 hoặc
dài hơn và dùng kiểm tra hết hạn của bus. Khai báo bằng
`lamp_body::gaze::Seen::declaration()` và
`lamp_body::targets::MoodCommand::declaration()`.

| Chủ đề và kiểu | Ví dụ | Tác dụng |
|---|---|---|
| `body/gaze_command` · `lamp_msgs/BodyGazeCommand` | `{"face":{"x":0.25,"y":-0.5,"size":0.2,"turned":0.0}}` | Một quan sát cho bộ lọc hướng nhìn hiện có. Gửi `{"face":null}` khi không có mặt người. Chỉ nhận khi đã cấu hình socket hướng nhìn. |
| `body/mood_command` · `lamp_msgs/BodyMoodCommand` | `{"mood":"reading","level":0,"toward":-0.5}` | `resting`, `listening`, `thinking`, `speaking` hoặc `reading`, mức 0–255. Chỉ `reading` dùng vị trí ngang tùy chọn từ −1 đến 1. |

Khi đăng ký, thân đèn bỏ qua giá trị đã lưu. Mỗi bước 20 ms lấy mục tiêu
hợp lệ mới nhất trong tối đa 32 bản tin với hạn 500 µs cho mỗi chủ đề,
rồi đọc socket. Socket được ưu tiên trong cùng bước và tư thế đọc vẫn
giữ ưu tiên cũ. Lỗi một chủ đề không chặn các nguồn khác. Cử chỉ, động tác
gửi nguyên vẹn và yêu cầu giữ yên vẫn qua socket. Quyền điều khiển thân
đèn vẫn dùng khóa riêng. Mọi chuyển động vẫn qua các bước kiểm tra hiện có.
