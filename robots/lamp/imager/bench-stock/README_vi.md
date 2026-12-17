# Máy ảo kiểm thử chuyển đổi

Chỉ dùng máy ảo ARM64 tạm thời. Tạo hai bản sao riêng của phân vùng
ext4 Orange Pi 20876 đã xác minh cho 21233 và 21434. Không dùng thiết bị
thật, bản đã tạo dữ liệu mẫu hoặc khóa ký bí mật.

1. Trong thư mục này trên máy chủ, chạy
   `python3 -B prepare.py 21434 RELEASE NEW`. Lặp lại với 21233 và thư
   mục đầu ra mới. RELEASE chứa `lampos-manifest.json`, `lamp-update`
   và `lamp-product-skills` của bản phát hành tương ứng. Chương trình
   dùng khóa công khai trong kho mã để kiểm tra chữ ký.
   Python trên máy chủ cần SQLite từ 3.42 với FTS5 để tạo hai tệp
   memory-days.sqlite3 và people.json từ dữ liệu giả lập. Bookworm
   kiểm tra stock.sha256 và sao chép hai tệp này mà không chạy lệnh
   secure-delete của FTS5 bằng SQLite cũ của hệ thống.
2. Trong máy ảo dựng ảnh có lọc mạng, gắn NEW chỉ đọc vào /media/seed
   và nối bản sao phân vùng đã mở rộng, chưa gắn, vào /dev/vdc.
   Chạy `bash /media/seed/install.sh`. Bộ cài tải dữ liệu qua các URL
   HTTPS trong bản kê đã ký. Chỉ giữ ảnh sau khi tháo thành công.
3. Khởi động bản sao ngoại tuyến với tên lamp-f3a7, cùng thư mục mẫu,
   kênh thử nghiệm đã xác minh ở /opt/pai-bench và chỉ dịch vụ quan sát.
   Chạy `python3 -IB /media/seed/observe.py seed` một lần rồi lưu bằng
   chứng từng người trước khi khởi động bình thường. Bước này chờ tối đa
   30 giây để dịch vụ bộ nhớ mở socket rồi dừng dịch vụ trước khi
   lấy dữ liệu đối chiếu. Nếu lỗi, bắt đầu lại từ bản sao sạch.
4. Sau khi khởi động bình thường, chạy
   `python3 -IB /media/seed/observe.py boot` trước khi cập nhật.
   Sau khi chuyển đổi thành công theo phê duyệt, chạy
   `python3 -IB /media/seed/observe.py switched` với cùng kênh.
   Vẫn cần kiểm tra chữ ký, dịch vụ, báo cáo sức khỏe mới và dữ liệu
   từng người. Các bước này không cấp quyền chuyển đổi.

Với máy ảo tám CPU, dùng `observe.py seed-lamp` thay cho `observe.py seed`
ở bước 3. Chỉ dùng bản sao tạm ngoại tuyến, không nối động cơ thật.
Máy ảo xác minh ext4 đã dùng hết /dev/vda (ít nhất 32 GiB), kiểm tra hai
tập lệnh mở rộng, hai dịch vụ và hai liên kết trước khi gỡ sáu tệp đó
như sau lần khởi động đầu. Máy ảo dùng tư thế giả lập trong bài kiểm
tra nhà máy và tự tạo khóa Policy ngẫu nhiên với quyền 0600. Hủy bản
sao sau khi chạy. Nhân máy ảo cung cấp bộ điều hợp trên bus 0 riêng.
Không ghi đè kết quả kiểm tra sức khỏe.
