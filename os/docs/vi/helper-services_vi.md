# Dịch vụ riêng cho ba chương trình trợ giúp

Các lệnh dưới đây dùng để thử trên đèn ảo. Các đơn vị đang cài và chương
trình gọi vẫn dùng socket như trước. Chạy dịch vụ song song với chương trình
xử lý socket, giữ nguyên tài khoản, thư mục, cấu hình và giới hạn quyền.
Dịch vụ cần quyền ghi vào thư mục bus (`LAMP_BUS_ROOT`, mặc định là
`/run/lampos-bus`). Chương trình thiết lập cũng nhận `--bus-root`.

| Dịch vụ | Kiểu cơ sở | Lệnh | Chương trình được gọi |
| --- | --- | --- | --- |
| `setup/change` | `lamp_msgs/SetupChange` | `lamp-setup change-service --config FILE` | lamp-cloud, lamp-skills chỉ được yêu cầu tắt máy, lamp-voice chỉ được đổi ngôn ngữ hoặc giọng nói |
| `skills/manage` | `lamp_msgs/SkillsManage` | `lamp-skills manage-service` | lamp-cloud, lamp-voice, lamp-control, lamp-bridge khi bộ phát triển đang bật |
| `apps/manage` | `lamp_msgs/AppsManage` | `lamp-apps-manage service` | lamp-cloud, lamp-voice, lamp-control chỉ quản lý ứng dụng do máy tính gửi |

Dùng kết nối riêng và gửi cùng đối tượng JSON như trên socket, tối đa
4.096 byte. Giữ nguyên mã cuộc gọi khi thử lại. Khi chương trình từ chối,
câu trả lời vẫn là JSON. Lỗi bus có nghĩa là chưa nhận được câu trả lời.
Bus kiểm tra đơn vị hệ thống và tài khoản gửi (root cho lamp-voice, lampos
cho các đơn vị khác). Nội dung yêu cầu không quyết định quyền của bên gửi.

Thay đổi thiết lập cần `--enable`. Một số thao tác khởi động lại diễn ra
sau khi trả lời. Dịch vụ cho phép tối đa bốn công việc cùng lúc. Khóa và
mật khẩu Wi-Fi vẫn đi qua socket riêng. Dịch vụ kỹ năng dùng các tùy chọn
thư mục và khóa của `asked`, kiểm tra trạng thái bộ phát triển mỗi lần gọi.
Dịch vụ ứng dụng giữ nguyên khóa khi dọn dẹp và công tắc cửa hàng.

Khi lamp-control mở socket quản trị và có bus, dịch vụ riêng `control/admin`
(`lamp_msgs/ControlAdmin`) chỉ nhận yêu cầu của lamp-cloud chạy dưới tài khoản
lampos. Mỗi yêu cầu chọn một thao tác trong `features`, `clients`,
`set_grants`, `revoke`, `cancel_code` và `take_back`. Chỉ `take_back` được
kèm trường `client`. Mã ghép đôi, thông tin xác thực phiên chạy và phiên SDK
vẫn dùng kết nối hiện tại.

## Giọng nói Phonon

Trên đèn ảo đã chọn giọng, thêm `--bus-root DIR` vào `lamp-phonon serve` để
bật hành động riêng `phonon/speak` (`lamp_msgs/PhononSpeak`). Chỉ lamp-voice
chạy dưới quyền root được gửi yêu cầu gồm `say` và `voice` như trên socket.
Hai đường dùng chung bộ tổng hợp. Nếu socket đang bận thì yêu cầu bị từ chối.
Lệnh hủy có hiệu lực ở ranh giới khung âm thanh và chỉ được xác nhận khi
bộ tổng hợp đã dừng.

Đăng ký trước khi gửi yêu cầu. Bus ở `audio-bus` trong thư mục riêng của
socket Phonon mang sự kiện `phonon/audio` (`lamp_msgs/PhononAudio`, PCM
đơn kênh 16 bit có dấu, byte thấp trước, 24 kHz). Đối chiếu tên chủ đề,
mã khởi động và số thứ tự trong phản hồi. Nếu thiếu hoặc mất khung thì
hành động thất bại. Phản hồi, trạng thái và kết quả trên bus chung không
chứa âm thanh hoặc lời nói. Thư mục cha phải chặn quyền của nhóm và người
khác. Tiến trình cùng tài khoản với Phonon vẫn truy cập được như với socket.
