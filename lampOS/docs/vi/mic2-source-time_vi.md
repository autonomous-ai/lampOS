# Đo độ trễ trả lời từ mic2

Lệnh `lamp-voice turn-times` in `source_to_first_write_ms` cho từng lượt. Hai giá trị là cận dưới và cận trên của thời gian từ khối âm thanh 10 ms cuối cùng mà bộ phát hiện còn nhận là lời nói đến lần đầu bộ phát nhận dữ liệu âm thanh. Khoảng này bao gồm cả thời gian đợi để quyết định người nói đã dừng. Nhật ký `local_endpoint` lưu khoảng thời gian thu khối đó trong `last_speech_capture_us`, tính bằng microgiây trên đồng hồ đơn điệu của đèn.

Tiến trình đang giữ mic2 đọc vị trí phần cứng từ chính thiết bị ALSA đang mở. Đường chuyển đổi tuyến tính đã kiểm tra ánh xạ 480 mẫu ở 48 kHz thành 160 mẫu ở 16 kHz. Nếu trình điều khiển chỉ trả về ước lượng DMA, đồng hồ bị gián đoạn hoặc thiếu cận thời gian, kết quả độ trễ là `null`. Trường `source_timed_turns` đếm số lượt có đủ hai cận. Số đo kết thúc ở lần ghi đầu tiên được chấp nhận; thời điểm người nghe thực sự nghe được âm thanh cần phép đo riêng.

Sau mỗi 6.000 khối, dòng `mic2 source clock` ghi số lần đọc, số khối hoàn chỉnh, số lần hỏi đồng hồ, số vị trí nguồn hợp lệ và số khối có đủ hai cận. Dòng này cũng ghi thời gian CPU của phần hỏi đồng hồ và của toàn bộ thao tác đọc, tính bằng nano giây. Dùng `journalctl -u lamp-voice -g 'mic2 source clock'` với tài khoản có quyền đọc nhật ký. [Tài liệu lệnh](../tools.md)
