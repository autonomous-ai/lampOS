# Các công tắc

Chương trình đã đổi tên đọc biến `PAI_` trước. Trong một bản phát hành,
chương trình chỉ dùng biến `LAMP_` cũ khi không có biến mới. Giá trị mới
để trống vẫn được ưu tiên. Trình cập nhật giữ các biến riêng trong
`/etc/lampOS/update.env`.

Để dùng tác nhân mặc định cho công việc của kỹ năng, đặt
`PAI_SKILL_DEFAULT_AGENT=on` trong `pai-tasks.service` và
`LAMP_SKILL_DEFAULT_AGENT=on` trong `lamp-update.service`. Trên đèn sản phẩm,
khi dịch vụ cập nhật không đặt biến này, trình cập nhật đọc giá trị từ
`/etc/lampOS/update.env`. Giữ hai thiết lập đồng nhất.

## Chuyển nguồn cập nhật ổn định sang CDN

Sau mỗi vòng `serve --apply on`, trình cập nhật tự chuyển nguồn GitHub
ổn định cũ sang CDN khi lệnh đang chạy và cấu hình systemd cùng trỏ tới
nguồn cũ. Cấu hình bật tắt trước đây không còn tác dụng. Trình cập nhật
kiểm tra chữ ký, kênh và số bản phát hành trước khi ghi tệp bổ sung.
Nếu đã có tệp thường `zz-cdn-feed.conf`, trình cập nhật giữ nguyên tệp đó
và dùng `zzz-lamp-update-cdn.conf`. Nếu cả hai tên đều đã dùng hoặc tên
đầu bị chặn, nguồn giữ nguyên. Nếu đọc lại hoặc nạp lại thất bại, trình
cập nhật chỉ gỡ tệp vừa tạo.
Nguồn thử nghiệm, nguồn cục bộ và nguồn tùy chỉnh vẫn giữ nguyên.
Sau một giờ không đọc được CDN, đèn thử GitHub cho từng vòng.

## Ngắt lời (14 tháng 12)

Người dùng có thể nói tiếp để sửa yêu cầu trước khi đèn bắt đầu trả lời.
Sau khi dừng đèn bằng tay hoặc chạm đầu đèn, hệ thống vẫn xét câu ngắn
theo quy tắc thông thường. Mọi bo mạch, kể cả ReSpeaker Lite, đều tính
tín hiệu bắt đầu lời nói như nhau ở chế độ song công. Khi bị ngắt mà
không nhận được lời cuối, đèn không tự nói tiếp. Nếu chỉ nhận được một
phần câu, đèn vẫn có thể hỏi lại tùy mức ồn, khuôn mặt và khoảng cách
giữa các lần hỏi. Lệnh dừng được ưu tiên.

## Thông báo khi mất mạng hoặc dịch vụ từ chối (14/12/2026)

Mỗi lượt được nhận là lời nói khi mất mạng đều có thông báo tại đèn,
kể cả khi người nói hỏi lại ngay hoặc đèn không nghe thấy tên mình.
`PAI_OFFLINE_RINGS` chỉ điều khiển hẹn giờ và nhắc việc khi mất mạng.
`PAI_SIMPLE_CALL` vẫn điều khiển hiển thị trạng thái nghe, với khoảng
20 giây sau khi đèn phát lời nói, kể cả thông báo tại đèn. Nếu nhận
dạng giọng nói hoặc kết nối thất bại trước khi xác định lời gọi, đèn
vẫn có thể phát `turn_lost`. Khi dịch vụ từ chối yêu cầu bằng mã 4xx
khác 429, đèn phát `DOWN_LINE_CANNOT` nếu đã có sẵn cho từng lượt nói,
kể cả hai lượt trong cùng một phút. Sau khi phát, tuyến thoại gửi
`DownLineSaid` để tránh phát thêm `turn_lost` cho cùng một lượt.

CI ARM64 từ chối công tắc `PAI_*` kiểu bật/tắt mới trong mã sản phẩm,
kể cả khi bỏ một công tắc khác hoặc mặc định tắt (#10584). CI so sánh
bản hợp nhất với nút cha đầu tiên, đọc tên biến trong mã nguồn các crate
và giá trị mặc định trong deploy/product và deploy/units. Đường dẫn, cổng,
kích thước và lựa chọn bộ suy nghĩ là giá trị cấu hình. Với giá trị khác,
ghi miền giá trị vào bảng tiếng Anh và đánh dấu **setting**. Phép thử
bật/tắt trực tiếp vẫn bị chặn. Người duyệt kiểm tra tên ghép và cách dùng
gián tiếp mà công cụ không nhận ra. Chạy từ thư mục gốc của kho mã bằng

    python3 -B -I os/tools/feature-flag-check/check.py BASE HEAD

## Giữ kín danh tính khi chưa chắc chắn (#5738)

Khi bật `PAI_FACE_KNOWN_HOLD`, cả `pai-eyes` và chương trình phát lại
đều áp dụng cùng một quy tắc, không cần công tắc riêng. Nếu không đọc
được đặc trưng khuôn mặt và không còn theo dõi liên tục được cùng một
khuôn mặt ở gần, đèn tạm chuyển tên và mã khuôn mặt sang `known-unsure`
và `known-unsure-face`. Chương trình đọc tệp `known` sẽ không thấy tên.
Khi có khuôn mặt ở gần, đèn kiểm tra lại mỗi 0,5 giây. Mã theo dõi cũ
xuất hiện trở lại không đủ để khôi phục tên.

Một lần nhận diện mới sẽ xác nhận hoặc xóa danh tính. Thời hạn giữ
thông thường vẫn là 4 giây. Chế độ giữ lâu vẫn dùng giới hạn riêng
30 giây. Giọng nói thứ hai chờ tối đa 1 giây sau khi câu nói kết thúc.
Nếu vẫn chưa xác định được người nói, câu nói được tính cho cả phòng.
Khi tắt chế độ giữ, đèn bỏ nhận diện ngay nếu không đọc được đặc trưng.

## Trợ lý cục bộ (#10529)

Chọn `PAI_SECOND_CHAT=agent` và đặt `PAI_SECOND_AGENT_URL` thành
`http://127.0.0.1:<cổng>/v1` hoặc `http://[::1]:<cổng>/v1`. Cổng phải khác
0. Tuyến này không dùng khóa trò chuyện cá nhân. Sau khi kiểm tra tiếng gọi,
tiếng vọng, quyền riêng tư và lệnh dừng, đèn chỉ chuyển câu cuối cùng của
người nói. Đèn không gửi câu tạm, ảnh, ghi chú bộ nhớ, danh sách công cụ hay
khóa dịch vụ. Nếu lỗi, đèn không tự gửi lại câu đó cho mô hình khác.
Đèn giữ nguyên tên hàm trong lời đáp, không tự suy ra yêu cầu chụp ảnh.
Quy tắc bảo vệ bộ nhớ và lời hỗ trợ khẩn cấp vẫn áp dụng.

### Trợ giúp ứng dụng (#7415)

Tuyến giọng nói thứ hai đọc `apps/help` khi có bus. Công cụ chỉ đọc
`app_help` chỉ xuất hiện khi ít nhất một ứng dụng đã cài có hướng dẫn
hợp lệ còn hạn. Đèn trích dẫn hướng dẫn bằng ngôn ngữ đã chọn hoặc tiếng
Anh, không mở ứng dụng và không thực hiện lệnh trong phần trích dẫn.

## Thông tin về phòng (#9152)

Khi có dữ liệu
`world/state` còn hiệu lực từ `pai-world`, tuyến thoại thứ hai thêm vào
lời nhắc hệ thống một dòng tóm tắt về phòng, chẳng hạn như số người
trong tầm nhìn. Dòng này không chứa tên, mã khuôn mặt, hình ảnh hay lời
nói của bất kỳ ai. Nếu thiếu dữ liệu hoặc dữ liệu đã hết hạn, đèn bỏ qua
dòng này và không chờ.

## Quyền truy cập và tác vụ (14/12/2026, #10573)

Đã bỏ 11 lựa chọn thử nghiệm. Chế độ canh gác vẫn nhận lệnh bằng giọng
nói và thông báo không nêu tên khách. Ứng dụng không thể bật chế độ
canh gác hay ghi thêm vào bộ nhớ. Đèn vẫn xoá dữ liệu khi gỡ ứng dụng.
Cổng điều khiển qua mạng dùng tuỳ chọn Connect SDK đã xác thực. Khi mất
kết nối, đèn không tự xin tắt mic lần nữa.

Máy tính không thể xác nhận tác vụ thay người dùng. Việc theo dõi từng
bước chỉ diễn ra trong chế độ giám sát. Đã bỏ dịch vụ trả lời nhanh của
SDK và bước kiểm tra trước khi chuyển tác vụ. Việc chọn cổng vẫn theo
`LAMP_HERMES_GATEWAY`. Bộ cài riêng của từng tác nhân vẫn hoạt động.

## Giữ lựa chọn khởi động OpenClaw sau khi đổi tên (#11429)

Trình cập nhật kiểm tra tác nhân mặc định một lần mỗi lượt và mỗi 10 giây
giữa các lượt. Khi chọn OpenClaw, trình cập nhật khởi chạy cổng nếu cần.
Bản cài mới bật cổng lúc khởi động. Khi vẫn còn biên nhận
`migration-kept.json`, cả hai lần kiểm tra đều giữ nguyên liên kết khởi
động của OpenClaw, kể cả khi chưa có liên kết. Chọn tác nhân khác sẽ dừng
cổng OpenClaw và gỡ liên kết. Khi chưa biết lựa chọn, đèn giữ nguyên trạng
thái cổng.

## Dọn các tuỳ chọn chưa dùng (14/12/2026)

Đèn dùng ngưỡng gọi bình thường cả khi di chuyển. Tiến trình nhận tên
không chạy mô hình dừng riêng. Đèn vẫn xử lý yêu cầu dừng qua giọng nói.
Khi ứng dụng được phép điều khiển theo bản đồ tầm với hợp lệ, thân đèn
vẫn đọc giới hạn của từng khớp. Đèn không chấm điểm tiếng ho hay hắt hơi,
không liếc theo lời nhận xét và không tải âm thanh từ URL. Mỗi lần tìm
trong bộ nhớ cục bộ đều tạo lại vector của câu hỏi.
## Ghi chú bộ nhớ trong lượt nói (13/12/2026)

Đã bỏ tuỳ chọn đưa ghi chú bộ nhớ lên đầu yêu cầu. Như trước đây trên đèn,
ghi chú vẫn nằm sau các lượt hội thoại, cùng với giờ và thông tin về phòng.

## Tiếp lời sau câu trả lời của đèn (13/12/2026)

Đã bỏ thử nghiệm chặn câu tiếp lời không liên quan đến câu trả lời trước
và hai ngoại lệ dựa vào khoảng thời gian 3 giây hoặc khuôn mặt người gọi
đang nói. Cả ba đều tắt trong sản phẩm. Đèn vẫn đối chiếu từ ngữ khi
người dùng chen lời để sửa hoặc hỏi về câu trả lời đang phát.

## Light-ASD chỉ giải mã các hàng quanh khuôn mặt (#10241)

Không có công tắc: đây là cách mắt luôn giải mã mỗi khung hình mà Light-ASD
cắt mặt. Camera của đèn đặt một điểm khởi động lại (restart marker) ở mỗi
hàng MCU, nên luồng cắt mặt cắt khung hình tại các điểm đó, chỉ giữ các hàng
từ đỉnh đến đáy vùng khuôn mặt (`asd::decode_rows_for_faces`,
`asd::rows::cut`), rồi libjpeg-turbo giải mã phần đó. Các hàng phía trên
khuôn mặt không còn phải giải mã. Ảnh cắt mặt giống từng byte với cách giải
mã cả chiều rộng như trước, vì ảnh xám chỉ lấy từ một thành phần, không cần
các hàng bên cạnh: ảnh xám của khung hình xám, hoặc kênh Y của khung hình
YCbCr khi Y có hệ số lấy mẫu lớn nhất theo cả chiều ngang lẫn chiều dọc.
`asd::rows::layout` xác định hệ màu như libjpeg (có APP0 JFIF là YCbCr; nếu
không thì theo transform của APP14 Adobe, 1 là YCbCr, 0 là RGB; nếu không
nữa thì theo ID thành phần, chỉ 'R', 'G', 'B' là RGB). Khung hình của camera
không có cả hai marker, ID là 1, 2, 3 và Y lấy mẫu 2 x 1 (mọi khung hình đã
ghi). Với khung hình RGB, ảnh xám dùng cả G và B, mỗi kênh được nội suy từ
các hàng xung quanh, nên phần cắt sẽ khác ở mép (phép thử của người review
trên khung hình RGB 4:2:0: khác 55 đến 88 điểm ảnh); khung hình có kênh màu
lấy mẫu mịn hơn Y cũng vậy: cả hai đều không được cắt. Bộ đệm của phần cắt
được xoá về 0 sau mỗi khung hình và khi camera đóng hoặc không còn quyền
nhìn. Khung hình nào không cắt được (không có điểm khởi động lại ở mỗi hàng,
không phải baseline, hệ màu không phải YCbCr hay xám, Y không có hệ số lấy
mẫu lớn nhất, điểm đánh dấu sai thứ tự, dữ liệu bị cụt, libjpeg từ chối phần
cắt) thì được giải mã cả chiều rộng như trước (`asd::decode_for_faces`):
không bao giờ mất một khung hình mà cách cũ giải mã được. Nhật ký ghi mỗi lý
do một lần (`asd::NotCut`: `a frame not cut to its faces' rows (why):
decoded whole-width`, hoặc với khung hình không cách nào giải mã được, như
một khung hình hỏng, `(why): not decoded whole-width either, counted
undecoded`), nên một khung hình hỏng không che mất lý do khác. Dòng mỗi phút
đếm số khung hình đã cắt theo hàng (`N by their faces' rows`) và số khung
hình giải mã cả chiều rộng (`N whole-width`), mỗi số chỉ ghi khi lớn hơn 0.
Khung hình có vùng khuôn mặt bắt đầu ở hàng điểm khởi động lại đầu tiên
(không có gì phía trên để bỏ qua, giải mã nguyên khung hình) không được đếm
vào số nào (`asd::ByRows`).

Trên máy Mac, với các khung hình 1280 x 960 có mặt ở gần (19.346 khung hình
của năm phiên ghi), mỗi lần giải mã mất ít thời gian hơn 17% đến 41%, mọi ảnh
cắt mặt giống hệt. Trên lamp-6baf (14/12, bản dựng gốc so với bản dựng này,
lần lượt từng khối 5 phút, có mặt người ở bàn): 87,9% khung hình được cắt
theo hàng, 0,03% giải mã cả chiều rộng. Mỗi lần giải mã và cắt mặt mất cùng
thời gian (4,39 ms ở bản gốc, 4,41 ms ở bản này), pai-eyes dùng ít hơn 0,9
điểm của một lõi (40,6% còn 39,8%), Light-ASD đọc như nhau. Khi mặt ở gần,
các hàng phía trên chỉ là phần nhỏ của khung hình, nên mức 17% đến 41% trên
Mac không lặp lại trên đèn. Chi tiết: `docs/eyes.md`, mục "Each frame cut to its faces' rows".
Từ #10543 (mục dưới), phần cắt này áp dụng cho các hàng mà ảnh cắt mặt đọc,
khi khung hình được cắt mặt; khung hình mà libjpeg không đọc được phần đầu
(header) vẫn được cắt theo vùng khuôn mặt ngay khi đến, như trên.

## Light-ASD giải mã khung hình khi cắt mặt, chỉ các hàng ảnh cắt đọc (#10543)

Không có công tắc. Trước đây luồng cắt mặt giải mã mỗi khung hình ngay khi
nó đến: toàn bộ vùng khuôn mặt (ô vuông cắt mặt của mỗi khuôn mặt, thêm một
phần tư ô vuông ở mỗi phía), vì hộp khuôn mặt dùng để cắt chỉ được chốt 5
khung hình (0,2 giây) sau đó. Nhưng ảnh cắt mặt chỉ đọc nửa giữa các hàng
của ô vuông (phép thu nhỏ về 224 chỉ giữ 112 điểm ở giữa), nên khoảng hai
phần ba số hàng đã giải mã không bao giờ được đọc. Nay mỗi khung hình được
giữ nguyên như camera tạo ra cho tới khi cắt mặt, rồi mới được giải mã: các
cột như cũ (vùng khuôn mặt), nhưng chỉ các hàng mà ảnh cắt đọc
(`asd::decode_rows_read`), khung hình trước hết được cắt tại các điểm khởi
động lại theo các hàng đó (`asd::decode_region_cut`), nên các hàng phía
trên không còn phải giải mã entropy, và không hàng nào phía dưới được đọc.
Mỗi điểm ảnh mà ảnh cắt đọc giống hệt điểm nó đọc trên vùng khuôn mặt như
trước (`asd::crop_rows` giữ mỗi hàng trong các hàng của vùng đó, như
`asd::crop`), nên mọi ảnh cắt mặt giống từng byte: trên các khung hình đã
ghi, 46.447/46.447 ảnh cắt của 43.403 khung hình có mặt giống hệt
(`examples/asd_rows_read_check.rs`;
`docs/verification/eyes-cpu-cut-20261214/`).

Khung hình mà libjpeg không đọc được phần đầu vẫn được giải mã ngay khi đến
như trước (`asd::decode_rows_for_faces`). Khung hình mà libjpeg không cho
các hàng đó thì được giải mã khi cắt mặt theo toàn bộ vùng khuôn mặt, như
khi nó đến, được đếm trong dòng mỗi phút (`N in their faces' whole region`,
chỉ ghi khi lớn hơn 0) và mỗi lý do được ghi vào nhật ký một lần. Con số
`ms a decode and crop` của dòng mỗi phút là thời gian của mỗi lần giải mã;
khung hình bị bỏ khi đang chờ (khi xoá, khi hết một lượt nói) được đếm vào
số khung hình nhưng không vào số lần giải mã. Bộ đệm của phần cắt thuộc
luồng cắt mặt (`asd::Cropper`), được xoá về 0 sau mỗi lần giải mã và khi
xoá. Khung hình đang chờ cắt mặt là cả khung hình JPEG màu của camera (không
chỉ vùng xám quanh khuôn mặt), chỉ trong bộ nhớ, tối đa 5 khung hình, bị bỏ
theo tuổi 2 giây như ảnh cắt mặt và ngay khi xoá, nên không khung hình nào
được giữ quá khoảng 2,2 giây.

Trên Mac (`docs/verification/eyes-cpu-cut-20261214/`, so với cách
pai-voice giải mã cả vùng khuôn mặt khi khung hình đến, trên cùng các khung
hình): ghi hình 25 khung hình mỗi giây ngày 9/12 (640 x 480, 19.455 khung
hình có mặt) từ 0,451 còn 0,107 ms mỗi khung hình (giảm 76%); khung hình
của bảy phiên ghi giảm 63% đến 77%. Trong 43.362 lần giải mã khi cắt mặt,
43.359 lần được cắt tại các điểm khởi động lại, 3 lần giải mã cả chiều
rộng, 0 lần phải giải mã cả vùng khuôn mặt. Trên lamp-6baf, bản xếp chồng
có cắt tại các điểm khởi động lại (`dde7cf56d6`, #10241 và #10543; ROW trên
#10543, c7691036441), cặp 1 (cặp 2 không tính: khối gốc không có ai ở gần):
mỗi lần giải mã từ 3,25 còn 1,30 ms, pai-eyes từ 38,5% còn 32,4% của một
lõi. Chi
tiết: `docs/eyes.md`, mục "The frame" và "Only the rows the crops read".

## Light-ASD chỉ giải mã và đọc khi có một câu nói (#10784)

Không có công tắc. Với `PAI_EYES_SPEAKING_SPAN`, mọi khung hình có khuôn
mặt ở gần đều được gửi tới luồng cắt mặt của Light-ASD, và trước đây luồng
này giải mã mỗi khung hình và đọc mỗi giây, dù có ai nói hay không. Nhưng
quyền phủ quyết của SPAN và CARRY chỉ dùng các lần đọc có giây kết thúc sau
khi câu nói bắt đầu (`asd::Verdicts::running_mean`, `evidence`). Nay mỗi
khung hình mang theo câu nói mà mắt biết khi khung hình đến (`asd::Job::line`:
lúc bắt đầu của đoạn nói bao trùm khung hình, `own_speech::Shared::span_at`,
cũng là đoạn mà SPAN của mỗi lần nhìn đọc). Hộp khuôn mặt vẫn được chốt như
trước, 5 khung hình sau; rồi, khi chưa có câu nói nào cần, khung hình được
giữ nguyên như camera tạo ra và bị bỏ mà không giải mã khi đã cũ hơn khung
hình mới nhất đến luồng cắt mặt 1,5 giây (`asd::LAZY_HOLD_US`); khi không có
khung hình nào đến (camera ngừng), tuổi 2 giây của ảnh cắt mặt (`RING_US`,
kiểm tra mỗi 200 ms) sẽ bỏ nó. Một giây của một khuôn mặt chỉ được đọc khi có câu nói
bắt đầu trước lúc giây đó kết thúc, và khung hình mới nhất đi kèm câu nói đó
cách lúc kết thúc tối đa một giây (`asd::LINE_TAIL_US`). Khi đó các khung
hình của giây đó mới được giải mã, theo thứ tự, giống như khi mỗi khung hình
được giải mã lúc cắt mặt. Giây nào đến hạn trước khi mắt biết câu nói (đoạn
nói của mắt được tìm ra sau khi bắt đầu 224 ms, p50, tối đa 272 ms, trên
`mic2.wav` của ba lần chạy màn hình) thì được đọc muộn, ngay khi biết câu nói
(`asd::Cropper::line`). Giây nào mà khung hình đã bị bỏ thì không được đọc,
thay vì đọc khi thiếu khung hình, và được đếm. Không có SPAN, khung hình chỉ
đến khi có câu nói và mọi giây được đọc như trước. Bản phát lại và bộ đọc
một luồng của các bài kiểm thử (`asd::Reader`) vẫn đọc mọi giây.

Mọi giây được đọc giống từng byte với khi không có thay đổi này (25 ảnh cắt
và 100 khung MFCC), và không bỏ sót giây nào mà một câu nói cần
(`docs/verification/eyes-asd-lazy-20261215/`). Các giây không câu nói nào
đọc, cùng khung hình của chúng, không bao giờ được giải mã. Dòng mỗi phút kết
thúc bằng `N frames not decoded for no line, N seconds read late as their
line began, N let go, the longest catch-up N frames in N ms` (lần đọc bù dài
nhất trong phút: số khung hình đã giải mã và thời gian). Trên lamp-9e5f
(16/12, pai-eyes của main 7feece2914 so với bản này, hai cặp khối 5 phút với
đoạn phim khuôn mặt tắt tiếng; các tệp của lần chạy được đính kèm PR dưới
dạng bản phát hành thử `lampos-rows-10784`, tệp cho từng số liệu có trong
README của `docs/verification/eyes-asd-lazy-20261215/`): lần 1 đạt 8/8 tiêu
chí, pai-eyes giảm 3,6 điểm của một lõi (36,5 xuống 32,9, trung vị của 60
mẫu của mỗi bản, gộp cả hai khối; theo cặp 36,1 xuống 31,4 và 37,5 xuống
34,2, trung bình của hai cặp giảm 4,0), 6.099 trên 11.838 khung hình (52%)
không được giải mã. Lần 2, trên bản có các sửa của lần duyệt: đạt 8/8,
pai-eyes giảm 5,4 điểm (30,1 xuống 24,7; theo cặp 30,9 xuống 24,9 và 29,4
xuống 24,6), 10.843 trên 11.854 khung hình (91%) không được giải mã. Không
giây nào bị bỏ, không giây nào được đọc muộn, không khung hình nào bị bỏ
qua hàng đợi ở cả hai lần. Thời gian đọc bù đã được đo trên đèn ở lần 2: lần
đọc bù dài nhất là 20 khung hình trong 60,3 ms, 3,0 ms mỗi khung hình, khoảng
gấp đôi thời gian giải mã ước tính (1,27 ms); với tốc độ đó, câu nói tệ nhất
của các khung hình đã ghi (muộn 2 khung hình, giải mã 28) mất khoảng 165 ms.
Con số đó vượt hàng đợi 4 khung hình của luồng cắt mặt (160 ms,
`asd::QUEUE`), nên trong một câu như vậy một khung hình camera có thể bị bỏ
khi đang đọc bù, được đếm trong `dropped` của dòng mỗi phút, không bao giờ
phải chờ; cả hai lần chạy trên đèn đếm 0. Việc đọc bù chạy trên luồng cắt
mặt, không bao giờ trên vòng nhìn của mắt hay trên giọng nói. Số `seconds
read` của Light-ASD mỗi phút nay chỉ đếm các giây của câu nói, nên giảm khi không ai
nói. Quy tắc mất kết quả đọc (`asd::READS_LOST_AFTER_US`) vẫn đếm qua các
câu nói như trước; vì các giây giữa hai câu không còn được đọc, hai giây đọc
lỗi cách nhau từ 30 s trở lên, mỗi giây ở một câu, sẽ đánh dấu mất kết quả
đọc, và SPAN đọc như khi không có nó cho đến khi có lần đọc tiếp theo, khoảng
một giây sau khi câu bắt đầu. Khung hình đang chờ là cả khung hình JPEG màu
của camera, chỉ trong bộ nhớ: 5 khung hình chờ cắt mặt, và khi không có câu
nói thì thêm những khung hình trong 1,5 giây tính từ khung hình mới nhất đến
luồng cắt mặt (khoảng 37); khi camera ngừng gửi khung hình, chúng bị bỏ theo
tuổi 2 giây (`RING_US`) như ảnh cắt mặt, và bị bỏ ngay khi xoá. Khoảng 42
khung hình là khoảng 5,7 MB với kích thước trung vị 136 KB mỗi khung hình
(ước tính từ các bản ghi của mắt, chưa đo trên đèn). Chi
tiết: `docs/eyes.md`, mục "Only for a line".

## Các công tắc đã bỏ ngày 11/12/2026

Ngày 11/12, chủ sản phẩm quyết định: công tắc nào đã bật sẵn trong sản phẩm
thì bỏ công tắc. Hành vi đó luôn bật, biến môi trường không còn, nên dòng của
nó trong `docs/switches.md` cũng được xoá. Hôm đó các công tắc sau được bỏ:

- cuối lượt nói: ngưỡng sàn 500 ms có tính cả phần đầu câu, câu ngắn từ
  0.2 s cũng được hỏi mô hình, kết quả dưới 0.5 được giữ như câu chưa xong,
  kết quả chưa chắc chờ 1200 ms im lặng (`coordinator/endpoint.rs`);
- tiến trình xét cuối lượt: các luồng không quay chờ, và chạy ở mức ưu tiên
  thời gian thực 10 (`WORKER_PRIORITY`);
- camera theo quyền của mắt, cùng với micrô;
- `PAI_SECOND_OPEN_NAME`: câu có từ cuối dừng ngay trước một cái tên ("Hey
  Lamp, my name is") được trả lời không sớm hơn 2,5 s sau khi câu kết thúc,
  và cái tên nói tiếp theo được nối vào câu đó, nên hai phần được hỏi như một
  câu (#2135);
- `PAI_NAME_FACE_OR_WORDS`: ở tuyến thứ hai, khi tên của đèn chỉ được nghe
  thấy trong âm thanh của phòng với điểm dưới 0,95, nó chỉ được tính khi có
  khuôn mặt quay về phía đèn hoặc lời trong câu gọi đèn; và một câu không có
  lời mà lần nghe tên bị ngưỡng nghe khẽ gạt đi thì không cần nhìn lại lần
  hai (#8136);
- giọng khi mất mạng: câu báo mất mạng, nhịp thở màu hổ phách, "back online";
- khi mất mạng lâu, mỗi lượt nói đều nghe câu báo, và `turn_lost` lấy từ bộ
  nhớ đệm giọng nói;
- lời nói chen vào câu của chính đèn trong phòng đông người được bỏ qua (vẫn
  tắt khi có `PAI_SIMPLE_CALL`, như trước);
- âm thanh đầu tiên của tuyến thứ hai phát sau 100 ms âm thanh
  (`SECOND_PLAYOUT_START_MS`);
- tạm giữ các lượt khi dịch vụ mô hình từ chối đèn;
- sau một tiếng gọi tên trơn, âm thanh tiếp theo được nhận ngay (chỉ cần
  `PAI_SECOND_NAME_CARRIES`).

tiến trình tuyến thứ hai được bỏ:

- âm thanh chờ: một tiếng "Hm." khẽ khi vòng đầu của một lượt chậm, và một
  lần mỗi câu trả lời khi một vòng chat tiếp theo chậm sau câu dẫn;
- câu báo đang chậm: "Sorry, my thoughts are slow just now. Ask me again in
  a moment." khi chat của một lượt không bắt đầu được (cờ `--wait-cue` và
  `--down-line` của tiến trình nay luôn được truyền);
- mỗi lượt được nói và lưu cho người (hoặc cả phòng) được nhận cùng yêu cầu
  đó, không bao giờ cho chủ phiên (ngữ cảnh theo phạm vi);
- sau mười phút yên lặng, lượt tiếp theo hỏi lại ghi chú của bộ nhớ (khi có
  bộ nhớ Days);
- câu nói được mang theo, khi được đọc là của người đó, được ghi vào nhật ký
  của chính họ (bước T9 của kế hoạch giữ danh tính);
- địa chỉ gần của relay cho chat, giọng nói và phần nghe, được hỏi ở nền,
  không bao giờ chặn đường của một lượt;
- kết nối của chat được mở sẵn khi một câu bắt đầu;
- kết nối của giọng nói đã cấu hình được mở sẵn khi một câu bắt đầu;
- kết nối chat đang rảnh được giữ tối đa 25 s (`CHAT_POOL_IDLE`), và việc
  mở sẵn đến sau 20 s;
- hàm `weather` cho thời tiết ở mọi nơi, mọi ngày, chỉ tra khi được hỏi;
- một câu cắt ngang câu trả lời của đèn ngay khi nó bắt đầu thì giữ các từ
  cuối là của người nói, không bị bỏ đi như tiếng vọng của chính đèn.

## Các công tắc phát triển đã xoá ngày 13/12/2026

Đợt dọn của PM yêu cầu mỗi công tắc đang chờ hoặc được phát hành, hoặc bị
xoá. Các công tắc pai-eyes dưới đây đều tắt trong sản phẩm, và Light-ASD
(`PAI_EYES_SPEAKING_ASD`) đã thay chúng trong phần chú ý đã phát hành, nên
mỗi công tắc được xoá cùng mã, kiểm thử và dòng của nó (#9157):

- `PAI_EYES_ASD_LONG_SPAN`: lần đọc Light-ASD cuối của một dòng nói dài
  bác một `yes` (lý do `asd_long_span_veto`).
- `PAI_EYES_SPEAKING_LIPS`: chỉ riêng môi quyết định một cửa sổ đã qua
  mesh khi không nghe thấy dòng nói nào (lý do `few_fit_looks`). Cách đọc
  môi vẫn giữ, do `PAI_EYES_SPEAKING_HEARD` dùng khi đang nghe một dòng.
- `PAI_EYES_SPEAKING_ONE_FACE`: khuôn mặt duy nhất ở gần được coi là đang
  nói chỉ dựa vào dòng nói mà giọng nghe thấy (lý do `one_face`,
  `from: heard`), quy tắc cho phòng yên tĩnh.

## Các công tắc đã bỏ ngày 14/12/2026

- `PAI_WAIT_KEEPS_ANSWER` và luồng nhận dạng lời nói riêng đã được gỡ.
  Người dùng có thể nói tiếp để sửa yêu cầu trước khi đèn bắt đầu trả lời.
  Sau khi dừng đèn bằng tay hoặc chạm đầu đèn, hệ thống vẫn xét câu ngắn
  theo quy tắc thông thường. Mọi bo mạch, kể cả ReSpeaker Lite, đều tính
  tín hiệu bắt đầu lời nói như nhau ở chế độ song công.
- `PAI_CUT_IN_WORDLESS_RESUMES` đã được gỡ. Khi bị ngắt mà không nhận được
  lời cuối, đèn không tự nói tiếp. Nếu chỉ nhận được một phần câu, đèn vẫn
  có thể hỏi lại tùy mức ồn, khuôn mặt và khoảng cách giữa các lần hỏi.
  Lệnh dừng được ưu tiên.
- `PAI_EYES_ASD_MFCC` (đặt `own` trong sản phẩm từ lần bật của #9157):
  pai-eyes luôn tự tạo MFCC cho Light-ASD từ `mic2/audio`, trên luồng của
  bộ dò lời nói riêng của mắt (eyes.md, "The sound made here"). Phía còn lại
  của công tắc, socket MFCC của giọng nói
  `/run/pai-voice-eyes/mfcc.sock`, vốn không phần nào của sản phẩm phục
  vụ, được xoá khỏi mã cùng với nó (quy tắc topic, #10152). Light-ASD nay
  cần `PAI_EYES_SPEECH_OWN` đang có hiệu lực; thiếu nó thì nói một lần khi
  khởi động, và cách đọc của `PAI_EYES_SPEAKING_HEARD` được giữ, như khi
  thiếu bất kỳ phần nào khác.
- `pai-eyes --frame-link`, cùng `--frame-link-boots` (#6543, #6693; đã tắt
  trong sản phẩm từ #10393): đường truyền khung hình riêng của camera cho
  `pai-seen` tại `/run/pai-eyes-frames/camera.frames`, với hai mã boot
  mà `pai-seen frame-link` giữ trong `/run/pai-seen/frame-link.env`,
  được xoá khỏi mã (quy tắc topic, #10152). `pai-seen` đọc `camera/image`.
  Lệnh `frame-link` của nó và các cờ `serve --frames-socket`, `--own-boot`,
  `--controller-boot`, `--frame-link-file` cũng được bỏ theo (eyes.md, "The
  camera's frame link for pai-seen (removed)").
- `PAI_EYES_FAST_STREAM` (pai-eyes): `camera.stream` của một máy tính đã
  ghép đôi nhận mọi khung hình camera tạo ra (`fast: true`), nay lấy từ
  `camera/image` trên bus, ở bất cứ đâu pai-control thấy được thư mục của
  mắt chứa tệp của topic đó; ở nơi khác, pai-control không có camera
  (từ #10152 mắt không còn giữ tệp ảnh nhìn, sight file). Socket khung hình
  riêng của mắt mà công tắc này bật
  (`/run/pai-eyes/frames.sock`, `--frames-socket` của pai-eyes và
  pai-control) cũng bị bỏ cùng nó (control.md, "The camera"; quy tắc
  topic, #10152; #10547).

## Các công tắc đã bỏ ngày 17/12/2026

Cả ba (bật trong sản phẩm) bị bỏ theo nhóm 4 của #10529 và mục tiêu "Không
thêm quy tắc mới trong code" (Leo và PM, 15/12): không đoạn code nào chọn
điều mô hình thấy bằng cách so từ, đếm hay hẹn giờ; mô hình tự quyết qua
lời nhắc và định nghĩa công cụ (các tham số ngày và khoảng ngày của recall).

- `PAI_MEMORY_HITS_JOURNAL`: bỏ tuần 7 ngày của nhật ký (tối đa 3 dòng của 7
  ngày gần nhất sau những điều đã nhớ, `HITS_JOURNAL`, `HITS_JOURNAL_DAYS`,
  `HITS_JOURNAL_NOTE`). Các dòng đã kể của một lượt nói chỉ còn đến từ
  `PAI_MEMORY_HITS_TOLD`, và chốt chặn người hỏi không xác định của #4196
  giữ nguyên chỉ với công tắc đó.
- `PAI_MEMORY_LOOKUP_FOCUS`: bỏ các quy tắc theo từ của nó. Lần tìm dòng đã
  kể không còn bỏ từ gọi, từ nhắc lại hay từ chỉ thời gian khỏi câu nghe
  được, không cụm thời gian nào («yesterday», «last night», «last week»)
  thành khoảng ngày của lần tìm, và câu hỏi về hôm nay không còn tìm thêm
  «tomorrow» hay đọc «tomorrow» nói hôm trước thành tối nay. Những gì sản
  phẩm đã chạy cùng nó vẫn giữ, không cần công tắc: `alias` ở mọi lần recall
  và ở lần tìm dòng đã kể của chính người hỏi, ghi chú dòng đã kể về từ khác
  và tên nghe nhầm, điều đã nhận thấy được kể trước, danh sách đã nhớ khớp
  theo gốc từ, và mô tả `about` của recall (`RECALL_ABOUT`). Không còn con số dòng
  nào: mọi dòng lần tìm trả lời mà các luật dòng đã kể giữ lại đều có thể
  được kể, mỗi dòng cắt còn `HIT_CHARS` (160 ký tự), chỉ bị giới hạn bởi
  giới hạn của từng yêu cầu (20 mục trong 8.192 byte cho người hỏi và
  8 mục trong 4.096 byte cho phòng). Dòng nối dùng chung giới hạn ký tự
  với các mục trả về. Một điều đã nhận thấy được kể ở đúng chỗ theo thứ hạng,
  không bao giờ lên trước (#10529 nhóm 7).
- `PAI_MEMORY_DAY_LINES_NO_WORD`: không cụm thời gian nào trong `about` của
  recall được đọc thành khoảng ngày, và giọng nói không gửi `day_lines`. Mô
  hình đưa ngày qua `days_ago` của recall (hoặc `days_ago_from` và
  `days_ago_to`); `about` giờ nói "Never a day or time: give that as
  days_ago", và rằng có `days_ago` thì chỉ tìm các câu của ngày đó có chung
  từ với nó (không có câu nào chung từ thì không có gì; bỏ `about` để nghe
  cả ngày). pai-memory vẫn nhận `day_lines` (giao thức không đổi), nhưng
  không giọng nói nào gửi nó nữa.

## Các công tắc đã bỏ ngày 16/12/2026

- `pai-eyes --visits` (bật trong sản phẩm từ #10573, qua tệp của
  `pai-seen visits`, `/run/pai-seen/eyes-visits.env`, mà unit của mắt nạp
  bất kể lựa chọn đồng ý là gì): mắt đếm số lần ghé thăm, và nói trên
  `humans/familiar`, khi lựa chọn đồng ý của chủ đèn cho hoạt động được
  thấy còn hiệu lực, như `pai-seen` nói trên `seen/opt_in`
  (`pai_msgs::SeenOptIn`, chỉ nhận từ `pai-seen.service` chạy bằng `pai`),
  và dừng ngay khi có lời không: quy tắc topic, #10152 (eyes.md, "How
  familiar a remembered person is"; seen.md, "The opt-in on the bus").
  `--visits`, mà các unit cũ còn truyền (`--visits environment` trong unit
  trước unit này, `PAI_EYES_VISITS` của tệp, hoặc tên cũ trong một bản phát
  hành), được nhận một lần rồi bỏ qua, kèm một dòng nhật ký lúc khởi động.
  Tệp đó, `pai-seen visits`, dòng `EnvironmentFile=` và
  `--visits environment` trong unit của mắt, và thư mục chạy của `pai-seen`
  cũng bị bỏ cùng nó.

## Các công tắc đã bỏ ngày 15/12/2026

- `pai-eyes --sight-from-look` (đặt `on` cùng `--full-look` trong unit sản
  phẩm từ nửa sản phẩm của #2791; Ten trên #2602): khung làm việc ngang 320
  điểm ảnh của tệp sight được mã hoá từ chính ảnh đã giải mã của lần nhìn,
  thay vì giải mã rồi thu nhỏ lại từ khung đầy đủ (lamp-75c9, 22/10: bước
  "sight file" trong dòng 10 s giảm từ 37,7 xuống 8,6 ms mỗi lần nhìn). Tệp
  sight đã bị bỏ (quy tắc topic, #10152): mọi bên đọc lấy ảnh từ
  `camera/image`, nên mắt không còn mã hoá và ghi một khung ngang 320 điểm
  ảnh mỗi lần nhìn. `--sight-from-look` và `--sight-file`, mà các unit cũ còn
  truyền, mỗi cờ được nhận một lần rồi bỏ qua, kèm một dòng nhật ký lúc khởi
  động; cả unit sản phẩm lẫn unit mẫu đều không truyền chúng (eyes.md, "What
  the model sees"). `tools/played/full-look-row.sh`, công cụ đo chi phí của
  cờ này, cũng bị bỏ cùng nó.

## Chuẩn bị câu trả lời khi dùng Nova (#9658)

`PAI_SECOND_PAUSE_CHAT` mặc định tắt. Khi bật `PAI_SECOND_PREPARED=on`,
có thể chọn thời điểm đèn bắt đầu chuẩn bị câu trả lời từ các từ Nova nhận dạng tạm thời.

| Giá trị | Thời điểm bắt đầu |
|---|---|
| `end` | Chỉ khi đèn xác định lượt nói đã kết thúc, Nova vẫn đang chờ các từ cuối cùng và đã có kết quả tạm thời. Nếu Nova đã chốt lời nói thì đèn xử lý kết quả theo cách thông thường. |
| `on` | Khi bật thêm `PAI_SECOND_EARLY_FINALIZE=on`, đèn có thể thử tối đa hai lần từ kết quả tạm thời trong các khoảng ngừng của một lượt nói. |
| Bỏ biến hoặc đặt giá trị khác | Đèn dùng cách chuẩn bị câu trả lời hiện hành. |

Đèn chỉ dùng câu trả lời đã chuẩn bị khi kết quả nhận dạng cuối cùng có cùng các từ,
cùng chữ hoa chữ thường (chỉ dấu câu và khoảng trắng được khác), với lời dùng để chuẩn bị, ngữ cảnh hội thoại và các ghi chú vẫn khớp, và lượt nói
được chấp nhận. Lúc đó đèn mới được phát âm thanh hoặc chạy công cụ. Công tắc này
chỉ áp dụng cho Nova. Đèn đọc giá trị khi mở luồng nhận dạng.

## Cấu hình thư viện Python cho tập lệnh (#11111)

Thư viện chỉ đọc tên cũ khi biến mới không có trong môi trường.
Nếu biến mới có giá trị rỗng, thư viện dùng giá trị mặc định.

- `PAI_HOME` (tên cũ `LAMPOS_HOME`) chỉ thư mục lưu khóa và thông tin
  ghép đôi. Mặc định là `~/.config/lampos` để giữ các kết nối đã ghép đôi.
- `PAI_LOG` (tên cũ `LAMPOS_LOG`) đặt mức ghi nhật ký. Chỉ mức `debug`
  mới ghi các khung dữ liệu đã che thông tin nhạy cảm ra stderr. Thư viện
  bỏ khoảng trắng ở hai đầu và không phân biệt chữ hoa, chữ thường.
  Mặc định thư viện không ghi các khung dữ liệu này.

## Connect SDK và kit phát triển (#9438)

Connect SDK mặc định bật sau khi thiết lập. Máy tính cùng mạng với robot dùng
cầu nối SDK ở cổng 8765 mà không cần ghép đôi hay xác nhận. Cổng TLS riêng của
Control vẫn yêu cầu ghép đôi. Ứng dụng (`control.set`) và tài khoản root
(`pai-setup kit off` hoặc `pai-setup kit on`) điều khiển cả hai cổng.
Khi không có `/etc/systemd/system/pai-control.service.d/developer.conf`,
`pai_msgs::kit::on()` trả về bật trừ khi còn dấu `developer.pending`. Tệp đặt `PAI_CONTROL=off` hoặc cấu hình
không hợp lệ đều đóng quyền truy cập. Bridge dùng lệnh chỉ đọc
`pai-setup kit check` làm ExecCondition.

Thao tác giữ khóa updater, dừng Bridge trước, đổi thiết lập, tải lại systemd,
khôi phục Eyes/Tasks đang chạy, khởi động lại Control rồi bật Bridge cuối cùng.
Tắt đóng Bridge và cửa local agent trước khi trả lời. Vẫn giữ phục hồi qua
developer.pending; reset xóa thiết lập và marker. Cài đặt giữ lựa chọn ứng
dụng và không tạo liên kết unit. Quyền camera, riêng tư và giới hạn chuyển
động vẫn có hiệu lực.

Xem [vòng đời kit](developer-kit-product_vi.md) và [danh mục tiếng Anh](../switches.md).

## Ghi chữ nghe được của câu ngắn (#9784, `PAI_SHORT_LINE_TEXT`)

Tắt trừ khi đặt đúng `on`; **không bao giờ nằm trong unit sản phẩm, vì nó ghi chữ
nghe được vào journal.** Chỉ được bật bằng drop-in `/run` của kit trên đèn thử,
nơi chỉ có giọng tổng hợp và không có người (không bao giờ trên Kai hay đèn có
phiên của người thật), và kit gỡ nó khi trả đèn (Lead, 13/12, #9784). Trên route
thứ hai, một câu từ 1 đến 3 từ được trả lời (không bị giữ như chỉ gọi tên) ghi
`request N: a short line is answered: heard "<chữ>", …
(PAI_SHORT_LINE_TEXT)`, chữ cắt còn tối đa 80 ký tự (`short_line_text`).
Ngoài ra không đổi gì.

Trong bảng công tắc nó được đếm là `setting` (công cụ chỉ dành cho kit), không
phải một hành vi đang tắt. Test
`short_line_text_absent::no_unit_under_deploy_sets_the_short_line_text_switch`
fail nếu bất kỳ unit nào dưới `os/deploy/` đặt nó (PM, 14/12).

## Gọi tên rồi chỉ nhìn (#9784, luôn bật từ 11/12, #10173)

Luôn bật, không còn công tắc (trước là `PAI_NAME_ALONE_LOOKS`); chỉ có tác dụng
cùng `PAI_SECOND_NAME_CARRIES=on` và `PAI_SIMPLE_CALL=on` trên route thứ hai,
luôn đi cùng lời gọi tên nhận câu hỏi sau nó. Ban ngày cũng như ban đêm,
một câu chỉ có tên đèn ("Hey Lamp") không được
trả lời bằng lời ("Yes?"): đèn chỉ nhìn sang (pai-body quay theo tên). Câu bắt
đầu trong 5 s sau tên (`NIGHT_NAME_CARRIES_FOR`) được coi là nói kèm tên và
được trả lời. Câu bắt đầu trong khoảng đó mà không có gì cho thấy cùng một người nói (giọng không thấy mặt) thì được xét như câu riêng; nếu bị giữ, tên được trả lời thay cho nó như khi tắt công tắc, khi quy tắc cho câu của chính tên đi qua (chỉ giấc ngủ ban đêm vẫn giữ tên lại, `name_alone_held`; ROW FAIL của Seventh trên Finn, #9784, 10/12: 6 trên 40 lời gọi cảnh B được trả lời, so với 20 khi tắt, ~/lamp-rows/seventh-9784/out-b028-1210-144325-live; kiểm thử `name_carries::looking_at_its_name_a_heard_call_is_still_answered_in_a_held_lines_place`). Gọi tên lần nữa trong lúc đang giữ (tên trơn, hoặc lời gọi pai-name nghe thấy) cũng chỉ được nhìn, không trả lời, giữ thêm 5 s mới và vẫn giữ lời gọi đầu. Với PAI_SIMPLE_CALL, câu trong lúc giữ chỉ được trả lời khi tên trước đó là lời gọi pai-name nghe thấy: câu được cho qua như câu của lời gọi đó, dù tên bị giữ chưa từng được cho qua (journal `said by a called name held with the look: the call's line, let out (PAI_NAME_ALONE_LOOKS)`); sau một tên trơn chỉ bộ chuyển giọng nói thành chữ nghe được, câu vẫn bị giữ vì không có lời gọi. Tên bị giữ được giữ thêm 3 s sau lúc hết chờ (`LATE_START_GRACE`) cho câu có Start đến muộn: câu đó chỉ đi kèm tên khi âm thanh đầu tiên của nó bắt đầu trong lúc chờ (Alex, 10/12, #9941 + #10037 trên 19145: hết chờ mà không câu nào được ghép 22 lần, trong khi 22/24 câu hỏi sau tên bị giữ bắt đầu trong lúc chờ). Ban ngày, một tên là lời gọi bị giữ (chỉ nhìn) vẫn giữ quyền mang theo của lời gọi (`worker::CALL_CARRIES_FOR`, 15 s từ lúc hết chờ tới âm thanh đầu tiên của câu, như quyền mang theo của quy tắc sau một lời gọi, đặt ngay khi tên bị giữ; lệnh dừng bằng tay, đầu hay bằng lời đều xoá nó; không áp dụng ban đêm): với PAI_SIMPLE_CALL, câu trong khoảng đó, bắt đầu trong lúc chờ hay sau đó, dù không ghép được với tên vẫn được cho qua như câu của lời gọi (Nova, 11/12, cảnh B: khi chỉ đặt lúc hết chờ, câu hỏi bắt đầu ở giây 2,6 của lúc chờ 4,6 s bị giữ, 4/20 được trả lời so với 11/20 khi tắt; ~/lamp-rows/seventh-9784/out-74ff-1211-130520-live, lượt VOID với 2 cặp đủ; kiểm thử `name_carries::looking_at_its_name_a_line_begun_in_a_held_calls_wait_not_joined_is_the_calls`). Trên đèn việc ghép hai câu hiếm khi xác nhận được (name_carried 0–4 mỗi nhánh trong bốn lần A/B ngày 10/12, trong đó out-b028-1210-194545-live là lượt VOID với 1 cặp), và trước bản này câu hỏi sau lời gọi bị giữ vẫn bị giữ (Alex, 10/12, cảnh B: 5/40 khi bật so với 26/40 khi tắt; ~/lamp-rows/seventh-9784/out-9adf-1210-172337-live/ab-report.txt). Mỗi
tên bị giữ ghi một dòng journal `its answer is held back: only the lamp's
name: the lamp looks and says nothing, ...`. Lý do: trên Finn (cặp 5–9), câu trả lời cho tên ở giây 2,5
rơi đúng lúc người hỏi tiếp sau một quãng ngừng là 10 trong 102 khoảnh khắc tệ
đã biết của nhánh B-9820, trong 2,792 giờ cảnh (3,58 mỗi giờ; #9784
c7537861290, ~/lamp-rows/seventh-9784/out-b028-1209-{003733,015308,030639,042053,070145}-live).

Bật cùng lời gọi tên nhận câu hỏi sau nó (#10108), vì nhìn mà không ghép thì câu
hỏi bắt đầu trong lúc chờ bị giữ (Alex, 10/12: cảnh B trả lời 5 trên 40, so với
26 khi tắt). Dòng journal vẫn giữ nhãn cũ để bộ kit đếm.


## Mở lượt nói với `PAI_SIMPLE_CALL` (#10573)

Đèn nhận lời gọi khi bộ nhận diện nghe tên ở đầu câu hoặc khi bản chép
lời bắt đầu bằng “Hey Lamp” hoặc lời chào theo ngôn ngữ đã chọn kèm tên
thật của đèn, ví dụ “Ey Lamp” hay “Hej Lamp”. Không bỏ qua từ đệm ở đầu.
Nhắc tên giữa câu hay nói từ gần giống không tự mở lượt. Đèn giữ nguyên
từ đầu câu. “Mom” không thuộc danh sách từ thay cho tên đèn. Sau khi
chạm đầu hoặc nhấn nhanh nút chính, người dùng có 8 giây kể từ lúc thả
tay để bắt đầu nói. Đèn bỏ qua sự kiện trùng lặp hoặc đến muộn từ 2 giây
trở lên sau khi thả tay.
Sau khi điểm xuống dưới ngưỡng, các điểm tăng lại trong 320 ms theo
thời gian âm thanh vẫn thuộc cùng một lời gọi. Một chuỗi điểm cao liên tục chỉ tính một lần. Nếu không có điểm
mới trong 500 ms, chuỗi kết thúc. Lệnh dừng vẫn có thời gian chờ 1 giây.

## Câu tiếp lời theo quy tắc gọi đơn giản (#10460)

Đã bỏ ba công tắc thử nghiệm cho phép mô hình từ chối câu tiếp lời. Khi bật
`PAI_SIMPLE_CALL`, mô hình không được dùng `not_for_me` để từ chối câu
đã được chấp nhận, kể cả khi người dùng chen lời hoặc nói tiếp câu bị ngắt.
Việc kiểm tra giọng người gọi trong cửa sổ 20 giây vẫn hoạt động.

## Nối lời bị cắt với quy tắc gọi đơn giản (#10680)

Khi bật cả `PAI_SIMPLE_CALL` và `PAI_JOIN_CUT_WORDS`, việc nối lời bị cắt
chỉ chạy trong phòng riêng (`PAI_PRIVATE_ROOM=on`); ở nơi khác lời bị cắt
không được nối, như trước. Việc nối không đọc khuôn mặt, giọng hay phòng, và
không mở camera cho việc này: trong phòng riêng, ai nói cũng là người dùng
(quan điểm của chủ sản phẩm ngày 9/11). Câu được nhận cắt ngang một câu đã
được nhận mà chưa phát phần trả lời nào thì được hỏi cùng lời của câu đó,
trong cùng giới hạn 3 giây, 60 từ và 20 giây như trước. Phần trả lời chưa phát
của các câu được nối bị xoá khỏi lịch sử hội thoại, nên mô hình không coi đó là
lời đèn đã nói. Lời của câu bị giữ không bao giờ được hỏi: chỉ lời bị cắt được
trả lời thay cho nó, như trước. Câu bị cắt trước khi có phán quyết không được
nối. “Stop” hay “never mind” vẫn bỏ lời bị cắt. Ở mọi chế độ, lượt đã gửi một
lệnh gọi công cụ có tác động (ví dụ đặt hẹn giờ), dù lệnh đã xong hay còn đang
chạy lúc bị cắt, không bao giờ được nối, vì hỏi lại sẽ chạy lệnh đó lần thứ hai.
Dấu “đã gửi lệnh” được đặt trước khi lệnh chạy và luôn đi theo lời bị cắt, không
bỏ sót lần cắt nào.
Điều này gồm cả lệnh do mô hình gọi, lệnh đang chờ được chạy nhờ câu “có” của
người dùng, việc được bắt đầu ngay trong mã nhờ câu “có”, và công cụ của ứng
dụng; lệnh bị giữ lại hoặc bị từ chối và không chạy thì không tính. Lệnh chỉ tra
cứu thông tin (tìm kiếm, đọc trang, thời tiết) hoặc chỉ đọc (nhớ lại, giờ ở bàn,
danh sách lời nhắc) không tính, kể cả khi đã xong: “What's the weather like” có kết quả tìm kiếm rồi vẫn được nối với
“in Saigon this weekend?”.

## Thay đổi kỹ năng và báo tiến độ (#10529)

Đèn dùng quy trình hỏi lại khi có xung đột hoặc yêu cầu xóa chưa rõ.
Cấu hình cũ không bỏ qua bước này. Đèn không tự báo tiến độ theo thời gian.
Chỉ giá trị `on` của `PAI_PROGRESS_NEWS` cho phép thông báo từ chính sách.

## Độ giống giọng của câu tiếp lời chỉ dùng để đo (#10529)

Với `PAI_SIMPLE_CALL`, nếu câu đã được nhận vì bắt đầu trong vòng 20 giây
sau lời của đèn, độ giống giọng với người mở cuộc trò chuyện không còn chặn
câu đó hoặc việc gia hạn sau khi đèn trả lời. Nhật ký vẫn ghi số đo và mốc
0,30 để so sánh, hoặc lý do không có số đo. Không ghi lời nói hay dấu giọng
trong dòng này. Tiếng TV cũng có thể được nhận trong khoảng đó. Các quy tắc
gọi tên, hết hạn, dừng, quyền truy cập dịch vụ và xóa dấu giọng khi đổi
quyền riêng tư vẫn giữ nguyên.

## Lệnh quên bị từ chối vẫn bỏ cuộc trò chuyện đang diễn ra (#10166, luôn bật từ 15/12)

Chỉ ở tuyến thứ hai. Một `forget` hay `forget_everything` người đó đã yêu cầu (lời của họ ở
câu này, `remember::forget_may_run`; hoặc một lệnh quên đang giữ, đã được yêu
cầu khi giữ) mà bị từ chối trước khi tới bộ nhớ sẽ bỏ mạch hội thoại và các ghi chú
đang chạy (`second_provider::drop_refused_forget_talk`,
`thread::Thread::forget_talk`; không bao giờ bỏ lệnh gửi dịch vụ đang chờ, vì
giọng ấy có thể không phải của chủ). Lời từ chối đánh dấu việc bỏ là đang chờ
(`second_provider::refused_forget_waits`); việc bỏ được làm sau khi mọi lời gọi
của vòng đã được trả lời, không bao giờ giữa chừng, nên không lời gọi nào mất
câu nó được nghe; nếu không thì khi lượt kết thúc (`TurnComplete` của worker,
cùng câu trả lời của lượt); nếu không nữa, sau một lượt kết thúc sớm (một câu
mới cắt ngang, lease cũ, lượt lỗi), thì ở đầu `answer` của yêu cầu kế tiếp,
trước khi kể mạch cho nó. Các kiểu từ chối: luật một khuôn mặt trong vòng
(`second_provider::one_face_refused`: không thấy miệng nói câu ấy), cùng luật ấy
sau cái nhìn muộn (`tools`) và khi chạy một lệnh quên đang giữ
(`run_tool_in_context`), lời «có» cho lệnh quên đang giữ mà không thấy mặt họ
nói (`Taken::Unseen` của `take_held_forget`).
Các câu hỏi lại (`HEARD_UNCLEAR`, `HEARD_KEPT`)
không bỏ gì; `needs_face` chỉ từ chối `remember`, không bao giờ từ chối lệnh
quên. Lệnh quên tới được bộ nhớ vốn đã bỏ mạch. Lệnh quên trong lúc đang giữ chờ
lời «có», đang hỏi lại một lần, hay mô hình gọi khi không được yêu cầu thì không
bỏ gì, nên một câu «không, giữ lại» vẫn giữ cuộc trò chuyện. Câu trả lời của lượt
ấy được ghi sau khi bỏ và vẫn ở trong mạch, nên nếu nó nhắc lại điều đó thì
không bị xoá. Không xoá gì trong bộ nhớ. Chỗ còn hở: lệnh quên một khuôn mặt
được yêu cầu ở lượt trước rồi bị từ chối khi họ chỉ nói «Yes.» thì không bỏ gì
(trên câu như vậy `forget_asker` không có, nên `asked_just_before` không bao giờ
đúng, và `forgets_asked` không bao giờ tính một `forget` thường); lệnh quên một
khuôn mặt đang giữ bị bỏ ngoài phòng riêng và chỉ được báo ở lời gọi kế tiếp
của mô hình (`Taken::OnForget`) cũng không bỏ gì.

Lý do: trên lamp-9adf ngày 11/12 (bản 19565), hai lệnh quên không tới được bộ
nhớ đã để lại trong mạch mã khoá xe vừa nói một phút trước, và nhiều khả năng
câu hỏi tiếp theo được trả lời bằng mã ấy từ mạch; chưa chứng minh được, nhật ký
của đèn không còn giữ lần chạy ấy.

Mặc định đề xuất cho sản phẩm: bật.

## Lời gọi tên nhận câu hỏi sau nó (#9784, #10108, luôn bật từ 11/12, #10173)

Luôn bật, không còn công tắc (trước là `PAI_CALLED_NAME_JOINS`); chỉ có tác dụng cùng
`PAI_SIMPLE_CALL=on` và `PAI_SECOND_NAME_CARRIES=on` trên tuyến thứ hai; truyền
cho worker của tuyến thứ hai. Một câu bắt đầu trong lúc chờ sau một tên mà quy
tắc cho câu của chính tên đi qua như một lời gọi (`kept_line_let_out`: pai-name
nghe thấy tên ở đầu câu), và chỉ "không phải một người" vì thiếu dấu hiệu
(`Joined::for_want_of_a_sign`: dấu hiệu cuối là không có gì để nhận ra một người
nói, không giữ được phòng, hoặc phòng, với nhiều nhất một khuôn mặt trong tầm nhìn
ở mỗi câu, không được biết là yên tĩnh; không bao giờ khi thấy hai khuôn mặt nói
hai câu, hai dấu giọng, một giọng khác hay hai khuôn mặt nói trong cuộc trò
chuyện, hơn một khuôn mặt trong tầm nhìn, hay phòng ồn; không phải dấu giọng còn
chờ; một khuôn mặt ở mỗi câu trong phòng chưa biết là yên tĩnh cũng là thiếu dấu
hiệu, #10173: trước đó bị coi là dấu hiệu, giữ 3 câu hỏi sau lời gọi trần trên
lamp-dbda ngày 11/12), thì được coi là nói kèm tên và được hỏi cùng lời của nó, như quy tắc vẫn mang
mọi câu bắt đầu trong 15 s sau một lời gọi được cho qua
(`Engine::joining_a_called_names_line`). Trước đây, khi tắt, câu đó được xét như câu riêng
và bị giữ (SIMPLE_HELD: câu của tên chờ nó nên chưa bao giờ được xét, và
`called_at` của worker không được đặt), chỉ tên được trả lời thay vào chỗ nó
("Yes?"): câu hỏi bị mất. Không bao giờ khi đèn ngủ ban đêm,
khi có dấu hiệu hai người, hay khi câu của tên
không phải lời gọi. Kiểm thử:
`name_carries::with_simple_call_a_called_names_line_takes_a_question_nothing_tells_apart`.

Lý do: trên Finn ngày 10/12 (14:43–15:33, cảnh B, giọng phát từ loa, không thấy
mặt), câu hỏi sau một lời gọi được nghe thấy bị giữ ở cả hai nhánh (#9784
c7581691071; ROW của Seventh,
~/lamp-rows/seventh-9784/out-b028-1210-144325-live: nhánh A trả lời 20 trên 40,
giữ 13).

Người dùng nhận thấy: nói "Hey Lamp", ngừng một chút rồi hỏi, kể cả ngoài tầm
camera, thì đèn trả lời câu hỏi chứ không chỉ "Yes?". Kiểm thử thêm:
`name_carries::looking_and_joining_a_called_name_takes_the_question_after_it_without_a_reply`
và `name_carries::looking_and_joining_a_wordless_sound_after_the_call_keeps_it_for_the_question`
(một tiếng động không lời sau "Hey Lamp." không làm mất lời gọi).


## Quay về phía tiếng gọi tên (#10529)

Khi bật `--look-at-name`, thân đèn nhận tín hiệu gọi tên hợp lệ không quá
1,5 giây ở chu kỳ điều khiển 20 ms kế tiếp. Đèn không chờ dịch vụ giọng nói
bắt đầu nghe. Nếu nhận nhầm tiếng gọi, đèn có thể liếc dù không ai nói tiếp.

## Câu chờ khi tra trí nhớ, thời gian ngồi bàn hoặc danh sách nhắc chậm (#9784, `PAI_RECALL_CHECKING_LINE`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (pai-voice.service, 10/12) sau A/B 6 cặp
trên Finn (#9861, bản 18533): trả lời trễ quá 5 s A 24 lần trong 3,60 giờ cảnh,
B 12 lần trong 3,80 giờ cảnh (~/lamp-rows/seventh-goal2/RECALL-LINE-ON-FIGURES-1210.md);
lượt hỏi thời gian ngồi bàn và danh sách nhắc không nằm trong A/B đó; chạy trên tuyến thứ hai.
Khi bật, một lượt nói mà vòng 1 chỉ gọi `recall`, `desk_time` hoặc
`list_reminders` (`recall_line_read`; không có `remember`, `forget`, công cụ
ứng dụng hay công cụ nào khác bên cạnh), không có lời riêng
và chưa nói gì, sẽ nói một câu ngắn ("Let me check." hoặc "Let me think.", đổi
theo lượt, bằng ngôn ngữ của chủ) đúng một lần nếu 1.5 s sau khi người nói
xong (`APP_WAIT_LINE_AFTER`, cùng ngưỡng với câu chờ của ứng dụng) vẫn chưa có
gì được nói: trong lúc các lệnh đọc chạy (vòng sau được báo là câu đã nói)
hoặc, khi chúng xong nhanh, trong lúc vòng 2 chưa bắt đầu. Lượt có câu trả lời bắt đầu
trong 1.5 s thì không có câu chờ. Nhật ký ghi một dòng, không có lời của
người, kèm tên lệnh gọi và tên công tắc. Tắt: như cũ, từng byte.

Chi tiết: [danh mục tiếng Anh](../switches.md).

## Truy xuất gộp (#9681, fused recall)

Luôn chạy khi bộ nhớ Days đang dùng. Một lần `search` của chính người đã biết có
`"fused":true` (điều mà truy xuất có từ của giọng nói gửi) xếp ba danh sách
cùng nhau bằng reciprocal-rank fusion (k = 60): kết quả theo từ, kết quả tìm
theo nghĩa (`PAI_MEMORY_SEMANTIC`, dưới đây) và các dòng có một từ viết hoa của
câu hỏi ("Gull and Lantern"). Mỗi danh sách chỉ giữ những dòng mà tìm theo từ
có thể trả: cùng người, ngày, loại, và không bao giờ là cuộc trò chuyện đang
diễn ra (`not_ids`). Gợi ý của một lượt chỉ gửi `fused` khi có
`PAI_MEMORY_HITS_MEANING` (dưới đây). Tìm theo nghĩa tắt hay lỗi thì không
thêm gì và lần tìm không bao giờ lỗi.

`PAI_MEMORY_HITS_MEANING` (#9771; tắt trừ khi đặt đúng `on`; unit pai-voice
của sản phẩm có đặt cùng the told lines by meaning (#9388), chỉ có tác dụng
khi unit đó cũng đặt `PAI_MEMORY_HITS_TOLD` và
`PAI_MEMORY_HITS_WITHIN_MS=400` (#9933); của voice, chỉ truyền cho worker second): lần tìm của chính
người đã biết trong gợi ý một lượt cũng gửi `"fused":true` và
`"meaning_within_ms":N` (`PAI_MEMORY_HITS_MEANING_MS`, 20 đến 1.000, ngoài
ra 250). Lần tìm của căn phòng không bao giờ gửi chúng. Trí nhớ chờ nhúng câu hỏi tối đa N ms trên một luồng riêng; quá hạn
thì chỉ trả kết quả theo từ và ghi `pai-memory: hits meaning cut at N ms,
keywords told`. Đặt `PAI_MEMORY_HITS_WITHIN_MS` lớn hơn N. Lý do:
memory-builder `score-v2/C-MISSES-1209.md`:112-122: 33 trên 87 lần trượt là dòng không chung
từ nào với câu hỏi, và mô hình gọi recall 0 trên 22 câu không tìm thấy như vậy;
khi gộp gợi ý một lượt (art 1208g/h), 62 trên 726 lần tra trong 17 lượt chạy
bị cắt ở `PAI_MEMORY_HITS_WITHIN_MS=400` của kit, so với p50 ~240 và p90
~390 ms (cùng file, :158). Tắt thì lần
tìm như trước, từng byte. Cái giá là thời gian trước tiếng đầu tiên của mô
hình: ở 1208j (`PAI_MEMORY_HITS_WITHIN_MS=400`) lần tìm của chính người đó
mất p50 279-288 / p90 332-387 ms khi bật, so với 30-33 / 41-43 ms ở nhánh
không tìm theo nghĩa (+289 đến +346 ms ở p90), và 3 trên 107 câu hỏi corpus
ON (2,8%) bị cắt ở giới hạn nên không kể gì (memory-builder
`score-v2/R6-1208j.md`:25-29). Nhánh ON của kit ban đêm đã chạy nó, và chỉ p90 tiếng đầu tiên ON−OFF trên đồng hồ nghe được mới gồm cái giá này (đồng hồ của kit bắt đầu sau lần tìm gợi ý, memory-builder `score-v2/HEARD-P90.md`:15): thước đo cố định, HEARD p90 ON−OFF của `night_report.py` ở 1208h, là corpus4 +358 ms (n 135/132) và corpus5 +224 ms (n 136/133) (`score-v2/HEARD-P90.md`:87-88), cả hai dưới ngưỡng phát hành +700 ms (memory-builder `score-owner/pr_row.py`:55, Leo 10 Dec). Bảng B của cùng file có các ô corpus4 vượt ngưỡng đó: không khớp thời gian +825 ms (n 113/109, :71) và khớp thời gian +2713 ms (n 42/68, :72; 3 cặp, chỉ buổi sáng); corpus5 khớp thời gian là +237 ms, hoặc +385 ms với các cặp n≥5 (:74-75). Mỗi nhánh ON mang mọi công tắc ON, không riêng `PAI_MEMORY_HITS_MEANING`.

the sentence meaning question (tắt trừ khi đặt đúng `on`; unit
pai-voice của sản phẩm có đặt; của voice, chỉ truyền cho worker second) chỉ
có tác dụng cùng `PAI_MEMORY_HITS_MEANING`: lần tìm gộp của chính người đó
trong gợi ý một lượt gửi thêm câu nghe được, bỏ tên đèn ở đầu, làm
`"meaning_query"`, và pai-memory hỏi tìm theo nghĩa bằng câu đó thay cho
`query` (là cả câu nghe được như nó là; với `recall_v2` trí nhớ bỏ các từ
thông dụng của nó; từ #10529 nhóm 4 không còn chọn từ trọng tâm); danh sách theo từ và theo tên vẫn đọc
`query`. Vẫn chỉ một lần nhúng mỗi lượt, trong cùng giới hạn
`PAI_MEMORY_HITS_MEANING_MS`; bị cắt thì chỉ có các kết quả theo từ, như trước. Trí nhớ từ chối
trường này thì được hỏi lại không có nó (`remember::send_with_stem`). Lần tìm của
căn phòng không bao giờ được gộp, nên không
bao giờ mang trường này. Lý do (#9633, khi `query` chỉ gồm các từ trọng
tâm): câu nói khác chữ gần với cả câu hỏi hơn là với vài từ trọng tâm. Tên đèn chỉ được bỏ khi câu mở đầu bằng
"Lamp" hoặc "Lamb" có dấu phẩy hoặc dấu chấm theo sau, sau tối đa một lời chào
(`second_provider::name_call_rest`); câu khác được gửi nguyên, chỉ làm nhúng kém
hơn chứ không ảnh hưởng riêng tư (đó là câu của chính người đó, gửi tới trí nhớ
của chính họ).
Trên Mac Studio (số của bench, không phải phần cứng đèn; memory-builder
`bench-offline/sentence/`, không gọi mô hình, cùng một binary tắt và bật, mọi
chủ ở cả hai nhánh, mỗi nhánh chạy hai lần; `scores-1213.txt`), mỗi bộ báo
riêng, không bao giờ cộng gộp (10 chủ và 7 câu tăng có ở cả hai bộ): dòng được
hỏi được kể ở 204 → 214 trên n = 276 câu (13 chủ, 1211) và 236 → 250 trên
n = 317 câu (16 chủ, 1208m) ở cả hai lần, không mất câu nào. Mọi câu tăng đều
do xếp lại thứ hạng, không phải chỉ nối thêm: ở 0 trên 10 câu tăng (1211) và 0
trên 14 câu tăng (1208m) các dòng kể khi tắt là phần đầu của các dòng kể khi
bật; một dòng kể của bản tắt bị bỏ ở 157 trên 302 lượt (1211) và 180 (`SQ`) hay
181 (`SR`) trên 350 lượt (1208m), chỉ thứ tự đổi ở 76 (1211) và 90 (1208m) lượt
(`batch/batchcmp.py` trên `SQ0`/`SQ1`, `SR0`/`SR1`, kết quả lưu ở memory-builder `bench-offline/sentence/batchcmp-1213.txt`). Tắt so với tắt, hai lần chạy khác
nhau ở 0 trên 302 và 1 trên 350 lượt, không câu nào đổi kết quả. Số dòng kể mỗi
lượt 4,92 → 4,92 (1211) và 4,92 → 4,91 (1208m); trung bình 303-305 byte kể mỗi
lượt, khi tắt và khi bật. Lần tìm của chính người đó, tắt →
bật, ở lần chạy thứ nhất và thứ hai (`SQ`, `SR`): với 1211 (n = 302 lượt mỗi
lần) p50 18 → 29 và 17 → 19 ms, p90 34 → 43 và 18 → 29 ms, tối đa 55 → 104 và
31 → 43 ms; với 1208m (n = 350 lượt mỗi lần) p50 26 → 29 và 17 → 18 ms, p90
39 → 49 và 25 → 19 ms, tối đa 71 → 64 và 41 → 52 ms; không lần tìm theo nghĩa
nào bị cắt. Chưa đo trên đèn (trên các đèn 1208j, cả lần
tìm gợi ý khi bật tìm theo nghĩa mất p50 ~280 ms, xem hàng của `PAI_MEMORY_HITS_MEANING`), nên một ROW
phải đếm các dòng `hits meaning cut`. Tắt thì yêu cầu như trước, từng byte.
Một ROW trên art có công tắc này quyết định nó có được giữ bật không: nếu nó không
giúp, hoặc các đèn cắt nhiều lần tìm theo nghĩa hơn, dòng của nó trong unit bị bỏ.

the told lines by meaning (#9388; tắt trừ khi đặt đúng `on`; unit pai-voice
của sản phẩm có đặt; của voice, chỉ truyền cho worker second): khi có
`PAI_MEMORY_HITS_MEANING`, lần tìm dòng đã kể của chính người đó gửi thêm
`"meant":true`, và pai-memory đánh dấu `"meant":true` cho mỗi mục mà lần tìm
gộp chỉ tìm thấy theo nghĩa, không theo từ. Khi bật `PAI_MEMORY_HITS_TOLD`,
giới hạn là tổng số mục hai lần tìm trả về. Dòng chỉ tìm thấy theo nghĩa
dùng chỗ còn lại sau các dòng khác, kể cả dòng của phòng. Một sở thích,
lời hứa hay mạch chuyện đã ghi nhận chiếm một chỗ như một dòng chung từ (ở đúng chỗ
theo thứ hạng, #10529: điều xếp hạng quá giới hạn là điều bị bỏ ra, dù nó
vẫn được tính khi đếm chỗ trống) (#9996 cùng #9921). Cuộc
trò chuyện đang diễn ra, `private_line` và việc bỏ dòng trùng điều đã giữ vẫn
áp dụng như mọi dòng; lần tìm của phòng không bao giờ gộp, nên dòng của phòng
không bao giờ được đánh dấu. Nó có tác dụng với
`PAI_MEMORY_HITS_TOLD`, và lưới "không biết" (`remember::dont_know_note`)
cũng nhận các dòng này. Cần pai-memory cùng bản build: bản cũ hơn từ chối
`meant` (`bad_request`), và giọng nói gửi lại lần tìm một lần nữa không có nó
(`remember::send_with_stem`). Lý do: memory-builder `score-v2/C-MISSES-1208j-partial.md`
R7a: ở nhánh ON 1208j, lần tìm của chính lượt xếp dòng được hỏi ở hạng 1-5 mà
không chung từ trong 17 trên 97 câu hỏi của chủ, và 16 câu không bao giờ được
kể. Phát lại trên các journal đó ở giới hạn 6 của sản phẩm khi đó (`FOCUS_JOURNAL`, bỏ ở #10529 nhóm 4)
kể được dòng được hỏi ở 5 trên 7 lần trượt như vậy, không đẩy ra dòng chung từ
nào ở phạm vi nào; trong 2 lần còn lại, 1 lần đã đầy chỗ và 1 lần có 2 chỗ
đánh dấu bị các dòng chỉ tìm theo nghĩa đứng trước lấy mất (memory-builder `score-v2/r7a-replay-1209/code-cap6-prod0.jsonl`). Tắt thì yêu cầu và các dòng
được kể như trước, từng byte.

the meaning fill không còn nữa (#10529): khi không còn số đếm dòng được đánh
dấu, những chỗ mà các dòng chung từ để lại (trừ
đi số dòng của phòng đã kể) đã nhận mọi dòng được đánh dấu, theo thứ tự của câu
trả lời (`remember::journal_told_up_to`), nên lượt lấp chỗ riêng, vốn kể thêm
các dòng đó ở cuối, không còn việc gì để làm. Một dòng được đánh dấu giờ tính vào
chỗ ký tự của the told next lines như mọi dòng được kể, và một lời đổi ý chỉ tìm
thấy theo nghĩa được đưa lên ngay trước dòng nó đổi và được đánh dấu là điều
đang đúng (`remember::tests::a_change_only_meaning_found_is_moved_and_marked`,
`the_follow_room_counts_every_told_line_and_none_is_dropped`).

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Tìm theo nghĩa (#9388, `PAI_MEMORY_SEMANTIC`)

Tắt trừ khi đặt đúng `on`; unit pai-memory và pai-voice của sản phẩm có đặt
(PR bật của #9388). Khi bật, pai-memory (cần `--memory-days`) tìm các điều
một người đã biết nhờ giữ theo nghĩa, không chỉ theo chữ ("tôi thích món tráng
miệng nào?" tìm ra "I love apple crumble"), bằng mô hình all-MiniLM-L6-v2 chạy
trên đèn. Unit pai-memory ghi thư mục mô hình mà `models.json` đặt và hai
SHA-256 (#9776); đèn chưa tải mô hình, hoặc tệp không khớp, thì nói ra và tìm
theo chữ như trước. Chỉ của chính người đó, không bao giờ của căn phòng hay của
người khác; quên một điều thì xóa luôn vector của nó. Trong voice, khi fused recall
tắt, `recall` có từ của người đã biết hỏi thêm `semantic`; khi bật (như trong
sản phẩm), kết quả theo nghĩa vào danh sách gộp ở trên và `semantic` không
được hỏi. Gợi ý của một lượt
không hỏi nó (một câu hỏi mất p90 179 ms trên đèn, 30 câu hỏi, lamp-b028, 7/12,
`run-semprobe-b028.log` của kit-semprobe). Tắt thì không có
bảng, không có mô hình, mọi yêu cầu như trước.


## Bộ dò tiếng nói riêng của mắt tốn ít CPU hơn (#10240, không có công tắc)

Khi bộ dò tiếng nói riêng của mắt chạy (`PAI_EYES_SPEECH_OWN`, bật trong sản
phẩm cùng phần chú ý), nó luôn làm hai việc; không có công tắc riêng
(`own_speech.rs`):

- **Cổng năng lượng:** một cửa sổ 32 ms dưới −50 dBFS (10 log10 của trung
  bình bình phương, `own_speech::GATE_DBFS`) không được đưa vào Silero VAD,
  trừ khi một cửa sổ mô hình đã đọc đạt 0,05 trong 20 cửa sổ (640 ms) trước
  nó. Cửa sổ đó được tính là xác suất 0; trạng thái của mô hình giữ nguyên và
  ngữ cảnh của cửa sổ kế tiếp là 64 mẫu cuối của nó. Một lần ngắt (đèn đang
  nói, mất khối, tắt tiếng, lỗ, khởi động lại) kết thúc thời gian giữ cùng
  trạng thái của mô hình. Một kiểm tra lúc build giữ cho cổng không bao giờ
  bỏ qua một cửa sổ bên trong một đoạn nói đang mở: ngưỡng giữ (0,05) không
  cao hơn ngưỡng của đoạn nói, và thời gian giữ (640 ms) không ngắn hơn quãng
  nghỉ kết thúc một đoạn nói, nên phần đuôi yên lặng của đoạn nói luôn được
  đọc và cổng không cắt ngắn đoạn nói nào.
- **Đọc theo loạt 4 cửa sổ** (`BURST_WINDOWS`): các cửa sổ chờ đủ 4 rồi được
  đọc liền nhau, mỗi cửa sổ vẫn được tính giờ như khi đọc từng cái. Xác suất
  và thời điểm của các đoạn nói không đổi, chỉ biết muộn hơn: 0 đến 96 ms âm
  thanh, tối đa 100 ms với khối 20 ms (trung bình 48 ms). Vì vậy một đoạn nói
  mở muộn hơn tối đa 100 ms, và dòng cũng kéo dài thêm tối đa chừng đó vào
  một quãng nghỉ (không quá 0,2 s sau cửa sổ có tiếng nói cuối, `GAP_US`).
  Khi nói đều, cửa sổ mới nhất được đọc chậm hơn khối mới nhất tối đa 124 ms,
  vẫn trong 0,2 s, nên một lần nhìn giữa lúc nói vẫn đọc được dòng. Khoảng
  dư 76 ms đó giả định âm thanh không bị trễ lệch (jitter) và lần nhìn hỏi
  đúng thời điểm của khối, như bài kiểm tra trên máy chủ; trên đèn, một lần
  nhìn hỏi về thời điểm chụp khung hình, và khối mới nhất khi đó có thể đã
  cũ tới 20 ms, nên khoảng dư là độ trễ của khung hình cộng 56 ms, trừ đi
  jitter của âm thanh. Một kiểm tra lúc build giữ cả một loạt (4 x 32 ms),
  một khối 20 ms và 50 ms cho jitter đó trong `GAP_US`: loạt 5 không build
  được (230 ms), còn loạt 6 có thể chậm 188 ms, 208 ms tính cả khối, và làm
  mất những lần nhìn như vậy. Một lần ngắt đọc hết các cửa sổ đang chờ
  trước. Mô hình chạy khi khóa của các đoạn nói đang mở; khóa chỉ được giữ
  cho từng lần đẩy một cửa sổ, nên lần nhìn không phải chờ cả loạt. Âm thanh
  cho Light-ASD vẫn được làm từ mỗi khối khi nó đến. Âm thanh chỉ ở trong bộ
  nhớ, tối đa 160 ms một lúc (các cửa sổ chờ loạt của chúng và các mẫu chưa
  vào cửa sổ nào, trong một bộ đệm 2.560 mẫu; trước #10240 là một cửa sổ
  32 ms), không bao giờ được ghi, đưa vào log hay gửi lên bus.

Journal ghi một dòng lúc khởi động về cổng và loạt 4. Dòng mỗi phút thêm số
cửa sổ cổng bỏ qua, số cửa sổ mô hình đọc và thời gian trung bình của chúng,
số loạt, tổng thời gian, và số cửa sổ không đưa được vào các đoạn nói vì khóa
hỏng (một lần nhìn bị panic). Con số "N windows at X ms each" của dòng đó tính
cả cửa sổ bị bỏ qua, nên giảm khi có cổng; để so thời gian của chính mô hình
giữa hai bản build, dùng "read by the model at X ms each".

**Mạng Silero được tính ngay trong mắt, không qua tract** (17/12, mục tiêu CPU
của chương trình thị giác; luôn bật, không có công tắc). Dưới tract, mỗi cửa sổ
mô hình đọc tốn 1,84 ms trên các nhân nhỏ của lamp-9e5f (eyesprof2, 17/12:
5,75% một nhân ở 1.875 cửa sổ mỗi phút, có mặt người hay không; tệp
`eyesprof2-1217-1642-summary.txt` trong bản phát hành thử `lampos-rows-11447`,
nơi có mọi tệp mà các số liệu của đoạn này lấy ra). Bản port ngày
15/12 của cùng đồ thị, tính từng khung một, đọc khoảng 2,7 MB trọng số mỗi cửa
sổ và chỉ tiết kiệm được 11% trên các nhân Cortex-A55 đó, nên có vẻ chi phí nằm
ở việc đọc trọng số từ bộ nhớ. `own_speech::silero` tự tính đồ thị của tệp đã
ghim từ chính các trọng số của nó (tract chỉ đọc tệp; việc ghim theo kích thước
và SHA-256 vẫn như trước; một tệp có các nút không đúng đồ thị đã ghim,
`silero::GRAPH`, bị từ chối khi nạp): STFT là một FFT 256 điểm (f64) dưới cửa
sổ của chính tệp, vì 258 hàng cơ sở của tệp là DFT của cửa sổ Hann tuần hoàn,
sai khác tối đa 7,7e-8 (một cơ sở lệch quá 1e-6, hay có NaN, bị từ chối khi
nạp); mỗi trọng số của các lớp tích chập và ô LSTM chỉ được đọc một lần mỗi cửa
sổ. Cùng trọng số; xác suất chỉ khác của tract ở mức làm tròn số thực: trên bốn
lần chạy giám sát mà micrô của lamp-6baf ghi lại, có 106.005 cửa sổ khi tắt
cổng (mô hình đọc 94.321 cửa sổ, 11.684 cửa sổ được giữ lại khi đèn nói), rồi
đọc lại như mắt đọc; chênh lệch lớn nhất 3,9e-5, không cửa sổ nào sang phía bên
kia của 0,98 hay 0,05, cổng đọc đúng những cửa sổ đó và mọi đoạn nói đều như
cũ (tệp `compare-out-a55.txt`). Ô LSTM đọc từng hàng một, để 0,5 MB trọng số của nó là một luồng đọc từ bộ
nhớ (đọc bốn hàng cùng lúc thì các nhân nhỏ không nạp trước kịp, và riêng LSTM
đã tốn 1,83 ms mỗi cửa sổ với NEON, 1,93 ms với tám làn của trình biên dịch, so
với 0,36 ms khi đọc từng hàng một; tệp `stages-1218.log`); các tổng tích dùng
lệnh vector của aarch64.
Chi phí trên đèn (lamp-9e5f, 18/12 08:27, phép đo nhỏ, CPU p50 mỗi cửa sổ;
tệp `bench3-1218.log` trong `lampos-rows-11447`): trên
nhân nhỏ (Cortex-A55) 0,823 ms so với 1,609 ms của tract theo loạt 4 của mắt
(ít hơn 49%); trên nhân lớn (Cortex-A76) 0,235 ms so với 0,594 ms (ít hơn
60%). A/B của
chính mắt, với clip khuôn mặt và giọng nói, vẫn còn nợ và sẽ được điền vào
trước khi merge. Dòng khởi động kết thúc bằng
"Silero's network is computed here, not under tract".

Số liệu offline trên micrô của lamp-6baf (lamp-vision-evals
`data/npu-silero-20261211/`, đủ số trong
[verification/eyes-speech-cost-20261211](../verification/eyes-speech-cost-20261211/README.md)):
cổng bỏ qua 21,7% cửa sổ trong phòng yên tĩnh 20:45, 32,6% và 37,5% trong hai
lần chạy yên tĩnh ngày 10 và 11/12, 15,5% ở văn phòng ồn 15:14. Với cả cổng và
loạt 4, giây nói một mình bắt được / giây im lặng một mình bị đọc là đang nói /
giây TV bị đọc là đang nói: phòng yên tĩnh 192/221, 25/324, 12/183 (đọc mọi
cửa sổ: 193, 26, 12); văn phòng ồn 178/222, 59/323, 17/178 (177, 56, 17).
Trong cột kết quả của dòng `PAI_EYES_SPEECH_OWN` ở danh mục tiếng Anh, mọi
số liệu là khi đọc mọi cửa sổ (trước #10240), trừ hai câu về cổng và loạt 4
và về tiếng nói nhỏ hơn.

Tiếng nói nhỏ hơn (phần xem lại của #10240; offline, ví dụ
`own_speech_sweep` và cách chấm điểm của nghiên cứu): tiếng nói mà mọi cửa sổ
đều dưới −50 dBFS thì không bao giờ đánh thức mô hình, nên bốn bản ghi được
giảm 10, 20 và 30 dB rồi đọc có cổng và đọc mọi cửa sổ ở cùng mức. Khi ghi,
các cửa sổ tiếng nói ở −18 dBFS RMS, cỡ một người nói ở micrô của đèn (−18 dBFS
trên đèn 4ace, −33 trên a0ae, [duplex-listening](../duplex-listening.md)), nên
giảm 10 dB là một người nói nhỏ ở đó, giảm 20 và 30 dB còn nhỏ hơn hoặc xa hơn.
So với đọc mọi cửa sổ, cổng bỏ lỡ 7/238 đoạn nói ở mức gốc (1,9% số giây),
5/243 khi giảm 10 dB (1,7%), 12/231 khi giảm 20 dB (4,7%) và 11/188 khi giảm
30 dB (6,6%); trong đó chỉ một đoạn ở 20 dB (1,4 s) và năm đoạn ở 30 dB
(24,2 s) không có cửa sổ nào từ −50 dBFS trở lên. Các đoạn còn lại vẫn được
đọc: trạng thái của mô hình, giữ nguyên qua các cửa sổ bị bỏ qua trước chúng,
để chúng ngay dưới 0,98. So với thực tế, giây nói một mình mà riêng các đoạn
nói của mắt bắt được: phòng yên tĩnh chênh không quá một giây (có cổng 172,
171, 172 và 170/221 ở mức gốc và giảm 10, 20, 30 dB, so với 170, 172, 171 và
169 khi đọc mọi cửa sổ); văn phòng ồn chênh không quá một giây hoặc tốt hơn ở
mức gốc và 10 dB (176, 176 so với 177, 173), và ít hơn 14 và 17 giây ở 20 và
30 dB (155 và 144/222 so với 169 và 161). Ngưỡng −60 dBFS đọc được mọi đoạn nói
nhỏ đó nhưng không lấy lại được số giây (152 và 125 ở văn phòng ồn; 172 và 167
ở phòng yên tĩnh) và bỏ qua ít cửa sổ hơn (25,5% so với 26,9% ở mức gốc), nên
ngưỡng vẫn là −50 dBFS. Các phần nói của chính giọng nói, được gộp vào dòng,
không bị giảm âm lượng trong lần kiểm tra này.

Trong một container arm64 trên Mac, đọc theo loạt 4 giảm 27% thời gian mỗi
cửa sổ. Trên đèn, mỗi cửa sổ đọc từng cái tốn 3,44 ms. Bài kiểm tra trên đèn
chạy trước khi gộp: lamp-6baf chạy xen kẽ pai-eyes build từ gốc của #10240 và
từ nhánh của nó, mỗi lần 5 phút.

Chi tiết: [danh mục tiếng Anh](../switches.md), [eyes.md](../eyes.md).

## Nhịp vòng lặp của mắt (#8964, không có công tắc)

Khi camera mở, vòng lặp duy nhất của pai-eyes đọc camera, ghi `camera/image`,
đưa khung hình cho Light-ASD, nhìn và giữ các mục trên bus. Trước đây nó quay
mỗi 5 ms bất kể có gì đến: 150 đến 170 vòng mỗi giây trên lamp-6baf. Bản chẩn
đoán looptimers (15/12 19:32) cho thấy riêng việc của các vòng đó tốn khoảng 4
điểm của một lõi, có mặt người hay không. Một khung hình chỉ đến mỗi 40 ms, và
một lần nhìn chỉ theo sau một khung hình.

Nay vòng lặp ngủ giữa những thời điểm có việc đến hạn (`pace`):

- **Khung kế tiếp:** được chụp sau khung trước một khoảng bằng khoảng cách
  chụp nhỏ nhất của 50 khung gần nhất (chu kỳ của chế độ camera đã mở, 40 ms
  ở 25 khung/giây, cho đến khi biết năm khoảng cách), nên camera chậm hơn
  chế độ của nó (phòng tối, 15 khung/giây) không bị hỏi những khung chưa đến,
  và đọc được sau đó bằng độ trễ đọc nhỏ nhất của 50 khung gần nhất. Vòng lặp thức dậy đúng lúc
  đó (`pace::EARLY`, không sớm hơn), trừ khung đầu tiên trong mỗi 50 khung
  được tìm sớm 5 ms, và cả khung sau nếu lần tìm sớm thấy khung đến sớm hơn
  độ trễ đã học: một lần đọc đầu chậm không thành độ trễ mãi (tốn một vòng
  trống mỗi 2 giây). Vì tính từ lúc chụp chứ không từ lúc đọc, một vòng dài
  (một lần nhìn tốn 50 đến 90 ms trên đèn) không làm mọi khung sau đó bị trễ
  theo.
- **Một lần nhìn:** khi đang giữ một khung, vòng lặp thức dậy đúng lúc lần
  nhìn đến hạn (250 ms khi đang theo dõi, 600 ms khi không có ai), nên các
  lần nhìn giữ nhịp (bốn lần mỗi giây khi theo dõi) và dùng khung mới nhất
  như trước; một lần nhìn bắt đầu trong vòng 5 ms sau lúc đến hạn được tính
  từ lúc đến hạn, nên việc của một vòng không đẩy lần sau muộn đi.
- **Cách nhau tối đa 40 ms** (`pace::MOST`). Khi có việc đã đến hạn hay trễ,
  mọi vòng cách nhau 5 ms như trước.

Ở 25 khung và bốn lần nhìn mỗi giây, vòng lặp quay 23 đến 29 lần mỗi giây
(các khung đến trong một lần nhìn dài được đọc cùng nhau sau đó).
Giấc ngủ là lúc chờ của chính quyền dùng camera (`permit::Permit::wait`): bất
kỳ quyền nào giọng nói gửi (có, không, hỏi biên nhận), qua `voice/camera_permit`
hay dịch vụ `eyes/permit`, đều đánh thức ngay khi được nhận, nên
camera vẫn đóng ngay khi giọng nói rút lại; giấc ngủ cũng không kéo dài quá
thời hạn của quyền, nên khi quyền hết hạn (giọng nói đã dừng) camera vẫn đóng
đúng lúc. Cái giá: một khung đúng giờ được
đọc trong vòng 5 ms như trước, một khung đến sớm hơn các khung khác chờ đến
lượt đọc của các khung khác; một câu hỏi "ai" chờ lượt tối đa 40 ms thay vì 5. Dòng
mười giây nói số vòng và khung hình được đọc bao lâu sau khi chụp (p50 và
p95).

## Camera, NPU và trang theo dõi (14/12/2026)

Đèn giữ nhịp dò mặt bình thường, kể cả khi hình ảnh ít thay đổi.
Đèn không loại người ngồi yên ở xa, vẫn đọc cử động miệng khi chưa
nghe tiếng và không suy ra tâm trạng từ lông mày hạ thấp. Không ghi
nhật ký điểm môi hoặc biểu cảm theo từng lần nhìn. Việc nhớ mặt vẫn
cần xác nhận. Ảnh do ứng dụng gửi chỉ được lưu chính thức sau khi
người trong ảnh đồng ý tại đèn. Đèn không yêu cầu mã người nói.

Khi NPU bận, mắt dùng CPU cho lần đó. Hai đợt ảnh hoạt động cách nhau
ít nhất một phút, lâu hơn nếu máy nóng. Trang theo dõi chỉ mở khi
chủ đèn bật trong ứng dụng. Cấu hình cũ của nhà phát triển không mở cổng.

## Bộ nhớ hằng đêm

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|

## Công tắc của giọng nói mới có dòng trong bảng điều tra

Các biến mà `pai-voice` đọc nhưng trước đây chưa có dòng nào trong
`docs/switches.md`. Đơn vị sản phẩm (`deploy/product/`) không đặt biến nào
trong số này. Hai biến chỉ dùng cho kiểm thử nằm ở mục "Móc thử nghiệm" bên dưới. Hai biến khác,
`PAI_SAME_VOICE_CONFIRM_BAR` và `PAI_APP_MAKE_GROUP`, nay cố định trong mã
(0.45 và nhóm `pai`).

| Biến | Mặc định | Tác dụng | Tính là |
|---|---|---|---|
| `PAI_CARE_REGION` | không đặt (hoặc không phải hai chữ cái): tệp vùng chỉ tính khi ghi `CN`; nếu không, lấy nước của múi giờ đã đặt (múi giờ mặc định của ảnh hệ thống `America/New_York` chỉ tính khi chủ đèn nói tiếng Anh); nếu không có gì, đọc lời mặc định | Hai chữ cái (`US`, `VN`, …): chọn đường dây hỗ trợ của nước nào khi đèn đọc lời quan tâm (luôn bật, #7689) | cài đặt |
| `PAI_HAND_OVERS_COMPUTER` | không đặt: không có | `claude` hoặc `codex`: chỉ cho lệnh kiểm tra `provider-check … --hand-overs` chạy từ máy bàn; giọng nói đang chạy không đọc | cài đặt |
| `PAI_NIGHTLY_MEMORY` | không đặt: không có | Đường dẫn tới tệp chạy bộ nhớ: chỉ cho lệnh kiểm tra `nightly-check` chạy từ máy bàn | cài đặt |
| `PAI_ONBOARDING_HARDWARE_PROFILE` | không đặt: chưa biết | Đường dẫn tuyệt đối tới tệp JSON tối đa 4 KiB có `privacy_switch_location`: đọc một lần khi bắt đầu hướng dẫn, để nói công tắc riêng tư vật lý nằm ở đâu | cài đặt |

Các đường dẫn, socket và móc thử nghiệm (`PAI_*_SOCKET`, `LAMP_APP_SOCKET`, `PAI_*_DIR`,
`PAI_*_FILE`, `PAI_*_TEST_*`, `PAI_BRIDGE_APPS`, `PAI_BUS`, `PAI_BUS_ROOT`, `LAMP_BUS_ROOT`, `PAI_CLOCK`) vẫn
không có dòng, theo quy tắc ở đầu `docs/switches.md`.

## Móc thử nghiệm (không phải công tắc sản phẩm)

Mã chỉ đọc các biến này cho kiểm thử hoặc cho lệnh kiểm tra chạy từ máy bàn.
Không đơn vị sản phẩm nào (`deploy/product/`) và cả danh sách sản phẩm của
đèn ảo cũng không đặt chúng.

| Biến | Dùng để làm gì |
|---|---|
| `PAI_STOP_WORDS_COUNTS` | Thử nghiệm phát từ dừng: đường dẫn tuyệt đối, ghi đè các con số của mỗi câu trả lời (từ dừng gửi và nhận gì, luồng nghe được gì, có dừng đèn không) dưới dạng JSON; đơn vị lamp-4ace trong repo có đặt |
| `PAI_PROBE_PLAIN` | Chỉ cho `provider-check … --tools … --written`: các hàm riêng của giọng nói được khai báo như hàm thường để so sánh; giọng nói đang chạy không đọc |

`PAI_STOP_WORDS_AUDIO`, biến ghi 10 giây âm thanh cuối của luồng từ dừng (âm
thanh trong phòng) ra tệp, đã bị gỡ cùng mã của nó ngày 11/12 (Queue #9075).

## `voice/mute` được nói cả khi tắt chạm đầu (#9697, `pai-voice --controls-mute`)

Có bản ghi tắt tiếng bền (`--controls-mute`) thì giọng nói nói trạng thái tắt
tiếng của nó trên `voice/mute` mỗi giây, dù `PAI_HEAD_TOUCH` bật hay tắt
(`ControlsOptions::says_mute`). Trước 11/12, nó chỉ được nói khi bật chạm đầu:
với `PAI_HEAD_TOUCH=off` (cài đặt của một kit ban đêm), giọng nói đang chạy
không tạo bên phát nào, nên mọi bên đọc chỉ thấy giá trị cuối của giọng nói
trước, cũ 2 giờ 55 phút, và cổng trước khi khởi động lại giữ mãi (PM trên #9697,
11/12 02:54, Amendment 15). Kiểm thử:
`hand_controls::tests::voice_mute_is_said_with_a_durable_mute_and_head_touch_off`.
Trong unit sản phẩm (bật chạm đầu) không có gì đổi.

## Kích thước lần tìm của chính họ (#10529; trước là `PAI_MEMORY_HITS_PLACES_20`, #9388)

Công tắc `PAI_MEMORY_HITS_PLACES_20` đã bị gỡ (#10529), cùng các tầng chỗ đầu
của #10087 (`hits_first_places`). Lần tìm những gì chính người hỏi đã kể
(`remember::hits_with_journal_told`, cả lượt nói lẫn lưới "không biết") hỏi
`remember::HITS_PLACES_ASKED` (20) mục trong `remember::HITS_PLACES_BYTES`
(8.192 byte) khi bật `PAI_MEMORY_HITS_TOLD`. Lần tìm của phòng vẫn hỏi 8 mục
trong 4.096. Các
dòng được kể theo thứ hạng của bộ nhớ trong một lượt: một dòng của họ mà bộ nhớ
không đánh dấu chỉ tìm thấy theo nghĩa (chung từ, hoặc khi bật told là mọi dòng
được xếp hạng) ở bất kỳ chỗ nào trong 20 chỗ đều lấy chỗ trước dòng của căn
phòng, còn dòng chỉ tìm thấy theo nghĩa chỉ lấy chỗ các dòng ấy để lại, theo thứ
hạng của nó. 20 mục và 8.192 byte được giữ như một giới hạn cứng về
công việc và câu trả lời của bộ nhớ mỗi lượt, không phải một cách chọn dòng: với mỗi mục tìm được, bộ nhớ còn tra dòng kế tiếp và lời đổi ý mới nhất
(`follow_ms`, `changes`, tới 200 dòng sau mỗi mục), và phần kể bị cắt ở `most`
dòng 160 ký tự sau đó; giới hạn riêng của bộ nhớ (`limit` tối đa 50, `max_bytes`
tối đa 16.384) giữ nguyên. Chi phí của 20 chỗ cùng dòng kế tiếp nói vào bất cứ
lúc nào chưa được đo; ROW đo nó trước khi lên train. Kiểm bằng
`remember::tests::their_own_told_search_asks_its_size_bound_and_tells_in_rank`.

## Cái nhìn bị tiếng ồn chen ngang (#9684, #9756, #9896, `PAI_LOOK_OUTLASTS_WORDLESS`, `PAI_LOOK_CARRIES_STILL`, `PAI_LOOK_ANSWER_OUTLASTS`)

Cả ba tắt trừ khi đặt đúng `on`, và được bật trong unit sản phẩm
(`deploy/product/pai-voice.service`) từ lần bật tính năng nhìn (#10030, xem
mục cuối); chỉ dùng trên tuyến thứ hai.

- `PAI_LOOK_OUTLASTS_WORDLESS`: khi đèn đã nói "Let me look." mà một tiếng ồn
  trong phòng bắt đầu trước khi nó nhìn, cái nhìn được giữ lại (parked) thay vì
  bị bỏ. Nếu các câu chen vào kết thúc mà không phát gì, cái nhìn tiếp tục
  (`look_resumed`); một câu có phát câu trả lời, hay các câu kéo dài quá 15 s
  (`sight::PARKED_LOOK_WAITS`), thì bỏ nó. Bị giữ lại lần nữa sau khi đã tiếp
  tục, cái nhìn vẫn tính từ lần giữ đầu tiên (`coordinator::park_look`), nên
  tổng thời gian chờ không quá 15 s. Cái nhìn tìm kiếm của một kỹ năng không bao
  giờ được giữ: câu bắt đầu trước thì bỏ nó, như trước. Lượt nhìn ghi rõ cái nhìn mà nó tiếp
  tục (`look_of` của `ProviderInput::Written`, chỉ đặt khi bật công tắc này),
  và tuyến thứ hai chỉ lấy đúng yêu cầu nhìn đã giữ của cái nhìn đó, không bao
  giờ của cái nhìn khác. Yêu cầu đã giữ bị bỏ sau 35 s (`PARKED_ASK_KEPT`).
- `PAI_LOOK_ANSWER_OUTLASTS` (chỉ cùng `PAI_LOOK_OUTLASTS_WORDLESS` và một
  cái nhìn đầy đủ, tức socket của mắt `PAI_EYES_PERMIT_SOCKET`): khi ảnh tĩnh đã đi cùng lượt nhìn mà một
  câu chen ngang trước khi bất kỳ phần nào của câu trả lời được phát, cái nhìn
  được giữ lại (`look_answer_parked`) thay vì mất. Nếu các câu chen vào kết
  thúc mà không phát gì, lượt nhìn được gửi lại từ đúng ảnh tĩnh cũ, kèm yêu
  cầu nhìn của tuyến và ghi chú cho ảnh, chỉ lấy khi đúng lượt nhìn của cái
  nhìn đó (`look_of`), kể cả ghi chú của một kỹ năng như `look_for` (không có
  yêu cầu nhìn), và lượt đó vẫn là lượt của cuộc tìm. Một câu có phát câu trả
  lời, dừng, tắt tiếng hay khoảng trống thì bỏ nó; một cái nhìn mới hơn thế chỗ
  nó; câu trả lời bị cắt lần đầu quá 30 s (`sight::LOOK_ANSWER_OUTLASTS_FOR`)
  thì bỏ, kiểm tra cả lúc cắt lẫn lúc sắp gửi lại. Tuyến thứ hai bỏ những gì
  đã giữ sau 50 s kể từ lần cắt đầu (`ANSWER_PARK_KEPT`), 35 s sau khi giữ,
  khi đóng quyền riêng tư hay tắt tiếng, hoặc ngay khi có một cái nhìn mới
  hơn. Mỗi lần giữ và bỏ đều được ghi vào nhật ký.
- `PAI_LOOK_CARRIES_STILL` (chỉ cùng công tắc trên): một câu có chữ nói ra khi
  cái nhìn đang được giữ có thể mang theo ảnh tĩnh của cái nhìn đó, chỉ khi
  điều phối viên vẫn giữ nó lúc câu bắt đầu (`LookHeld`) và cùng phạm vi bộ
  nhớ. Khi bật `PAI_LOOK_SAYS_CANT_TELL`, ảnh tĩnh được mang theo cũng kèm lời
  dặn chỉ gọi tên khi thấy rõ, như lượt nhìn của chính cái nhìn đó (`carry_note`).
  Ghi chú kèm ảnh nêu câu hỏi của cái nhìn (`carried_question`, tối đa
  200 ký tự) và dặn trả lời cả hai khi câu mới chỉ hỏi đèn việc khác: cái
  nhìn trước, rồi câu mới (lamp-6baf, 9 Dec, obj-19: "What time?" chỉ được
  trả lời giờ); câu nói với người khác (mở đầu bằng tên người đó) thì để
  yên. Giới hạn: câu rút lại cái nhìn ("forget that", "don't worry about
  it") do mô hình tự hiểu, không có danh sách từ trong mã, nên đôi khi vẫn
  được trả lời theo ảnh. Một câu "dừng" (`says_stop`) không gửi ảnh và báo
  ngay là cái nhìn đã kết thúc
  (`LookCarried`). Mọi kết quả của một cái nhìn được mang theo (`LookCarried`,
  `LookPutBack`) được báo ngay vào hàng kết quả riêng, được đọc trước mọi đầu
  ra khác (kể cả `Started` của câu mới hơn) và không bị bỏ khi câu bị thay. Tắt tiếng, đóng quyền riêng tư hay một lần dừng thì bỏ
  cái nhìn, không bao giờ giữ lại; một câu trả lời không phát gì, hay một câu
  mới hơn cắt ngang một câu không phải "dừng", thì đặt cái nhìn về trạng thái
  giữ như cũ và báo cho điều phối viên (`LookPutBack`) lúc câu đó kết thúc,
  chỉ khi không có gì được trả lời (nếu câu vẫn trả lời bằng lời, cái nhìn bị
  bỏ như mọi câu đã trả lời): tiếng mà câu đó phát
  (tiếng chờ, "my thoughts are slow") không bao giờ làm bỏ cái nhìn, và cái nhìn
  được gửi tiếp thành lượt nhìn riêng khi các câu chen vào kết thúc. Một câu
  "dừng" bị cắt ngang hay bị dừng trước khi kịp báo thì bỏ
  cái nhìn và việc kết thúc được báo ngay lúc đó. Chi tiết ở
  [danh mục tiếng Anh](../switches.md) và [second-voice.md](../second-voice.md).

## Cái nhìn nói rõ điều nó không chắc (#9823, `PAI_LOOK_SAYS_CANT_TELL`)

Tắt trừ khi đặt đúng `on`. Chỉ truyền cho worker của tuyến thứ hai
(`process::second_route_worker_environment`), và chỉ có tác dụng cùng một cái
nhìn đầy đủ (socket của mắt, `PAI_EYES_PERMIT_SOCKET`); không có cái nhìn đầy đủ thì công
tắc không làm gì. Khi bật, mỗi lượt nhìn của chính tuyến thứ hai có ảnh (do lời
gọi `take_a_look`, hoặc do lời của đèn tự bắt đầu cái nhìn; không bao giờ là
cái nhìn tìm kiếm của một kỹ năng) kết thúc bằng một ghi chú
(`look_told::CANT_TELL_NOTE`): chỉ gọi tên một vật khi thấy đủ rõ để chắc
chắn; khi bị lóa, gợn sóng, mờ, phản chiếu hay chỉ thấy một phần thì nói nó
trông giống gì và rằng mình không chắc; và nói trước, rõ ràng, điều mình hoàn
toàn không nhận ra. Khi người dùng đã nói vật đó là gì (`PAI_LOOK_TOLD`), ghi
chú là `look_told::CANT_TELL_NOTE_TOLD`: nói trước điều không nhận ra, rồi
rằng nó có thể là thứ họ nói. Ảnh tĩnh được một câu mang theo
(`PAI_LOOK_CARRIES_STILL`) cũng kèm ghi chú này, sau các ghi chú của cái nhìn
và trước ghi chú mang theo. Tắt thì lời gửi cho mô hình giữ nguyên từng chữ
như trước. Chi tiết ở [danh mục tiếng Anh](../switches.md).

## Con số đọc trên ảnh (#9900, `PAI_LOOK_FIGURES_SEEN`, cùng `PAI_LIVE_FACT_CHECKED`)

- `PAI_LIVE_FACT_CHECKED`: tắt trừ khi đặt đúng `on`; chỉ truyền cho worker
  của tuyến thứ hai. Mỗi câu trả lời được xét theo chính lời của nó: một câu
  nói ra một con số "sống" (giá, tiền tệ, đơn vị vàng, nhiệt độ hay gió cạnh
  một từ thời tiết, phần trăm hay điểm cạnh một từ thị trường, tỷ số…) mà
  không có lần tra cứu nào trong lượt xác nhận thì không được nói ra. Nếu vòng
  đó chưa gọi gì, mô hình được hỏi lại một lần với việc tra cứu bắt buộc
  (`weather` hoặc `web_search`), và được dặn nói lại trọn vẹn mọi phần khác
  của câu trả lời bị giữ (#10680: lời nhắc lại của một skill vừa làm, bị giữ
  cùng một cái giá, đã mất trong câu trả lời hỏi lại nên lời «có» không được
  nhận); không được nữa thì đèn nói "Sorry, I couldn't
  look that up just now." (`live_fact::COULD_NOT_LINE`).
- `PAI_LOOK_FIGURES_SEEN`: tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng
  `PAI_LIVE_FACT_CHECKED=on` (không có thì worker báo và không đổi gì); chỉ
  truyền cho worker của tuyến thứ hai. Lời của câu trả lời không bao giờ tự
  xác nhận một con số. Trong một lượt nhìn mà ảnh tĩnh của chính cái nhìn còn
  trong cuộc trò chuyện (không bao giờ là ảnh của chủ đèn gửi từ ứng dụng, và
  không còn sau khi ảnh bị từ chối, bị thay sau các lời gọi của vòng đầu, hay
  bị quên), một con số bị giữ mà không cần tra cứu (`live_fact::needs_lookup`:
  không có dấu hiệu "sống" như today, trừ "now", "current", "up", "down" của
  chính tấm nhãn đứng ngay trước một giá ("now $9.99", "down to $9.99") hay
  "now" ngay sau giá; trước một phần trăm hay điểm thì đó là biến động thị
  trường và vẫn được tra cứu; không phải thời tiết, vàng, thị trường, hàng
  hóa, cặp tiền tệ hay quy đổi giữa hai loại tiền) được hỏi lại một lần
  với `live_fact::PICTURE_NOTE` thay cho tra cứu: chỉ nói những con số in rõ
  trên ảnh, như "the tag says …", hoặc rằng không đọc được. Vòng đó có 5 s để
  bắt đầu; không được thì đèn nói `live_fact::CANT_READ_LINE` thay vì im lặng.
  Một con số vẫn cần tra cứu thì bị giữ và tra cứu như mọi vòng. Tắt thì con
  số bị giữ được tra cứu như trước. Chi tiết ở
  [danh mục tiếng Anh](../switches.md).

## Câu hỏi về vật trước mặt buộc phải nhìn (#9903, `PAI_LOOK_ASKED_FORCED`)

Tắt trừ khi đặt đúng `on`; chỉ truyền cho worker của tuyến thứ hai, và chỉ có
tác dụng với cái nhìn bằng lời gọi (socket của mắt, `PAI_EYES_PERMIT_SOCKET`; không có thì
worker báo và không đổi gì). Khi bật, một câu nói của người (không bao giờ là
ghi chú đèn tự viết) hỏi rõ về một vật trước mặt đèn phải gọi `take_a_look`
ngay vòng đầu (`tool_choice`, `look_asked::force`). Chỉ đọc câu đầu tiên của
lời nói không chỉ là lời gọi đèn ("Hey Lamp"), cả mệnh đề của nó: what is this,
what colour is this/are these, how many … do you see / are here, read this,
what does this say, how much is this, take a look…; chỉ với "this" và "these",
không bao giờ "the" ("What does the bill say?" có thể nói về một thứ đã nhắc
trước đó),
và danh từ sau đó chỉ trong danh sách `look_asked::THINGS`; không có câu đếm
trống ("How many are there?"). Một từ của `look_asked::DOUBT` ở bất kỳ đâu
trong câu (never mind, don't, stop, …) thì không buộc gì. Một tiếng đứng đầu
có thể là tên đèn bị nghe nhầm chỉ được bỏ qua khi pai-name nghe thấy tên lúc
câu bắt đầu, hoặc khi câu gọi đúng tên đèn; không bao giờ bỏ qua một từ gọi
người ("Mom,", "Kids,") hay một tên người cũng là tên thay thế ("Hey, man,",
"Hey, Lynn,") nếu pai-name không nghe thấy tên. Một câu mang theo ảnh tĩnh
của cái nhìn đang được giữ (`PAI_LOOK_CARRIES_STILL`) được trả lời từ ảnh đó
và không bao giờ bị buộc nhìn, dù lời của nó là gì. Câu trả lời chỉ hứa sẽ
nhìn ("I'll look.") mà không gọi hàm thì để như trước, có chủ ý. Tắt thì
không buộc gì và không có `tool_choice` nào được gửi. Chi tiết ở
[danh mục tiếng Anh](../switches.md).

## Cái nhìn chờ lâu hơn (#9930, `PAI_LOOK_WAITS_LONGER`)

Tắt trừ khi đặt đúng `on`; chỉ truyền cho worker của tuyến thứ hai. Khi bật,
vòng đầu của một lượt nhìn mà ảnh tĩnh của chính cái nhìn đã ở trong cuộc trò
chuyện (chỉ lượt nhìn; không bao giờ là một câu nói kèm ảnh của chủ đèn gửi từ
ứng dụng, câu đó giữ giới hạn và câu báo chậm của riêng nó), nếu chưa bắt đầu
trong 5 s (`LOOK_BEGIN_WITHIN`), nói "Still looking." (`STILL_LOOKING`, bằng
ngôn ngữ của chủ đèn, từ đoạn âm thanh đã dựng sẵn khi có) một lần mỗi lượt,
rồi chờ tới 12 s tính từ cùng lúc bắt đầu (`LOOK_WAITS_WITHIN`) trước khi nói
"I couldn't get a good look." (`COULD_NOT_LOOK`). Bắt đầu trong khoảng đó thì
câu trả lời theo sau câu chờ; ảnh bị từ chối sau câu chờ thì được hỏi lại
không kèm ảnh trong cùng 12 s, không có câu chờ thứ hai. Không có câu chờ nào
khi một câu mới hơn đã bắt đầu; một lần dừng, đóng quyền riêng tư hay một câu
mới hơn kết thúc lượt thì kết thúc luôn việc chờ. Từ đoạn âm thanh dựng sẵn,
câu chờ được gửi như một tiếng chờ (`spoken: false`), không bao giờ tính là câu
trả lời của cái nhìn, nên với `PAI_LOOK_ANSWER_OUTLASTS` một câu cắt ngang
lượt nhìn sau riêng câu chờ đó vẫn để cái nhìn được giữ lại
(`coordinator::Reply::answer_played`); chưa có đoạn dựng sẵn thì lời của nó đi
qua giọng nói và được tính là đã phát. Tắt thì cái nhìn kết thúc ở 5 s như
trước. Chi tiết ở [danh mục tiếng Anh](../switches.md).

## Câu hỏi bị nghe méo vẫn là câu hỏi về vật trước mặt (#9680, `PAI_LOOK_ODD_WORDS`)

Tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng `PAI_LOOK_ASKED_ABOUT=on`
(bật riêng thì không đổi gì); chỉ truyền cho worker của tuyến thứ hai
(`process::second_route_worker_environment`), cùng cái nhìn của chính tuyến
(`take_a_look`). Unit sản phẩm bật nó (#9680, xem mục cuối). Khi bật, mô tả của hàm nhìn
là `worker::LOOK_DESCRIPTION_ASKED_ABOUT`, rồi một dấu cách, rồi một câu
(`worker::LOOK_ODD_WORDS_NOTE`, `worker::look_description_with`): tai của đèn
nghe méo chữ, nên một câu hỏi đèn về "this" hay "these", có bao nhiêu, hay một
thứ ghi gì (biển, nhãn, mã hay mật khẩu), dù có một từ lạ, vẫn là hỏi về thứ
trước mặt (chỉ trừ khi điều vừa nói đã nêu nó là gì); với một câu hỏi như thế,
gọi `take_a_look` thay vì hỏi lại họ muốn nói gì, và gọi lại dù vừa nhìn xong;
không bao giờ nói không thấy, không đọc được hay không biết thứ trước mặt mà
chưa gọi nó; không dùng cho "okay", "yeah" hay lời không hỏi gì. Mô tả dài 946 byte, 1.051 byte khi có ghi
chú point-light theo sau, trong giới hạn 16.384 byte của tuyến
(`second_provider::MOST_DESCRIPTION_BYTES`). Tắt, hay bật mà không có
`PAI_LOOK_ASKED_ABOUT`, thì mô tả giữ nguyên từng byte như trước.

Lý do: trong các lần chạy thử nhìn trên lamp-6baf ngày 11 Dec, mô hình trả lời
mà không nhìn khi bộ chuyển giọng nói thành chữ làm méo câu hỏi: "Can you re
this for me?", "Can you count? These for me?", "Can we read this link for
me?", "how many are there?", "what's the Wi-Fi password?". Chạy lại ngoại
tuyến, chỉ bằng chữ, 5 lần mỗi câu qua deepseek-v4.1-flash-1017, so D (có câu
này) với A (chỉ mô tả asked-about)
([verification/look-odd-words-replay-20261211](../verification/look-odd-words-replay-20261211/README.md)):
tỉ lệ nhìn ở các cảnh cần nhìn từ 93,5 % lên 94,9 % (n=1055); các câu bị méo
từng bị bỏ lỡ được nhìn 25 trên 35, so với 12; nhìn nhầm ở các cảnh không cần
nhìn từ 1,3 % lên 1,9 % (n=155); ở các câu trong phòng ngày 7 Dec từ 8,7 % lên
10,9 % tính trên mọi câu (n=275, 55 câu × 5 lần), nhưng từ 5 xuống 2 trên 95
tính trên 19 câu đèn đã trả lời.

Cái giá về riêng tư: mỗi lần nhìn nhầm gửi một ảnh camera ra khỏi đèn tới mô
hình. Nhìn nhầm tăng ở nolook-04 ("Hey Lamp, what time is it?" như bộ cảnh
viết, bị nghe méo, hỏi ngay sau một lần nhìn), từ 1 lên 3 trên 5 lần chạy, và ở
các câu trong phòng mà đèn không trả lời, hai câu trong đó từ 1 lên 5 trên 5 và
từ 1 lên 3 trên 5 (chỉ ghi bằng số, trong thư mục trên). Lần chạy trên đèn với
công tắc bật (lamp-6baf, 11 Dec 04:37, đặt cạnh lần 03:18 không bật,
[verification/look-odd-words-lamp-20261211](../verification/look-odd-words-lamp-20261211/README.md)):
nhìn nhầm ở cảnh không cần nhìn 0 trên 12 (0 trên 13 khi không bật); đúng 67 trên
74 (64 trên 73); câu hỏi cần nhìn mà không nhìn 3 trên 86 ở cả hai lần, vẫn có các
câu bị nghe méo "Is this what?" và "re-what?", nên một lần chạy chưa cho thấy cải
thiện trên đèn. Khi bật cùng `PAI_LOOK_SAYS_AT_ONCE`, bộ thử nhìn trên lamp-6baf
ngày 11 Dec 06:11 (100 cảnh): nhìn nhầm ở cảnh không cần nhìn 0 trên 13, nhìn khi
cần nhìn 84 trên 86; thư mục của lần chạy:
[verification/look-says-at-once-lamp-20261211](../verification/look-says-at-once-lamp-20261211/README.md). Chi tiết ở
[danh mục tiếng Anh](../switches.md).

## Xử lý tại chỗ khi hết hạn mức

Khi máy chủ xác nhận đã hết hạn mức, nếu dùng tiếng Anh, đèn vẫn xử lý
yêu cầu đơn giản về ánh sáng, âm lượng và giờ địa phương. Hẹn giờ và lời
nhắc dùng âm thanh đã tạo sẵn. Lỗi mạng hoặc mã 429 thông thường không đủ
để kích hoạt hành vi này. Dù đã hết hạn mức ngày, mã 429 thông thường
chỉ làm đèn báo sớm hơn, không cho phép xử lý tại chỗ ở lượt sau.

## "Let me look." được nói ngay khi lượt hỏi bắt đầu (#9680, `PAI_LOOK_SAYS_AT_ONCE`)

Tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng `PAI_LOOK_ASKED_FORCED=on`
và cái nhìn bằng lời gọi hàm (socket của mắt, `PAI_EYES_PERMIT_SOCKET`; thiếu công tắc ép
nhìn thì worker ghi lại và không đổi gì); chỉ truyền cho worker của tuyến thứ
hai (`process::second_route_worker_environment`); bộ điều phối chỉ làm theo
những gì tuyến đó báo (`ProviderOutput::LookAtOnce`), không bao giờ đọc công
tắc. Unit sản phẩm bật nó (#9680, xem mục cuối). Khi bật, một câu nói của người mà lượt chat đầu tiên bị công tắc ép phải
gọi `take_a_look` (`Services::forced` trên các tin nhắn của lượt 1, cùng phép
đọc mà dòng journal của lượt 1 dùng) sẽ nghe `second_provider::LOOKING`
("Let me look.", theo ngôn ngữ của chủ) ngay khi lượt đó được gửi đi, một lần
mỗi lượt: từ đoạn âm thanh đã dựng sẵn khi có (`FixedClips`, dựng sẵn khi công
tắc bật, như "Still looking." của `PAI_LOOK_WAITS_LONGER`), nếu không thì qua
giọng nói. Lời gọi của mô hình vẫn diễn ra như trước (ảnh tĩnh, lượt nhìn, câu
trả lời), và câu "Let me look." mà tuyến vẫn nói sau lời gọi không được nói nữa.
Không bao giờ nói hai lần: toàn bộ lời của chính lượt đó bị giữ lại, không nói
và không lưu, như một lượt đã mở đầu bằng câu nhìn dưới
`PAI_LOOK_BEFORE_WORDS` (`look_first::LookFirst::said_already`), dù công tắc
đó bật hay không; câu nhìn ở đầu lời của lượt sau bị bỏ
(`look_at_once::LookSaid`, theo `speak_up::look_opening`, kể cả lời cuối của
lượt và phần mở đầu còn đang giữ), và lượt nhìn đi tiếp từ cái nhìn của chính
câu đó (lời xin nhìn nó lấy, hay cái nhìn mà bộ điều phối nêu tên;
`Engine::look_turn_at_once`, đặt khi lượt bắt đầu, đọc qua
`second_provider::said_at_once_for`, kể cả lượt nhìn được gửi lại sau khi câu
trả lời bị cắt) cũng không nói câu nhìn ở đầu câu trả lời. Dấu của câu đó được
bỏ khi một cái nhìn khác được xin, hay khi một câu nói sau bắt đầu mà cái nhìn
đó không còn đến nữa (`second_provider::let_go_said_at_once`): một cái nhìn
sau, bị ép hay không, vẫn nói câu nhìn của chính nó như khi tắt công tắc. Câu
nhìn chỉ được nhận ra bằng tiếng Anh (`speak_up::look_opening`, như
`PAI_LOOK_BEFORE_WORDS` đọc nó): lượt nhìn mở đầu bằng câu nhìn bằng ngôn ngữ
khác sẽ nói nó sau câu của đèn. Bộ điều phối chỉ đọc lời nhìn của đèn bằng
tiếng Anh (`speak_up::asks_to_look`), nhưng nó lấy cái nhìn của câu nói ngay
từ lời báo của tuyến (`LookAtOnce`, `coordinator::at_once_look_wanted`) bằng
mọi ngôn ngữ, nên một câu chen vào trước lời gọi của lượt 1, có lời hay không,
thấy cái nhìn đó được giữ và gác lại hay mang nó theo, bằng tiếng Việt cũng
như tiếng Anh. Giới hạn đã biết: cái nhìn đó được tính như cái nhìn mà lời của
đèn xin, nên một lời gọi dịch vụ liên kết được báo cho cùng lượt
(`ServiceCalled`, `coordinator::service_called`) bỏ nó, như nó bỏ một cái nhìn
từ lời tiếng Anh; một lời gọi nhìn được báo sau đó được nhận như cái nhìn của
công cụ và vẫn giữ. Không có tiếng chờ ("Hmm.") sau câu đó; lượt vẫn
giữ giới hạn thời gian mà tiếng chờ cho nó. Không bao giờ "Let me look." rồi im
lặng: lượt 1 không bắt đầu kịp, hay lỗi (sau các lần thử lại sẵn có), kết thúc
bằng cái nhìn như một "Let me look." không có lời gọi
(`second_provider::look_after_its_phrase`: `ask_look` cùng lời của người cho
lượt nhìn; nếu không xin nhìn được thì nói `COULD_NOT_LOOK`), không nói câu báo
chậm sau đó; lượt không gọi nhìn, hay không có chữ nào, cũng kết thúc bằng cái nhìn như
vậy; lượt nhìn sau đó mà
lỗi trước khi nói chữ nào, hay chỉ nói câu nhìn của chính nó, hay gọi nhìn lại
mà chưa nói gì, sẽ nói `COULD_NOT_LOOK` ("I couldn't get a good look."), như
khi không bắt đầu kịp. Một câu mới, lệnh dừng, đóng công tắc riêng tư, tắt mic
hay chạm vào đèn xử lý cái nhìn như sau mọi "Let me look." khác: lời xin nhìn
được giữ ngay khi câu đó được nói, trước mọi lời gọi (cùng `PAI_LOOK_TOLD`
hay `PAI_LOOK_KEPT_WITH_ASK`; không có tham số, lời của người là câu hỏi;
`second_provider::look_asked_at_once`), nên một câu chen vào trước lời gọi của
lượt 1 sẽ gác cái nhìn lại như với cái nhìn đã gọi
(`PAI_LOOK_OUTLASTS_WORDLESS`), và với `PAI_LOOK_CARRIES_STILL` thì mang ảnh
tĩnh của nó theo và trả lời cả hai; khi lời gọi đến, tham số của nó thay chỗ.
Lượt 1 bị chat từ chối trước sự kiện đầu tiên vì giới hạn sử dụng hay lỗi 4xx
không kết thúc bằng cái nhìn: lời xin nhìn đã giữ bị rút lại, không xin nhìn,
và tuyến báo cho bộ điều phối rằng cái nhìn đã bị rút (`LookAtOnce` với
`taken_back`); bộ điều phối bỏ cái nhìn mà lời của câu đó xin (`look_dropped`,
`its round was refused before its look was asked`) và không lấy cái nhìn nào
từ lời sau đó của câu, dù lượt kết thúc thế nào, nên không ảnh tĩnh nào được
gửi. Câu báo từ chối của chính nó được nói khi nó có câu để nói (câu giới hạn
sử dụng khi `say_limit` nói nó, câu báo chậm, câu không trả lời được, như với
mọi câu, rồi lượt thất bại như trước); khi nó không nói gì (câu giới hạn sử
dụng đã nói trong đợt, mà `say_limit` chỉ nói lại cho một câu gọi tên đèn từ
`LIMIT_AGAIN_NAMED`, 300 s, trở lên sau lần nói cuối, mọi câu khác không nghe
gì; hay câu đó chưa bật hoặc chưa dựng sẵn), đèn nói `COULD_NOT_LOOK` ("I
couldn't get a good look.") và lượt kết thúc có câu trả lời: không bao giờ "Let
me look." rồi im lặng. Khi giới hạn sử dụng đã biết trước lượt 1
(`DownLine::limit_known`: lời báo giới hạn nghe trong `LIMIT_TRY_AGAIN`, hay
câu giới hạn đã nói trong đợt lỗi 429 này, chưa có lượt nào bắt đầu từ đó) thì
không nói câu nhìn ngay, bất kể ngôn ngữ: câu đó nghe đúng
như mọi câu bị từ chối (#7362), không bao giờ "Let me look." rồi câu không nhìn
được. Giới hạn đã biết: dấu "câu giới hạn đã nói trong đợt này" không có hạn
thời gian; nó chỉ mất khi một lượt chat bắt đầu (`DownLine::answered`) hay khi
có một lời từ chối khác lỗi 429. Sau khi giới hạn đã hết, một câu bị ép nhìn
không được nói câu nhìn sớm cho tới khi lượt chat của một câu nào đó bắt đầu
(lượt của chính câu bị ép xóa dấu này khi nó bắt đầu), và nói "Let me look."
sau lời gọi như khi tắt công tắc: chỉ mất tốc độ, không bao giờ im lặng. Lỗi 5xx hay mất mạng vẫn kết thúc bằng cái nhìn. Tuyến báo cho bộ điều
phối, ngay khi câu đó được đẩy đi, rằng câu đó là của câu nói này
(`LookAtOnce`), và bộ điều phối muốn cái nhìn của nó ngay
(`coordinator::at_once_look_wanted`, `look_asked` như với cái nhìn mà lời của
đèn xin; bằng tiếng Anh thì lời của nó cũng xin, `record_look_intent`, chỉ một
lần), nên ảnh tĩnh được xin ngay khi câu đó phát, trước lời gọi của mô hình;
chỉ với câu nói đó, lời gọi sau đó (hay lời xin
nhìn của chính tuyến khi lượt không gọi gì) nhập vào cùng cái nhìn ấy, chỉ
chụp một lần, và 15 s để cái nhìn bắt đầu (`sight::LOOK_BEGINS_WITHIN`) được
tính từ lời xin đó chứ không từ câu nói (`coordinator::renew_words_look`), nên
một lượt 1 chậm (gửi lại sau khi mất mạng) không bao giờ bỏ cái nhìn để lại im
lặng sau câu đó; ảnh tĩnh đã xin từ 10 s trở lên trước lời xin đó
(`coordinator::AT_ONCE_STILL_AGAIN_AFTER`) được xin lại
(`sight::Look::ask_afresh`), nên cái nhìn không bao giờ đi với ảnh cũ hơn
`sight::FULL_FRESH` (15 s), vốn sẽ đi như không có ảnh. Cái nhìn mà lời hay lời
gọi của chính mô hình xin ở mọi câu khác vẫn như trước: lỗi sau đó không bao
giờ bỏ nó. Các dòng journal của
phần giữ lời được gắn `(PAI_LOOK_SAYS_AT_ONCE)` cho lượt mà câu nhìn được nói
ngay. Tắt thì mọi lượt giữ nguyên từng byte như trước.

Lý do: trên lamp-6baf ngày 11 Dec (01:55, request 14, một cái nhìn bị ép), lời
của người được nghe xong, lượt 1 mất 1600 ms mới có sự kiện đầu tiên, "Let me
look." của tuyến đi tới giọng nói 1647 ms sau khi nghe xong lời, và âm thanh
đầu tiên của nó đến sau đó 391 ms; từ cuối câu hỏi tới âm thanh đầu tiên khoảng
4,2 s, trong khi mức của PM là trung vị ≤ 3 s. Với công tắc, câu đó đi ngay khi
lượt 1 được gửi, chỉ sau phần chuẩn bị của lượt (ghi chú bộ nhớ và dòng sự
kiện; dòng journal ghi số ms), và từ đoạn dựng sẵn thì không cần tổng hợp
giọng. Còn nợ: một lần chạy bộ thử nhìn trên lamp-6baf với công tắc bật (trung
vị từ cuối câu hỏi tới âm thanh đầu tiên, mọi cái nhìn vẫn được trả lời, không
"Let me look." hai lần, không im lặng sau nó). Khi bật cùng
`PAI_LOOK_ODD_WORDS`, bộ thử nhìn trên lamp-6baf ngày 11 Dec 06:11 (100 cảnh):
trung vị từ cuối câu hỏi tới âm thanh đầu tiên 2,14 s, p95 5,14 s (n=97), so
với 4,05 s lúc 04:37 khi chưa bật nó
([verification/look-odd-words-lamp-20261211](../verification/look-odd-words-lamp-20261211/README.md));
"Let me look." là âm thanh đầu tiên ở 85 cảnh, trung vị 2,09 s; nhìn khi cần
nhìn 84 trên 86; thư mục của lần chạy:
[verification/look-says-at-once-lamp-20261211](../verification/look-says-at-once-lamp-20261211/README.md). Chi tiết ở
[danh mục tiếng Anh](../switches.md).

## Ảnh của cái nhìn lấy từ `camera/image` (#10152, luôn bật từ #10242, không có công tắc)

Theo quy tắc của chủ sản phẩm (#10152): chỉ pai-eyes mở camera và nói từng
khung hình trên `camera/image`; mọi chương trình khác lấy ảnh từ topic đó,
không theo đường riêng nào khác. Theo quy tắc mới (Queue #9075): không có công
tắc bật/tắt mới cho một hành vi; thay đổi được bật sẵn trong sản phẩm ngay
trong PR thêm nó. Kể từ #10242, ảnh của mỗi lần nhìn ("take a look") luôn
lấy từ `camera/image`.

Giọng nói không còn gửi yêu cầu `{"look_full":ID}` tới mắt hay đọc hai tệp
ảnh cũ của mắt. Các biến môi trường từng chỉ đường dẫn đến hai tệp này đã
bị loại bỏ. Dù dùng tiền tố cũ hay mới, chúng không thể bật chức năng nhìn
hoặc đổi nguồn ảnh. Đèn nhìn khi giọng nói được cho mắt
(`PAI_EYES_PERMIT_SOCKET`, `sight::looks`); worker được chạy với
`--eyes-look /run/pai-voice/look.jpg --eyes-look-full`. Trên đèn ảo,
giọng nói được build với tính năng `sim-paths` (không bao giờ có trong bản
build sản phẩm) giữ ảnh tĩnh và đọc khung hình của mắt dưới thư mục mà
`PAI_SIM_RUN_DIR` chỉ ra, thay cho `/run` (`look_topic::still_file`,
`look_topic::eyes_image`; pai-sim đặt nó là `DIR/run`), nơi mắt thay thế của
pai-sim nói các khung `camera/image` từ ảnh camera của nó bằng chính mã của
mắt (simulator-lamp.md, "Take a look"). Một `PAI_SIM_RUN_DIR` không được
nhận sẽ được ghi một lần vào nhật ký lúc bộ giữ ảnh khởi động
(`look_topic::say_sim_run`): bản build `sim-paths` ghi thư mục bị từ chối
(không tuyệt đối, có `..`, hoặc đường dẫn dài quá 200 byte) cùng các đường
dẫn dưới `/run` được dùng thay; bản build khác ghi rằng biến này bị bỏ qua.
Sau đó đã bỏ khỏi mắt (#10152): ảnh tĩnh riêng của mắt cho cái nhìn. Lời hỏi
`{"look_full":ID}` (hay `{"look_full":ID,"side":N}`) trên socket permit của
mắt không còn hỏi gì (bị bỏ qua); `--full-look-file PATH` và
`--full-look-movement on|off`, mà các unit cũ còn truyền, mỗi cái được nhận
một lần rồi bỏ qua, kèm một dòng nhật ký lúc khởi động; mắt không còn ghi
`/run/pai-eyes/look.jpg` hay `/run/pai-eyes/full-look.jpg`.
`pai-eyes --full-look 1280x960` (của sản phẩm) tự nó đặt cỡ của camera: khung
`camera/image`, tức ảnh của cái nhìn. Bỏ khỏi giọng nói cùng lúc:
`PAI_LOOK_FULL_SIDE`, công tắc đặt cạnh ảnh tĩnh của mọi cái nhìn và chỉ có
tác dụng với ảnh tĩnh của mắt; unit nào còn đặt nó thì không thay đổi gì.
Cũng đã bỏ khỏi giọng nói (#10152): `PAI_EYES_SIGHT_FILE` (`--eyes-sight`,
ảnh từ tệp sight của mắt gửi kèm khi người bắt đầu nói, không unit nào đặt);
unit nào còn đặt nó thì không thay đổi gì. Cũng đã bỏ khỏi mắt (#10152): chính
tệp sight (`--sight-file`, `--sight-from-look`), vì những phần cuối cùng đọc nó
nay lấy `camera/image`, cùng `tools/played/full-look-row.sh`, công cụ đo chi
phí của tệp đó. Vẫn giữ: `look = { side = N }` của skill (không được làm, nhật
ký ghi rằng có hỏi một cạnh).

Khi đèn hỏi ảnh tĩnh (cùng các thời điểm như trước), một luồng của giọng nói
(`look_topic::TopicLook`, đăng ký `camera/image` với tên `voice_look` chỉ
trong lúc một lần nhìn đang chờ khung hình) chờ đầu đèn đứng yên theo đúng quy
tắc của mắt (`pai_msgs::head_settle`, đọc `body/joint_states` cùng mỗi khung
hình đến, 25 lần mỗi giây, và mỗi 50 ms khi không có khung; không có thân đèn
trên bus thì không chờ), rồi giữ khung hình đầu tiên được **chụp** sau lúc đầu
đứng yên: chính khung của camera (MJPEG 1280 x 960, trung vị 136 KB), giữ
nguyên khi vừa giới hạn byte, còn khi quá lớn thì được giải mã, mã hóa lại và
thu nhỏ dần cho đến khi vừa (1,6% trong 25.739 khung đã ghi), không bao giờ bị
từ chối chỉ vì kích thước; gắn id của lần hỏi (`look_topic::tagged`), lưu ở
`/run/pai-voice/look.jpg` (0600, thời gian của tệp là lúc chụp). Một khung
chỉ được lấy khi tin nhắn do `eyes` nói, chưa hết hạn, trỏ đúng
`/run/pai-eyes-image/camera.jpg`, được chụp sau lần hỏi, sau lúc đầu đứng
yên và sau lần camera được cho phép gần nhất (theo đồng hồ đơn điệu), không cũ
hơn 1 s, và tệp là tệp thường, không qua liên kết, được ghi không muộn hơn tin
nhắn, là JPEG trọn vẹn đúng kích thước tin nhắn nói; nếu không, khung sau được
thử. Trong lúc một lần nhìn chờ, mắt thấy người đăng ký `voice_look` và không
đóng camera để thử lại cỡ lớn giữa chừng. Mọi quy tắc của cái nhìn vẫn như cũ:
bộ điều phối chờ ảnh tĩnh có đúng id tối đa 2,6 s, không có ảnh thì cái nhìn
đi với ghi chú "mắt đã nhắm" (không bao giờ "Let me look." rồi im lặng), không
có ảnh khi đang tắt tiếng, worker chỉ nhận ảnh trong 15 s từ lúc chụp, tối đa
184 KiB, và vẫn chờ đầu đứng yên. Bộ giữ ảnh bỏ một lần nhìn 2,5 s sau lần hỏi
(`head_settle::GIVE_UP_US`, như mắt), và xét thời hạn đó trước khi lấy một
khung và xét lại dưới khóa của nó ngay trước khi ghi ảnh tĩnh, không chỉ ở
mỗi vòng của luồng: một khung được xử lý sau thời hạn, hay một khung lấy trước
đó nhưng thu nhỏ xong sau đó, không ghi gì, nên không có ảnh tĩnh nào đến cho
một lần nhìn đã bị bỏ trong lúc bộ điều phối còn chờ. Khi camera bị từ chối (tắt tiếng, đóng riêng
tư, giọng nói dừng), lần nhìn đang chờ bị bỏ và ảnh tĩnh bị xóa ngay.

Thời gian sống của ảnh tĩnh do chính mã của giọng nói giới hạn, với ba lần
xóa đều có kiểm thử (phán quyết của PM, c7672489157): 15 s sau khi lưu
(`look_topic::tests::a_look_with_no_frame_is_given_up_and_a_still_is_removed_after_its_time`);
khi bộ giữ ảnh bị hủy, lúc giọng nói dừng
(`look_topic::tests::a_still_left_from_before_is_removed_and_none_outlives_the_keeper`);
và ảnh tĩnh còn sót từ trước (giọng nói bị kill: thư mục runtime được giữ qua
các lần dừng) bị xóa khi giọng nói khởi động, trước khi mở bus, nên dù mở được
bus hay không
(`look_topic::tests::a_still_left_from_before_is_removed_as_the_voice_starts_with_or_without_a_bus`,
qua `TopicLook::started`, phần khởi động mà `TopicLook::from_environment`
chạy với bus và các đường dẫn của đèn).
`ExecStopPost=` của unit sản phẩm cũng xóa nó sau mỗi lần dừng, kể cả khi bị
kill, nhưng giới hạn này không dựa vào dòng đó: một unit không có dòng ấy vẫn
có đủ ba lần xóa trên.

Unit sản phẩm: `pai-voice.service` không còn ẩn thư mục ảnh của mắt
(`InaccessiblePaths=-/run/pai-eyes-image`, #10303, được bỏ; lớp ẩn
`-/dev/ttyACM0` vẫn giữ). Mọi unit khác chạy như một phần của đèn vẫn ẩn nó,
trừ unit của mắt (ghi tệp) và của pai-seen (đọc tệp); kiểm thử
`only_the_eyes_see_camera_images_folder` của lamp-update nay cho giọng nói đứng
cạnh pai-seen. Về riêng tư: khi bỏ lớp ẩn, cả unit giọng nói (chạy bằng root,
kể cả các worker) có thể đọc mọi khung hình trong lúc camera mở; giọng nói chỉ
đăng ký `camera/image` khi một lần nhìn đang chờ, và chỉ luồng giữ ảnh đọc tệp.

Thời gian (quy tắc 7 của CLAUDE.md): ảnh là khung kế tiếp được chụp sau lần
đọc thấy đầu đã đứng yên (các khung cách nhau 40 ms), không giải mã hay mã hóa
với khung vừa giới hạn; khung đầu tiên được ước tính đến trong khoảng 200 ms
sau lần hỏi, trong lúc đèn đang nói "Let me look.". Con số 200 ms này, cũng như
khoảng 80 ms từ lúc đầu đứng yên đến khung được chụp ở second-voice.md, là
**ước tính tính từ mã, chưa đo trên đèn**; chúng vẫn là ước tính cho đến
khi lần kiểm tra trên đèn bên dưới đo được (từ lần hỏi đến lúc chụp ảnh, theo dòng nhật ký, và
âm thanh đầu tiên của câu trả lời). Ảnh gửi đi gấp khoảng hai lần số byte
so với ảnh tĩnh cũ của mắt; chi phí thêm cho việc tải lên của chat chưa được
đo. Trước khi gộp: một lần kiểm tra trực tiếp trên bản build thử của nhánh
(`scripts/10242/live.sh` trong lamp-vision-evals, trên lamp-6baf), chủ sản
phẩm hỏi 3 đến 5 câu "take a look" và chấm mỗi câu đúng hay sai bằng một phím.
Chi tiết ở [second-voice.md](../second-voice.md) ("A look's picture from
`camera/image`").

## Tính năng nhìn ("take a look") được bật trong sản phẩm (#9680, #10030)

Unit giọng nói của sản phẩm (`deploy/product/pai-voice.service`) bật chín
công tắc của tính năng nhìn: `PAI_LOOK_ASKED_ABOUT`, `PAI_LOOK_ASKED_FORCED`,
`PAI_LOOK_BEFORE_WORDS`, `PAI_LOOK_OUTLASTS_WORDLESS`,
`PAI_LOOK_CARRIES_STILL`, `PAI_LOOK_ANSWER_OUTLASTS`,
`PAI_LOOK_SAYS_CANT_TELL`, `PAI_LOOK_FIGURES_SEEN` và
`PAI_LOOK_WAITS_LONGER`.
Khi chín công tắc cùng bật, bộ thử nhìn trên lamp-6baf (100 cảnh, 9 Dec
22:56, trên bản cũ) trả lời đúng 64
trên 73 câu hỏi cần nhìn và chỉ 1 câu sai một cách tự tin; kết quả từng cảnh ở
[verification/look-train-lamp-6baf-20261209](../verification/look-train-lamp-6baf-20261209/README.md).
Trong mã, mỗi công tắc vẫn tắt trừ khi được đặt; muốn tắt lại trên một đèn thì
dùng một drop-in đặt `off`. Lý do và quy tắc của từng công tắc nằm ở dòng của
nó trong [danh mục tiếng Anh](../switches.md).

Sau đó unit bật thêm hai công tắc (#9680), bên cạnh chín công tắc trên:
`PAI_LOOK_ODD_WORDS` (câu hỏi về "this" hay "these" mà tai nghe méo vẫn gọi
cái nhìn) và `PAI_LOOK_SAYS_AT_ONCE` (câu bị công tắc ép phải nhìn nghe "Let
me look." ngay khi lượt hỏi được gửi, không phải sau lời gọi). Bằng chứng là
các lần chạy bộ thử nhìn trên lamp-6baf ngày 11 Dec: 04:37 với
`PAI_LOOK_ODD_WORDS`
([verification/look-odd-words-lamp-20261211](../verification/look-odd-words-lamp-20261211/README.md)),
06:11 với cả hai ([verification/look-says-at-once-lamp-20261211](../verification/look-says-at-once-lamp-20261211/README.md)); số liệu của từng công tắc ở mục
riêng của nó ở trên.

## Bật hẳn: đợt 5a (11/12/2026)

Quy tắc của chủ sản phẩm ngày 11/12: tính năng ra mắt ở trạng thái bật, không
còn công tắc. Sáu công tắc sau của pai-voice trước đây tắt trong sản phẩm, nay
luôn bật; biến môi trường của chúng không còn được đọc, nên dòng của chúng
trong [danh mục tiếng Anh](../switches.md) đã được xoá. Bộ kiểm tra phát hành đo
thay đổi này (Queue #9075). Chỗ nào mã của phần khác vẫn gọi tên (danh sách
truyền của `process`, worker thứ hai), tên được giữ cùng một hàm đọc luôn trả
về true, và không gì đọc biến đó nữa.

- **Câu nói đèn đang làm một việc với ánh sáng được kiểm tra** (trước là
  `PAI_ACTION_CLAIM_DOING`, #7285): cùng phần kiểm tra lời nói đã làm (luôn
  bật, công tắc cũng đã bỏ), câu trả lời mà câu đầu nói đang làm một việc với ánh sáng
  ("Warming that up.") mà không có lời gọi thì bị giữ, hỏi lại một lần rồi nói
  là chưa làm.
- **Câu nói đã tắt lời nhắc sức khoẻ được kiểm tra** (trước là
  `PAI_NUDGE_CLAIM_CHECKED`, #7878): câu nói lời nhắc đã dừng, hoãn hoặc tắt
  chỉ đứng được khi có `wellbeing_nudges` đã chạy trong lượt; nếu không, hỏi
  lại một lần rồi nói là chưa làm.
- **Tiếng chuông người dùng đã dừng thì dừng hẳn** (trước là
  `PAI_RING_STOP_ENDS_IT`, #5258): chuông nhắc việc bị dừng bằng lời "stop",
  chạm đầu hoặc nút, sau khi đã phát một phần, được giữ lại, không reo lại
  sau 5 s; chuông bị cắt vì người nói chen vẫn reo lại một lần.
- **Một lần "yes" cho việc giao** (trước là `PAI_TASKS_ONE_YES`, #5169): khi
  có phần tasks, giọng nói luôn truyền `--tasks-one-yes` cho worker:
  `start_agent_task` được gọi trước khi đọc lại việc.
- **Kỹ năng tạo ra phải khớp lời đã nghe** (trước là
  `PAI_MADE_UNRELATED_REFUSED`, #7621): khi đèn dùng tiếng Anh, kỹ năng
  tạo bằng giọng nói mà `keep_asked` sẽ giữ được xét bằng một lời gọi ngắn
  từ tên và toàn bộ skill.toml, sau khi các bước kiểm tra của chính đèn đã
  qua (#11340; không còn bước đối chiếu từ từ #10680); câu trả lời "không" rõ
  ràng sẽ từ chối nó và hỏi lại người dùng; hết giờ hay lỗi thì giữ nó và câu
  nói lại cho biết nó chạy khi nào và cử động gì (phán quyết (b) của Leo,
  17/12, #10680).
- **Sổ đếm trong ngày** (trước là `PAI_VOICE_DAY_TALLY`, #7347): giọng nói và
  worker thứ hai đếm, chỉ bằng con số, chi phí suy nghĩ, nghe và nói trong
  ngày, ở `/var/lib/pai/voice/day-tally/tally.json`. Bản build để chạy
  kiểm thử không bao giờ ghi tệp này.

## Hỏi về chính mình, thành từng trang của recall (#9774, `PAI_MEMORY_ABOUT_ME_TOLD`)

Tắt trừ khi đặt đúng `on`; bật trong sản phẩm (#9774); điều phối chỉ chuyển nó
cho worker của tuyến thứ hai. Khi bật, `recall` nhận thêm hai tham số (nằm
trên tham số, nên phần mô tả của recall giữ nguyên): `whole`
(`remember::ABOUT_ME_WHOLE_PARAMETER`: true khi họ hỏi đèn biết gì về họ, họ
là ai, hay tóm tắt về họ) và `page` (`remember::ABOUT_ME_PAGE_PARAMETER`: 1,
mặc định, cho các dòng mới nhất, 2 cho các dòng cũ hơn sau đó; `whole` là
true hay "true", `page` là một số, "2" hay 2.0, nên lời gọi gõ lỏng vẫn được đọc
đúng ý). Một lần recall với `whole` từ người đã được nhận ra đọc `about_me`
trong phạm vi riêng của họ, mỗi yêu cầu một đợt của mỗi loại (đợt 0 không kèm
`run`, nên pai-memory cũ vẫn trả nó), và được kể bản tóm tắt hằng đêm hiện tại của chính họ, các điều họ
đã giữ, sở thích và dòng hồ sơ (tối đa 24 với `PAI_MEMORY_ABOUT_ME_MORE`, bên
dưới), rồi tối đa 24 dòng fact và 12 dòng thread với
`PAI_MEMORY_ABOUT_ME_THREADS` của pai-memory, mới nhất trước; một dòng fact,
sở thích hay hồ sơ được kể không kèm lúc nói (nó lâu dài, dù dòng nói gì:
không từ nào của dòng được xét; điều đã giữ và dòng thread vẫn kèm), dưới lời
dẫn `remember::ABOUT_ME_NOTE` (bảo mô hình kể tên các điều cụ thể: công việc,
gia đình, thú nuôi, thú vui, kèm tên riêng, không bao giờ tóm tắt mơ hồ hay đọc
danh sách), dạng `{"about_them":…,"page":n}` (`remember::about_me_read`). Một
trang là số dòng vừa một câu trả lời công cụ (`tools::sendable`, 4.096 byte
như mọi câu trả lời công cụ; bản tóm tắt dài quá một trang thì bị cắt cho
vừa); mỗi trang bắt đầu đúng chỗ trang trước dừng, và mỗi đợt của pai-memory
bắt đầu một trang riêng: đợt 0 (bản tóm tắt, tối đa 24 dòng đã giữ, sở thích và
hồ sơ, 24 fact và 12 thread, khoảng 60 dòng) có thể chiếm hơn một trang (một
trang vừa khoảng 45 dòng khoảng 70 byte), nên các dòng đã giữ và hồ sơ cũ hơn
của đợt 1 bắt đầu ở trang 3 với người như vậy (`remember::about_me_read`: các
trang của đợt 0, rồi của đợt 1 khi bộ nhớ nói `more`, cứ thế, mỗi yêu cầu một
đợt, nên không câu trả lời bộ nhớ nào lớn dần theo trang, và không dòng nào mất
vì số byte của một trang hay bị kể ở hai trang); trang còn dòng phía sau (một
trang sau của đợt đó, hoặc `more` của pai-memory: một loại còn dòng sau đợt
đó) thì có
`more` kèm `remember::ABOUT_ME_MORE_NOTE`; trang quá trang cuối là
`{"found":[],"page":n}`. Mô hình tự quyết khi nào hỏi và có hỏi trang sau hay
không: không từ nào của câu nói được xét.

Trước thay đổi này, các dòng tìm của lượt được kể ghi chú về chính mình khi câu
nghe được khớp `ABOUT_ME_PHRASES` ("about me", "who am I", "sum me up", "what
do you know about me", "describe me", "bạn biết gì về tôi", "tôi là người thế
nào", sau khi bỏ khung có/không "có … không") hoặc không còn từ nội dung nào,
và với `PAI_MEMORY_ABOUT_ME_NARROW` chỉ khi không có từ nào khác
(`asks_about_me`, `asks_about_me_whole`, `without_yes_no_frame`), trong 4.096
byte (`ABOUT_ME_BYTES`), cùng với lần tìm: một luật theo từ (#10529, "định
tuyến asks_about_me*/ABOUT_ME_*"), nay bỏ, không có gì thay vào. Ở nhánh ON
của đêm mục tiêu 17-18/12 (art 02012d3020), nó không kể ghi chú cho "what have
you learned about me so far?" (viktor-a41.p2, request 151) và cho "Hey Lamp,
what do you know about me?" nghe thêm một từ (caspian-a41.p1, request 209),
dù kho có cả hai điều được hỏi (Garra là fact 1088, mới thứ 10; Chorizo là
preference 162 và profile 166, đều mới nhất). Ở saoirse-a41.p3 (request 110)
ghi chú kể 48 dòng và dòng nữ hộ sinh, profile 59 (thứ 29 trên 33) và fact 58
(thứ 176 trên 186), không nằm ở dòng nào: dòng profile đó ở đợt 1 nếu không quá 19 dòng đã giữ hay
sở thích mới hơn xếp trước nó (các đợt đếm chung dòng đã giữ, sở thích và hồ sơ,
mới nhất trước; chưa đối chiếu với kho đó), và với người như vậy đợt 1 bắt đầu ở
trang 3 (một trang chứa khoảng 45 dòng như thế, mỗi dòng khoảng 70 byte, và đợt
0 tới 60), nên sẽ cần ba lượt recall.

Không bao giờ của căn phòng hay của người khác; recall với `whole` mà không ai
được nhận ra là một lần recall thường (không hỏi `about_me`; với
`PAI_MEMORY_UNPLACED_SOLE_OWNER`, tắt trong sản phẩm, người hỏi không được
nhận ra trong phòng chỉ có một chủ đã đăng ký là chủ đó). Các điều đã giữ
trong đó được tính là đã cho xem, như các điều đã giữ của lượt, chỉ khi trang được
kể (trang quá thời gian của lệnh gọi thì không điều nào), và khi một lượt trao đổi
chỉ liên kết những gì lượt đó dùng (`remember::link_used_on`) thì mỗi điều được
liên kết theo chính các từ của nó (`remember::tests::a_whole_recall_page_not_told_shows_none_of_its_kept_things`,
`a_whole_recall_page_links_each_kept_thing_by_its_own_words`), để một lời sửa
hay một lời "quên cái đó" sau đó gọi được một dòng; dòng sở thích hay hồ sơ thì
không bao giờ, vì bộ nhớ chỉ thay một điều đã giữ. Độ trễ: không lượt nào gửi
thêm yêu cầu (các dòng tìm của lượt không còn hỏi `about_me`); một câu trả lời
về chính mình tốn một lần gọi recall của mô hình, và mỗi trang sau thêm một
lượt mô hình và một lần gọi recall; một trang hỏi `about_me` một lần cho mỗi đợt
tới đợt của nó (trang 3 của người có đợt 0 chiếm hai trang: đợt 0 và 1), mỗi
câu trả lời một đợt (tối đa 60 dòng), trong thời gian của lần gọi. Chưa đo trên
đèn. Tắt thì recall như trước, từng byte. Chưa phủ: một trang mà các đợt trước
nó không đọc kịp trong thời gian của lần gọi (mỗi đợt một yêu cầu); mô hình không hỏi (khi đó lần tìm của lượt trả lời, như mọi
câu hỏi khác). Ngày 8/12 (30 ngày, lượt 2), trong 21 tham chiếu của chủ đèn
không nằm trong lần tìm nào, 3 đến từ một câu "what do you know about me?" không
tìm gì vì không còn từ nội dung, và 3 từ một câu "sum me up" chỉ tìm "sum"
(memory-builder `score-v2/NOT-FOUND-1208.md:14-15`).

## Tới 24 dòng về chính mình (#9388, `PAI_MEMORY_ABOUT_ME_MORE`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`pai-memory.service`, hàng
ON của art 1208m), chỉ được kể khi `PAI_MEMORY_ABOUT_ME_TOLD` của giọng nói bật
(ở đó đang bật); pai-memory tự đọc từ môi trường của nó lúc khởi động (`about_me_more=on` trong journal), giọng nói
không chuyển gì. `about_me` trả tối đa 24 dòng (`summaries::ABOUT_ME_MORE_LINES`)
thay cho 6, cùng thứ tự mới nhất trước, nên 6 dòng đầu giống hệt khi tắt. Giọng
nói kể chúng theo từng trang vừa một câu trả lời công cụ
(`remember::about_me_read`), phần còn lại ở `page` kế tiếp của recall. Mới nhất trước thì những điều người ta kể về mình đầu tiên (nghề,
gia đình, sở thích) nằm cuối: trên ba bản dump kho corpus 1208k một người có 11
tới 21 dòng như vậy, các dòng kể đầu tiên nằm ở hạng 4/5, 8, 9/10, 15/16 và 17
(memory-builder `score-v2/ABOUTME-FIX.md:46-47`); 12 dòng không bao giờ tới được
15/16. Chỗ 3.594 byte của ghi chú (3.735 trước khi lời dẫn hỏi tên từng điều cụ
thể) từng chứa khoảng 17 dòng 160 ký tự kèm lúc nói (nay chỉ điều đã giữ và dòng
thread còn kèm lúc nói, nên vừa nhiều dòng hơn), và
khoảng 9 dòng bên cạnh một bản tóm tắt 1.748 byte (cỡ bản tóm tắt trên bản dump
1114, memory-builder `score-v2/FIX-9395.md:53`), nên trang đầu chỉ tới hết 24 dòng
khi các dòng của người đó ngắn; phần còn lại ở trang kế tiếp. Tắt thì 6 dòng, từng byte như trước.

## Cả các dòng fact và chuyện đang diễn ra (#9774, `PAI_MEMORY_ABOUT_ME_THREADS`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`pai-memory.service`), chỉ
được kể khi `PAI_MEMORY_ABOUT_ME_TOLD` của giọng nói bật (ở đó đang bật);
pai-memory tự đọc từ môi trường của nó lúc khởi động (`about_me_threads=on`
trong journal), giọng nói không chuyển gì. `about_me` trả thêm tối đa 24
(`summaries::ABOUT_ME_FACT_LINES`) quan sát hằng đêm loại `fact` còn hiệu lực
mà chính người đó đã nói và không có ngày hết hạn (strength `said`, không có
`expires`, và chính lời của fact cũng đọc ra là `said` theo
`strength::Strength::of`, như mọi đường đọc gắn nhãn một dòng, kiểm trước
giới hạn 24, nên một fact ban đêm xếp `said` mà đọc ra "might move to Hue" hay
"will start piano" cũng bị bỏ; không bao giờ là `plan`, `maybe` hay fact chỉ
đúng tới một ngày;
kind `fact`, giọng nói kể không kèm lúc nói), rồi tối đa 12
(`summaries::ABOUT_ME_THREAD_LINES`) quan sát loại `thread` còn hiệu lực của
họ, mỗi loại mới nhất trước, sau các dòng khác, nên các dòng thread đến cuối, ở trang sau khi một trang
đã đầy; không bao giờ là đích của một lời sửa (chỉ điều đã
giữ được tính là đã cho xem). Ban đêm xếp nhiều điều người ta kể về mình (nghề,
con vật nuôi, việc làm thêm) vào `thread`, không vào `profile`, nên trước đây
`about_me` không bao giờ kể được: trên 13 câu hỏi về chính mình của các hàng ON
đêm 1208m (bản dump id), 17 trong 41 dòng được hỏi chỉ tới được một dòng
`thread` và không dòng nào nằm sau 24; thêm tối đa 12 dòng thread ngay sau 24
dòng (chỉ thread, trước khi có fact) thì 33 trong 41 nằm trong câu trả lời, và
đủ mọi dòng của câu hỏi ở 7 trong 13 câu (2 khi tắt; memory-builder
`score-v2/aboutme14/sim2.py`, `why.py`); bên cạnh một bản tóm tắt 1.500 byte
(các lượt đó không có bản tóm tắt nào) thì 25 trong 41 và 5 trong 13, khi tính
lúc nói đúng như đèn viết (`sim3b.py`; sim2 tính phẳng 22 byte mỗi dòng nên ra
31). Với fact đứng trước (tính mọi fact, trường hợp xấu nhất cho thread vì bản
dump không có strength; lúc nói tính theo mô hình đã kiểm của
`aboutme-facts/sim.py`): 30 trong 41 và 6 trong 13 câu với 3.594 byte chỗ trống
(33 và 7 khi thread đứng ngay sau 24 dòng), và 22 trong 41 và 2 trong 13 bên
cạnh một bản tóm tắt 1.500 byte (2.094 byte chỗ trống; 25 và 5 khi thread đứng
ngay sau; memory-builder `score-v2/aboutme14/sim3b.py`, `sim3b.txt`): fact
chiếm chỗ của thread, nhiều hơn khi có bản tóm tắt hằng đêm. Bản tóm tắt hằng
đêm hiện chưa bật trong sản phẩm.

Các dòng fact đến từ ROW về chính mình te1211e trên Alex (art 6618e66b9f,
kit-corpus17f out-rowbatch-1332594352 priscilla và out-rowbatch-1522414352
rafael, hàng ON, 2 trong 2 câu): ghi chú kể 24 và 34 dòng, dùng 2.406 và 3.138
byte chỗ dành cho các dòng (trong đó 1.408 và 1.727 byte chữ của dòng, tức
`bytes_told` trong journal), nhưng không dòng nào trong 31 và 28 fact còn hiệu
lực của họ; các dòng được hỏi
về nghề, gia đình, ban nhạc (kế toán, con trai học kiến trúc; giáo viên hoá, vợ
là nữ hộ sinh, chơi bass) chỉ nằm trong fact hoặc trong thread ngoài 12 dòng mới
nhất, và cả hai câu trả lời bỏ qua điều được hỏi: của priscilla nói "a little
firm on Calder Street" mà không nói nghề, của rafael kể gia đình (Mateo, Sofi,
Lena) mà không nói môn hoá, nữ hộ sinh hay bass.
Chạy lại trên hai bản dump đó với số byte của từng dòng (không lưu chữ; lần chạy
lại cho đúng id và số byte đèn đã kể), ghi chú tới được các lần nói được hỏi 6
trên 6 khi có fact, so với 5 trên 6 khi không có (priscilla 2/3 → 3/3, rafael
3/3 → 3/3, tính theo lần nói: khi không có fact, 4 lần chỉ tới qua một dòng hồ
sơ từ cùng lần nói đó, và không dòng fact được hỏi nào được kể; khi có fact,
các dòng fact đó và thread mới nhất, tên con mèo) trong 46 và 47 dòng, dùng 3.587 và 3.503 trên 3.594 byte chỗ dành cho các
dòng; thread ngoài 12 dòng mới nhất vẫn không được kể (memory-builder `score-v2/aboutme-facts/sim.py`, `priscilla.txt`,
`rafael.txt`, hàng `A0/24`). Lần chạy lại tính mọi fact: bản dump không có
strength hay ngày hết hạn nên không loại được `plan` hay `maybe`. Bớt fact đi
không làm mất dòng cần kể nào còn lại: khi tính mọi fact và không giới hạn 24
(hàng `A0`) chúng vẫn vừa hết, và các dòng kể khi ít fact hơn là một dãy con
của các dòng đó, nên mỗi dòng không kết thúc muộn hơn. Các fact cần kể là lời chính
người đó nói về mình ("I'm an accountant", "I teach chemistry"), mà ban đêm
xếp là `said` (`voice::nightly_prompt`: A "plan" or "maybe" is not done or
booked.); chưa đo. Kiểm thử trong
`summaries::tests::about_me_threads_adds_the_persons_newest_thread_lines_after_the_others`,
`about_me_threads_adds_the_persons_newest_fact_lines_before_the_threads` và
`remember::tests::an_about_me_fact_line_is_told_without_when_it_was_said`. Tắt
thì như trước, từng byte.

## "next <thứ>" là thứ đó của tuần sau (#9674, `PAI_NEXT_WEEKDAY_NEXT_WEEK`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`pai-voice.service`); chỉ
chuyển cho tuyến thoại thứ hai, tuyến của sản phẩm
(`process::next_weekday_worker_environment`; tuyến Gemini Live giữ 8 đến 14 ngày
và mô tả `remember` trong giới hạn 1.024 byte của Live). Khi bật,
"next <thứ>" (tiếng Anh) là thứ đó của tuần kế tiếp, tuần tính từ thứ Hai đến
Chủ nhật, cách 1 đến 13 ngày (`remember::dates::next_weekday_ahead`), giống cách
đọc "thứ <x> tuần sau". Chỉ khác với khi tắt nếu thứ được nhắc là ngày nói hoặc
sớm hơn trong tuần: nói vào thứ Năm, "next Wednesday" là 6 ngày sau (tắt: 13),
"next Thursday" 7 ngày (tắt: 14), còn "next Friday" vẫn 8 ngày; nói vào Chủ
nhật, "next Monday" là ngày hôm sau. Một quy tắc cho mọi nơi đọc nó: ngày ghi vào
dòng đã kể (`PAI_TOLD_DATES`), vào điều được giữ và ngày
`on` của sự việc được giữ (`remember::on::names_the_day`, `PAI_MEMORY_EVENTS`); mô tả của `remember`
cũng nói quy tắc này (`remember::on::NEXT_WEEK_DESCRIBED`) để ngày mô hình đưa
khớp với phần kiểm tra. Với những dòng đó, `on` của sự việc, và các dòng hỏi
lại và dòng sự việc của nó, sớm lên một tuần. Nhắc việc và hẹn giờ không dùng
nó: lịch nhận ngày do mô hình đưa. Tắt thì 8 đến 14 ngày và mô tả như trước.

Số liệu (đêm 11-12/12, nhánh ON, art te1211c): "next Wednesday" của oswin-a42.p1
nói hôm thứ Năm 3/12 được kể là "(Wed 16 Dec)" và trả lời "Next Wednesday, the
16th, at two."; "next Friday" của eamon-a42.p1 nói hôm thứ Sáu 4/12 thành "(Fri
18 Dec)", trả lời "Wednesday the eighteenth"; bộ kiểm muốn ngày 9 và 11/12 (câu trả lời: memory-builder
`kit-corpus17f/out-rowbatch-2247001536/answers.tsv` và `out-rowbatch-0250551536/answers.tsv`). Bộ
kiểm cũng ủng hộ cách đọc này: chính tobias-w01 nói "next Wednesday afternoon at two, so
six days from now".

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Codex và Claude Code chạy trực tiếp (#9646, #9647)

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|

## Chờ phần còn lại sau "When I say X," (#10046, thuộc `unfinished_words`)

Không có công tắc riêng (người phụ trách sản phẩm đã đồng ý trên #9961): luật này chạy
luôn luôn, cùng luật từ chưa xong (`unfinished_words`, công tắc của nó đã bỏ ở #10512). Các từ nghe được đến lúc
đó mà MỞ ĐẦU câu bằng "when", "whenever" hoặc "if", rồi "I say", rồi tối đa 3 từ
(`unfinished_words::SAY_PHRASE_MOST`), phía trước chỉ có lời chào, tên đèn hoặc từ đệm
(ví dụ "Hey Lamp, when I say ocean,"), được coi là chưa nói xong, loại `say_trigger`.
Luật đọc cả câu đến lúc đó (mọi đoạn, vì mỗi lần ngừng từ 300 ms trở lên là một đoạn
mới), không chỉ đoạn cuối; một kết quả chưa phải bản cuối được thay bằng kết quả tiếp
theo. Câu nói việc cần làm trước ("Flash the light when I say
party.") là câu đủ, không chờ thêm, kể cả khi có khoảng ngừng trước "when". Nếu trong
các từ sau "say" có dấu phẩy, ";", ":", "!" hoặc "?" (kể cả nằm trong ngoặc kép) và sau
đó còn từ khác thì việc cần làm đã được nói ("When I say night, lights off."), nên câu
không bị giữ. Dấu "." không tính, vì dịch vụ chuyển giọng nói thành chữ hay đặt dấu chấm
ở cuối mỗi đoạn. Luật chỉ áp
dụng cho tiếng Anh. Đèn giữ điểm kết thúc lượt nói bằng đúng khoảng chờ hiện có
(`unfinished_words::WAIT_BLOCKS`, tối đa 1,3 s mỗi câu), không thêm bộ đếm giờ mới.
Từ cuối đã có loại riêng thì giữ loại đó ("when I say so" vẫn là `joining`).

Lý do: ngày 11/12, 15 trong 23 lần thử câu đặt cụm từ (f31–f42) bị cắt ở dấu phẩy
(`kit-10046-report/gap-1211-hermes-rest.md:24`), với khoảng ngừng 0,28–0,44 s trên
các clip "say" đã đo (s05, s13, f33, w03; `kit-10046-report/gap-1211-jade-art.md:39`),
nên model và bước tạo skill chỉ thấy nửa sau. Clip của kit là giọng TTS (ElevenLabs, kit-10046/clips/render.sh); khoảng ngừng
của người thật có thể khác, và việc 1,3 s đủ phủ khoảng ngừng chưa được đo trên đèn.
Cái giá: ai thật sự dừng sau "when I say hello", hoặc nói một câu ngắn không có các dấu
đó ("When I say night lights off.", hoặc "When I say ocean." rồi "Lights off." thành
một đoạn riêng), sẽ được trả lời chậm hơn tối đa 1,3 s. Journal:
`request N: unfinished words (say_trigger) held its end N ms, more speech came: yes/no`.
Bản đầy đủ: [second-voice.md](../second-voice.md).

### Nhận biết người đang nói bằng hình ảnh (#10529)

`pai-eyes` luôn loại mẫu có khoảng cách giữa hai mắt lệch từ 30% so với
trung vị của cửa sổ. Không ghép hai mẫu qua khoảng trống này. Nếu loại hơn
một mẫu hoặc còn dưới năm mẫu, kết quả là `unknown`. Trong chế độ ổn định,
nếu một mẫu đứng yên lệch trên 5% so với cả hai mẫu kề và hai mẫu kề khớp
nhau trong phạm vi 5%, hệ thống ghép hai mẫu kề. Khi đó cần ít nhất bốn
cặp ổn định để kết luận `yes`. Hai quy tắc này không còn công tắc riêng.

### Nhìn người đang được trả lời (#10529)

Khi có dữ liệu người nói và `voice/state`, mắt chọn một người duy nhất
được ghi nhận đang nói ít nhất ba lần trong mười giây trước câu trả lời.
Thân đèn giữ hướng nếu mất dấu người đó. Nếu thiếu dữ liệu hoặc có nhiều
người đủ điều kiện, đèn vẫn dùng cách chọn khuôn mặt gần như bình thường.
Hành vi này không còn công tắc riêng.

### Dọn 12 tùy chọn thử nghiệm (#9075)

Đèn không giữ lượt sau khi kết thúc hoặc chuyển tiếng gọi sang câu kế tiếp.
Giọng nói không thêm nhận xét về nét mặt, hoạt động, tên đã lưu hay gợi ý
hỏi tiếp. Tin tác vụ dùng thời hạn trả lời thông thường, không kể lại tin cũ
hay thêm tên máy và tài khoản. Khi thiết lập, đèn không hỏi về biểu cảm.

### Đèn vòng khi ngủ hoặc tắt micrô (#10592)

Khi có đèn vòng và bus, ứng dụng vẫn đọc và đổi trạng thái đèn lúc tắt
micrô. Màu mới chỉ hiện khi đèn thức, không che tín hiệu riêng tư. Ban đêm,
đèn vòng dùng trạng thái ngủ còn hiệu lực từ Expression khi đèn cá nhân đã
tắt. Chỉ khi bộ bảo vệ tắt micrô sau lỗi khởi động lại, mặt ngủ mới sáng màu
hổ phách bốn giây mỗi phút. Người dùng tự tắt micrô sẽ không thấy tín hiệu này.

## Giữ phần cuối câu nói nhỏ (#10529)

Khi đèn im lặng, sáu khối tiếng nói 10 ms trong 300 ms gần nhất có thể
mở lượt nói dù bị ngắt quãng. Ngưỡng là 0,35 như trong lượt đang nói.
Khi đèn phát tiếng, dừng hoặc bỏ phần đầu, lịch sử này bị xóa.

## Nhịp thở chung (#10529)

Khi chạy, `pai-mood` luôn gửi `mood/state` cho vòng sáng và phần đầu.
Dịch vụ chỉ đọc loại biểu cảm còn hiệu lực từ `humans/seems`. Khi dữ liệu
tâm trạng hết hạn, vòng sáng và phần đầu trở về nhịp thở bình thường.

## Mức năng lượng (#10529)

Khi người dùng đã chọn mức năng lượng, đèn giữ nguyên mức đó. Nếu chưa chọn, dịch vụ
đám mây có thể ước tính mức năng lượng từ lời mô tả nhân vật đã lưu.

### Đối chiếu tín hiệu gọi tên (#10612)

Bộ xử lý không còn dùng điểm gần giống tên để bác tín hiệu khác hay thay
từ mở đầu. Điểm 0,86 không bác tín hiệu khác và cũng không đạt ngưỡng
0,95 để xét độ gần. Mức tăng âm phải nằm trong khoảng từ 1,5 giây trước
đến 0,3 giây sau tiếng gọi hợp lệ. Các ví dụ cũ về ngoại lệ 0,999 chỉ
mô tả phiên bản trước.
