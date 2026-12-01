# Lời nói hướng tới đèn trong cửa sổ hội thoại

`LAMP_WINDOW_WORDS=on` thêm một điều kiện tùy chọn cho `LAMP_SIMPLE_CALL`:
trong cửa sổ 20 giây, chỉ giữ lại câu khi mô hình trả về `room`. Mặc định tắt.
Ứng viên này ở trạng thái **train-hold**; chủ sản phẩm đo và bật từng quy tắc
thoại riêng. Tài liệu này không cho phép bật trên đèn.

Lời gọi trực tiếp và lượt do đèn mở vẫn được ưu tiên. `lamp`, `unknown`, kết quả
sai định dạng, cấu hình không dùng được, lỗi mạng và kết quả đến muộn giữ nguyên
quyết định hiện tại. Kết quả chỉ áp dụng cho đúng mã lượt và toàn bộ văn bản cuối;
không được chuyển sang câu khác. Trong cửa sổ, câu nối tiếp sau lời gọi ngắn
“Hey Lamp” và “Yes?” của đèn vẫn được xét. Kết luận `room` sai có thể giữ câu
“set a timer”; bảo vệ lời gọi trực tiếp không bảo đảm cho câu tiếp theo.
Có kiểm thử hồi quy cho cả kết luận `room` và `lamp` trong chuỗi này. Nhánh câu được giữ để trả lời sau cũng kiểm tra
điều kiện này trong cửa sổ; nhánh nối lời gọi bên ngoài cửa sổ không đổi.

Tác vụ bắt đầu yêu cầu mô hình khi lời nói kết thúc, bằng văn bản STT đã có,
không chặn thu âm. Mốc thu gói microphone cuối đã chuyển đặt hạn một giây,
bao gồm thời gian trong hàng đợi từ gói đó và STT cuối. Mốc này sớm hơn End của
bộ điều phối; thiếu mốc hoặc mốc ở tương lai không được giữ câu. Mốc kết thúc
giọng nói trong âm thanh và độ trễ phát hiện kết thúc vẫn cần đo trên đèn. Nếu văn bản cuối khác, bỏ kết quả cũ và chỉ dùng
thời gian còn lại cho yêu cầu mới. Nếu chưa có chữ, đợi STT cuối nhưng không
đặt lại hạn. Lượt bất đồng bộ có thể chờ đến hạn trước khi quyết định; đây là
chi phí độ trễ, chưa chứng minh thời gian phát âm thanh đầu tiên trên đèn.

Chỉ chạy trên tuyến chat DeepSeek gốc; tuyến khác hoặc mô hình cá nhân không
bật ứng viên này. Dùng tuyến DeepSeek hiện có, HTTP streaming hiện có, tắt suy luận, không có công
cụ, temperature bằng 0, tối đa 32 token đầu ra và 128 byte văn bản kết quả.
Chỉ nhận JSON có một giá trị kết luận hợp lệ. Mô hình xét câu nói dành cho ai,
không chỉ xét đó là câu hỏi hay đổi chủ đề. `unknown` không đồng nghĩa với `room`.

Ngữ cảnh chỉ nằm trong RAM: tối đa 64 câu, tổng 32 KiB, mỗi câu tối đa 4 KiB;
gồm lời STT và các đoạn trả lời lượt nói hiện tại đã chuyển đầy đủ tới loa.
Không có văn bản lời chủ động hoặc đoạn chưa phát trọn. Không có danh tính, hướng
nhìn hoặc dữ liệu bộ nhớ lâu dài. Chỉ giữ câu được cho qua và câu trong phòng đủ điều kiện bắt đầu trong cửa sổ
hội thoại. Không giữ lời trong phòng bị bỏ qua lúc đèn đang nhàn rỗi hoặc ngoài
cửa sổ, kể cả khi có lời gọi ngay trong 20 giây sau đó. Văn bản được giữ sẽ được
gửi làm ngữ cảnh cho mô hình chat đã cấu hình trong lần xét tiếp theo.
Không cắt câu quá dài để tạo quyết định giữ. Tối đa một tác vụ mô hình và bốn
kết quả gắn với văn bản chính xác. Lượt mới hủy tác vụ cũ; thay đổi quyền riêng
tư, dừng rõ ràng và quên thành công vô hiệu hóa tác vụ cùng bộ đệm. Kết thúc
lượt hủy tác vụ cũ nhưng giữ hội thoại đã hoàn thành để nối tiếp. Thông báo im
lặng lặp lại không kéo dài hạn 20 giây ban đầu. Khi hết hạn, nhịp
kiểm tra sẵn có xóa ngữ cảnh. Không ghi nội dung, prompt hoặc trả lời mô hình vào
log, đĩa hay bus, và không gửi tới nhà cung cấp bổ sung. Chẩn đoán chỉ có số
lượng, kết luận đóng và thời gian.

Thử nghiệm kịch bản ngoại tuyến giữ 34/38 câu lỗi khi thiếu chữ trong câu trả
lời trước, nhưng chỉ 26/38 khi tái tạo câu trả lời tổng hợp; cả hai giữ sai 0/10
câu hỏi tiếp theo đơn giản. Đây chưa phải tiêu chuẩn triển khai. ASR thật, lời
bị ngắt, đổi chủ đề tự nhiên và độ trễ trên đèn vẫn cần đo. Xem bằng chứng thời
gian đến được ghim trong PR của bản triển khai này.

Đo trên máy phát triển bằng adapter thật cho kết luận hợp lệ trong một giây ở
**37/48** câu kiểm tra, dự kiến giữ **20/38** câu lỗi nền và giữ sai **0/10** câu hỏi
tiếp theo (hai câu quá hạn vẫn được trả lời). Chưa đạt mục tiêu 90% và chưa
xác nhận độ trễ trên đèn. Xem
[bằng chứng được ghim](../verification/window-words-20261201/README.md).

[Kịch bản so sánh trên đèn](../verification/window-words-20261201/lamp-session.md)
dùng cùng một bản dựng được ghim, lần lượt tắt/bật công tắc. First đặt lịch và
thực hiện; trả lại cấu hình trước buổi đo, không lưu bản ghi hay lời cá nhân.
Mỗi nhánh có 48 câu nói trong phòng và 10 câu nối tiếp, thứ tự A1/B1/B2/A2.
Báo riêng câu được trả lời, im lặng, bị quy tắc giữ, không hợp lệ và giữ sai;
dừng nhánh B nếu giữ sai câu nối tiếp. Mục tiêu: ít nhất 90% câu trong phòng
được để yên và không giữ sai câu nối tiếp.

Đếm riêng câu nói trong phòng bắt đầu khi đèn đang phát lời: âm thanh đèn có
bị cắt hay không, sau đó đèn có trả lời câu đó hay không. Đây là tập con của
48 câu, không cộng thêm vào số thành công. Quy tắc xét chữ sau thu âm; giữ câu
trả lời không chứng minh đã ngăn việc cắt lời ban đầu. Giữ nguyên trạng thái
`LAMP_CUT_IN_STALE_ONSET` ở cả hai nhánh.

Bằng chứng phát lại ở trên có trước bản sửa quyền riêng tư loại lời ngoài cửa
sổ khỏi ngữ cảnh. Đầu vào tổng hợp cố định và các số đếm vẫn là bằng chứng lịch
sử; chưa đo lại qua relay với ngữ cảnh mới. Prompt, adapter và hạn thời gian
không đổi. Không coi 20/38 là tỷ lệ cải thiện đã đo của bản sửa hoặc trên đèn.
