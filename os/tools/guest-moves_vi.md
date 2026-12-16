# Kiểm tra quên một người và chuyển dữ liệu về trên #10966

Dùng máy ảo ARM64 chạy trực tiếp, cách ly và dùng một lần cho từng bản gốc.
Chỉ thử bản di chuyển đã ký sau S1. Giữ các kiểm tra chữ ký, tình trạng dịch vụ
và nhật ký. Bài thử dùng kho dữ liệu giả lập, không thử giọng nói, không tự
cập nhật. Không dùng dữ liệu khách hàng.

Biên dịch bằng `cargo build --locked -p pai-update --example guest-people`
trong os/. Đặt tệp thực thi ở nơi cả hai tài khoản dịch vụ truy cập được.
Máy ảo chỉ có mạng nội bộ lo, tên m3-trusted-test hoặc lamp-f3a7, tệp thường
/opt/pai-bench/receipt.json đọc được và có dữ liệu, cùng tệp
/run/pai-guest-rollback chứa "synthetic stores only". Thiếu điều kiện thì dừng,
không tính kết quả. Giữ khóa riêng trong máy ảo.

Làm theo ba khối lệnh trong [hướng dẫn](guest-moves.md) với quyền root trong
thư mục riêng mới. Đặt FIX là đường dẫn tuyệt đối đến tệp thực thi. Ban đầu
hai thư mục lampos-memory và lampos-eyes trống, quyền 0700, thuộc tài khoản
dịch vụ tương ứng. Dùng dữ liệu mẫu này thay mẫu thông thường. Dừng các tiến
trình ghi bộ nhớ và khuôn mặt trước từng khối lệnh. Khôi phục đúng tập dịch vụ
đã chạy trước khi gọi trình cập nhật. Dừng khi có lỗi.

Sau khi tạo mẫu, chạy migration-check và migrate rồi kiểm tra tình trạng
dịch vụ. Quên một người và thêm một ký ức cho người còn lại. Trước bản cập
nhật thường, chạy migrate-back với mã băm bản phát hành và cấu hình ban đầu.
Kiểm tra biên nhận hoàn tác, không còn công việc bị giữ, chỉ đích cũ hoạt
động và các dịch vụ cũ chạy tốt. Chụp lần cuối và chạy verify.

Cả năm lần phải thiếu cả hai tên ở phía đối diện, kể cả liên kết hỏng.
Mã băm có khóa ràng buộc số inode của hai thư mục trên cùng hệ thống tệp.
Dữ liệu từng người phải giữ nguyên khi chuyển. Người bị quên không còn ký ức hay mẫu khuôn mặt. Chỉ còn số thế hệ và dấu xóa bản ghi dịch vụ. Người
còn lại có thêm một ký ức. Mã băm khi chuyển về phải khớp với
lần ghi cuối. Chỉ chia sẻ số đếm và mã băm có khóa. Bỏ máy ảo sau khi thử.
