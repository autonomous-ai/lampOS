# Các công tắc

## Connect SDK và kit phát triển (#9438)

Connect SDK có sẵn trong ứng dụng (`control.set`) điều khiển kit. Lựa chọn
chung duy nhất là `/etc/systemd/system/lamp-control.service.d/developer.conf`,
nội dung chính xác `[Service]\nEnvironment=LAMP_CONTROL=on\n`, tệp thường
thuộc root quyền0644 trong thư mục root0755. Thiếu hoặc sai là tắt.
`lamp_msgs::kit::on()` kiểm tra chung; Bridge dùng `lamp-setup kit check` chỉ
đọc làm ExecCondition. Root có thể dùng `lamp-setup kit on|off` để đổi cùng
lựa chọn. Bỏ qua cờ cũ `/etc/lampOS/kit/on` và biến môi trường; không thêm UI
hay yêu cầu người dùng SSH.

Thao tác giữ khóa updater, dừng Bridge trước, đổi thiết lập, tải lại systemd,
khôi phục Eyes/Tasks đang chạy, khởi động lại Control rồi bật Bridge cuối cùng.
Tắt đóng Bridge và cửa local agent trước khi trả lời. Vẫn giữ phục hồi qua
developer.pending; reset xóa thiết lập và marker. Cài đặt giữ lựa chọn ứng
dụng và không tạo liên kết unit. Quyền camera, riêng tư và giới hạn chuyển
động vẫn có hiệu lực.

Xem [vòng đời kit](developer-kit-product_vi.md) và [danh mục tiếng Anh](../switches.md).

## Camera/image (#9511)

Connect SDK hoặc `LAMP_EYES_CAMERA_IMAGE=on` bật công bố khi `LAMP_BUS=on`
và camera được phép. Kiểm tra lựa chọn mỗi 250 ms và trước ghi/đổi tên/phát
thông báo; tắt xóa tệp, thử lại nợ xóa ở mỗi vòng lặp. Thông báo cũ hết hạn
trong 2 giây. `camera/jpeg` vẫn đọc sight độc lập. Xem
[chi tiết và giới hạn đo lường](camera-image_vi.md).
