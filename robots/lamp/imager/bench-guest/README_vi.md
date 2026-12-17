# Hệ thống tệp Orange Pi cho máy thử

Dùng thư mục riêng ngoài kho mã. Đặt B là đường dẫn tuyệt đối đến thư mục
chứa tài liệu này. Chạy các lệnh trong [README](README.md) trên Apple Silicon
với Python 3, xz, cpio và vfkit. Dùng nhân Linux ARM64 tin cậy và initrd
tương ứng từ initramfs-tools, hỗ trợ đĩa virtio, console và ISO. Cấp tám CPU
ảo cho mỗi máy. Dịch vụ lamp-name dùng CPU 6 và 7 và thoát với mã 215
nếu thiếu cả hai. Ghi SHA-256
của cả hai. Mac 3 dùng nhân Ubuntu generic 5.15.0-208 với hệ thống Orange Pi.

Công cụ kiểm tra SHA-256 của ảnh nén và phân vùng Linux duy nhất trong MBR,
rồi tạo đĩa thưa 32 GiB. Luôn khởi động trên bản sao. Trình kiểm tra chạy từ
/run, yêu cầu Bookworm, systemd 252, ext4 trên vda, không có giao diện
enforce của SELinux và chỉ có mạng loopback. Chế độ control kiểm tra Orange Pi
4 Pro 1.0.6 và bản 20876. Kết quả này không tính vào kiểm thử chuyển đổi.

Với mỗi bản có chữ ký (21233 và 21434), gắn bản sao mới làm vdc trên máy
Linux tạm. Khi chưa gắn kết hệ thống tệp, chạy `e2fsck -fp /dev/vdc` rồi
`resize2fs /dev/vdc` trước khi cài. Chỉ máy tạo ảnh được dùng mạng có bộ lọc.
Không chia sẻ thư mục máy chủ, thông tin đăng nhập hay khóa ký. Giữ ảnh đã
kiểm tra ngoại tuyến.

Khởi động bản sao của mỗi ảnh đã cài bằng chế độ normal và ISO chỉ đọc mới
chứa check.sh tin cậy. Chế độ này giữ đích khởi động mặc định. Kịch bản phải
chờ hệ thống sẵn sàng và kiểm tra trạng thái kích hoạt. Máy tự tắt khi kết thúc.
Yêu cầu mã thoát thành công và đủ ba dấu xác nhận theo thứ tự. Chế độ control còn yêu cầu BENCH:control-20876 trước khi kết thúc. Giữ kín nhật ký, đặt thời
hạn từ bên ngoài. Khi giả lập, dùng tham số nhân trong boot.sh, hvc0, vda
ghi được, vdb chỉ đọc, không có mạng. Chỉ tính lần chạy ARM64 trực tiếp.

## Bus 0 trên máy thử

Khi thử chuyển đổi, truyền tệp `i2c-stub.ko` chưa nén từ gói tin cậy
đúng phiên bản nhân làm đối số thứ ba cho prepare-initrd.sh. Nhân cần
hỗ trợ I2C và thiết bị ký tự I2C. Initrd cần insmod hoặc kmod. Dùng hai
đối số khi cần đối chứng không có bộ điều hợp. Mô-đun chỉ nằm trong initrd.
Bộ điều hợp giả lập dùng địa chỉ 0x03 và không cấp số liệu cho Air hay
Controls. Phải thấy `BENCH:i2c-stub-0` trong nhật ký và xác nhận dịch vụ
air-clock gốc kết thúc thành công ở chế độ normal.

Mac 3 dùng gói Ubuntu ARM64 5.15.0-208.218. Chạy các lệnh trong
[hướng dẫn tiếng Anh](README.md#bus-0-on-the-stock-bench), kiểm tra cả
hai mã SHA-256 và dừng ngay nếu xảy ra lỗi. Với nhân khác, dùng gói
tương ứng của bản phân phối và xác minh độc lập mã băm của gói.
Dùng bench-i2c-initrd ở cả hai chế độ control và normal. Vẫn phải kiểm tra
cảm biến thật trên thiết bị.
