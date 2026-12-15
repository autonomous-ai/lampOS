# Sự kiện gọi dịch vụ

Khi có `--bus-root`, mỗi yêu cầu tạo ra câu trả lời trên socket xóa dữ liệu
riêng của bộ nhớ phát một sự kiện `memory/forget_calls` kiểu
`lamp_msgs/ServiceCall` phiên bản 1. Sự kiện chỉ có ba số.

- `started_us` là thời điểm đồng hồ đơn điệu tính bằng micro giây khi máy chủ
  nhận đủ dòng hoặc xác định dòng quá dài.
- `duration_us` là thời gian từ lúc đó đến khi ghi xong câu trả lời hoặc ghi lỗi.
- `result` bằng 0 khi thành công, 1 khi từ chối, 2 khi lỗi lưu trữ và 3 khi
  ghi câu trả lời thất bại. Mã 3 được ưu tiên và không cho biết dữ liệu đã bị xóa hay chưa.

Thời gian chờ và yêu cầu dở dang bị bỏ qua mà không có câu trả lời không
được tính. Socket chính không phát sự kiện này. Sự kiện không chứa nội dung,
mã người hay tên ứng dụng. Luồng riêng của `lamp_ipc::service_call` phát theo
thứ tự từ hàng đợi 64 phần tử sau khi máy chủ gửi câu trả lời. Có thể mất
sự kiện khi hàng đợi đầy, tiến trình dừng hoặc bus lỗi. Khi đọc tiếp, luồng ghi nhật ký số sự kiện bị loại do hàng đợi đầy.
Không dùng số sự kiện
để kết luận đã xóa dữ liệu hay đã đếm đủ lượt gọi. `memory/forgot` vẫn là
thông báo riêng về việc xóa dữ liệu của một người.
