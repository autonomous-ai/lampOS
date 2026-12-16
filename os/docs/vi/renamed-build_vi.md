# Những tên mới trên đèn

Ngày 18 tháng 12 năm 2026 · [English](../renamed-build.md)

**Nếu bạn dùng đèn, không có gì thay đổi.** Đèn vẫn hoạt động như trước và giữ nguyên tên trên mạng. Bạn không cần đổi tên gì cả.

## Nếu bạn viết phần mềm cho đèn

Xem [lệnh vận hành, đường dẫn mô hình và cách kiểm thử](installed-programs_vi.md) theo từng công việc.

Khi viết phần mềm mới, hãy dùng tên mới. `pai` chỉ phần mềm, `robot` chỉ thiết bị và `lamp` vẫn là tên sản phẩm.

**Trong một phiên bản, bạn vẫn dùng được mọi tên đã công bố trước đây cho các thiết lập, chủ đề, kiểu thông điệp, biến chỉ đường dẫn socket của thư viện hỗ trợ tập lệnh và công cụ của tác nhân AI.** Hãy cập nhật các tích hợp của bạn trong thời gian này. Nếu tập lệnh khởi động dịch vụ hoặc đọc tệp trực tiếp, hãy cập nhật các lệnh và đường dẫn đó khi nâng cấp.

| Ví dụ | Tên cũ | Tên mới |
| --- | --- | --- |
| Chương trình giọng nói | `lamp-voice` | `pai-voice` |
| Dịch vụ giọng nói | `lamp-voice.service` | `pai-voice.service` |
| Dịch vụ cổng OpenClaw | `lamp-openclaw-gateway.service` | `pai-openclaw-gateway.service` |
| Thư mục chương trình | `/opt/lampOS` | `/opt/pai` |
| Thư mục cấu hình | `/etc/lampOS` | `/etc/pai` |
| Thư mục dữ liệu | `/var/lib/lampOS` | `/var/lib/pai` |
| Biến môi trường của bus | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Chủ đề về tình trạng thiết bị | `lamp/health` | `robot/health` |
| Kiểu thông điệp về tình trạng thiết bị | `lamp_msgs/Health` | `pai_msgs/Health` |
| Biến chỉ đường dẫn socket điều khiển của tập lệnh | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Công cụ để tác nhân AI điều khiển ánh sáng | `lamp_light` | `robot_light` |

Với các biến môi trường đã đổi tên, giá trị của biến `PAI_` được ưu tiên ngay cả khi để trống. Chương trình chỉ đọc biến `LAMP_` khi chưa đặt biến mới.

Trong tập lệnh của kỹ năng, hãy gọi `await Lamp.local()` mà không truyền đường dẫn. Đèn đặt cả hai biến trỏ đến cùng một socket tại `/run/pai-control/control.sock`. Nếu bạn truyền `path`, thư viện dùng đường dẫn đó và bỏ qua cả hai biến. Trong một phiên bản, đường dẫn cũ `/run/lampos-control/control.sock` cũng trỏ đến cùng socket đó trong môi trường chạy riêng của kỹ năng.

Nếu kết nối trực tiếp với cầu nối WebSocket, hãy gửi trường tiêu đề `X-PAI-Names: robot` để thấy tên mới. Nếu không gửi trường này, bạn sẽ thấy tên cũ. Mỗi chủ đề chỉ xuất hiện một lần trên mỗi kết nối.

Trình cập nhật giữ nguyên tên và đường dẫn, kể cả `lamp-update` và `/opt/lampOS/update`. Tập lệnh Python vẫn dùng `import lampos`.

Khi sao chép ngoại tuyến, Codex, Claude và OpenClaw giữ các liên kết tượng trưng tương đối của npm. Trình cập nhật kiểm tra từng chuỗi liên kết trong phạm vi thư mục riêng của từng công cụ, rồi xác minh nội dung, chủ sở hữu và nhãn SELinux (nếu có) của liên kết đã sao chép. Nếu nhãn khác hoặc liên kết có thuộc tính mở rộng khác, quá trình chuyển đổi sẽ dừng. Liên kết tuyệt đối, vòng lặp hoặc đường dẫn đi ra ngoài thư mục đó sẽ chặn việc chuyển đổi. Các kho dữ liệu riêng khác vẫn từ chối liên kết tượng trưng.
