# Giữ nguyên lượt nói gần nhất cho yêu cầu chat tiếp theo

Cập nhật ngày 8 tháng 12 năm 2026. Mã nguồn: `crates/voice/src/thread.rs`,
`thread/recent_turn.rs` và `second_provider/worker.rs`.
[Bản tiếng Anh](../conversation-thread.md).

Bản trích lưu trong tệp, nhật ký và bản tóm tắt vẫn giữ giới hạn 300 byte cho
người nói, 400 byte cho câu trả lời. Riêng tuyến thoại thứ hai giữ thêm trong
RAM một lượt người dùng đã được chấp nhận và một lượt vừa được trả lời; mỗi
mục tối đa 4.096 byte UTF-8. Mục vừa được trả lời thay thế đúng thông điệp lịch
sử của nó trong yêu cầu chat tiếp theo. Nhờ vậy, đoạn văn người dùng cung cấp
không bị cắt giữa chừng ở byte 300 trước khi họ hỏi về phần cuối.

Mục được gắn với mã yêu cầu, lượt trao đổi và phạm vi người nói. Quy tắc chọn
lịch sử, lời nói chung trong phòng và bản tóm tắt vẫn được giữ nguyên. Một lượt
được trả lời mới thay thế mục cũ, kể cả khi đổi người. Chat không dùng mục quá
10 phút. Dừng hoặc kết thúc hội thoại, yêu cầu quên, tải lại lịch sử, rút lại hay
cắt câu trả lời, và lượt đọc dịch vụ riêng tư đều xóa phần mở rộng. Khởi động
lại không khôi phục phần này từ tệp. Mã và tài khoản đăng nhập được lọc trước
khi giữ lại. Không thêm dữ liệu trên đĩa, yêu cầu dịch vụ, bộ hẹn giờ hay worker.

Khoảng trắng được chuẩn hóa. Nếu vượt giới hạn, phần đầu được cắt tại ranh giới
UTF-8 và thêm `[remaining words omitted]` trong cùng ngân sách 4 KiB. Phần bị
bỏ không được coi là một đoạn văn đầy đủ. Giới hạn lớn hơn chỉ áp dụng cho mục
chat gần nhất trong RAM, không áp dụng cho cả 12 lượt trao đổi hay bộ nhớ bền vững.

Kiểm thử cục bộ kiểm tra nội dung yêu cầu gửi tới model, cách ly người nói,
thời hạn, ngắt/hủy, giới hạn tệp và lịch sử thường, cùng văn bản Unicode quá dài.
Chi phí ghép lịch sử trên máy tính được đo riêng với thời gian phản hồi dịch vụ.
Mục tiêu thử nghiệm phát triển theo cặp: trung vị từ đầu vào đến văn bản trả lời
đầu tiên không tăng quá 10%, đồng thời báo cáo p90. Chưa xác minh độ trễ âm thanh
trên đèn hoặc mức cải thiện chất lượng câu trả lời.

## Tên dùng trong cấu hình mới

`pai-voice` dùng `PAI_CLOCK` cho dòng thời gian và `pai-gemini` cho kết nối
với nhà cung cấp. `PAI_CONVERSATION_ROOM_LINES_TOLD` cho phép đưa lời trong
phòng vào ngữ cảnh. `PAI_CONVERSATION_LAMP_LINES_TOLD` áp dụng cho lời đèn
tự nói. `PAI_LAMP_LINES_OWNER` gắn lời đó với người nhận.

`PAI_CONVERSATION_SUMMARY` bật bản tóm tắt. `PAI_HISTORY_AFTER_NOTE` tránh
kể lại các lượt đã có trong bản tóm tắt. Nếu đặt `PAI_THREAD_FILE` hoặc
`--thread-file`, dịch vụ có thể đọc lại lịch sử ngắn khi khởi động lại.
Đặt lại đèn sẽ xóa thư mục `/run/pai-voice`. Tệp lịch sử không lưu phần
mở rộng 4 KiB của lượt chat gần nhất.
