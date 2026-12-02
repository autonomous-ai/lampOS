# Vòng đời bộ công cụ phát triển trong sản phẩm

Thiết lập chế độ nhà phát triển hiện có trong ứng dụng (control.set) điều
khiển đồng thời cầu nối cổng 8765, camera/image và socket think/fast của Tasks.
Không thêm ghép đôi, phụ thuộc SDK hoặc khóa nhà cung cấp vào cầu nối.
Mã bộ công cụ nằm trong dev/: cầu nối chuyển sang dev/bridge, giao diện sang
dev/mirror, và helper vòng đời sản phẩm ở dev/product.
Unit của cầu nối kiểm tra LAMP_BRIDGE đúng bằng on trước khi khởi chạy.

Lựa chọn duy nhất được lưu tại
/etc/systemd/system/lamp-control.service.d/developer.conf. Khi bật, tệp đặt
LAMP_CONTROL, LAMP_BRIDGE, LAMP_EYES_CAMERA_IMAGE và LAMP_TASKS_THINK thành on.
Các unit Bridge, Eyes và Tasks dùng liên kết developer-kit.conf đến cùng tệp.
Đây là cấu hình sản phẩm, không phải các lựa chọn độc lập. Không có tệp thì
các cờ đều tắt; cấu hình cục bộ không nhận diện được sẽ bị từ chối. Drop-in
xung đột được giữ nguyên, dịch vụ đọc nó bị dừng, và việc đóng vẫn chờ
cho đến khi xung đột được xử lý.

Thao tác giữ khóa updater trước khi ghi và trong suốt quá trình đổi dịch vụ:
dừng Bridge, ghi nguyên tử lựa chọn, tải lại systemd, khởi động lại Eyes và
Tasks vốn đang chạy, restart Control, rồi khởi động Bridge cuối cùng nếu bật. Bật lại khi
đã áp dụng thành công không khởi động lại Tasks. Tắt luôn dừng Bridge còn sót,
xóa lựa chọn nhà phát triển và tác nhân cục bộ. Control vẫn phục vụ các socket
sản phẩm cục bộ khi cửa mạng đã đóng. Chế độ giám sát độc lập không thay đổi.

Chỉ báo thành công sau khi áp dụng toàn bộ. Mục tiêu độ trễ thông thường dưới
10 giây, chưa đo trên thiết bị. Cloud chờ control.set tối đa 120 giây; hết hạn
là lỗi, không phải thành công. Nếu lỗi, xóa lựa chọn bật và thử
đóng mọi thành phần; thành phần không thể khởi động lại ở chế độ tắt sẽ bị
dừng. Phản hồi từ chối và giữ developer.pending bên cạnh developer.conf để
lần thử sau hoặc vòng cập nhật tiếp theo hoàn tất đóng. Marker được ghi và đồng bộ trước mọi lệnh dừng, kể cả Bridge còn sót khi đã tắt.
Marker ghi nhớ Eyes/Tasks vốn đang chạy; lần thử On, Off hoặc phục hồi của updater
khởi động lại các dịch vụ này dù lần đổi bị lỗi đã làm chúng dừng. Dịch vụ vốn
không chạy và không có nợ phục hồi vẫn giữ nguyên. Không đọc được trạng thái thì
từ chối trước khi đổi dịch vụ. Chỉ xóa marker khi phục hồi và đổi cả nhóm thành công.
Không tuyên bố đã đóng hoặc sẵn sàng khi thất bại. Marker bị xóa khi thành công và khi reset. Reset
dừng lampos.target, gồm Bridge; liên kết không có tệp đích không bật gì khi
khởi động lại hoặc thiết lập tại chỗ.

Unit sở hữu StateDirectory=lampos-bridge (0700), đặt
LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps cho chương trình được triển khai.
Systemd cho phép ghi thư mục này dưới ProtectSystem=strict. Reset xóa toàn bộ
/var/lib/lampos-bridge sau khi dừng target. Triển khai và giám sát ứng dụng là
phần mã cầu nối riêng, chưa được kiểm chứng chỉ bằng unit này.

Skill từ bộ công cụ: khi bộ công cụ bật, helper quản lý skill (skills manage
helper) cũng nhận ba yêu cầu của cầu nối (install_kit, list_kit, remove_kit).
Helper đọc cờ riêng của bộ công cụ, /etc/lampOS/kit/on (của root, do lamp-setup
kit on đặt), ở mỗi yêu cầu và từ chối khi cờ tắt; developer.conf của
lamp-control, tức Connect SDK của ứng dụng, không bao giờ được đọc, nên bật hay
tắt Connect SDK không thay đổi gì cho bộ công cụ. Cầu nối đặt mỗi gói vào
/var/lib/lampos-bridge/skills. Bật bộ công cụ là sự đồng ý của chủ sở hữu cho
những gì skill từ bộ công cụ yêu cầu, kể cả quyền camera, được lưu như ứng dụng
lưu. Skill từ bộ công cụ vẫn được cài và tiếp tục chạy khi tắt bộ công cụ; ứng
dụng gỡ được chúng, như lm skill rm khi bộ công cụ đang bật. Quy tắc chi tiết ở
docs/skills.md, mục "Skills pushed from the developer kit".

Bản phát hành có Bridge yêu cầu updater cấp 14: updater cũ phải tự nâng cấp
trước khi đổi các thành phần vì danh sách sản phẩm biên dịch của nó chưa có
Bridge. Cài đặt và cập nhật tạo liên kết, chuyển đổi nội dung On cũ, nên đèn
đã bật chế độ phát triển không cần tắt rồi bật lại. Unit Eyes và Tasks mặc định
cờ mới là off. Rollback giữ lựa chọn của chủ sở hữu; chương trình cũ bỏ qua
các cờ mới. Lệnh install vẫn không khởi động dịch vụ.

Công tắc riêng tư vật lý, tắt tiếng phần mềm, quyền camera và giới hạn cơ cấu
chấp hành vẫn có hiệu lực. Chế độ phát triển không tự cấp quyền camera hoặc
mở camera thứ hai. Mã camera và endpoint Tasks là các thay đổi riêng; phần này
chỉ xác minh suy ra cờ và vòng đời. Chưa xác minh thiết bị, độ trễ hoặc thu hồi
hình ảnh. Bản Bridge đầu tiên chưa hỗ trợ --version; không suy đoán cách công
cụ bản dựng mới xử lý phiên bản UNKNOWN.

Giới hạn dịch vụ hiện tại: cầu nối từ chối memory/call rõ ràng; socket 0600
bên dưới thuộc lampos-memory. Chỉ thêm nhóm không giải quyết
quyền 0600. Bản vá này không đổi quyền memory; first builder phụ trách phản
hồi từ chối serviceCallFailure rõ ràng trong bản này (#9419, 21:25 ngày 2/12).
Hook memory chỉ cho chế độ phát triển được hoãn đến sau hackathon. Không tính
memory/call là dịch vụ đã kiểm chứng tích hợp thành công.

Cấp updater hiện tại là 14; tài liệu [cập nhật](../updates.md) ghi cùng giá trị.
Bản có `lamp-bridge.service` cần `DEVELOPER_KIT_UPDATER=14`; bản không có Bridge
vẫn giữ ngưỡng acceleration 13. Đây là yêu cầu tương thích, không tự bật kit.
