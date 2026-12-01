# Giọng mở đầu trong cửa sổ hội thoại

`LAMP_WINDOW_SAME_VOICE=on` là thử nghiệm, mặc định tắt, chỉ áp dụng cho
`LAMP_SIMPLE_CALL` trên tuyến second duy nhất, cần đường `LAMP_ATTENTION`
và cấu hình `LAMP_SAME_VOICE_MODEL`. Trong cửa sổ 20 giây hiện có, câu
không gọi đèn chỉ bị giữ khi điểm cosine với giọng mở đầu nhỏ hơn 0,30.
Điểm bằng hoặc lớn hơn 0,30, câu quá ngắn, hoặc không có dấu giọng đều giữ
cách trả lời hiện tại. Lời gọi do bộ phát hiện tên xác nhận, chạm đầu, lượt
máy tính và lượt do đèn khởi tạo vẫn được ưu tiên. Câu được giữ để xử lý
sau cũng phải qua cùng điều kiện; thời gian mang tiếp lời gọi 15 giây
không vượt qua được quyết định giữ trong cửa sổ.

Tham chiếu luôn là giọng của người mở đầu, không học thêm từ các câu tiếp
nối. Lời gọi mới thay thế tham chiếu, kể cả khi giọng mới chưa xác định.
Thay đổi riêng tư, dừng, lượt đèn tự mở, từ chối, sự kiện xóa bộ nhớ đã
được xác thực và hết hạn xóa bộ nhớ mới này. Cụ thể, `Did::Stopped` xóa
ngay khi dừng bằng lời; dừng bằng tay/chạm đầu xóa trước câu tiếp theo,
hoặc khi hết hạn nếu sớm hơn. `WentQuiet` chỉ rút ngắn hạn lời nói vì sự
kiện này còn biểu thị kết thúc lượt bình thường.
Điều đó không thay đổi thời hạn trả lời hiện có; khi thiếu tham chiếu,
đèn vẫn trả lời như trước. Kết quả tính toán muộn không được phục hồi
tham chiếu đã hết hạn hoặc thuộc lượt trước.

Việc suy luận dùng tiến trình CAM++ cục bộ hiện có và không chặn quyết
định trả lời. PCM và dấu giọng chỉ đi qua pipe giữa các tiến trình trên
thiết bị; tính năng này không ghi chúng vào tệp, gửi qua mạng, đưa lên
bus, đăng ký danh tính, bộ nhớ hay dịch vụ. Trước khi xác nhận lời gọi,
chỉ giữ tối đa một đoạn âm thanh có giới hạn trong RAM, chưa tạo dấu giọng.
Trong hội thoại, giữ tối đa bốn dấu giọng của câu và một tham chiếu mở đầu.
Mỗi đoạn tối đa 1,8 giây ở 16 kHz: 0,3 giây trước lời nói và 1,5 giây lời
nói. Câu ngắn hơn, bắt đầu chồng lên tiếng đèn/âm báo, mô hình chưa sẵn
sàng, bận hoặc lỗi đều được xem là chưa xác định và không làm giữ câu.

Thời hạn là cuối lời đèn cộng 20 giây; ngắt lời có thể rút ngắn hạn.
Kiểm tra trước mỗi lần đọc/nhận và ở nhịp worker danh định 2 ms, kể cả khi
rảnh. Sau hạn, dấu giọng không còn được dùng; giải phóng ở nhịp kế tiếp
nếu lịch chạy bị chậm. Người gọi chưa nhận được câu trả lời có hạn tạm
20 giây. Mô hình cục bộ có thể tiếp tục được nạp sẵn. Sự kiện xóa bộ nhớ dùng bộ
đọc đã xác thực hiện có, tối đa tám sự kiện mỗi lần, chu kỳ 500 ms; không
giữ mã định danh người trong bộ nhớ của tính năng này.

Mục tiêu phần so sánh đã có dấu giọng trên máy chủ là dưới 1 ms cho lần
đầu và các lần lặp. Kiểm thử giả lập xác minh quy tắc và vòng đời, không
đại diện cho độ chính xác nhận giọng. Đánh giá suy luận thật phải có mười
câu tiếp nối khác nhau cho mỗi giọng tổng hợp; số nhận nhầm là giọng khác
phải bằng 0/10 cho từng giọng. Kết quả âm thanh tổng hợp không thay thế
phép đo qua mic của đèn.

PR có thể được đẩy lên và đọc, nhưng không được vào train. Cần A/B xen kẽ
trên dbda sau cặp #9216, đo lỗi mỗi giờ, giữ nhầm cùng người, độ phủ dấu
giọng và độ trễ, rồi có sự đồng ý của chủ sản phẩm. Thay đổi này không
cài đặt hoặc bật công tắc trên đèn. Xem [bản tiếng Anh](../window-same-voice.md)
để biết đầy đủ hợp đồng và giới hạn.

Đánh giá tổng hợp ngày 1/12/2026: Daniel và Samantha, tốc độ 185, mỗi giọng
một câu mở đầu và mười câu tiếp nối khác nhau. Với cả cắt sớm 1,8 giây,
toàn câu và ví dụ TurnDetector hiện có, mỗi giọng có 0/10 nhận nhầm thành
giọng khác và 10/10 so sánh với giọng đối diện dưới 0,30. Không thiếu dấu
giọng trong 22 câu. Đây là bộ câu mới, không phải bản phát lại chính xác
của Fifth. Mô hình cắt sớm nạp trong 1.801 ms, suy luận mỗi đoạn 72–141 ms
(trung vị 93,5 ms) trên Intel Mac; không phải độ trễ của đèn. Tiến trình
riêng tăng chi phí CPU/RSS cần được đo trong A/B trên dbda. Các hash,
điểm số và giới hạn nằm trong [biên bản](../verification/window-same-voice/synthetic-inference.json).
