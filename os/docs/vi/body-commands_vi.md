# Lệnh hướng nhìn và tư thế trên bus

Thân đèn nhận thêm hai luồng mục tiêu. Các chương trình hiện có vẫn gửi
qua socket. Bên phát dùng phiên bản 1, loại `latest`, JSON tối đa 512 byte
và thời hạn 250 ms. Thân đèn bỏ qua bản tin thiếu thời hạn, bằng 0 hoặc
dài hơn. Tuổi bản tin khi nhận phải từ 0 đến hết thời hạn đã khai báo.
Với thời hạn 250 ms, 250 ms được nhận, 251 ms bị từ chối. Không cộng
50 ms dung sai của bus. Cùng lần khởi động thì dùng đồng hồ đơn điệu,
khác lần khởi động thì từ chối, thiếu mốc chung thì dùng giờ hệ thống.
Khai báo bằng
`pai_body::gaze::Seen::declaration()` và
`pai_body::targets::MoodCommand::declaration()`.

| Chủ đề và kiểu | Ví dụ | Tác dụng |
|---|---|---|
| `body/gaze_command` · `pai_msgs/BodyGazeCommand` | `{"face":{"x":0.25,"y":-0.5,"size":0.2,"turned":0.0}}` | Một quan sát cho bộ lọc hướng nhìn hiện có. Gửi `{"face":null}` khi không có mặt người. Chỉ nhận khi đã cấu hình socket hướng nhìn. pai-skills gửi `look_at` của một skill vào đây khi chạy dưới `pai-skills.service` với user `pai` (bên gửi duy nhất mà pai-body nhận diện được; ở nơi khác thì gửi qua socket hướng nhìn), và coi subscriber đang sống của chính pai-body (socket tên `body`, `pai_body::ask::SOURCE`) là có hướng nhìn đã đo; một tap, một bản ghi hay bridge không tính (#10709). |
| `body/mood_command` · `pai_msgs/BodyMoodCommand` | `{"mood":"reading","level":0,"toward":-0.5}` | `resting`, `listening`, `thinking`, `speaking` hoặc `reading`, mức 0–255. Chỉ `reading` dùng vị trí ngang tùy chọn từ −1 đến 1. |

Thân đèn kiểm tra cả tên dịch vụ systemd và UID do nhân hệ điều hành
cung cấp cho từng bản tin. Hướng nhìn nhận từ pai-eyes và pai-skills
chạy bằng `pai`. Tư thế nhận từ pai-voice chạy bằng `root` và
pai-skills chạy bằng `pai`. Control và Addons vẫn gửi động tác và
cử chỉ qua socket. Khi Connect SDK bật (mặc định sau khi thiết lập), cầu nối
(pai-bridge.service chạy bằng `pai`) được gửi cả hai loại với đúng
kiểu và thời hạn ngay từ lần đầu. Tên nguồn tự khai không cấp quyền.
Nếu không xác minh được bên gửi, socket vẫn hoạt động. Thân đèn không
đọc bản tin đã lưu trên đĩa cho hai chủ đề này.

Mỗi bước 20 ms lấy mục tiêu
hợp lệ mới nhất trong tối đa 32 bản tin với hạn 500 µs cho mỗi chủ đề,
rồi đọc socket. Socket được ưu tiên trong cùng bước và tư thế đọc vẫn
giữ ưu tiên cũ. Lỗi một chủ đề không chặn các nguồn khác. Cử chỉ, động tác
gửi nguyên vẹn và yêu cầu giữ yên vẫn qua socket. Quyền điều khiển thân
đèn vẫn dùng khóa riêng. Mọi chuyển động vẫn qua các bước kiểm tra hiện có.
