# Những tên mới trên đèn

Ngày 18 tháng 12 năm 2026 · [English](../renamed-build.md)

**Nếu bạn dùng đèn, không có gì thay đổi.** Đèn vẫn hoạt động như trước và giữ nguyên tên trên mạng. Bạn không cần đổi tên gì cả.

## Nếu bạn viết phần mềm cho đèn

Khi viết phần mềm mới, hãy dùng tên mới. `pai` chỉ phần mềm, `robot` chỉ thiết bị và `lamp` vẫn là tên sản phẩm.

**Trong một phiên bản, bạn vẫn dùng được mọi tên đã công bố trước đây cho các thiết lập, chủ đề, kiểu thông điệp, biến chỉ đường dẫn socket của thư viện hỗ trợ tập lệnh và công cụ của tác nhân AI.** Hãy cập nhật các tích hợp của bạn trong thời gian này. Nếu tập lệnh khởi động dịch vụ hoặc đọc tệp trực tiếp, hãy cập nhật các lệnh và đường dẫn đó khi nâng cấp.

| Ví dụ | Tên cũ | Tên mới |
| --- | --- | --- |
| Chương trình giọng nói | `lamp-voice` | `pai-voice` |
| Dịch vụ giọng nói | `lamp-voice.service` | `pai-voice.service` |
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

## Kiểm tra khi chỉ cập nhật trình cập nhật trên máy ảo dùng thử

Bắt đầu với sản phẩm dùng tên cũ và cài đặt thật cả Hermes lẫn OpenClaw. Chờ trình cập nhật cũ chạy xong vòng đầu và trình cài đặt kết thúc. Từ thư mục gốc của kho mã trong máy ảo, lưu bản đối chiếu bên ngoài các thư mục cần kiểm tra.

```sh
python3 -B os/tools/agent_update_bench.py / > /var/tmp/agents-before.json
```

So sánh với cùng bản đối chiếu này hai lần, sau khi trình cập nhật mới tự xác nhận và sau vòng chạy dịch vụ đầu tiên khi trình cài đặt đã dừng.

Đặt SEQUENCE bằng số bản phát hành trong bản kê đã ký của bản thử nghiệm. Kiểm tra lại sau khi khởi động lại trình cập nhật. Tệp `self-confirmed-sequence` phải chứa đúng số này và không được còn tệp `self.json` đang chờ. Trình cập nhật gốc của bản 21233 không ghi số này trong hồ sơ đang chờ, nên hãy dùng tệp thực thi đã phát hành để kiểm tra.

```sh
python3 -B os/tools/agent_update_bench.py / --compare /var/tmp/agents-before.json --expect-confirmed "$SEQUENCE"
```

Mọi khác biệt đều làm kiểm tra thất bại. Công cụ so sánh nội dung tệp, đích liên kết, chủ sở hữu, nhóm và quyền trong thư mục unit hệ thống, thư mục chứa lệnh khởi chạy và cả hai thư mục hỗ trợ, cùng hồ sơ cài đặt và yêu cầu đang chờ. Tệp thực thi dùng để khôi phục cũng được kiểm tra. Kiểm tra riêng mã băm của trình cập nhật đang chạy, số bản sản phẩm vẫn giữ nguyên và nhật ký không ghi lần khởi chạy mới của dịch vụ cài Harness. Chỉ riêng việc tệp không đổi chưa chứng minh trình cập nhật mới đã chạy.
