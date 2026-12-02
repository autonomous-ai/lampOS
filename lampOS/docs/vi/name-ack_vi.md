# Phản hồi không lời khi nghe tên đèn

#9315 là thử nghiệm mặc định tắt: đèn hơi ngẩng đầu và làm sáng vòng đèn
khi nghe tên với độ tin cậy đủ cao. Không thêm âm thanh, lời gọi mô hình,
yêu cầu chuyển giọng nói thành văn bản hay suy luận camera. Cửa sổ nối câu
2,5 giây, kiểm tra cùng người nói và thời điểm trả lời khi không có câu
tiếp theo giữ nguyên. Đây là dấu hiệu chú ý, không chứng minh câu nói đã
được chấp nhận, danh tính được xác định hay câu trả lời đã sẵn sàng.

Cần đặt `LAMP_NAME_ACK_NONVERBAL=on` trên Expression, Body và Voice.
Expression còn cần `LAMP_NAME_ACK_SCORE`: số hữu hạn lớn hơn 0 và không
quá 1. **Không có ngưỡng mặc định**. Thiếu ngưỡng hoặc giá trị không hợp lệ
thì không có phản hồi mới. Không unit sản phẩm nào bật thử nghiệm này.
Trước khi bật theo quyền đã được cấp, phải đánh giá ngưỡng trên bản phát
lại cuộc họp và hội thoại bàn làm việc, với đúng phiên bản mô hình tên.
Ngưỡng trong kiểm thử tổng hợp không phải khuyến nghị sử dụng. Yêu cầu:
không quá một lần ngẩng đầu sai mỗi giờ; báo cáo thêm tỷ lệ lời gọi thật
được phản hồi cho cả hai mô hình.

Expression dùng `name/heard` hiện có. Độ trễ nhận từ lúc phát bản tin phải
nhỏ hơn 100 ms, tổng tuổi từ lúc bắt đầu tên không quá 1.500 ms, gồm cả
thời gian truyền, và điểm đạt ngưỡng đã cấu hình. Từ chối nếu không thể
biểu diễn thời điểm bắt đầu trên đồng hồ cục bộ. Cần trạng thái Resting hoặc Listening đang giữ được
đầu vào, thông tin Voice và khớp còn mới; không tắt riêng tư, giữ lượt,
mất mạng, tập trung, tạm dừng, ngủ hoặc đang phát tiếng đèn. Không giữ phản
hồi chờ đến khi sẵn sàng. Phiên/lượt mới, dừng, hủy hoặc mất điều kiện trên
xóa phản hồi.
Mất điều kiện được ghi nhận ngay khi nhận dữ liệu hoặc lệnh điều khiển,
kể cả khi trạng thái sẵn sàng trở lại trước khung vẽ tiếp theo. Thông tin
khớp mới sau khi bị kẹt không làm sống lại phản hồi đã mất bằng chứng còn hạn.
Cả thời điểm phát bản tin và bắt đầu nghe đều không được trước ranh giới liên quan:
lần nghe bắt đầu trước gián đoạn không được tạo phản hồi mới khi sẵn sàng
trở lại, kể cả khi chỉ kết thúc và phát bản tin sau khi trạng thái đã phục hồi. Lập kế hoạch trực tiếp còn cần lease `voice/privacy`
đầy đủ, còn mới, cho phép và khớp phiên bộ điều khiển hiện tại. Chỉ mở công
tắc vật lý, bị phần mềm từ chối, lease hết hạn hoặc thiếu bên phát riêng tư
đều không cấp quyền cho phản hồi mới. Quy tắc riêng tư cũ cho ban đêm và
chạm đầu không đổi.

Bên phát tên dùng đồng hồ riêng của tiến trình, nên bộ chuyển đổi hiện có
tính tuổi bản tin bằng giờ thực. Thử nghiệm còn từ chối dấu thời gian ở
tương lai, mất bản tin, bên phát khởi động lại và nguồn khác `name`.
Bộ lọc bổ sung chỉ áp dụng cho phản hồi mới, không bỏ bản tin của đường xử lý ban đêm hiện có.
Đây là lần nghe đã kết thúc, có thể trễ tới 800 ms sau lần đầu vượt ngưỡng,
không phải tín hiệu sớm `name/rising`. Tín hiệu sớm hay log điểm đỉnh đã
làm tròn đều không đủ để xác nhận ngưỡng hoặc mục tiêu 300 ms từ cuối lời gọi.

Biên độ tăng êm trong 100 ms, giữ 200 ms rồi giảm trong 300 ms. Chỉ cộng
tối đa -0,035 radian vào góc gật đầu để hơi ngẩng lên; không tạo động tác
quay ngang, nghiêng hay cánh tay. Các lần nghe lặp được gộp trong 2.500 ms
từ lần được chấp nhận. Body vẫn áp dụng lease, giới hạn chuyển động,
tốc độ/tải/nhiệt và quyền ưu tiên hiện có. Khi bật thử nghiệm, Body không
đăng ký đường liếc theo tên cũ không có ngưỡng này, kể cả khi thiếu cấu
hình điểm. Khi tắt, đường cũ không đổi.

Bản tin tên không có hướng âm thanh. Mục tiêu nhìn hợp lệ hiện có vẫn
chịu trách nhiệm cho việc quay về phía người trong ảnh; một khuôn mặt
không tự chứng minh ai đã gọi. Không có mục tiêu hợp lệ thì chỉ ngẩng đầu,
không đoán hướng hoặc quét phòng. Giữ nguyên điều kiện ảnh ổn định.

`ExpressionBody.name_ack` và `ExpressionLight.name_ack` là các trường tùy
chọn hữu hạn trong 0..1. Động tác ngẩng đầu **không** nằm trong offsets
thông thường, nên Body cũ không thể áp dụng nhầm. Bộ nhận được bật rõ ràng
trong Body kiểm tra độc lập quyền microphone hiện tại, định danh Voice và
hạn dùng trước khi cộng góc gật sau phân xử tạm dừng, ngủ, rút điện và
lease điều khiển cục bộ. Vòng servo báo liệu phân xử cử chỉ và bảo vệ cơ
khí có cho phép phản hồi hay không; một bước bị chặn hủy phản hồi trước
lần nhận tiếp theo. Phản hồi cục bộ bao gồm cả khớp vừa được phát hiện kẹt
ngay trong bước đó, trước khi tín hiệu mới có thể đổi mục tiêu dùng để
nhả trạng thái giữ. Phản hồi này không được serialize. Các giới hạn
chuyển động vẫn áp dụng.
Bên phát cũ bỏ qua trường này; bên đọc cũ không dùng nó. Thiếu trường nghĩa là
không có phản hồi mới. Giữ nguyên face, brightness và cài đặt ánh sáng
lâu dài. Bộ nhận chuyên biệt trong Voice chỉ áp dụng phản hồi khi Voice
và quyền xuất phù hợp còn mới, lease còn hạn; vẫn tuân thủ riêng tư,
tắt đèn/độ sáng của người dùng, giới hạn chớp và tín hiệu ưu tiên cao hơn.
Kế hoạch đã phát không phải bằng chứng cơ cấu chấp hành đã chạy. Trường
mới không cấp quyền đầu vào, danh tính, bộ nhớ hay ghi đèn.
Sau khi hủy, chỉ khung thông thường được phát sau mốc hủy với quyền hợp
lệ mới cho phép nhận một phản hồi mới tiếp theo. Khung thông thường đã
lưu không thể mở lại đầu ra; biên độ bằng 0 của phản hồi đang chạy không
phải khung thông thường.

Khi bật thử nghiệm, Voice phát thời gian Expression với định danh boot
của bộ điều khiển hiện tại. Vòng đèn yêu cầu đúng định danh đó trong cả
thời gian và lease ánh sáng, rồi kiểm tra kênh quyền riêng của nó. Khi
tắt, cách đặt tên phiên theo invocation/lần khởi động giữ nguyên. Sau
một hội thoại kết thúc, trạng thái nghỉ mới và sẵn sàng có thể đáp lại
lời gọi mới, không phát lại phản hồi của lượt cũ. Bên phát khởi động lại
cần bộ đọc mới. Bộ đọc vòng đèn lấy hai giá trị kế hoạch mỗi 20 ms ngoài
vòng vẽ. Khi bật chạm đầu, nó còn đọc trạng thái bàn tay và ghi nhớ từng
lần giữ đã thấy, kể cả khi nhả trước lúc vẽ. Ưu tiên face thực tế (gồm
phản hồi bàn tay) hủy phản hồi ở cả hai đường vẽ. Body có worker riêng
đọc ba giá trị: kế hoạch thân, tiến trình
Voice và quyền microphone. Cả hai vòng xuất không đọc tệp hay chờ mutex
cho phản hồi này. Dữ liệu của bộ đọc bị kẹt bị từ chối sau 60 ms; Body còn
kiểm tra hạn lease microphone tối đa 50 ms ngay lúc xuất. Mỗi tiến trình
chỉ có tối đa một bộ đọc phản hồi riêng. Khi hủy, gửi tín hiệu dừng không
chờ I/O; từ chối bộ thay thế cho đến khi bộ cũ thực sự thoát. Khi bên phát,
bộ điều khiển hoặc planner khởi động lại, bộ đọc bị khóa suốt vòng đời,
kể cả khi khung mang định danh cũ đến trễ.

Mục tiêu: thấy vòng đèn đổi sáng **và đầu bắt đầu chuyển động trong 300 ms
từ cuối âm thanh lời gọi**, không phải quay xong. Tách thời điểm nhận tên,
khung kế hoạch, lệnh áp dụng vòng đèn/servo và chuyển động quan sát được.
Ngân sách thành phần: thêm không quá 1 ms mỗi bước lập kế hoạch và 100 ms
từ nhận tên đến đầu ra áp dụng đầu tiên. Đây là mục tiêu chưa được đo
trên đèn, gồm lần đầu, lặp lại và phụ thuộc chậm/hỏng. Chưa đo điện năng
và tiếng motor. Trạng thái có kích thước cố định; dùng vòng lập kế hoạch
20 ms và đường xuất vòng đèn có giới hạn.

Đo ghép cặp tắt/bật: lời gọi riêng và câu hỏi sau 0/0,3/1,2/2,4 giây;
thêm gọi lặp, hai người/không thấy mặt, TV/tiếng vọng, cloud chậm, riêng tư,
ban đêm và motor bị chặn. Báo cáo p50/p90, tỷ lệ cả hai dấu hiệu trong
300 ms, bỏ sót, phản hồi sai/giờ, mẫu đủ điều kiện và tổng mẫu, cùng độ đúng
hướng khi có mục tiêu. Hỏi người dùng có thấy đèn đáp lại trước khi phải
gọi lại không; ghi mức tự nhiên và số lần gọi lại. KR3 vẫn là cuối câu hỏi
đến đầu âm thanh trả lời; lời đáp cho lời gọi riêng là nhóm riêng. Không
tuyên bố giảm 2,2 giây độ trễ lời nói. Nói đè, mất câu nối và chuyển động
không mong muốn là tình huống xấu. Cần buổi thử giọng thật tại bàn trước
khi bật.

[English](../name-ack.md).
