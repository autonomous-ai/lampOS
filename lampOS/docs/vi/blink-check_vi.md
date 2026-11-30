# Thử nghiệm xác nhận bằng chớp mắt

Trạng thái ngày 30-11-2026, #8971: đang kiểm chứng triển khai. Chưa chọn bộ
tham số và chưa có thành phần presence, nhận diện, welcome-back, lamp-seen hay
chuyển động nào dùng kết quả. Video phát lại có chớp mắt có thể vượt qua phép
kiểm tra; đây không phải bằng chứng danh tính hoặc khả năng chống phát lại.

`blink.rs` thực hiện kế hoạch OPEN → CLOSED → OPEN đồng thời ở cả hai mắt.
`Config::default()` tắt và không chọn ngưỡng. Chất lượng khuôn mặt vẫn cần đạt;
chuyển động không thay thế chớp mắt. Một Gate thuộc một lần ngồi được gán nhãn
độc lập, bắt đầu từ thời điểm chụp ứng viên thô đầu tiên, trước lọc chất lượng.
Mất mẫu, đổi track, camera hoặc quyền không được bắt đầu lại thời hạn.

| Đại lượng | Giá trị |
|---|---|
| OPEN: cả hai hệ số không lớn hơn | 0.2 hoặc 0.3 |
| CLOSED: cả hai hệ số không nhỏ hơn | 0.6 hoặc 0.7 |
| Số mẫu CLOSED liên tiếp | 1 hoặc 2 |
| Khoảng cách thời điểm chụp | tối đa 100 ms |
| Từ CLOSED đầu tiên đến mở lại | tối đa 500 ms |
| Thời hạn N | 1, 2, 3, 5, 10 giây |
| Mục tiêu xử lý số trên ARM | dưới 1 ms/mẫu, chưa đo trên thiết bị |

Phải có OPEN ban đầu; bắt đầu nhắm mắt không được tính. Mẫu trung gian hoặc
một mắt đóng làm đứt chuỗi CLOSED chưa hoàn tất. Giới hạn 500 ms không kéo dài
khi có thêm mẫu CLOSED. Mẫu thiếu/sai, trùng hoặc đảo thời gian, mất track hoặc
đổi quyền thu hồi xác nhận hiện tại. OPEN hợp lệ sau khoảng trống có thể bắt
đầu lại bằng chứng, nhưng giữ nguyên thời hạn của lần ngồi. Không yêu cầu chớp
mắt định kỳ khi các quan sát hợp lệ vẫn liên tục. Lịch sử thành công trước N
khác với xác nhận còn hiệu lực sau đó.

`ready_us` là lúc kết quả đến được bộ rút gọn, gồm thời gian xếp hàng và giao
kết quả. Không thay thời gian chụp bằng thời gian xử lý. Các thế hệ track,
camera và quyền phải khớp tại ranh giới sử dụng kết quả. Caller phải báo mất
mẫu/thời hạn/quyền qua `check_current`, `reset` hoặc `observe_after_drop` kể cả
khi mô hình không trả kết quả. Hết N nghĩa là chưa xác nhận, không phải không
có người.

## Trace camera tùy chọn

`LAMP_EYES_BLINK_TRACE=on` bật worker chẩn đoán; mặc định tắt và không unit nào
bật. Cần `--mouth-model` và `--seems-blendshapes`. `LAMP_EYES_BLINK_TRACE_FPS`
nhận 15 hoặc 30; mặc định 30 khi bật trace. Nếu client luồng hình cần 25 fps
và trace yêu cầu 15, camera yêu cầu 25. Phải đo cadence thật, không suy ra từ
yêu cầu. Cadence nhìn thông thường và mọi đầu ra presence giữ hành vi hiện có.

Một worker giữ tối đa một JPEG đang xử lý và một JPEG mới nhất chờ xử lý,
tối đa 8 MiB mỗi ảnh, chỉ trong bộ nhớ. Worker dùng YuNet, Face Mesh V2,
Blendshape V2 đã ghim cùng phép crop từ khung hình gốc, hệ số eyeBlink 9/10;
không suy luận khi có nhiều khuôn mặt. Không huấn luyện hoặc thêm mô hình.
Nạp mô hình, đọc tệp quyền và ghi trace đều ở worker. Luồng nhận chỉ sao chép
khung hình có giới hạn; mục tiêu phần chi phí thêm dưới 2 ms, chưa đo trên
thiết bị lúc lạnh/ấm.

Trace cần lời đồng ý face-expressions được lưu rõ ràng. Noticing mặc định bật
và ngoại lệ chỉ đo hướng nhìn không cấp quyền cho trace. Kiểm tra camera hold,
epoch và thế hệ tệp quyền trước suy luận và trước ghi. Bỏ khung hình chụp trước
quyền vừa quan sát, thời gian chụp không rõ, hoặc kết quả cũ. Đóng camera xóa
ảnh đang chờ. Worker chuẩn bị và giới hạn dòng số trước, rồi kiểm tra thế hệ
đồng ý và camera hold/epoch ngay trước ghi; kiểm tra sai thì bỏ kết quả. Kiểm
tra này không nguyên tử với thay đổi quyền bên ngoài: một dòng lịch sử đã được
chấp nhận có thể ghi xong sau thu hồi đồng thời. Đóng camera không chờ I/O
trace. Dòng lịch sử không cấp quyền cho bằng chứng hiện diện trực tiếp.

Cửa sổ tối đa 30 giây từ lúc bắt đầu nạp mô hình được cấp quyền; kết quả đang
xử lý cuối cùng có thể đến muộn và giữ thời gian thực. Tệp mới độc quyền
`/run/lampos-eyes/blink-trace.jsonl`, mode 0600, tối đa 2.000 dòng hoặc 2 MiB
kể cả header; không ghi đè, nối tệp cũ, tự tải lên hoặc tự xóa. Thư mục runtime
chuẩn được systemd xóa khi dừng dịch vụ/khởi động lại. Người vận hành được cấp
quyền phải giữ trace số cục bộ trước khi khôi phục bộ thử; mã này không thao
tác thiết bị.

Header chứa schema, fps yêu cầu, cửa sổ, hash mô hình và thời gian nạp lạnh.
Mỗi dòng chỉ có thời điểm chụp/bắt đầu xử lý/mô hình xong/kết quả sẵn sàng, sequence và các
thế hệ cục bộ, số job thay thế, thời gian xử lý, hai hệ số và số đo detector/
hình học cùng mã unavailable. Số đo gồm score, tỷ lệ rộng/cao, khoảng cách
chuẩn hóa nhỏ nhất tới biên, mắt/mũi trong hình, khoảng cách mắt ở kích thước
gốc, yaw/pitch và clipping. Không có ảnh, landmarks, tên, embedding hay
lời nói. Thời gian detector thuộc worker shadow, không phải latency của gate
sản phẩm. Track dùng IoU ≥0.5 giữa hai khuôn mặt đơn liên tiếp và khoảng trống
≤100 ms; không chứng minh cùng người khi có giao cắt. Thay đổi camera hold
cũng tạo track mới, kể cả thu hồi/cấp lại giữa hai lần main loop kiểm tra;
importer phải giữ ranh giới này. Dòng trace có thêm `camera_hold`.

Trong trace, `model_finished_us` tách lúc mô hình kết thúc khỏi `ready_us` sau
kiểm tra quyền cuối. `processing_us` chỉ tính xử lý mô hình từ
`processing_started_us` đến `model_finished_us`. `ready_us` được lấy sau mã hóa và kiểm tra quyền cuối, trước khi
thêm hậu tố timestamp có giới hạn và ghi dòng; chưa gồm ghi tệp hay chuyển tới consumer tương lai; phép đo
khả dụng hiện diện thực phải cộng các chi phí đó.

Khoảng trống sequence và thời gian chụp phải giữ là thiếu quan sát.
`dropped_total` là tổng thay thế hàng chờ tại lúc kết quả sẵn sàng, có thể gồm
job mới hơn; không gán nó thành mất mẫu trước chính khung hình đó. Không nội
suy. Hệ số unavailable là null, không phải 0. Dấu mắt/mũi trong hình không
chứng minh mí mắt không bị che; nhãn khả năng nhìn thấy độc lập không phải
đầu vào mô hình. Mã: 0 đo được, 1 giải mã, 2
detector, 3 không có mặt, 4 nhiều mặt, 5 crop/hình học, 6 mô hình/hệ số sai.

## Đánh giá ngoại tuyến

`blink_features` nhận yêu cầu JPEG cục bộ dạng JSONL qua stdin, tối đa 5.000
ảnh, 8 KiB/yêu cầu, tệp thường không symlink tối đa 8 MiB; chỉ xuất số.
`blink_replay --enable` đánh giá đủ 40 bộ tham số từ `lamp-blink-trial/1`;
không có `--enable` thì ứng viên tắt. Giới hạn 1 MiB/dòng, tổng 128 MiB,
5.000 lần ngồi, 2.000 mẫu và 30 giây/lần. Giữ mọi lần dự kiến trong mẫu số,
kể cả không có ứng viên, không dùng được và timeout. Tách kết quả trước N,
đến muộn, mất các lần baseline thành công theo cùng thời hạn/toàn cửa sổ,
latency so với lúc vào nếu có nhãn, và xác nhận còn hiệu lực cuối cửa sổ.
Không chọn ngưỡng bằng dữ liệu regression đã xem.

Corpus 5b có 3.636 ảnh tĩnh. Baseline chuyển động cũ chỉ dịch tọa độ detection,
không phải chuyển động vật thật hoặc chớp mắt. Lặp hệ số cố định chỉ kiểm tra
tính bất biến; biến đổi pixel rồi chạy mô hình chỉ là điều khiển chuyển động
tự tạo. Không gọi chúng là video thật, chống giả mạo hay khả năng giữ người.
Các test đã xem là regression, không phải tập giữ lại mới.

Thử tại đèn cần cửa sổ 30 giây có đồng ý, nhãn độc lập và nhóm nguồn/người tách
trước chấm: người không chớp mắt, kính, nhìn xuống, quay đầu, đã ngồi sẵn,
ảnh in/màn hình di chuyển thật, video phát lại và giao cắt. Không thêm ảnh hoặc
âm thanh lưu. Báo mẫu số, thiếu quan sát, khoảng cách khung, CPU/nhiệt độ,
latency mô hình lạnh/ấm và latency giọng nói ghép cặp. Báo p50/p90 có điều kiện
trên các lần xác nhận cùng tỷ lệ xác nhận trên mọi lần dự kiến. Không bỏ timeout
để suy ra percentile vô điều kiện; nếu thiếu dữ liệu thì ghi chưa đo/bị kiểm duyệt.

[Eyeblink8](https://www.blinkingmatters.com/research) có giấy phép dữ liệu GPLv3
công bố bởi tác giả. Cần ghim hash archive, nhãn, thời gian và chia nhóm trước
suy luận. Dữ liệu video và trace từng mẫu giữ cục bộ; chỉ công bố phương pháp,
hash và số tổng hợp. Giấy phép mã không tự cấp quyền cho dữ liệu video khác.

Phân phối khoảng cách giữa hai chớp mắt khác thời gian chờ từ lúc camera thấy
người. Với các khoảng hoàn chỉnh T và giả định vào độc lập ở trạng thái dừng,
cơ hội trước N là `sum(min(T,N))/sum(T)`, không phải tỷ lệ khoảng ngắn hơn N.
[Acosta và cộng sự](https://doi.org/10.1006/exer.1998.0656) có histogram nghỉ/
máy tính; [Johnston và cộng sự](https://pmc.ncbi.nlm.nih.gov/articles/PMC3565584/)
cho thấy biến thiên/phụ thuộc thời gian. Rate không cho CDF hoặc p50/p90 thật.
Mô hình nhạy cảm Poisson phải ghi rõ giả định khoảng mũ, quan sát hoàn hảo và
không có độ trễ. Không dùng nó để chọn N hoặc cho phép bật sản phẩm.

Bảng sau chỉ là **tính độ nhạy theo mô hình**, không phải độ nhớ lại thực đo
của cổng hay độ trễ đo trên đèn. Với quá trình Poisson đồng nhất có tốc độ trung
bình r đã công bố, `P(chớp mắt trước N) = 1 - exp(-r*N/60)` và phân vị thời gian
chờ vô điều kiện là `-60*ln(1-q)/r`. Trung bình nhóm không chứng minh từng người
tuân theo quá trình này. Xác suất giả định quan sát hoàn hảo, chớp mắt tức thời,
không có thời gian chờ hàng đợi/mô hình; xác nhận thực còn cần mắt mở lại.

| Điều kiện Acosta | Lần/phút | N=1 s | 2 s | 3 s | 5 s | 10 s | p50 chờ theo mô hình | p90 chờ theo mô hình |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Nghỉ | 12.4 | 18.7% | 33.9% | 46.2% | 64.4% | 87.3% | 3.35 s | 11.14 s |
| Làm việc máy tính, 10 phút | 7.3 | 11.5% | 21.6% | 30.6% | 45.6% | 70.4% | 5.70 s | 18.93 s |
| Làm việc máy tính, 30 phút | 6.1 | 9.7% | 18.4% | 26.3% | 39.9% | 63.8% | 6.82 s | 22.65 s |

Bài báo có khoảng cách chớp mắt trung bình khi nghỉ/làm máy tính là 4.8/7.5 s,
với biểu đồ phân bố không chuẩn. Ở đây chưa khôi phục được số đếm chính xác của
mỗi khoảng và phần đuôi; p50/p90 thực nghiệm từ thời điểm vào ngẫu nhiên và tỷ
lệ xác nhận theo N vẫn chưa có. Bảng mô hình không chọn N hay thay thế phép đo
video công khai và đèn có đồng ý. Các kết quả đó phải được báo riêng khi có.


## Kiểm tra bộ giải mã, nhịp lấy mẫu và thời gian

So sánh JPEG đầu tiên không đạt: Pillow và Zune của đèn tạo ra chênh lệch
eyeBlink tới 0.06924, vượt các ngưỡng đã cố định ở hai trong sáu ảnh nền được
chọn. Kết quả này được giữ nguyên. Khi cấp cùng RGB cho cả hai runtime, cả
24 kiểm tra đều đạt (12 trường hợp có mặt, 12 trường hợp cùng không tìm thấy
mặt); chênh lệch eyeBlink lớn nhất là 0.000009328, không thay đổi phân loại
ở 0.2, 0.3, 0.6 hoặc 0.7. Cùng hộp mặt cho crop và cùng landmarks cho phép
ánh xạ điểm tạo ra kết quả giống từng bit. Sáu nguồn không chứng minh tính
tương đương trên toàn bộ tập dữ liệu.

Lần chạy lại đối tượng giải mã đúng các JPEG đã cố định bằng đường Zune Rust
hiện có, giữ nguyên model và tiền xử lý. Kết quả Pillow là một tập thăm dò
riêng. Video công khai giữ RGB 640×480 gốc, không mã hóa lại thành JPEG.
Ánh xạ từ khung hình sang dấu thời gian thu nhận vẫn chưa xác định, như
phần kết quả công khai trình bày bên dưới. Cả 16 kiểm tra video được chọn trước ở scale 0.5
đều đạt (12 có mặt, bốn cùng không có mặt), chênh lệch eyeBlink lớn nhất
0.000003577. Các kiểm tra này không xác nhận suy luận trên thiết bị hay liveness.

Bộ giới hạn nhịp tiến theo thời hạn đã lên lịch và bỏ qua các lượt lỡ,
không tạo loạt công việc để bắt kịp. Nó đặt lại khi camera hold/epoch mới,
từ chối đồng hồ lặp hoặc đảo chiều, và từ chối khi thời hạn tràn số.
Với cùng đầu vào giả lập 10 giây, mỗi 32 ms một frame, phiên bản cũ nhận
105/157 frame khi yêu cầu 15/30 fps; bản sửa nhận 150/300. Đây là số frame
được nhận trước suy luận và mất hàng đợi, không phải nhịp xử lý đo trên đèn.
Bản sửa chỉ dùng timestamps, trước khi chấm gate thật; không chọn lại ngưỡng
blink, N, nguồn, cửa sổ hay kết quả.

Thời gian offline được tách rõ: `ideal` dùng chi phí xử lý bằng không;
`warm` mô phỏng một job đang chạy và một job chờ mới nhất bằng chi phí model
đo trên máy host, đánh dấu thiếu quan sát khi job chờ bị thay thế; `cold`
cộng phép đo tải model host đầu tiên đã cố định vào job đầu. Đây không phải
phép đo cold-boot hay độ trễ đèn. Cả ba loại không gồm giải mã, serialization,
ghi file, consumer và lịch chạy của sản phẩm. Context hình học được dựng từ
các quan sát đã nhận và được giả định biết ngay lúc kiểm tra giao kết quả;
đó cũng là giả định mô phỏng.

Mốc detector và movement cố định dùng cùng detections đã nhận và đúng quy
tắc Rust gốc, với thời điểm capture cộng chi phí detector shadow, không có
hàng đợi sản phẩm. Vì vậy độ trễ tăng thêm là so sánh mô phỏng, không phải
time-to-presence đo thực tế. Khoảng trống nguồn, annotation chưa biết, suy
luận thiếu, kết quả muộn, censoring và các trường hợp mất baseline đều được
giữ rõ. Báo cáo đủ 40 cấu hình; chưa chọn cấu hình nào.

## Kết quả ngoại tuyến với vật thể, ngày 30 tháng 11 năm 2026

[Tổng hợp số liệu đầy đủ](../verification/blink-check-20261130/object-results.json)
giữ mọi cấu hình, nhóm nguồn, loại vật thể, chế độ thời gian và tốc độ yêu cầu.
Ghép mảng cột với từng hàng sẽ khôi phục toàn bộ chỉ số; không công bố mã nguồn
mẫu hoặc dữ liệu từng khung hình. Có 1.088 trường hợp từ 138 nhóm nguồn:
540/68 nhóm hiệu chỉnh và 548/70 nhóm hồi quy đã được xem trước, không trùng
nhóm. Gồm 540 bản in, 544 màn hình và bốn vật thể khác; các biến thể lặp lại
không phải các vật thể độc lập.

Giải mã Zune và đường mô hình đã cố định tạo 18.496 lượt thử: mỗi trường hợp
có một ảnh gốc và 16 phép dịch điểm ảnh. Có 10.076 kết quả một khuôn mặt đo
được, 8.215 không thấy mặt và 205 có nhiều mặt. Đối chứng lặp số liệu ảnh gốc
hoặc chu kỳ 16 kết quả dịch trên đồng hồ 30 giây được tạo sẵn. Việc lặp không
thêm suy luận mới, chuyển động quan sát được hay dữ liệu độc lập.

| Đối chứng | Tốc độ yêu cầu và xử lý | Xác nhận nhầm bản in / 540 | Xác nhận nhầm màn hình / 544 |
|---|---|---:|---:|
| Lặp số liệu cố định | 15/30 fps, lý tưởng/ấm | 0 | 0 |
| Chu kỳ dịch điểm ảnh được tạo sẵn | 15 fps, lý tưởng/ấm | 0 | 0 |
| Chu kỳ dịch điểm ảnh được tạo sẵn | 30 fps, lý tưởng | 0 | 0–1 (0–0,184%) |
| Chu kỳ dịch điểm ảnh được tạo sẵn | 30 fps, mô phỏng hàng đợi ấm | 0 | 0 |

Khoảng kết quả giữ cả tám tổ hợp ngưỡng/số mẫu tại mỗi N. Cùng một trường
hợp màn hình hiệu chỉnh được xác nhận với cả bốn cặp ngưỡng OPEN/CLOSED khi
chỉ cần một mẫu CLOSED, sau 0,233333 hoặc 0,266666 giây, nên đạt mọi N.
Đây là một nhóm nguồn, không phải 20 vật thể nhầm khác nhau. Trong nhóm màn
hình hiệu chỉnh, tỷ lệ là 1/272 (0,368%); nhóm hồi quy không có xác nhận quan
sát được. Yêu cầu hai mẫu CLOSED cho kết quả bằng không ở các đối chứng này,
nhưng chưa chọn cấu hình nào: khả năng giữ người thật và hành vi với vật thể
thật vẫn chưa đủ điều kiện. Mất mẫu do hàng đợi ấm loại một lỗi ở chế độ lý
tưởng không chứng minh độ vững. Không thấy lỗi không có nghĩa tỷ lệ lỗi của
quần thể bằng không; quan sát thiếu hoặc không dùng được vẫn nằm trong mẫu số.

Tập con dương tính với cổng chuyển động trước đây gồm 401 trường hợp/71 nhóm
(220 hiệu chỉnh; 181 hồi quy). Nó có cùng một màn hình được xác nhận nhầm ở
chế độ lý tưởng 30 fps với một mẫu CLOSED. Đối chứng cũ dịch kết quả phát hiện
6%; đối chứng mới dịch điểm ảnh tối đa tám điểm rồi chạy lại mô hình. Hai
chuyển động được tạo sẵn khác nhau, nên không thể gọi chênh lệch là cải thiện
được đo cặp trên vật thể chuyển động thật. Tham chiếu chuyển động mới trên
cùng đầu vào chấp nhận 181/1.088 ở 15 fps và 5/1.088 ở 30 fps; phép tính 30
giây phụ thuộc nhịp lấy mẫu. Cổng hiện tại dương tính trong toàn cửa sổ ở
614/1.088 trường hợp cố định và 629/644 trường hợp chu kỳ tại 15/30 fps.
Tổng hợp giữ số mất so với cổng hiện tại và số dương tính của tham chiếu
chuyển động; loại các vật thể này không cho biết số người thật bị mất.

Chi phí xử lý mô hình trên máy chủ ở lượt Zune: p50 30,452 ms, p90 47,112 ms,
p99 64,257 ms. RPC giải mã Zune riêng, một lần mỗi trường hợp: p50 2,934 ms,
p90 4,206 ms; lượt đầu 591,718 ms gồm khởi động tiến trình/mô hình. Các phép đo
trên Mac dùng chung không bao phủ đường sản phẩm và không chứng minh tăng tốc
so với lượt Pillow đã loại khỏi chấm điểm.

## Thời gian từ video công khai chưa đủ điều kiện

Việc trích Eyeblink8 giữ đủ 48 cửa sổ định trước và 42.219 vị trí dự kiến.
Có 42.020 hàng đặc trưng một khuôn mặt, 101 hàng không thấy mặt và 98 vị trí
theo thứ tự giải mã không khả dụng. Theo tác giả có tám tệp nguồn và bốn
người, nhưng chưa xác định ánh xạ tệp–người. Cửa sổ và tệp phụ thuộc nhau;
tám tệp không phải tám người. Hai cửa sổ 30 giây có thời gian theo dõi trong
tệp dấu thời gian ngắn hơn.

**Tỷ lệ xác nhận đo theo thời điểm chụp tại N và p50/p90 chờ chưa xác định
cho cả 48 cửa sổ.** Mỗi AVI có 49 mục chỉ mục dài bằng không trước các gói
mã hóa. DTS của gói bắt đầu ở 49, không có PTS gốc; dấu thời gian ước lượng
sau giải mã không chứng minh ánh xạ với bộ đếm thu hình hoặc chú thích.
Tác giả liên kết mã khung chú thích với tệp thời gian nhưng không giải quyết
thứ tự giải mã. Chưa chứng minh ánh xạ đồng nhất hay phép cộng 49. Không thể
coi 98 vị trí không khả dụng là phần đuôi nguồn gốc bị mất. Diễn giải đuôi
cũ được giữ trong lịch sử cục bộ và đã được đính chính; không đổi thời gian
hay nhãn khung hình.

Các bảng sau **chỉ là phân tích độ nhạy với ánh xạ chưa kiểm chứng**, giữ giả
định có trước khi chấm: chỉ số giải mã bằng chỉ số thu hình. Đây không phải
recall công khai thực nghiệm, recall sự kiện chớp mắt, độ trễ từ lúc người
bước vào hay độ trễ của đèn. Không cấu hình nào đủ điều kiện nhờ các bảng.
[Tổng hợp độ nhạy đầy đủ](../verification/blink-check-20261130/public-sensitivity.json)
đặt kết quả đủ điều kiện là null trước các phép tính giả định. Giữ mọi cấu
hình trong 40 cấu hình, mọi cửa sổ dự kiến và mọi vị trí không khả dụng.

Khoảng biểu thị tám tổ hợp ngưỡng/số mẫu, không phải khoảng tin cậy hoặc
điểm vận hành được chọn. Mỗi tỷ lệ dùng đủ 48 cửa sổ theo giả định ánh xạ
chưa kiểm chứng:

| Giả định xử lý / fps | N=1 s | 2 s | 3 s | 5 s | 10 s |
|---|---:|---:|---:|---:|---:|
| lý tưởng / 15 | 2.1–6.2% | 2.1–8.3% | 4.2–12.5% | 4.2–18.8% | 4.2–33.3% |
| lý tưởng / 30 | 2.1–8.3% | 2.1–10.4% | 2.1–14.6% | 2.1–20.8% | 4.2–39.6% |
| ấm / 15 | 2.1–6.2% | 2.1–8.3% | 4.2–10.4% | 4.2–18.8% | 4.2–33.3% |
| ấm / 30 | 0.0% | 0.0–2.1% | 0.0–4.2% | 0.0–8.3% | 0.0–12.5% |
| lạnh / 15 | 0.0–4.2% | 0.0–6.2% | 2.1–8.3% | 2.1–16.7% | 2.1–31.2% |
| lạnh / 30 | 0.0% | 0.0–2.1% | 0.0–4.2% | 0.0–8.3% | 0.0–12.5% |

Bảng tiếp theo dùng xác nhận đầu tiên trong toàn cửa sổ khả dụng, kể cả sau
N. Phân vị có điều kiện là có xác nhận; phần chờ thêm được tính cặp so với
cổng hiện tại không có hàng đợi. Chúng vẫn là phép tính độ nhạy theo cùng
giả định ánh xạ chưa kiểm chứng:

| Giả định xử lý / fps | Số xác nhận / 48 | p50 (s) | p90 (s) | p50 thêm (s) | p90 thêm (s) |
|---|---:|---:|---:|---:|---:|---:|
| lý tưởng / 15 | 3–28 | 2.90–18.88 | 18.88–25.87 | 2.90–18.88 | 18.88–25.87 |
| lý tưởng / 30 | 5–32 | 6.13–18.94 | 20.85–25.84 | 6.13–18.94 | 20.85–25.84 |
| ấm / 15 | 3–28 | 2.94–18.92 | 18.92–25.92 | 2.93–18.90 | 18.90–25.91 |
| ấm / 30 | 0–12 | 9.84–20.05 | 20.05–28.32 | 9.83–20.04 | 20.04–28.30 |
| lạnh / 15 | 3–28 | 9.81–20.05 | 21.44–25.92 | 9.78–20.04 | 21.43–25.91 |
| lạnh / 30 | 0–12 | 9.84–20.05 | 20.05–28.32 | 9.83–20.04 | 20.04–28.30 |

Hai trong tám tổ hợp tại 30 fps ấm/lạnh không có xác nhận, nên phân vị là
null; khoảng thời gian hiển thị dùng sáu tổ hợp còn lại. Không gán N làm
thời gian chờ cho ca thất bại. Báo cáo này thận trọng để phân vị vô điều kiện
là null nếu còn ca dự kiến chưa xác nhận; tệp đầy đủ cũng có phân vị có điều
kiện theo từng N. Cổng hiện tại dương tính ở cả 48 cửa sổ mô phỏng. Tại 15
fps ấm, mất 32–46 ca này trước N=10 giây và 20–45 ca trong toàn cửa sổ; tại
30 fps ấm là 42–48 và 36–48. Cuối cửa sổ chỉ còn 0–6 và 0–1 xác nhận tương
ứng còn hiệu lực. Chúng cho thấy chi phí của quy tắc khoảng trống/đặt lại
theo giả định, không đo khả năng giữ người thật. Mô phỏng lạnh thêm thời gian
nạp mô hình đầu tiên cố định 125,412 ms trên máy chủ; giữ riêng các lần nạp
sau, không chọn lần nhanh nhất.

Các phép tính công khai không giải quyết ánh xạ nguồn và không thay thế thử
nghiệm có đồng ý trên đèn với đồng hồ chụp/sẵn sàng gốc, vật thể thật, thời
điểm bước vào biết được và nhãn độc lập. Cổng tiếp tục tắt mặc định, chưa chọn
N hoặc ngưỡng.
