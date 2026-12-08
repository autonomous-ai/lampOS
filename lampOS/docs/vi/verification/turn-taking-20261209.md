# Bộ ghi kiểm tra wait-words — ngày 9 tháng 12 năm 2026

Cho [#9680](https://github.com/autonomous-ai/lampOS/issues/9680). Fourth chỉ xây và
kiểm tra bộ chẩn đoán trên máy chủ. Fourth chưa chạy đèn, ghi âm thực tế, phát
âm thanh hay mô hình. Trước khi người vận hành chạy, cần KIT READ-OK của Tests,
sự đồng ý của người giữ đèn trên đúng SHA và PLAYING trên #8309.

## Bản đóng gói

`turn-taking-kit-20261209-v1.tgz`: 2.090.085 byte, 100 mục.
SHA256: `b1a693354b0257810e9f9c05583ac1f2152ba07a930aa5ee1ead218e2fe7bf4e`.
[artifact.json](../../verification/turn-taking-20261209/artifact.json) ghi khóa;
`CONTENTS.json` băm từng tệp nội dung. Gói nằm trong `.harness/` của Fourth.
Không đưa Python, tệp âm thanh hay bản ghi riêng tư vào Git. Gói chỉ chứa mã,
kiểm thử, thông tin phát hành/mã nguồn công khai, lời nói tổng hợp mới, kế hoạch
chuẩn bị và tài liệu; không có bản ghi hoặc lời nói thực của người dùng.

`PROTOCOL.md`, `LOCAL-COMMANDS.md`, `SCHEMA-NOTES.txt` và
`ENVIRONMENT-CONTRACT.txt` trong gói mô tả đầy đủ giao thức. Giải nén vào thư mục
mới, không dùng cache Python cũ. Lệnh chuẩn bị không truy cập đèn. Chỉ lệnh đọc
thiết bị hoặc chạy được chọn rõ ràng mới có tác động đó. Runner không đổi
systemd, âm lượng, tắt tiếng hay công tắc của nhánh thử.

## Các lượt và ràng buộc lúc chạy

Lịch: lamp-dbda, 07:30–08:30 GMT+7 ngày 9/12. Biên nhận thực tế lúc 07:25 phải
xác nhận bản 18439 hoặc 18503, với byte voice/name đang chạy và đã cài trùng
bản phát hành. Sáu tệp nguồn đã kiểm tra giống nhau giữa hai bản; điều này
không chứng minh danh tính tiến trình đang chạy.

Kế hoạch có 48 lần thử đầu tiên: 30 lượt No/Wait/cough (mỗi loại năm lần mỗi
nhánh), sáu lượt cảnh chính xác, mười lượt nói chuyện với người khác và hai
lượt đáp ngắn. Nhánh `on` chạy trước `words`. Không dùng lần thử lại để thay
lần đầu thất bại. Tệp ho và cảnh read-10/read-14/cc-01 còn thiếu được giữ null/
chưa chạy; không tạo vật thay thế. Đã tạo 13 tệp lời nói tổng hợp phục vụ phát
triển nhưng chưa phát. Bốn lần kiểm tra cấu hình build/nhánh đều giữ 16 lượt
bị từ chối vì thiếu tài sản.

Ngân sách trường hợp xấu nhất là 2.520 giây. Hai nhánh dùng chung giới hạn
50 phút, dừng tuyệt đối lúc 08:20 để còn thời gian khôi phục trong lịch đã đặt.
Nhánh thứ hai không đặt lại thời hạn. Lượt thiếu, muộn, phát dở và chưa chạy
vẫn nằm trong mẫu số.

Âm thanh chen vào được lên lịch một giây sau khi trình phát câu hỏi kết thúc,
cho phép trễ tối đa 80 ms. Phải thấy một yêu cầu đang chờ có chủ sở hữu, phiên
provider và endpoint rõ ràng; đầu ra hoặc tiếng báo đã xuất hiện sẽ chặn phát.
Ảnh chụp metadata vẫn có thể chậm hơn sản phẩm. Thời gian của trình phát không
phải thời điểm âm thanh đến mic; cần kiểm tra bản ghi độc lập cùng sai số để
xác định đầu vào và câu trả lời thực. Kiểm tra byte tài sản trước và sau mỗi lần phát.

Mỗi nhánh có biên nhận riêng về invocation/PID/kernel/build. Công tắc hiệu lực
và băm dòng lệnh phải khớp kế hoạch. Băm môi trường ổn định chỉ loại biến thử
và năm tên systemd rõ ràng: INVOCATION_ID, JOURNAL_STREAM, SYSTEMD_EXEC_PID,
WATCHDOG_PID, LISTEN_PID. Giá trị invocation/PID phải khớp tiến trình; băm toàn
bộ môi trường vẫn được giữ cho từng invocation. Mọi thay đổi khác chặn phép so
sánh. Khả năng reader words phải có trong metadata, không suy ra từ nhãn biến.

Người vận hành được phép chịu trách nhiệm cài nhánh và khôi phục. Chỉ thu bằng
chứng khôi phục sau khi ghi xong, không xác nhận trước. Bộ này chỉ đọc biên nhận
và quản lý các tiến trình ghi/theo dõi/phát do chính nó tạo.

## Kết quả và giới hạn

Đóng tài nguyên của worker và dọn nhóm tiến trình của supervisor là hai bằng
chứng riêng. `load_run` chỉ kết hợp khi biên nhận supervisor khớp byte worker
và manifest. Đây là nhóm cục bộ của bộ chạy, không phải kiểm tra nhóm tiến trình
ở xa. Follower từ xa có giới hạn thời gian riêng.

Metadata số giữ chủ sở hữu, phiên provider, candidate, chuỗi sự kiện và độ phủ
đồng hồ. No lấy lượt; Wait đứng riêng dừng câu trả lời mà không tạo yêu cầu mới;
ho/đáp ngắn phải giữ câu trả lời ban đầu. Muốn ghi nhận nhánh phần mềm cần đúng
thứ tự hủy/retirement và thời gian nguyên trên thiết bị. Bản ghi thừa sai dạng
hoặc thiếu bằng chứng vẫn giữ các lượt unknown. Kế hoạch thiếu/sai bị từ chối
toàn bộ vì không có mẫu số đáng tin.

Đánh giá riêng tư cung cấp khoảng thời gian đầu vào/câu trả lời, lời nói tiếp
tục và kiểm tra nghĩa, gắn với tài sản lưu giữ. Băm không chứng thực lời đánh
dấu. `SUPPORTED` chỉ là hỗ trợ nhánh phần mềm ngoại tuyến; kết luận thiết bị,
âm học và biên độ suy ra vẫn unknown. Không lấy mã thoát để cấp DEFAULT-ON hay
kết quả mục tiêu #9660.

Asker-first hiện chỉ ghi Keep nên dữ liệu bị chọn lọc. Kiểm tra nguồn xác nhận
không có luồng trace/audio hiện tại dựng lại đủ mọi cửa sổ đã gán nhãn. Giá trị
45 đơn vị/6 dB vẫn chưa đo. PM đồng ý PR observer chỉ ghi số trong
`LAMP_ASKER_FIRST=record` vốn mặc định tắt, hạn thứ Tư 18:00; thử có nhãn sau
khi được đọc. Bật on/cut-in là công việc riêng.

## Kiểm tra trên máy chủ

107 kiểm thử tổng hợp đạt, kể cả từ gói giải nén mới và băm 99 tệp nội dung.
Bốn kiểm thử dọn dẹp dùng giả lập cũ cũng đạt. Không chạy thiết bị/âm thanh thực
hay mô hình. Người đọc độc lập tìm bảy nhóm lỗi; bản sửa trả unknown cho 11
trace mâu thuẫn, giữ 48 lượt khi thiếu tài sản/bằng chứng và từ chối biên nhận
sai. 62 kiểm thử tập trung và bộ tái hiện độc lập đạt; thực thi runner/transport
ngoài phạm vi đọc đó. Lần đọc KIT cuối của Tests vẫn là cổng riêng.

[English](../../verification/turn-taking-20261209/README.md).
