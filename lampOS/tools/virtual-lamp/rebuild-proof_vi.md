# Kiểm tra bản tái cấu trúc giọng nói

Tại thư mục gốc của kho mã trên phiên bản cần kiểm tra, chạy

```sh
python3 lampOS/tools/virtual-lamp/rebuild-proof.py
```

Dùng máy Unix có Python 3 và bộ công cụ Rust của dự án. Cargo biên dịch mã
hiện tại theo tệp khóa. Dùng bản mã sạch để tái hiện đúng mã phiên bản in ra.
Kết quả đạt gồm chín dòng JSON theo thứ tự và `PASS 9/9`. Mã thoát khác 0 nghĩa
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

Bước chín, `name_pause_request`, đưa vào bộ phát hiện tiếng nói một tiếng gọi
“Lamp.” dài 400 ms, 900 ms im lặng rồi một câu hỏi dài 1 giây. Hai đoạn có
dấu âm thanh riêng. Mô hình giả lập đợi 500 ms sau khi nhận câu. Âm thanh
đưa vào nhận dạng và câu hỏi hiện tại gửi đến mô hình không được lẫn tiếng
gọi. Đèn chỉ được trả lời câu hỏi một lần và phải im lặng khi người dùng nói.
Nếu bước này lỗi, tám kết quả trước vẫn hiển thị.
