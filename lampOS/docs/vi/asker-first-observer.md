# Bộ ghi số cho asker-first

Cho #9680. Chỉ `LAMP_ASKER_FIRST=record` mở bộ ghi. Khi không đặt biến hoặc dùng
`on`, không tạo thư mục hay luồng ghi mới. Mặc định mã nguồn là off; unit sản
phẩm hiện đã chọn record. Không đổi unit, quyền nhận lượt, phát lời, cut-in hay
biên 45 đơn vị.

Giữ sự kiện Keep cũ. Nó chỉ là ví dụ được chọn, không phải toàn bộ quyết định.
Dữ liệu mới nằm trong `asker-first/` dưới thư mục phiên: thư mục 0700, tệp 0600,
tách khỏi tệp cho shared session reader. Chỉ có số, enum cố định và ID trong
lần chạy; không có âm thanh, lời nói, tên, hình ảnh hoặc nhãn người nói.

`candidate` mở cửa sổ gắn với candidate và các epoch capture/DSP/privacy.
`evaluation` ghi lần gọi luật khi cửa sổ live hoặc shadow còn mở, kèm số lần,
đồng hồ, frame cuối được giữ, thời điểm nhận name, lý do hết hạn và cờ censor.
`observation` giữ lý do nhánh Take/Wait/Keep, trạng thái baseline, số block,
median/p90, bão hòa, giới hạn/vứt block, thời gian và ngưỡng trừ bão hòa.
Giá trị thiếu là null. Chỉ `level_evaluated` xác nhận đã so mức âm. Boundary
đóng cửa sổ; lần gọi shadow cũ sau đó không tự mở lại nó. Live retry cũng không
mở lại shadow đã kết thúc quyết định hoặc bị đóng khi đổi baseline.

`end` giữ số lần đánh giá và kết quả xử lý cửa sổ. Không lần đánh giá không
có nghĩa là Take. Nhận qua admission không chứng minh provider hay câu trả
lời nghe được. Live và shadow có vòng đời riêng. Thay candidate/baseline,
privacy, đứt capture hoặc hết phiên đánh dấu cửa sổ chưa đủ. Record nhận ngay
nên shadow có thể theo câu trả lời đã hủy hoặc mất baseline. Đây không phải
phát lại đầy đủ hành vi On. Đếm candidate riêng với các Wait lặp lại; giữ
những trường hợp unknown/censored trong mẫu số báo cáo.

Mỗi tập giữ tối đa 400 block; thống kê dùng histogram 256 ô. Quyết định trả
về vẫn do judge cũ cung cấp. Gửi vào hàng đợi không có I/O, JSON, network,
chờ hoặc cấp phát. Một luồng riêng xử lý queue SPSC 64 phần tử, tối đa 200
row trong một giây trượt. Mọi lần thử tăng sequence trước admission; envelope
và health giữ số mất/rate limit/lỗi ghi. Bốn đoạn tối đa 4 MiB mỗi đoạn,
record tối đa 4096 byte; dữ liệu cũ bị ghi đè. Chuỗi còn lại liên tục không
chứng minh dữ liệu đầy đủ.

Lỗi khởi tạo tắt observer, không cấp quyền hoặc trả lỗi voice. Tạo thư mục và
tệp chạy đồng bộ khi chuẩn bị phiên; độ trễ này riêng với việc gửi queue và
cần đo trên đèn. Kết thúc chờ tối đa 500 ms,
không join vô hạn. Báo cáo `asker_observer_health` của coordinator và health
riêng là hai bằng chứng. Thiếu báo cáo cuối, mất dữ liệu hoặc lỗi writer làm
khoảng liên quan unknown. Không row nào tự nhận bằng chứng hoàn chỉnh.

Kiểm thử host chỉ chứng minh logic tổng hợp. Mục tiêu chi phí thêm p99 dưới
100 microsecond/lần, tối đa dưới 1 ms trên đèn được phép, so build nền và build
mới cùng bật Record với đầu vào khớp nhau. Off và On chỉ kiểm tra observer
không được tạo, không tách riêng chi phí observer. Cần đo lần đầu/lặp, queue đầy,
đĩa chậm/lỗi, privacy và đường
capture tới quyết định; chưa có kết quả phần cứng hay độ trễ âm học.

Sau khi được đọc đúng head, dùng lượt có đồng ý và nhãn độc lập trên lịch
lamp-dbda được phép. Tách người hỏi nói tiếp, người khác nói chuyện bên cạnh,
cùng người nói chuyện khác và câu gọi trực tiếp; giữ session/participant
held-out, unknown và bão hòa. Chia đơn vị cho 7,5 chỉ là quy đổi danh nghĩa
của luật, không phải phép đo dB đã hiệu chuẩn. Giữ đúng `saturating_sub(45)` gần zero. Chưa suy ra biên mới
hay đề nghị bật tính năng.

[English](../asker-first-observer.md).

[Kiểm chứng trên host](../verification/asker-first-observer-20261208/README.md).
