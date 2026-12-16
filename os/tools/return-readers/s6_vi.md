# S6 trên máy ảo dùng một lần

Chỉ dùng trên máy thử ARM64 Linux cô lập có dữ liệu giả, biên nhận và dấu
xác nhận. Biên dịch ví dụ guest-people riêng, giữ nguyên bản đã ký. Dừng
các tiến trình ghi trước mỗi nhóm thao tác. Dùng tài khoản sở hữu kho.
Không ghi đè danh sách khuôn mặt. Nếu có lỗi, bỏ bản sao máy ảo.

1. Thay mẫu mặc định bằng seed-memory và seed-eyes. Ghi nhận lampos.
2. Chạy tác vụ chuyển đổi đã ký, kiểm tra dịch vụ và sức khỏe. Ghi nhận pai.
3. Chạy forget-memory và forget-eyes trên pai. Ghi nhận pai.
4. Chạy replace-memory để xóa ký ức ban đầu của người còn lại theo mã,
   kiểm tra số lượng bằng 0 rồi thêm hai mục. Chạy reminder để đặt một lời
   nhắc hằng ngày cho người đó trong lịch trống. Ghi nhận pai.
5. Cho phép ghi lại, chạy migrate-back với cùng mã băm trước khi cập nhật
   thường, kiểm tra sức khỏe và biên nhận bản cũ. Ghi nhận lampos.

Dùng cùng khóa riêng 32 byte qua stdin cho mỗi lần ghi nhận. Ghép năm tệp
JSON theo thứ tự và đưa vào guest-people verify. Kiểm tra riêng inode thư
mục lịch khi hoàn tác và xác nhận đường dẫn cũ không còn liên kết. Trích
xuất riêng khi máy tắt các thư mục var/lib/lampos-{memory,eyes,schedule}
cùng tệp phụ SQLite. Chạy `python3 -B s6.py 21233 "$ROOT"` hoặc thay bằng
21434 đúng theo máy thử. Thư viện bản cũ mở bản sao tạm hai lần. Chỉ báo cáo
số lượng và mã băm có khóa. Phép thử kho không kiểm tra giọng nói. Kết quả
trên máy chủ riêng lẻ chưa đủ để xác nhận S6.
