# Phát lời đáp của tác nhân

Khi dùng tác nhân cho cuộc trò chuyện, bộ cung cấp giọng nói thứ hai gửi
lời đã tiếp nhận đến bộ chuyển tiếp đúng một lần. Tác nhân quyết định câu trả
lời và cách gọi công cụ. Các tuyến khác vẫn xử lý hội thoại như trước. Lời
trích dẫn của tiện ích và lời nhắc đến hạn không có quyền gọi công cụ.

Trong `second_provider::answer`, yêu cầu đi thẳng tới
`second_provider/agent_reply.rs` trước khi tạo lượt hội thoại cục bộ.
Theo thứ tự các dòng OFF-ON-THE-AGENT-PATH của
[bản rà soát ngày 14 tháng 12](../cleanup-1214/old-rules-audit.md):

- 38–45. Không tự hỏi lại vì tên công cụ hoặc câu chờ, rút gọn câu trả lời,
  kết thúc sớm, giới hạn số lượt gọi, kéo dài thời gian chờ hay chèn lời báo.
- 46–51. Các quy tắc cục bộ về lưu, truy xuất, hẹn giờ và nhắc việc không
  thay đổi câu trả lời hay ép gọi công cụ.
- 52–65. Tác nhân xử lý việc chọn, tạo, thử lại và hủy kỹ năng, kể cả lời chờ.
- 66–74. Việc chuyển tác vụ, kết quả ứng dụng, kịch bản thiết lập, câu hỏi
  bị ngắt, yêu cầu nhìn và thẻ giọng nói không thay đổi lời đáp ở đây.

Có thể phát câu đầu khi luồng còn mở, hoặc sớm hơn theo số từ đã cấu hình.
Dấu câu, dấu ngoặc và ký hiệu danh sách được giữ nguyên. Khi nhận Done, phần
còn lại được phát. Hai tuyến dùng chung hàng đợi âm thanh, thứ tự phát, cơ chế
hủy, đo thời gian và kiểm tra quyền riêng tư. Lượt bị lỗi nếu nhận lệnh gọi
công cụ, thiếu Done hoặc một đoạn chưa chia vượt 64 KiB. Giọng nói không tự
gửi lại yêu cầu cho tác nhân.

Chạy `cargo test --locked -p lamp-voice --lib agent_reply` trong `lampOS`
để kiểm tra trên máy phát triển với bộ chuyển tiếp mô phỏng.

Trên tuyến này, lời nhắc đến hạn được đọc trực tiếp sau khi kiểm tra dữ liệu,
quyền phát và loại khỏi bộ nhớ. Đèn báo khi đọc lại. Lời nhắc muộn hoặc gộp
được giới thiệu là từ trước, không ước lượng độ trễ. Đèn đọc từng mục theo
thứ tự rồi kết thúc nhóm một lần. Nếu một mục không có âm thanh sau hai lần
thử, đèn báo lỗi thay vì đánh dấu cả nhóm đã phát xong. Không gửi lời nhắc
cho dịch vụ trò chuyện.

Trên tuyến tác nhân, đèn đọc trực tiếp lời trích dẫn đã được chấp nhận từ
tiện ích, tác nhân hoặc kỹ năng do người dùng tạo. Chỉ nội dung bên trong
khung gốc được đọc. Nội dung này không cấp quyền gọi công cụ, không đi vào
hội thoại hay bộ nhớ và không được phát tiếp khi bị ngắt. Khung sai bị từ
chối trước khi đọc. Nếu hai lần tổng hợp đều không có âm thanh, lượt bị lỗi.

Với lời trích dẫn và lời nhắc, luồng phải có âm thanh và kết thúc bình thường
trong giới hạn 20 giây âm thanh mỗi mục. Khi đã đủ số mẫu, sự kiện kế tiếp
cho biết luồng kết thúc hay vượt giới hạn. Đèn không phát mẫu dư. Nếu luồng
quá dài hoặc gặp lỗi khi đang phát, đèn báo lỗi, không phát lại mục đó,
không chuyển sang mục sau và không báo hoàn tất.
