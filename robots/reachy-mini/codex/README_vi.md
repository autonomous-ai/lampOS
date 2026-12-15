# Codex trên Reachy Mini Wireless

[English](README.md) · [Trình cài đặt](../../../lampOS/docs/install.md) · [Giao việc](../../../lampOS/docs/tasks.md)

Chỉ thực hiện bước tùy chọn này sau khi cài bản lampOS có chữ ký cho Reachy,
thiết lập chủ sở hữu và kiểm tra riêng giọng nói, camera, âm thanh. Giữ
nguyên Debian và dịch vụ của Pollen. Đặt lịch và giữ khóa của robot khi thử.

## Tài khoản và tài nguyên

- Dùng tài khoản dịch vụ `lampos` do trình cài đặt tạo, tách biệt với Pollen
  và người vận hành. Codex dùng chung UID với lamp-tasks. Mỗi tác vụ có
  không gian tên riêng cho người dùng, điểm gắn và PID. Muốn dùng UID riêng
  cho Codex phải sửa trình khởi chạy và quyền truy cập tệp.
- HOME của dịch vụ là `/var/lib/lampos-tasks`. Trong
  `/var/lib/lampos-codex` (0700, thuộc `lampos`), `npm/` chứa chương trình,
  `home/` là tmpfs mới cho HOME và CODEX_HOME mỗi lần chạy, chứa cấu hình
  cố định và AGENTS.md nếu có cặp tệp robot. Mỗi tác vụ bằng giọng nói có
  thư mục tạm trong `work/`. Không đặt khóa API hoặc tài khoản cá nhân ở đây.
- [R4](https://github.com/autonomous-ai/lampOS/issues/10751#issuecomment-7733524869)
  đo Codex 0.177.4 chiếm 401 MiB đĩa và đạt 145 MiB RSS cho một tác vụ ngắn.
  Dùng bản do trình cập nhật ấn định, hiện là **0.174.0** cùng Node 24.22.2.
  Đo lại khi Pollen hoạt động.
- [limits.conf](limits.conf) bắt đầu thu hồi bộ nhớ ở 512 MiB, giới hạn
  **toàn bộ dịch vụ lamp-tasks** ở 768 MiB và tắt swap cho nhóm này. Còn
  3,25 GiB trong tổng 4 GiB ngoài hạn mức. Tính cả tiến trình con và bộ
  nhớ đệm, trừ trình cập nhật và các gateway riêng. Thiếu bộ nhớ có thể
  làm dừng tác vụ hoặc khởi động lại dịch vụ. Thử một tác vụ ngắn trước.

## Cài đặt và kiểm tra

Dùng [các lệnh cài đặt](README.md#install) từ thư mục gốc trên robot. Kiểm
tra Debian 13 arm64, cgroup v2, còn ít nhất 2 GiB trên /var/lib và 1 GiB
MemAvailable sau khi cài các phần khác. Harness, Node của OpenClaw, dịch vụ
chuyển tiếp mô hình lamp-cloud và trình cập nhật phải sẵn sàng.

Ghi lại tác tử mặc định. Khi không có tác vụ, cài tệp giới hạn riêng cho
Reachy, không ghi đè tệp có sẵn. Sau khi tải lại systemd và khởi động lại
lamp-tasks, kiểm tra MemoryHigh, MemoryMax và MemorySwapMax lần lượt bằng
536870912, 805306368 và 0 byte. Trong ứng dụng đã ghép đôi, chọn cài Codex
một lần (`update/engine_install`, `codex`). Cấu hình
`LAMP_CODEX_ON_LAMP=tap` cho phép yêu cầu này. Đợi vòng cập nhật đủ điều
kiện và tác vụ cài đặt Harness hoàn tất. Chọn Codex làm mặc định trên
robot. Kiểm tra `default=codex` và `gateway=ready`. Giữ nguyên trình bao.

Dùng [các lệnh kiểm tra trực tiếp](README.md#verify-a-live-round-trip).
Yêu cầu robot giao cho Codex trên chính robot tính 173 cộng 294 và chỉ
trả về chữ số. Xác nhận giao việc. Phải có dòng nhật ký bắt đầu tác vụ
Codex mới, tác vụ hoàn tất với **467** trong ứng dụng và câu trả lời đọc
thành tiếng. Chỉ có giọng nói trả lời ngay thì chưa đạt.

lamp-tasks kiểm tra trình bao rồi gọi
`/usr/local/bin/codex exec --json --skip-git-repo-check` một lần mỗi tác vụ.
Trình bao chạy Node và CLI. Bộ chuyển đổi lấy lời đáp cuối khi hoàn tất.
Khi không còn việc, pgrep phải trả mã 1, số lần bị dừng do thiếu bộ nhớ
và số lần khởi động lại không tăng, Pollen hoạt động bình thường. Nếu lỗi,
dừng thử, chọn lại tác tử trước đó và ghi riêng kết quả giọng nói. Để gỡ
giới hạn khi rảnh, chỉ xóa tệp vừa thêm, tải lại systemd và khởi động lại
lamp-tasks. Giữ nguyên các tệp của trình cập nhật.

## Thử trong container

Chạy [lệnh thử trên M2](README.md#reproduce-the-container-check) với Podman
hoặc Docker đang chạy, Python 3, curl, tar, Rust và cgroup v2. Bộ chuyển đổi
trên máy chủ gửi tác vụ đến CLI arm64 chạy dưới tài khoản `lampos` trong
Debian 13, có giới hạn bộ nhớ, không swap hay mạng ngoài. Kiểm tra mã băm
của Node và các gói npm, nội dung tác vụ và hướng dẫn robot gửi cho mô hình
giả lập, kết quả `REACHY_OK_9284`, kết thúc lượt, không bị dừng do hết bộ
nhớ và dọn tiến trình. Đỉnh bộ nhớ gồm giải nén và bộ nhớ đệm. Phép thử
mô phỏng bước cài qua ứng dụng, trình bao không gian tên và mô hình.
Vẫn cần kiểm tra dịch vụ, quyền và phần cứng trên robot.
