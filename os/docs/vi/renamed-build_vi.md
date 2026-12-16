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

Việc di chuyển ngoại tuyến giữ liên kết tương đối trong từng thư mục Codex,
Claude, OpenClaw, Hermes và Tasks. Trình cập nhật kiểm tra toàn bộ chuỗi
mà không đi theo liên kết trên đĩa. Liên kết tuyệt đối bên trong thư mục
Hermes gốc được đổi thành đường dẫn tương đối trong kho mới. Nhật ký
lưu cả hai cách viết để trả lại liên kết chưa sửa. Vòng lặp, đường dẫn ra ngoài, thay đổi
chủ sở hữu hoặc nhãn SELinux và thuộc tính không hỗ trợ đều chặn chuyển
đổi. Các kho riêng khác vẫn từ chối liên kết tượng trưng.

Chỉ Hermes được có tệp thường với nhiều liên kết cứng. Mọi tên của cùng
inode phải nằm trong một kho. Đổi tên giữ nguyên inode và các tên
liên kết. Trình cập nhật kiểm tra cả nhóm lẫn nội dung. Thiếu tên hoặc có
liên kết ra ngoài kho sẽ chặn thao tác.

## Lần chuyển đầu tiên trên đèn đã cài đặt

Tác vụ di chuyển của trình cập nhật giữ khóa và kiểm tra quyền chuyển.
Phần xử lý trên đèn nhận cấu hình đã được kiểm tra của bản 21233 và 21434
sau khi thiết lập. Nó ghi lại các đơn vị đang bật, phiên bản chính xác của
các đơn vị cổng và tập lệnh hỗ trợ đã cài. Nếu đơn vị đã bị sửa, tập lệnh
không xác định hoặc đích đã có dữ liệu, tác vụ dừng lại. Tác vụ không chạy
trình cài đặt tác nhân.

### Di chuyển dữ liệu riêng

Trước khi chuyển dữ liệu sang tên mới hoặc trả về tên cũ, tác vụ chặn ghi,
dừng các nguồn kích hoạt rồi liệt kê các dịch vụ đã nạp. Với cả tên cũ và
tên mới, tác vụ dừng các dịch vụ đang chạy hoặc đang chuyển trạng thái thuộc
các mẫu đã duyệt, kể cả ứng dụng và yêu cầu quản lý kỹ năng đã tiếp nhận.
Tác vụ kiểm tra tên, trạng thái và cả hai mã tiến trình của từng phiên bản
rồi liệt kê lại dịch vụ. Tác vụ tiếp tục chặn ghi nếu có dịch vụ theo mẫu
lạ đang chạy, thiếu bằng chứng hoặc có tiến trình ghi xuất hiện muộn.
Thông báo lỗi không ghi tên từng phiên bản.

Trình cập nhật đổi tên từng kho dữ liệu trên cùng một hệ thống tệp.
Ví dụ, thư mục `/var/lib/lampos-memory` trở thành `/var/lib/pai-memory`
và giữ nguyên inode. Chỉ có một kho bộ nhớ. Đường dẫn cũ không giữ
bản sao dự phòng. Nếu đích đã tồn tại hoặc hai đường dẫn nằm trên hai
điểm gắn kết khác nhau, tác vụ dừng lại.

Trước khi đổi tên, trình cập nhật ghi hướng di chuyển, mã thiết bị và
inode của từng kho vào nhật ký. Sau mỗi lần đổi tên, trình cập nhật đồng bộ
cả hai thư mục cha. Khi khôi phục sau khi mất điện, trình cập nhật kiểm tra
cả đường dẫn cũ lẫn đường dẫn mới. Mỗi kho đã ghi trong nhật ký phải nằm
ở đúng một trong hai vị trí và khớp với mã thiết bị và inode đã ghi.
Nếu không, tác vụ dừng để kiểm tra.

Khi quay lại phiên bản cũ sau khi đã chuyển xong, trình cập nhật kiểm kê
lại dữ liệu hiện có rồi di chuyển các kho về đường dẫn cũ theo thứ tự
ngược lại. Nhờ vậy, những thay đổi đã lưu sau khi chuyển vẫn còn và
các mục đã xóa không xuất hiện trở lại.

### Cài đặt và khôi phục chương trình

Khi các tiến trình ghi đã dừng, tác vụ kiểm tra chương trình đã ký và tệp đi
kèm, giữ lại quy tắc khởi động và tập lệnh cũ, rồi đổi tên biến và đường dẫn
socket trong hai tệp cấu hình bổ sung của Control. Đơn vị, lựa chọn bản phát
hành và tệp khôi phục của trình cập nhật vẫn ở nguyên chỗ. Đèn phải chạy các
đơn vị thật và có báo cáo tình trạng mới. Cầu nối có thể không chạy nếu chủ
đèn đã tắt SDK. Với mỗi cổng đã bật trước khi chuyển, tác vụ kiểm tra liên kết
kích hoạt mới, nội dung đơn vị, tiến trình đang chạy và điểm kết nối cục bộ.
Hermes phải trả về HTTP 200 khi kiểm tra tình trạng. OpenClaw phải nhận kết nối
nội bộ qua cổng 18789. Các cổng đã tắt không cần chạy.

Khi khôi phục, tác vụ giữ cùng khóa và dùng bản ghi ban đầu để thu hồi chương
trình mới, phục hồi cấu hình và tập lệnh cũ, rồi kiểm tra danh sách đơn vị và
liên kết kích hoạt ban đầu. Nếu tệp chương trình đã chuẩn bị có thay đổi ngoài
dự kiến, quá trình khôi phục tự động dừng để kiểm tra. Không sửa biên nhận
hoặc tự gỡ chặn.

Trước khi sao chép chương trình, tác vụ dành một thư mục riêng cho bản dựng
đã ký và ghi lại mã thiết bị cùng inode của từng tệp rỗng. Khi khôi phục,
tác vụ kiểm tra các mục còn lại trước khi xóa và có thể tiếp tục nếu lại
mất điện. Lần thử sau sao chép lại chương trình và đối chiếu với bản kê.
Với cấu hình và trình khởi chạy, tác vụ chỉ xóa tệp tạm ở đường dẫn đã
dành sẵn nếu chủ sở hữu, quyền và các byte đầu đều khớp. Thư mục cấu hình
chỉ bị xóa khi rỗng và chưa tồn tại trước lúc chuyển. Nếu có mục lạ hoặc
tệp chương trình bị thay thế, cần kiểm tra trước khi tiếp tục.
