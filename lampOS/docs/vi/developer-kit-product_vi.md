# Vòng đời bộ công cụ phát triển trong sản phẩm

Kit độc lập với **Connect SDK** trong ứng dụng (`control.set`). Connect SDK
chỉ điều khiển cửa mạng và thiết lập tác nhân cục bộ của lamp-control; không
bật, tắt, khởi động lại hoặc phục hồi kit. Mục bật kit trong ứng dụng sẽ được
thêm sau. Không dùng lại thiết lập nhà phát triển hoặc chế độ giám sát.

Lựa chọn duy nhất của kit là `/etc/lampOS/kit/on`: tệp thường thuộc root,
quyền **0644**, nội dung chính xác `on\n`. Thư mục chứa tệp thuộc root, quyền
0755, để `lampos` đọc được nhưng không sửa được. Thiếu tệp, không đọc được,
liên kết tượng trưng, sai chủ sở hữu, sai quyền hoặc sai nội dung đều được
xem là tắt. `lamp_update::developer::on() -> bool` chỉ đọc tệp này và trả về
false khi kiểm tra lỗi; không đọc Connect SDK hoặc biến môi trường thay thế.
Lệnh bật từ chối tệp không hợp lệ thay vì tự nhận tệp đó làm lựa chọn bật.

Root dùng `lamp-setup kit on` hoặc `lamp-setup kit off`. Không nhận đường dẫn
thay thế và không có thao tác kit trên socket đổi thiết lập của ứng dụng.
Lệnh yêu cầu effective uid 0 trước khi tạo hồ sơ hoặc đổi dịch vụ, rồi giữ
khóa updater trong toàn bộ thao tác: dừng Bridge, ghi hoặc xóa cờ nguyên tử,
tải lại systemd, khởi động lại Eyes/Tasks vốn đang chạy, cuối cùng khởi động
Bridge nếu bật. Không khởi động lại Control. Bật lại sau thành công không
làm gì; Off luôn dừng Bridge còn sót.

`lamp-setup kit check` chỉ đọc, **không** yêu cầu root, và chỉ thành công khi
`developer::on()` là true. Unit Bridge chạy với `User=lampos`, có
`ConditionPathExists=/etc/lampOS/kit/on` và
`ExecCondition=/opt/lampOS/setup/current/lamp-setup kit check`. Chỉ có tệp là
chưa đủ để khởi động. Quyền 0644 của tệp và 0755 của thư mục cho phép kiểm tra
không đặc quyền dưới `ProtectSystem=strict`; không cấp quyền ghi hoặc chạy
root cho Bridge. Bridge không có khóa nhà cung cấp hay bước ghép đôi.

Trước mọi lệnh dừng, helper ghi và đồng bộ `/etc/lampOS/kit/pending`, ghi nhớ
Eyes/Tasks vốn đang chạy. Nếu áp dụng lỗi, xóa cờ, thử đóng mọi thành phần,
dừng dịch vụ không thể khởi động lại ở trạng thái tắt và giữ marker phục hồi.
Lần thử sau hoặc vòng updater tiếp theo phục hồi về tắt trước khi tải bản cập
nhật, chỉ khôi phục dịch vụ vốn đang chạy hoặc có nợ phục hồi. Không đọc được
trạng thái thì không đổi dịch vụ hoặc cờ. Chỉ báo thành công và xóa marker
sau khi hoàn tất. Chưa đo độ trễ thiết bị; mục tiêu vẫn dưới 10 giây.

Skill từ bộ công cụ: khi bộ công cụ bật, helper quản lý skill (skills manage
helper) cũng nhận ba yêu cầu của cầu nối (install_kit, list_kit, remove_kit).
Helper đọc cờ riêng của bộ công cụ, /etc/lampOS/kit/on (của root, do lamp-setup
kit on đặt), ở mỗi yêu cầu bằng lamp_msgs::kit::on(), hàm mà developer::on()
cũng dùng, và từ chối khi cờ tắt; developer.conf của
lamp-control, tức Connect SDK của ứng dụng, không bao giờ được đọc, nên bật hay
tắt Connect SDK không thay đổi gì cho bộ công cụ. Cầu nối đặt mỗi gói vào
/var/lib/lampos-bridge/skills. Bật bộ công cụ là sự đồng ý của chủ sở hữu cho
những gì skill từ bộ công cụ yêu cầu, kể cả quyền camera, được lưu như ứng dụng
lưu. Skill từ bộ công cụ vẫn được cài và tiếp tục chạy khi tắt bộ công cụ; ứng
dụng gỡ được chúng, như lm skill rm khi bộ công cụ đang bật. Quy tắc chi tiết ở
docs/skills.md, mục "Skills pushed from the developer kit".

Cài đặt, nâng cấp và rollback không tạo cờ hoặc chuyển lựa chọn Connect SDK
thành lựa chọn kit. Chúng giữ lựa chọn kit hiện có và chỉ xóa liên kết cũ đã
biết `developer-kit.conf -> ../lamp-control.service.d/developer.conf`.
Không tạo liên kết drop-in mới, kể cả lúc bật. Giữ nguyên và từ chối drop-in
cục bộ xung đột, nhưng vẫn dọn các liên kết khác. Installer ghi nợ tải lại
trước khi dọn và vẫn không khởi động dịch vụ. Giữ nguyên drop-in Connect SDK.

Lỗi liên kết thiếu đích ban đầu thuộc công cụ đọc hệ thống tệp. Trong systemd
v252, [bộ nạp drop-in](https://github.com/systemd/systemd/blob/v252/src/core/load-dropin.c#L90-L110)
gọi [config_parse](https://github.com/systemd/systemd/blob/v252/src/shared/conf-parser.c#L271-L284),
ghi ENOENT ở mức debug rồi trả về 0. Liên kết .conf thiếu đích không thêm
thiết lập và tự nó không làm lỗi nạp unit. Vòng đời mới bỏ hẳn sự phụ thuộc này.

Reset dừng `lampos.target`, gồm Bridge, rồi xóa `/etc/lampOS/kit` (cờ, marker
và tệp tạm do ghi bị ngắt) cùng toàn bộ kho `/var/lib/lampos-bridge`. Unit tạo
kho với `StateDirectory=lampos-bridge`, quyền 0700, và đặt
`LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps`.
Reset cũng xóa marker cũ
`/etc/systemd/system/lamp-control.service.d/developer.pending` của thiết kế
dùng chung công tắc trước đây; marker phục hồi mới nằm trong `/etc/lampOS/kit`.

Bản phát hành có Bridge yêu cầu updater cấp 14 vì danh sách sản phẩm của
updater cũ chưa có Bridge. Mã kit nằm dưới `dev/`: `bridge`, `mirror`, `product`.
Công bố camera, endpoint think/fast của Tasks và helper skills là các phần
triển khai riêng, phải dùng lựa chọn kit độc lập. Công tắc riêng tư, tắt tiếng,
quyền camera và giới hạn cơ cấu chấp hành vẫn có hiệu lực. Kit không tự cấp
quyền camera hoặc tạo chủ sở hữu camera thứ hai.

Kiểm tra trên máy phát triển không chứng minh độ trễ, dữ liệu công bố, socket
sẵn sàng hay thu hồi riêng tư trên thiết bị. Bridge bản đầu chưa hỗ trợ
`--version`. `memory/call` vẫn bị từ chối rõ ràng; socket 0600 thuộc
lampos-memory. Không đổi quyền memory và không tính dịch vụ này là đã kiểm
chứng tích hợp thành công.
