# Chặn nhánh Sure khi câu hiện tại gọi tên khác

Thuộc #9660. `LAMP_NAME_SURE_LINE_VETO=on` chỉ hoạt động trên tuyến thứ hai
khi `LAMP_NAME_WORDS=on` và `LAMP_SIMPLE_CALL=on`. Mặc định tắt; chỉ giá trị
chính xác `on` bật tính năng. Không thay đổi unit sản phẩm hoặc ngưỡng điểm.

Sau khi quy tắc hiện tại trả về `Sure`, chỉ từ chối lần nghe tên đó nếu câu
gốc đã có của **cùng request** mang lớp `GreetingAnotherName`. Lớp hiện tại cũng bao gồm "Hey can you help"
và "Hello there"; không chứng minh đó là tên người. Khi bật có thể từ chối
lời gọi thật thuộc lớp này. Không sửa bộ phân loại. Nhật ký ghi
`path=sure_another_name`, chỉ lớp và số liệu, không lưu lời nói. Thiếu câu,
câu thuộc request khác, lớp `Other`, cách gọi Lamp có giọng địa phương và
mọi kết quả không phải Sure giữ nguyên. `OK Lamp` vẫn được từ chối trước.
Không dùng bản đọc đoạn âm thanh để chặn; không thêm STT, I/O, khóa hoặc
thời gian chờ. Câu gốc được ghi nhận trước khi ghép tiền tố hoặc sửa tên.

Đây là từ chối **một lời gọi tên mới**, không chặn quyền trả lời đã có từ
cuộc hội thoại, lời gọi gần đây, chạm đầu, lượt mở từ máy tính, lượt của đèn
hoặc lời gọi yên tĩnh được chuyển tiếp. Vì vậy `no call` không tự chứng minh
đèn đã bỏ qua câu nói. Cache một câu vẫn được thay bằng câu mới; vòng đời
request, quyền riêng tư và kiểm tra đầu ra vẫn thuộc engine hiện tại.

Phát lại dữ liệu lớp/số đã xem trước đây giữ nguyên kết quả của 400 câu
được gắn nhãn gọi: **345/400 được nhận trước và sau**, không phải nhận đủ
400 câu. Câu không gọi được nhận giảm **24/400 xuống 23/400**, chỉ đổi 0239.
Nửa vốn được giữ lại: **182/209 không đổi**, **11/206 xuống 10/206**. 61 mẫu
không có câu giữ nguyên kết quả quiet đã lưu; không kiểm tra quyền chuyển
tiếp trực tiếp. Đây là phát lại phục vụ phát triển, không phải xác thực
mới hay điểm mục tiêu.

Mục tiêu: không thêm chờ hoặc mạng; chi phí CPU tăng p99 dưới 100 us, tối đa
dưới 1 ms. Chưa đo độ trễ trên đèn, STT chậm, lần dùng đầu, lượt lặp hoặc
đầu ra âm thanh. Cần lượt kiểm tra trên đèn được cho phép riêng, có cùng
điều kiện và chứng cứ build/switch/request/lớp gốc/kết quả/đầu ra.

[Hợp đồng tiếng Anh](../name-sure-line-veto.md).
