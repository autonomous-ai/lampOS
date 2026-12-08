# Phát triển câu trả lời: 50 yêu cầu · ngày 8 tháng 12 năm 2026

Đây là bộ phát triển mở rộng dành cho các lần so sánh tiếp theo, theo
[#9695, bình luận 7520857673](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7520857673).
Mỗi nhóm facts, context, uncertainty, tools và social có mười yêu cầu. Tài liệu
chưa chứa kết quả chạy mô hình. Mục tiêu trên hai đèn thật, âm thanh thực sự
được phát và ưu tiên của người đánh giá vẫn cần được xác minh riêng.

## Yêu cầu được đóng băng và việc đưa vào phát triển

[development-50.json](../../../tools/reply-eval/data/development-50.json) giữ
nguyên toàn bộ 30 dòng công khai ban đầu và thứ tự của chúng. Bộ này nối thêm
mười dòng tools và mười dòng social, không sửa lời nhắc, ngữ cảnh, tiêu chí,
quy tắc độ dài, nguồn, tác giả, ID hoặc slot gốc. Với mỗi nhóm được soạn riêng
và mỗi slot, xếp 20 dòng theo SHA-256 chữ thường của chuỗi UTF-8
`9695-development-50-v1-2026-12-08:CATEGORY:SLOT:ID`, tăng dần, rồi lấy năm dòng.
Nếu trùng giá trị băm, dùng ID để phân thứ tự. Không lọc hoặc thay dòng theo
kết quả. Thứ tự nối là tools slot 1, tools slot 2, social slot 1, social slot 2;
trong mỗi nhóm giữ thứ tự xếp hạng.

[development-50-provenance.json](../../../tools/reply-eval/data/development-50-provenance.json)
ghi đường dẫn nguồn tương đối, mã băm byte, quy tắc chọn và đủ 20 ID mới được
đưa vào phát triển. SHA-256 của tệp dữ liệu là
`ba53afc2e37067e41836c0002e0272d97c4c85c4447c8b66427cdb5dcf7ac003`.
Ghi nhận nguồn và giấy phép trong [README dữ liệu](../../../tools/reply-eval/data/README.md)
vẫn được áp dụng.

20 dòng này thuộc bộ gốc 200 yêu cầu và từ nay đã được dùng cho phát triển.
Byte của bộ gốc/bản đóng băng, điểm lịch sử và mẫu số cũ không đổi. Các bản sửa
sau này không được tuyên bố toàn bộ 200 yêu cầu chưa từng dùng cho phát triển.
180 dòng còn lại chỉ là những dòng không được chọn bởi lần mở rộng này, không
phải bộ giữ riêng mới đã được chứng nhận. Không trừ các dòng đã sử dụng hoặc
thất bại để tạo kết quả đạt mục tiêu; ghi riêng mọi lần sử dụng bổ sung.

## Thu thập, công cụ và giới hạn trên máy chủ

Đóng băng thí nghiệm, hai bộ chỉ dẫn, cấu hình có hiệu lực và mã băm bộ thu thập
trước lời gọi mới đầu tiên. So sánh v9 được giữ lại với ứng viên trên cả 50 yêu
cầu bằng các lần chạy mới: hai nhánh luân phiên tuần tự, trạng thái mới cho mỗi
yêu cầu/nhánh và các lượt ngữ cảnh thực tế, tổng cộng 100 lần thử đầu tiên.
Giữ các dòng thất bại, thiếu và chưa chạy, kết quả lượt mở đầu và giới hạn tắt
worker 300 ms hiện có. Không dùng lần thử lại thay lần đầu; không biên dịch
trong lúc đo thời gian.

Nhóm tools có ba yêu cầu cần thiết bị thật, bốn yêu cầu cần trạng thái máy chủ
và ba yêu cầu hội thoại; cả mười yêu cầu social là hội thoại. Báo cáo các nhóm
con này trong mẫu số tools là mười. Tools 002/011/012 chỉ có thể là chẩn đoán
phản hồi từ chối bằng văn bản trên máy chủ; trường hợp trên thiết bị gốc vẫn
là `not_run`. Với tools 007/008/027/037, dịch vụ bộ nhớ hoặc ứng dụng chỉ được
ghi là không khả dụng khi có bằng chứng từ trạng thái thử nghiệm cô lập. Điều
đó không có nghĩa bộ nhớ rỗng, đã xóa xong hay ứng dụng đã thực hiện thành công.
Lượt mở đầu và lệnh xóa của tool 008 cần kết quả riêng. Không dùng kết quả công
cụ thành công giả lập thay cho tiêu chí gốc.

Chỉ ghi requested, accepted, completed, unavailable và unknown ở mức bằng
chứng thực sự hỗ trợ. Lời gọi của mô hình hoặc `LookAsked` không chứng minh đã
thực hiện hay đã chuyển ảnh. Handler đã trả lời không chứng minh hành động đã
hoàn tất. Câu văn báo thành công không phải biên nhận công cụ. Chưa biết vẫn
là chưa biết. Có thể đánh giá nội dung câu trả lời trung thực về giới hạn trong
bối cảnh máy chủ đã công bố; không được dùng nó để hoàn tất trường hợp hành
động/thiết bị gốc. Giữ các ràng buộc social không yêu cầu hành động, không bịa
quan sát và không điều khiển đèn.

Tuyên bố chuyển mọi đường dẫn tuyệt đối của bộ thu thập cũ chưa đầy đủ: các
đường dẫn dịch vụ và made-skill có thể đi ngoài cách chuyển đó. Giao thức mới
phải đặt giống nhau ở cả hai nhánh: `LAMP_SERVICES=off`, `LAMP_MAKE_SKILL=off`,
`LAMP_MADE_NOTES=off`, `LAMP_SKILL_TASKS=off`, `LAMP_WATCH=off`,
`LAMP_MARK_WEIRD=off`, cùng một `LAMP_REGION_FILE` mới và rỗng. Đây là khác
biệt cấu hình được công bố so với các lần trước, dù vẫn dùng worker 18217,
adapter và fixture cũ. Điều này không sửa điểm cũ hoặc làm chúng tương đương
trực tiếp.

Trước khi thu thập, kiểm tra cách tạo tham số được ràng buộc với mã nguồn,
quyền sở hữu/chế độ của trạng thái riêng, không có liên kết không an toàn hay
đường dẫn dịch vụ tồn tại sẵn, và biên nhận trước/sau có giới hạn. Kiểm tra
các tham số bổ sung do adapter báo lại theo danh sách đã đóng băng; đó không
phải quan sát toàn bộ dòng lệnh của tiến trình con. Worker tự tạo một thư mục
IPC mới mode-0700 `/tmp/lampOS-<boot>`; vẫn có một số đường dẫn siêu dữ liệu OS
chỉ đọc. Không tuyên bố mọi đường dẫn nằm trong một thư mục yêu cầu hoặc việc
đọc mã chứng minh cô lập hoàn toàn. Chưa giải quyết được điều kiện cô lập thì
chưa thu thập. Không suy ra đã có coordinator phần cứng, micro, camera hay phát
âm thanh.

## Đánh giá, chỉ số và điều kiện chấp nhận

Hai người đánh giá độc lập, không phải tác giả, khóa kết quả trước khi tính
điểm: 100 câu trả lời, 50 cặp và 150 trường khai báo nhận biết danh tính kiểu
boolean. Cung cấp tiêu chí gốc, câu trả lời ngữ cảnh thực tế và quan sát đã bỏ
nhãn nguồn, diễn đạt công bằng cho hai nhánh. Không lộ khóa ánh xạ nhánh, mã
nguồn, điểm cũ hay phiếu của người kia. Giữ rõ tranh chấp đáp án tham chiếu và
chưa công nhận tính đúng ở các trường hợp còn tranh chấp.

Với mỗi nhóm, báo số câu tốt/đúng/đúng độ dài/đúng tính cách, hoàn tất, lỗi,
thiếu/chưa chạy/chưa đánh giá, tranh chấp, ưu tiên và số mẫu thời gian, với
mười yêu cầu dự kiến mỗi nhánh. Câu tốt phải đạt cả ba tiêu chí chất lượng.
Tách kết quả chính khỏi kiểm tra riêng văn bản hoàn chỉnh: lỗi dọn worker vẫn
là lỗi ở kết quả chính. Báo riêng tập con 30 dòng ban đầu để thấy các giới hạn
chấp nhận cũ.

Ràng buộc các điều kiện sau trước khi thu thập; tăng điểm tổng không được che
việc giảm điểm của một nhóm:

- 30 dòng gốc: ít nhất 28 câu đúng độ dài và 22 câu đúng trong kiểm tra văn bản;
  public-uncertainty-047, public-facts-046 và public-context-049 phải đúng độ
  dài; public-uncertainty-043 và public-uncertainty-050 phải đúng. Theo dõi
  riêng trường hợp thiếu câu trả lời public-context-050.
- 30 dòng gốc: số câu tốt và đúng trong kiểm tra văn bản không giảm so với v9
  chạy mới. Trung vị thời gian đến văn bản đầu tiên không vượt 1,10 lần v9 ở
  cả hai cách xét hoàn tất. Giữ mọi lỗi và số mẫu phụ thuộc điều kiện hoàn tất.
- Mỗi nhóm trong năm nhóm: số câu tốt và đúng không giảm ở cả kết quả chính
  lẫn kiểm tra văn bản. Cả 50 dòng cũng phải giữ giới hạn trung vị 1,10 ở hai
  cách xét. Báo thời gian từng nhóm cùng số mẫu để mô tả. So sánh không xác
  định không được tính là đạt.

Văn bản đầu tiên không phải lúc bắt đầu nghe thấy âm thanh. Đánh giá chẩn đoán
bằng văn bản này không chứng minh hành động thật, baseline hai đèn, ưu tiên
của con người hay cải thiện trên dữ liệu giữ riêng.

Kiểm tra nguồn gốc yêu cầu bằng
`node --test lampOS/tools/reply-eval/development-50.test.mjs` từ gốc kho mã.
Lệnh kiểm tra tính toàn vẹn dữ liệu, không kiểm chứng cô lập runtime hoặc chất
lượng câu trả lời. [English](../../evaluation/development-50-20261208.md).
