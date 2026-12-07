# Kiểm tra bus trên đèn bằng một câu thử

Đây là bước kiểm tra nguồn dữ liệu cho #9711, không phải chương trình A/B đầy đủ,
ROW trên thiết bị hay kết quả mục tiêu. Tests phải đọc đúng gói thực thi trước
khi PM chạy lệnh trong [OPERATOR.md](OPERATOR.md), ở khung giờ yên tĩnh đã được
cho phép. Fourth chưa dùng SSH, thiết bị, micro, phát âm thanh hay gọi mô hình.

Gói giữ nguyên loa và sản phẩm ở bản 18263 / e448501aa1. `speaker/audio` là âm
thanh máy tính gửi vào Voice, không phải câu trả lời. Không dùng mic1, không thêm
đường ghi âm, không sửa cấu hình hoặc khởi động lại dịch vụ. Tám topic được ghi:
`voice/heard`, `voice/said`, `voice/exchange`, `voice/timing`, `voice/playout`,
`voice/state`, `voice/turn`, `mic2/audio`.

Mac chỉ phát một câu hiệu chuẩn có sẵn. Micro của Mac và mô hình nhận dạng lời
nói không được mở. Bộ ghi phải nhận được khai báo các topic, khối mic2 và trạng
thái resting/listening còn mới trước khi phát. Điều này chỉ chứng minh đã đăng
ký và đang nhận dữ liệu, không chứng minh âm thanh nghe được. Giữ ba giây nền
trước câu thử và sáu mươi giây sau câu thử; không phát lại để che lỗi.

`voice/said` trên tuyến second gửi từng đoạn `finished:false`, rồi một đoạn rỗng
`finished:true`. Phải ghép đủ các đoạn theo thứ tự và cùng request. Đoạn cuối
không phải toàn bộ câu trả lời. Đây là chữ của provider, không phải bản ghi đúng
những gì đã phát qua loa. Thiếu đoạn, mất gói, đổi publisher, sai request/session,
bị hủy, hoặc có câu trả lời khác chồng lên thì kết quả là unknown.

`voice/state` và mic2 không có request; không được tự tạo trường này. Phải nối
bằng cửa sổ thời gian và bằng chứng liên tục. Mic2 nằm sau bộ khử tiếng vọng:
nó dùng để đối chiếu dạng sóng câu thử và ghi nhận âm thanh xuất hiện sau bằng
chứng phát. Âm thanh đó không chứng minh nguồn hay nội dung câu trả lời.

Bốn số đo được giữ riêng, không đổi tên:

| Trường | Ý nghĩa |
| --- | --- |
| `first_answer_audio_ms` | Từ cuối câu đến lúc provider chuyển khối âm thanh trả lời đầu tiên cho coordinator; số chính |
| Lịch mẫu đầu từ `voice/timing` | Thời điểm monotonic tuyệt đối; muốn tính độ trễ phải có gốc cuối câu được chứng minh trên cùng đồng hồ |
| `chat_first_ms` | Từ cuối câu đến sự kiện chat đầu tiên của vòng một, có thể không phải chữ |
| Âm thanh mic2 | Chỉ sự hiện diện theo thời gian, không phải thời điểm nghe thấy hay bằng chứng nội dung |

Không còn yêu cầu first text. Không lấy percentile của thời điểm tuyệt đối như
thể đó là độ trễ. `voice/playout` gồm các khoảng suy ra từ hàng đợi và có thể báo
trước đến 200 ms; không phải đo âm thanh trong phòng. Cùng bản và tuyến không
chứng minh độ trễ hàng đợi/thiết bị ở hai nhánh bằng nhau. Một câu preflight
không tạo ra p50/p90 cho A/B.

Thời hạn sẵn sàng là 10 giây, ghi từ xa 90 giây, mỗi topic tối đa 16 MiB. Dọn
nhóm tiến trình sở hữu có các bước 1/3/3 giây và 0,2 giây thu hồi. Chuyển tệp có
ngân sách 30 giây và giới hạn ghi bị nghẽn 10 giây. Worker Mac có hạn 170 giây;
supervisor ngoài dừng ở 180 giây rồi dọn trong tối đa 16,2 giây. Mất kết nối,
lệnh dừng, tín hiệu hoặc lỗi kiểm tra đều kích hoạt dọn. Thiếu biên nhận dọn
không được coi là đã dừng.

Tệp gốc ở thư mục riêng mới trên đèn; bản tải về được kiểm tra tên, offset,
kích thước và SHA-256. Chữ, PCM và cấu hình riêng không đưa lên GitHub. Chỉ báo
cáo số lượng, thời gian, trường thiếu và giới hạn. Binding thực tế, bản chạy,
boot, đồng hồ và mức loa được giữ và kiểm tra trước/sau; kiểm tra hai đầu không
chứng minh không có thay đổi tạm thời ở giữa.

178 phương thức kiểm tra host đạt trong 18,951 giây ở nice 10. Các kiểm tra
dùng dữ liệu tổng hợp và phụ thuộc mô phỏng. Chưa kiểm tra
bus thật, Linux trên đèn, phát câu thử hay dọn từ xa. Sau khi Tests đọc gói, PM
chạy preflight rồi các bên đánh giá dữ liệu. Profile nhiều câu và helper v4 vẫn
cần đọc riêng, giữ các kiểm tra owner/provider và hủy đã có. Trạng thái
`bus_contract_observed` không phải ROW PASS hay kết quả mục tiêu. Các gói #9715
và #9722 đã được duyệt không thay đổi; Python và âm thanh vẫn chỉ lưu cục bộ.
