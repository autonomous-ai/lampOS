# Kiểm tra bản tái cấu trúc giọng nói

Tại thư mục gốc của kho mã trên phiên bản cần kiểm tra, chạy

```sh
python3 lampOS/tools/virtual-lamp/rebuild-proof.py
```

Dùng máy Unix có Python 3 và bộ công cụ Rust của dự án. Cargo biên dịch mã
hiện tại theo tệp khóa. Dùng bản mã sạch để tái hiện đúng mã phiên bản in ra.
Kết quả đạt gồm tám dòng JSON theo thứ tự và `PASS 8/8`. Mã thoát khác 0 nghĩa
là chưa đạt. Giữ lại lỗi đầu tiên và mã phiên bản.

Đèn ảo không cần giao diện. Actions và Schedule chạy với socket, kho dữ liệu
và bus riêng trong thư mục tạm. Chương trình kiểm thử chạy bộ máy Voice với
nhận dạng, câu trả lời của mô hình, tổng hợp giọng và thời điểm phát theo kịch bản.
Các bước gồm gọi đèn, đặt hẹn giờ, hỏi tiếp sau khi phát xong 19 giây, nói chuyện
trong phòng sau 21 giây, ngắt lời, yêu cầu dừng, xác nhận một lần và phát lời nhắc
đúng mã hẹn giờ. Lệnh dừng dùng tình huống nói chồng riêng. Cổng xác nhận dùng
lời đọc lại và câu đồng ý đã ghi nhận, không gửi tin nhắn. Trình kiểm thử chuyển
hẹn giờ cho Voice đúng hạn theo đồng hồ ảo, kiểm tra câu báo hết giờ, âm thanh
và trạng thái hoàn tất. Phép thử không đo độ trễ của micrô và loa thật hay
kiểm tra toàn bộ trình giám sát thiết bị.

Actions dùng thư mục riêng `output-caps` (0700) trong thư mục tạm. Trình kiểm tra truyền đường dẫn bằng `--caps-dir`.
