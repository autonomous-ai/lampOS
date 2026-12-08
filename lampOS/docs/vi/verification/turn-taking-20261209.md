# Bộ ghi kiểm tra wait-words — ngày 9 tháng 12 năm 2026

Cho [#9680](https://github.com/autonomous-ai/lampOS/issues/9680). Fourth chỉ xây và
kiểm tra bộ chẩn đoán trên máy chủ. Fourth chưa chạy đèn, ghi âm thực tế, phát
âm thanh hay mô hình. Trước khi người vận hành chạy, cần KIT READ-OK của Tests,
sự đồng ý của người giữ đèn trên đúng SHA và PLAYING trên #8309.

## Bản đóng gói

`turn-taking-kit-20261209-v4.tgz`: 2.788.351 byte, 158 mục.
SHA256: `9e522eec2c8170d1e586759bac271700263366a5254cb3b46b02e8638e1c208c`.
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
xác nhận bản 18572 theo lịch, với byte voice/name đang chạy và đã cài trùng
bản phát hành. Ràng buộc 18439/18503/18533 được giữ để tái hiện, không cho phép tự
đổi build đã đặt. Sáu tệp nguồn giống nhau giữa cả bốn bản; điều này không
chứng minh danh tính tiến trình đang chạy.

Kế hoạch có 48 lần thử đầu tiên: 30 lượt No/Wait/cough (mỗi loại năm lần mỗi
nhánh), sáu lượt cảnh chính xác, mười lượt nói chuyện với người khác và hai
lượt đáp ngắn. Nhánh `on` chạy trước `words`. Không dùng lần thử lại để thay
lần đầu thất bại. Tệp ho và cảnh read-10/read-14/cc-01 còn thiếu được giữ null/
chưa chạy; không tạo vật thay thế. Giữ nguyên 13 tệp lời nói tổng hợp từ v2; không tạo
hay phát thêm cho bản thay thế. Tám lần kiểm tra build/nhánh đều giữ 16 lượt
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
sánh. Khả năng reader phải xuất hiện đúng một lần trong phiên mới trước khi
phát setup và candidate: true cho words, false cho on. Nhãn biến không thay
thế bằng chứng này. Thiếu turn của provider hoặc endpoint trước admission sẽ
chặn phát. Profile từ chối ASKER_FIRST=on và CUT_IN_NEAR_ASKER=on trước khi
capture, kể cả khi băm hợp lệ. Record có sẵn được giữ nguyên ở cả hai nhánh;
bộ này không tự đổi các công tắc đó.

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
thứ tự hủy/retirement và thời gian nguyên trên thiết bị. Tail có âm thanh chỉ
hợp lệ với user_interrupted và successor thực đầu tiên được nhận sau khi hủy,
với cancel <= authority-issued <= tail start. Phải có trường authority riêng,
không thay bằng giờ admission. Tail của Take không chứng minh spoken Stop.
Live idle dùng cùng điều kiện: Take đã nghỉ hoàn toàn và đủ bằng chứng cho
phép lượt tiếp theo; âm thanh chưa rõ trạng thái sẽ chặn lượt đó. Bản ghi thừa sai dạng
hoặc thiếu bằng chứng vẫn giữ các lượt unknown. Kế hoạch thiếu/sai bị từ chối
toàn bộ vì không có mẫu số đáng tin.

Đánh giá riêng tư cung cấp khoảng thời gian đầu vào/câu trả lời, lời nói tiếp
tục và kiểm tra nghĩa, gắn với tài sản lưu giữ. Băm không chứng thực lời đánh
dấu. Setup phải khớp pending owner, phiên provider và admission sequence mà
runner đã giữ. Candidate của setup khác candidate chen vào sau đó. Scorer kiểm
tra mốc trình phát và clock brackets của capture với quy tắc thời gian và cửa
sổ đánh giá. Không dùng lượt cũ trong cùng invocation để thay lượt đã chạy.
`SUPPORTED` chỉ là hỗ trợ nhánh phần mềm ngoại tuyến; kết luận thiết bị,
âm học và biên độ suy ra vẫn unknown. Không lấy mã thoát để cấp DEFAULT-ON hay
kết quả mục tiêu #9660.

Asker-first hiện chỉ ghi Keep nên dữ liệu bị chọn lọc. Kiểm tra nguồn xác nhận
không có luồng trace/audio hiện tại dựng lại đủ mọi cửa sổ đã gán nhãn. Giá trị
45 đơn vị/6 dB vẫn chưa đo. PM đồng ý PR observer chỉ ghi số trong
`LAMP_ASKER_FIRST=record` có sẵn, hạn thứ Tư 18:00; thử có nhãn sau
khi được đọc. Bật on/cut-in là công việc riêng.

## Kiểm tra trên máy chủ

V4 chỉ thêm pin phát hành/mã nguồn 18572 và danh sách build được chấp nhận
trong bốn tệp Python cục bộ. Giữ nguyên quy tắc owner, hủy, khả năng reader,
tài sản, chấm điểm và dọn dẹp. Diff đầy đủ nằm trong
`host-audit-v4/production-diff.patch`. Không đổi gói v2/v3 hay bằng chứng cũ.

Sáu tệp producer được kiểm tra độc lập rồi so lại với Git chính xác và nguồn
v3. Bản 18572 là commit `4a4279679eaecbb48c74e9dc14021c168a344e68`;
manifest SHA256 `53433901424eea8a060892c49cdb5b509091051f50546fec241fad8a7b97d96e`.
Voice SHA256 `8a4503426fe9485f5347939705f0f36860ccbe61942690cf4a740a35c466e70f`.
Đây không phải bằng chứng build tái lập, chữ ký đã xác minh hay runtime thực.

Giải nén mới xác minh 157 tệp nội dung; 175 kiểm thử và bốn kiểm thử dọn dẹp
giả lập đều đạt. Tám kiểm thử mới bao phủ 18572 và từ chối build/binary/runtime
sai, đổi manifest/nguồn hoặc bản kế tiếp chưa cho phép. Tám kiểm tra build/nhánh
giữ 48 lượt, 16 từ chối tài sản và 2.520 giây. Audit hook ghi nhận không có
lần gọi tiến trình/mạng thật, âm thanh hay mô hình. Chưa chạy đèn, chưa xác
nhận âm học hay mục tiêu.

[Tests đã duyệt v3](https://github.com/autonomous-ai/lampOS/pull/9842#issuecomment-7516553784).
Kết quả và sự đồng ý cho 18533 không chuyển sang v4. V4 cần KIT READ-OK
trên đúng SHA và sự đồng ý cùng SHA của người giữ đèn trước khi chạy.
V1 vẫn HOLD; v2/v3 không dùng cho lịch này. Observer chỉ ghi là việc riêng.

[English](../../verification/turn-taking-20261209/README.md).
