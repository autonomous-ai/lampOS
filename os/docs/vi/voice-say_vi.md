# Yêu cầu đèn nói qua bus

[English](../speaking-first.md#asking-on-the-bus-10152)

Khi dịch vụ nói và bus đang chạy, tác vụ `voice/say` (`lamp_msgs/Say`)
nhận một câu qua [dịch vụ riêng tư](bus-services_vi.md). Dùng
`lamp_bus::action::Client::new_private` và giữ nguyên mã lần gọi khi thử lại.
Ví dụ về nội dung yêu cầu
`{"skill":"timer","text":"Hết giờ rồi.","priority":6,"expires_in_ms":30000}`.
Nhân hệ điều hành xác định dịch vụ và người dùng gửi yêu cầu. Tác vụ nhận
ghi chú, văn bản (kể cả lời đọc nguyên văn và lời của kỹ năng tự tạo),
trích dẫn và câu trả lời của trợ lý. Lệnh điều khiển, tệp âm thanh và luồng
âm thanh vẫn đi qua socket. Các chương trình hiện có vẫn dùng `say.sock`
kể cả khi tác vụ không khởi động được.

Hai đường dùng chung giới hạn 16 yêu cầu, hàng đợi, thứ tự ưu tiên, quy
tắc và loa. Bên gửi nhận mã yêu cầu trong phản hồi riêng khi được chấp nhận.
Trạng thái công khai liệt kê các mã đang xử lý. Sự kiện `begun` ghi thời điểm
bắt đầu lượt nói (`at_us`), có thể sớm hơn âm thanh đầu tiên. Kết quả là
`succeeded` khi đã nói, `cancelled` khi đã dừng theo yêu cầu của bên gửi,
hoặc `failed` kèm mã lý do cố định. Sự kiện công khai không chứa lời nói hay
văn bản lỗi tự do. Chỉ dịch vụ và người dùng đã gửi mới có quyền hủy.
Giọng nói chờ hàng đợi hoặc loa kết thúc trước khi xác nhận đã dừng.
