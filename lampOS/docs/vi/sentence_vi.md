# Nhận biết câu khi nghe và nói đồng thời

`lamp-voice serve --turn-taking duplex` dùng chính sách trong
`voice/src/sentence.rs` cho cả dịch vụ sản phẩm và cấu hình do keeper tạo.
Trình mô phỏng và thiết bị đều dùng mốc im lặng dự phòng 600 ms của chế độ
song công mà không truyền `--end-silence-ms`.
Có thể đo các cấu hình khác khi phát lại trong thử nghiệm.

Tiến trình thứ hai phát Ready và trạng thái kết nối ban đầu trước khi
tạo âm thanh xác nhận dừng và hủy. Việc nghe không phải chờ hai âm này.

Tiến trình vẫn ghi nhận có người khác nói trong cuộc trò chuyện để kiểm tra
quyền riêng tư. Chỉ các bài kiểm thử lưu lịch sử phòng và người nói theo
từng câu để ghép các lượt nói riêng biệt.

Khi đã cấu hình tính năng quan sát bàn, yêu cầu “stop watching me” vẫn
được chuyển đến công cụ quản lý sự đồng ý ngay cả khi đèn đang nói hoặc
vừa nói xong. Lệnh “stop” đứng riêng vẫn ngắt lời đèn.

- Bộ thu âm, bộ nhận lượt và bộ nhận tên gọi so sánh số thứ tự cùng mốc
  thời gian gốc. Mất khối, thời gian lùi hoặc khoảng cách trên 50 ms sẽ
  ngắt lịch sử. Dữ liệu mới nhất phải dưới 100 ms. Bộ phát bỏ nửa gói còn
  lại khi bị gián đoạn. Khi phục hồi, hệ thống chờ đồng hồ tham chiếu chạy.
- Một vùng đệm giữ tối đa 160 khối liên tiếp, mỗi khối 10 ms. Trong đó có
  300 ms cơ bản, tối đa 300 ms thêm cho lời mở đầu nhỏ và 200 ms trước
  tiếng nói. Khoảng lặng hoặc thiếu bằng chứng hạn chế việc lấy thêm âm thanh.
  Lượt mới không phát lại âm thanh của lượt bị cắt hoặc chưa được trả lời.
  Bộ đệm chỉ lấy âm thanh sau khi lượt trước kết thúc. Lời gọi tên là một
  lượt riêng. Yêu cầu sau có lời, âm thanh và mốc bắt đầu riêng. Hệ thống
  nhận yêu cầu trong 15 giây từ lời gọi chưa được trả lời hoặc 20 giây từ
  lời đáp gần nhất đã phát ra.
- PlaybackMask so sánh âm thu với âm đang phát. Hệ thống thay tiếng vọng
  đã xác định bằng khoảng lặng trước khi nhận dạng, giữ nguyên thời gian và
  lời người nói xen vào. Khi xác nhận, hệ thống không xóa từ trong bản chép.
- Sau 200 ms im lặng, hệ thống có thể hỏi Smart Turn Fast. Nếu có ít nhất
  500 ms tiếng nói và kết quả chắc chắn, câu có thể kết thúc sau 400 ms.
  Mốc dự phòng là 600 ms. Khi chưa chắc hoặc câu chưa xong, giới hạn chung
  là 1.200 ms từ lúc bắt đầu im lặng. Nói tiếp sẽ đặt lại bộ đếm. Lời giới
  thiệu, từ đệm và câu dang dở không kéo dài thời gian chờ. Bộ nhận cuộc gọi
  xử lý ngữ cảnh chỉ có tên gọi.

Các bài thử `sentence`, `coordinator::tests::endpoint_session` và
`coordinator::tests::duplex` đo theo khối âm thanh. Cần thử riêng tiếng vọng
trong phòng, giọng vùng miền và độ trễ thiết bị.

Sự kiện chỉ gọi tên chặn xác nhận ghi kỹ năng trong lượt đó ngay cả khi bản chép lời dùng ngôn ngữ khác. Người dùng vẫn có thể xác nhận rõ ràng ở lượt sau.
