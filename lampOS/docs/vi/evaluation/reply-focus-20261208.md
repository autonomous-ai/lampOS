# Trả lời đúng trọng tâm: so sánh phát triển ngày 8 tháng 12 năm 2026

Thay đổi tiếp nối #9711 nhắm đến các lỗi về cách trả lời trong bộ 30 yêu cầu phát
triển của #9695. Hướng dẫn mặc định cho Voice, camera và Fast yêu cầu bắt đầu câu
trả lời kiến thức bằng đáp án, dùng mức độ chi tiết đúng với câu hỏi, sửa tiền đề
sai ngắn gọn và dựa trên thông tin nêu rõ trong đoạn văn được cung cấp. Vẫn đáp
ứng yêu cầu giải thích dài hoặc kể chuyện. Chỉ thay đổi lời hướng dẫn; không cắt
văn bản sinh ra, đổi luồng truyền, giới hạn token hay quyền dùng công cụ.

| Nguyên nhân đã quan sát | Số trường hợp | Cách xử lý |
|---|---:|---|
| Lượt nói gần nhất mất phần sau 300 byte | 5 | #9755: sửa lịch sử riêng, cần ROW trên thiết bị. |
| Thêm chi tiết không được yêu cầu | 4 | Thử lời hướng dẫn này; chưa khẳng định cải thiện. |
| Bỏ sót dữ kiện có sẵn trong đoạn văn | 1 | Thử lời hướng dẫn này; chưa chứng minh nguyên nhân hay hiệu quả. |
| Cụm mở đầu bị đứt | 1 | Giữ bằng chứng luồng; không khẳng định đã sửa cơ chế truyền. |
| Chỉ có tranh chấp đáp án tham chiếu | 2 | Chưa giải quyết; giữ nguyên tham chiếu và điểm. |

Một số lỗi lịch sử và diễn giải còn có tranh chấp tham chiếu. Không sửa đáp án
mong đợi để làm điểm tăng. Bộ 200 yêu cầu kiểm định giữ nguyên, không chạy lại.

So sánh lời hướng dẫn đã được đọc của #9711 với ứng viên mới bằng cùng worker
18217 trên máy chủ, bộ chuyển typed-STT và 30 yêu cầu phát triển riêng. Hai nhánh
cùng worker, cấu hình, model, trạng thái tạm độc lập và giới hạn hai luồng. Các
lượt chạy nối tiếp, luân phiên nhánh chạy trước. Mỗi câu hỏi có đúng một lần thử
đầu ở mỗi nhánh, không thay thế. Không bao gồm sửa lịch sử #9755 và không đại diện
cho build thực tế trên đèn. Giữ dữ liệu thô riêng tư.

Đo riêng từ lúc gửi đầu vào đến văn bản trả lời đầu tiên và đến khi kết thúc
lượt. Mục tiêu: trung vị đến văn bản đầu không chậm hơn quá 10%; báo cáo cả phần
đuôi phân bố. Không thêm I/O chặn hay tác vụ bất đồng bộ. Lỗi speech HTTP 401
khiến chưa đo được âm thanh và độ trễ trên thiết bị.

Lần baseline đầu bị từ chối vì file hướng dẫn có quyền 0644, trước khi có lượt
model. Đã sửa thành 0600, không đổi nội dung. Giữ lần đó là lỗi, không chạy lại;
phần tiếp tục bỏ qua bản ghi đã có và thu 59 lần thử đầu còn lại. Bằng chứng được
giữ tại `/tmp/third-9695-development-v3` trên máy thu.

Điểm chính giữ mọi lỗi trong mẫu số 30 mỗi nhánh. Góc nhìn chỉ xét văn bản dùng
bộ kiểm tra đã được đọc: đầu vào và câu trả lời khớp, transcript cuối thuộc đúng
lượt, generation-complete rồi turn-complete ở trạng thái idle, và xác nhận đã
thu hồi tiến trình khi cleanup phải cưỡng chế. Không biến cleanup lỗi thành
thành công hoặc chấp nhận bằng chứng thiếu. Người chấm độc lập đọc văn bản ẩn
nhãn; cả hai cách tính giữ 30 yêu cầu và các đáp án còn tranh chấp.

Đang thu dữ liệu và chờ chấm độc lập; chưa có cải thiện đo được. Chưa có kết quả
kiểm định, hai đèn, âm thanh hay sở thích của con người. Fast A/B đã niêm phong
của #9711 vẫn dùng ứng viên cũ; thử nghiệm riêng này không thay đổi lượt đó.
