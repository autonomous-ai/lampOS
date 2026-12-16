# Kiểm tra cập nhật và quay về trên máy ảo (#10966)

Chạy theo [hướng dẫn đầy đủ](guest-return.md) trên bản sao ARM64 cách ly,
chỉ dùng dữ liệu giả lập. Chụp lại bằng cùng phiên bản công cụ cho cả ba
bản A (sau di chuyển), B (bản cập nhật) và C (phát hành lại nội dung A với
số thứ tự lớn hơn). Kiểm tra chữ ký và tình trạng dịch vụ riêng trên từng bản.

Lệnh `guest_return.py capture` yêu cầu pai.target hoạt động, lampos.target
không hoạt động và pai-health.service đang chạy, được bật và nằm trong
Wants của pai.target. Báo cáo sức khỏe phải có dữ liệu. Chỉ lưu tên thành
phần đạt mức OK, không ghi thông báo chẩn đoán.

Lệnh `guest_return.py update A.json B.json C.json` so sánh từng bước.
Giữ nguyên danh sách đơn vị sản phẩm được bật và danh sách Wants của
pai.target trong phạm vi sản phẩm. Mỗi đơn vị đang hoạt động và mỗi thành
phần OK phải tiếp tục như vậy ở bước sau. Thành phần lỗi được phép phục hồi.
Kiểm tra các đơn vị sản phẩm đã ký, hai cổng tác tử và dịch vụ tạo thư mục
khởi động kỹ năng, pai.target, pai-setup-done.path, pai-region.path,
pai.slice, pai-parts.slice và pai-voice.slice. Cả hai truy vấn danh sách
đều nêu rõ pai.slice. Công cụ từ chối dữ liệu cũ thiếu phạm vi kiểm tra
này. Hãy chụp lại cả ba bước bằng phiên bản này. Không tính lỗi của dịch vụ ngoài sản phẩm. Giữ các bước
kiểm tra bản phát hành, quyền sở hữu kỹ năng và tình trạng trước di chuyển.
Bài thử chỉ đổi kỹ năng không thay thế bài kiểm tra chuyển dịch vụ.
