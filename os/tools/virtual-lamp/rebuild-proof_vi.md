# Kiểm tra bản tái cấu trúc giọng nói

Tại thư mục gốc của kho mã trên phiên bản cần kiểm tra, chạy

```sh
python3 os/tools/virtual-lamp/rebuild-proof.py
```

Dùng máy Unix có Python 3 và bộ công cụ Rust của dự án. Cargo biên dịch mã
hiện tại theo tệp khóa. Dùng bản mã sạch để tái hiện đúng mã phiên bản in ra.
Kết quả đạt gồm mười sáu dòng JSON (13a và 13b tính chung) theo thứ tự và `PASS 15/15`. Mã thoát khác 0 nghĩa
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

## Các bước 10–15 (#10529)

10. Khi trả lời chậm, đèn phát đúng một âm báo chờ tại 1,5 giây và không báo sau khi bắt đầu trả lời.
11. Khi công cụ lỗi, đèn báo lỗi một lần và không xác nhận thêm.
12. Đèn lưu theo yêu cầu bằng lời, nhớ lại ở lượt sau và chỉ xóa mục đó khi người nói đồng ý rõ ràng.
13. Cả hai phần phải đạt theo [quyết định đã sửa](https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7747961917).
    - 13a. Lời nhắc đến hạn khi người dùng đang nói phải chờ một giây yên lặng, phát một lần và hoàn tất một lần.
    - 13b. Câu tùy chọn của kỹ năng phải chờ người dùng nói xong và yên lặng 15 giây, hoặc 60 giây sau cuộc trò chuyện. Câu dùng trong phép thử vẫn còn hiệu lực suốt khoảng chờ.
14. Khi bị ngắt lời, đèn dừng ngay trong lượt đó và câu trả lời tiếp theo biết đã dừng ở đâu.
15. Vuốt đầu khiến đèn đáp một lần mà không ngủ, còn giữ yên 3 giây khiến đèn ngủ.

Lỗi công cụ và phản hồi của mô hình theo kịch bản. Memory dùng kho trống
ở chế độ Days và socket riêng. Khi từ chối, cả hai mục phải còn nguyên.
Khi đồng ý, chỉ mục về chiếc ô bị xóa, mục mới hơn về xe đạp vẫn còn. Controls nhận mẫu cảm ứng ảo mỗi 10 ms.
Voice ghi nhận trạng thái ngủ và Skills tạo yêu cầu phát lời đáp khi được
vuốt đầu. Phép thử dừng ở yêu cầu đó, trước khi loa phát âm thanh.
Các bước độc lập vẫn chạy sau lỗi. Chỉ khi đạt tất cả mới in PASS.
