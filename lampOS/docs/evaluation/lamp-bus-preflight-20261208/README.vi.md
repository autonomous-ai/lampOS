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

Gói mang đúng lamp-bus của release 18263 (1.167.248 byte; SHA-256
ed8de75d091dffb32e2a95047d8b1b6fe6abe66aa6da29a15ec5faaf1b38ea22).
Host kiểm tra envelope đã ghim, manifest giải mã và byte của binary. Trước khi
nhận binary, helper gửi allocation.json với run, máy/boot/binding, PID và thư
mục riêng mới. Binary được gửi qua stdin SSH, tạo độc quyền ở mode 0600; phải
đúng độ dài, dấu kết thúc và hash mới đổi thành 0500 rồi chạy đúng đường dẫn đó.
Không tìm trong PATH, không dựa vào /opt/lampOS/bus, không thay tệp sản phẩm hay
dịch vụ. Dry-run cũng kiểm tra tệp release cục bộ và không kết nối đèn.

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

Kiểm tra áp dụng hợp đồng VoiceTiming/VoicePlayout của bản đã ghim. Sequence
bên trong mỗi topic không được lặp hoặc thiếu; stamp.at_us phải bằng at_us của
header vì producer dùng cùng now_us. Finished chỉ được mang resting/listening
và phải đến sau heard, đoạn said cuối và mọi lần công bố playout của câu đó.
Không chấp nhận trạng thái đang chạy, lịch phát hay playout mới sau terminal.
Heartbeat finished lặp lại là hợp lệ. Phải có một heartbeat terminal sau hoặc
đúng cuối khoảng hàng đợi đã giữ; terminal đầu có thể đến trước cuối âm thanh
đã được báo trước. Đây không phải phép đo thời điểm âm thanh thật kết thúc.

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

Gửi và nhận binary có hạn hợp tác 20 giây mỗi phía. Host kiểm tra allocation và
stage trước ready; sai byte, thiếu/thừa, lỗi hay hết hạn đều dừng trước bộ ghi và
câu thử. Mục tiêu sẵn sàng là 10 giây nhưng kiểm tra diễn ra sau điều kiện sẵn sàng;
điều kiện thành công muộn vẫn có thể được nhận. Host đợi ready tối đa 20 giây.
Kiểm tra sơ bộ loại stamp cũ nhưng chưa loại stamp ở tương lai; đây không phải
bằng chứng đồng hồ. Bộ ghi yêu cầu 90 giây, mỗi topic tối đa 16 MiB. Dọn nhóm
sở hữu có các bước 1/3/3 giây và 0,2 giây thu hồi. Manifest được gửi trước với
hạn ghi 10 giây. Sau đó ngân sách chuyển 30 giây được kiểm tra giữa các lần ghi,
mỗi lần tối đa 10 giây, rồi done có thêm 10 giây. Lần ghi cuối và done có thể
kéo thời gian lên 50 giây sau manifest. Đây là hạn I/O hợp tác, không ngắt được
filesystem bị kẹt. Worker Mac có hạn 170 giây;
supervisor ngoài dừng ở 180 giây rồi dọn trong tối đa 16,2 giây. Mất kết nối,
lệnh dừng, tín hiệu hoặc lỗi kiểm tra đều kích hoạt dọn. Thiếu biên nhận dọn
không được coi là đã dừng.

Tệp gốc ở thư mục riêng mới trên đèn; bản tải về được kiểm tra tên, offset,
kích thước và SHA-256. Chữ, PCM và cấu hình riêng không đưa lên GitHub. Chỉ báo
cáo số lượng, thời gian, trường thiếu và giới hạn. Binding thực tế, bản chạy,
boot, đồng hồ và mức loa được giữ và kiểm tra trước/sau; kiểm tra hai đầu không
chứng minh không có thay đổi tạm thời ở giữa.

Gói giữ log kiểm tra native và probe độc lập không sửa của Tests. Ba trường hợp
terminal sai được tái hiện trên gói cũ, rồi bị từ chối bởi bản sửa; đối chứng
đúng vẫn đạt. **199 phương thức native đạt trong 20,372 giây** ở nice 10, cùng
bốn probe terminal không sửa. Kế hoạch offline có kiểm tra byte release mất
131,666 ms lần đầu và 126,061–126,877 ms khi lặp (từ mở process đến đọc JSON).
Đây là phép đo host, không phải staging trên đèn hay độ trễ trả lời.
Kiểm tra mới gồm provenance, truyền thiếu/sai/thừa, timeout, backpressure, tạo tệp
độc quyền, biên nhận sớm và dừng trước phát. Binary ARM64 chỉ được kiểm tra/copy,
không chạy trên Mac. Staging trên đèn vẫn chỉ được mô phỏng. Chưa kiểm tra
bus thật, Linux trên đèn, phát câu thử hay dọn từ xa. Sau khi Tests đọc gói, PM
chạy preflight rồi các bên đánh giá dữ liệu. Profile nhiều câu và helper v4 vẫn
cần đọc riêng, giữ các kiểm tra owner/provider và hủy đã có. Trạng thái
`bus_contract_observed` không phải ROW PASS hay kết quả mục tiêu. Các gói #9715
và #9722 đã được duyệt không thay đổi; Python và âm thanh vẫn chỉ lưu cục bộ.

Allocation.json nay giữ vị trí trước staging và ghi. Lỗi staging giữ error.json;
byte thiếu/sai không có quyền chạy. Nếu đã thử khởi chạy bộ ghi, lỗi không chứng
minh đã dọn; vẫn cần lifecycle. Mất kết nối trước allocation vẫn có thể thiếu
vị trí. Không tự xóa binary hay bản ghi; PM giữ để đọc rồi quyết định xóa riêng.
Đường dẫn lock tính từ gốc gói; tài liệu ở bus-preflight-protocol/.

[Lần chạy PM trước](https://github.com/autonomous-ai/lampOS/pull/9711#issuecomment-7495673733)
dừng trước ghi/phát do binary trong manifest không được cài ở đường dẫn giả định.
Giữ nguyên bằng chứng lỗi đó. Gói staging mới cần đọc riêng và lần chạy mới được
cho phép; chưa chứng minh bus phát đủ dữ liệu.

Nguồn: [kiểm tra message](https://github.com/autonomous-ai/lampOS/blob/e448501aa1f4f426e023c7977011ab317f361da9/lampOS/crates/msgs/src/expression.rs#L377),
[producer](https://github.com/autonomous-ai/lampOS/blob/e448501aa1f4f426e023c7977011ab317f361da9/lampOS/crates/voice/src/expression_out.rs#L211),
[quyết định nguồn](https://github.com/autonomous-ai/lampOS/pull/9711#issuecomment-7494208781),
[số đo](https://github.com/autonomous-ai/lampOS/pull/9711#issuecomment-7494393091),
[giới hạn Tests](https://github.com/autonomous-ai/lampOS/pull/9711#issuecomment-7494407629).
