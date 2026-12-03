# Vòng đời bộ công cụ phát triển trong sản phẩm

**Connect SDK** có sẵn trong ứng dụng (`control.set`) là công tắc của kit.
Bật thì Bridge chạy; tắt thì Bridge dừng. Không thêm mục mới, bước ghép đôi
hay yêu cầu người dùng SSH. Ban tổ chức có thể dùng root chạy
`lamp-setup kit on|off`; lệnh đổi cùng lựa chọn, không tạo công tắc ghi đè.

Lựa chọn duy nhất nằm ở
`/etc/systemd/system/lamp-control.service.d/developer.conf`, nội dung chính xác
`[Service]\nEnvironment=LAMP_CONTROL=on\n`. `lamp_msgs::kit::on()` kiểm tra
một tệp này: tệp thường thuộc root, quyền0644, thư mục thuộc root quyền0755,
thư mục systemd cha không cho người khác ghi và có thể đi qua. Thiếu tệp,
không đọc được, symlink, sai chủ sở hữu/quyền hoặc nội dung đều là tắt.
`lamp_update::developer::on()` dùng cùng kiểm tra. Cờ cũ `/etc/lampOS/kit/on`
và biến môi trường không còn bật kit.

Khi đã cài kit, ứng dụng và lệnh của ban tổ chức dùng chung thao tác dưới
khóa updater, hoàn tất rồi mới báo thành công: dừng Bridge trước, ghi/xóa
nguyên tử developer.conf, tải lại systemd, khôi phục Eyes/Tasks vốn đang chạy,
khởi động lại Control, cuối cùng khởi động Bridge nếu bật. Tắt cũng xóa lựa
chọn local agent như Connect SDK trước đây. Control tiếp tục phục vụ socket
nội bộ của sản phẩm khi cửa mạng đóng. Bật lại không đổi gì nếu Bridge đang
chạy; Bridge đã dừng được khởi động lại. Tắt luôn dừng Bridge còn sót. Khi
chưa cài kit, ứng dụng giữ đường chạy chỉ đổi Control như cũ. Cả bật và tắt
đều lấy khóa updater trước khi kiểm tra kit đã cài, giữ khóa qua ghi và
khởi động lại Control cũ. Kit được cài trong lúc chờ sẽ dùng thao tác kit;
updater giữ khóa quá 8 giây thì từ chối, không thay đổi. Lệnh tổ chức
vẫn yêu cầu effective uid0 trước khi ghi và không nhận đường dẫn thay thế.

`lamp-setup kit check` chỉ đọc, không cần root. Bridge chạy bằng `lampos` trong
`lampos-parts.slice`; điều kiện unit dùng developer.conf và
`ExecCondition=/opt/lampOS/setup/current/lamp-setup kit check` kiểm tra cả
nội dung lẫn metadata, không chỉ sự tồn tại. Không thêm khóa nhà cung cấp hay
quyền root cho Bridge.

Marker phục hồi là
`/etc/systemd/system/lamp-control.service.d/developer.pending`, được ghi bền
trước khi dừng dịch vụ và chỉ nhớ Eyes/Tasks vốn đang chạy. Marker không hợp
lệ hoặc nêu reader lạ được coi như cả Eyes và Tasks đã bị dừng: lần đổi sau
khôi phục cả hai, ghi lại marker và xóa nó khi thành công, nên marker không bao
giờ chặn app, CLI hay việc phục hồi. Nếu đổi lỗi, đóng cùng lựa chọn và cửa
local agent, thử đóng mọi reader rồi giữ nợ phục hồi. Vòng updater sau thử phục
hồi về tắt trước khi tải cập nhật. Nếu phục hồi lỗi, hoặc trước rollback thường
không đọc được marker hay lỗi đọc trạng thái, vòng chỉ đóng kit: xóa cả hai lựa
chọn và dừng Bridge. Control chỉ đọc lựa chọn khi khởi động, và tệp đã bị xóa
không chứng minh gì về Control đang chạy (khởi động lại và dừng đều lỗi, hoặc
bị cắt trước khi tải lại, vẫn để nó giữ lựa chọn cũ). Vì vậy, trừ khi lần đổi
của chính vòng đó để lại Control đã khởi động lại sau khi xóa cả hai và tải
lại, vòng tải lại systemd và khởi động lại Control không có cửa mạng, vẫn giữ
các socket cục bộ của sản phẩm. Control chỉ bị dừng khi không xác nhận được
việc đóng (tải lại lỗi hoặc không xóa được lựa chọn), và một vòng sau khởi động
lại nó. Eyes và Tasks không đọc lựa chọn từ môi trường và không bao giờ bị bước
này dừng, nên phục hồi lỗi nhiều vòng liền vẫn
để Eyes, Tasks và Control chạy sau mỗi vòng. Phần nào bị chính rollback của lần
đổi lỗi dừng sẽ chạy lại ở lần phục hồi thành công kế tiếp. Vòng giữ nợ, ghi log
nếu đóng chưa xong, rồi vẫn tải và áp dụng cập nhật để bản sửa có thể tới. Ngoài
marker không hợp lệ, không bật lại reader vốn không chạy. Lỗi đọc trạng thái khi
app/CLI đổi không đổi gì. Chỉ báo thành công và
xóa marker sau khi hoàn tất. Fixture kiểm tra bật, tắt, đổi liên tiếp khi đang
chạy, khóa và phục hồi lỗi. Mục tiêu từ yêu cầu tới hoàn tất dưới10giây; chưa
đo systemd/thiết bị thực ở đây.

Cài đặt, nâng cấp và rollback giữ lựa chọn Connect SDK hiện có; không tạo
hoặc nhập công tắc thứ hai. Chỉ xóa liên kết cũ đã biết
`developer-kit.conf -> ../lamp-control.service.d/developer.conf`, không tạo
liên kết mới. Giữ nguyên/từ chối cấu hình bên ngoài và vẫn dọn liên kết khác.
Ghi nợ tải lại trước; installer không tự khởi động dịch vụ. Runtime và unit
Bridge mới đọc trực tiếp lựa chọn Connect SDK đã bật ở lần khởi động sau.

Lỗi liên kết thiếu đích ban đầu thuộc công cụ đọc hệ thống tệp. Trong systemd
v252, [bộ nạp drop-in](https://github.com/systemd/systemd/blob/v252/src/core/load-dropin.c#L90-L110)
gọi [config_parse](https://github.com/systemd/systemd/blob/v252/src/shared/conf-parser.c#L271-L284),
ghi ENOENT ở mức debug rồi trả về 0. Liên kết .conf thiếu đích không thêm
thiết lập và tự nó không làm lỗi nạp unit. Vòng đời mới bỏ hẳn sự phụ thuộc này.

Kế hoạch reset sản phẩm kết hợp có 68 đường dẫn, trong giới hạn 96; vẫn giữ
việc xóa toàn bộ thư mục người dùng và các dấu lưu của Voice từ #9332. Hash mới
được đăng ký và mọi hash kế hoạch đã phát hành trước đó vẫn được chấp nhận.

Reset dừng `lampos.target`, gồm Bridge, rồi xóa developer.conf,
developer.pending, lựa chọn local agent, thư mục cũ `/etc/lampOS/kit` và toàn
bộ kho `/var/lib/lampos-bridge`. Unit tạo kho bằng `StateDirectory`, quyền0700,
và dùng `LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps`.

Bản phát hành có Bridge yêu cầu updater cấp 14 vì danh sách sản phẩm của
updater cũ chưa có Bridge. Mã kit nằm dưới `dev/`: `bridge`, `mirror`, `product`.
Công bố camera, endpoint think/fast của Tasks và helper skills là các phần
triển khai riêng, phải dùng kiểm tra Connect SDK chung. Công tắc riêng tư, tắt tiếng,
quyền camera và giới hạn cơ cấu chấp hành vẫn có hiệu lực. Kit không tự cấp
quyền camera hoặc tạo chủ sở hữu camera thứ hai.

Kiểm tra trên máy phát triển không chứng minh độ trễ, dữ liệu công bố, socket
sẵn sàng hay thu hồi riêng tư trên thiết bị. Bridge bản đầu chưa hỗ trợ
`--version`. `memory/call` vẫn bị từ chối rõ ràng; socket 0600 thuộc
lampos-memory. Không đổi quyền memory và không tính dịch vụ này là đã kiểm
chứng tích hợp thành công.

Bản xuất chẩn đoán đếm các dòng nhật ký Bridge bị bỏ qua dưới `lamp-bridge`
trong `left-out.json`, khớp danh sách unit sản phẩm. Nội dung các dòng này
vẫn bị loại bỏ.
