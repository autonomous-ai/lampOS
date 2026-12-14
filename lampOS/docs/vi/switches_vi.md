# Các công tắc

CI ARM64 từ chối công tắc `LAMP_*` kiểu bật/tắt mới trong mã sản phẩm,
kể cả khi bỏ một công tắc khác hoặc mặc định tắt (#10584). CI so sánh
bản hợp nhất với nút cha đầu tiên, đọc tên biến trong mã nguồn các crate
và giá trị mặc định trong deploy/product và deploy/units. Đường dẫn, cổng,
kích thước và lựa chọn bộ suy nghĩ là giá trị cấu hình. Với giá trị khác,
ghi miền giá trị vào bảng tiếng Anh và đánh dấu **setting**. Phép thử
bật/tắt trực tiếp vẫn bị chặn. Người duyệt kiểm tra tên ghép và cách dùng
gián tiếp mà công cụ không nhận ra. Chạy từ thư mục gốc của kho mã bằng

    python3 -B -I lampOS/tools/feature-flag-check/check.py BASE HEAD

## Giữ kín danh tính khi chưa chắc chắn (#5738)

Khi bật `LAMP_FACE_KNOWN_HOLD`, cả `lamp-eyes` và chương trình phát lại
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

## Mức độ quen thuộc của người đã yêu cầu đèn ghi nhớ (#1670)

`lamp-eyes` tự tính mức độ quen thuộc khi nhận diện bằng bộ dữ liệu,
ổ cắm và tệp danh tính của sản phẩm. Chế độ ghi hình, chẩn đoán, bộ dữ
liệu thử nghiệm và chế độ chỉ dùng camera không tính mức độ này. Đèn
chỉ tính cho người đã yêu cầu được ghi nhớ. Quyền gọi tên họ với người
khác vẫn cần sự đồng ý riêng. Tính năng nhận biết hoạt động tại bàn của
`lamp-seen` vẫn cần sự đồng ý của chủ đèn và không điều khiển việc này.

Đèn đếm trong bộ nhớ tối đa một lần mỗi 16 giờ, cập nhật điểm lúc 03:00
theo giờ địa phương và không lưu giờ đến của từng người. Điểm giảm một
nửa sau mỗi 14 ngày và bị xóa khi quên khuôn mặt. Chủ đề `humans/familiar`
chỉ cho biết mức độ quen thuộc, không kèm tên hoặc ảnh. `lamp-seen`
không còn tạo tệp môi trường cho `lamp-eyes`.

## Trợ lý cục bộ (#10529)

Chọn `LAMP_SECOND_CHAT=agent` và đặt `LAMP_SECOND_AGENT_URL` thành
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
`world/state` còn hiệu lực từ `lamp-world`, tuyến thoại thứ hai thêm vào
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
thời gian (4,39 ms ở bản gốc, 4,41 ms ở bản này), lamp-eyes dùng ít hơn 0,9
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
lamp-voice giải mã cả vùng khuôn mặt khi khung hình đến, trên cùng các khung
hình): ghi hình 25 khung hình mỗi giây ngày 9/12 (640 x 480, 19.455 khung
hình có mặt) từ 0,451 còn 0,107 ms mỗi khung hình (giảm 76%); khung hình
của bảy phiên ghi giảm 63% đến 77%. Trong 43.362 lần giải mã khi cắt mặt,
43.359 lần được cắt tại các điểm khởi động lại, 3 lần giải mã cả chiều
rộng, 0 lần phải giải mã cả vùng khuôn mặt. Trên lamp-6baf, bản xếp chồng
có cắt tại các điểm khởi động lại (`dde7cf56d6`, #10241 và #10543; ROW trên
#10543, c7691036441), cặp 1 (cặp 2 không tính: khối gốc không có ai ở gần):
mỗi lần giải mã từ 3,25 còn 1,30 ms, lamp-eyes từ 38,5% còn 32,4% của một
lõi. Chi
tiết: `docs/eyes.md`, mục "The frame" và "Only the rows the crops read".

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
- `LAMP_SECOND_OPEN_NAME`: câu có từ cuối dừng ngay trước một cái tên ("Hey
  Lamp, my name is") được trả lời không sớm hơn 2,5 s sau khi câu kết thúc,
  và cái tên nói tiếp theo được nối vào câu đó, nên hai phần được hỏi như một
  câu (#2135);
- `LAMP_NAME_FACE_OR_WORDS`: ở tuyến thứ hai, khi tên của đèn chỉ được nghe
  thấy trong âm thanh của phòng với điểm dưới 0,95, nó chỉ được tính khi có
  khuôn mặt quay về phía đèn hoặc lời trong câu gọi đèn; và một câu không có
  lời mà lần nghe tên bị ngưỡng nghe khẽ gạt đi thì không cần nhìn lại lần
  hai (#8136);
- giọng khi mất mạng: câu báo mất mạng, nhịp thở màu hổ phách, "back online";
- khi mất mạng lâu, mỗi lượt nói đều nghe câu báo, và `turn_lost` lấy từ bộ
  nhớ đệm giọng nói;
- lời nói chen vào câu của chính đèn trong phòng đông người được bỏ qua (vẫn
  tắt khi có `LAMP_SIMPLE_CALL`, như trước);
- âm thanh đầu tiên của tuyến thứ hai phát sau 100 ms âm thanh
  (`SECOND_PLAYOUT_START_MS`);
- tạm giữ các lượt khi dịch vụ mô hình từ chối đèn;
- sau một tiếng gọi tên trơn, âm thanh tiếp theo được nhận ngay (chỉ cần
  `LAMP_SECOND_NAME_CARRIES`).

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
xoá. Các công tắc lamp-eyes dưới đây đều tắt trong sản phẩm, và Light-ASD
(`LAMP_EYES_SPEAKING_ASD`) đã thay chúng trong phần chú ý đã phát hành, nên
mỗi công tắc được xoá cùng mã, kiểm thử và dòng của nó (#9157):

- `LAMP_EYES_ASD_LONG_SPAN`: lần đọc Light-ASD cuối của một dòng nói dài
  bác một `yes` (lý do `asd_long_span_veto`).
- `LAMP_EYES_SPEAKING_LIPS`: chỉ riêng môi quyết định một cửa sổ đã qua
  mesh khi không nghe thấy dòng nói nào (lý do `few_fit_looks`). Cách đọc
  môi vẫn giữ, do `LAMP_EYES_SPEAKING_HEARD` dùng khi đang nghe một dòng.
- `LAMP_EYES_SPEAKING_ONE_FACE`: khuôn mặt duy nhất ở gần được coi là đang
  nói chỉ dựa vào dòng nói mà giọng nghe thấy (lý do `one_face`,
  `from: heard`), quy tắc cho phòng yên tĩnh.

## Các công tắc đã bỏ ngày 14/12/2026

- `LAMP_EYES_ASD_MFCC` (đặt `own` trong sản phẩm từ lần bật của #9157):
  lamp-eyes luôn tự tạo MFCC cho Light-ASD từ `mic2/audio`, trên luồng của
  bộ dò lời nói riêng của mắt (eyes.md, "The sound made here"). Phía còn lại
  của công tắc, socket MFCC của giọng nói
  `/run/lampos-voice-eyes/mfcc.sock`, vốn không phần nào của sản phẩm phục
  vụ, được xoá khỏi mã cùng với nó (quy tắc topic, #10152). Light-ASD nay
  cần `LAMP_EYES_SPEECH_OWN` đang có hiệu lực; thiếu nó thì nói một lần khi
  khởi động, và cách đọc của `LAMP_EYES_SPEAKING_HEARD` được giữ, như khi
  thiếu bất kỳ phần nào khác.
- `lamp-eyes --frame-link`, cùng `--frame-link-boots` (#6543, #6693; đã tắt
  trong sản phẩm từ #10393): đường truyền khung hình riêng của camera cho
  `lamp-seen` tại `/run/lampos-eyes-frames/camera.frames`, với hai mã boot
  mà `lamp-seen frame-link` giữ trong `/run/lampos-seen/frame-link.env`,
  được xoá khỏi mã (quy tắc topic, #10152). `lamp-seen` đọc `camera/image`.
  Lệnh `frame-link` của nó và các cờ `serve --frames-socket`, `--own-boot`,
  `--controller-boot`, `--frame-link-file` cũng được bỏ theo (eyes.md, "The
  camera's frame link for lamp-seen (removed)").

## Chuẩn bị câu trả lời khi dùng Nova (#9658)

`LAMP_SECOND_PAUSE_CHAT` mặc định tắt. Khi bật `LAMP_SECOND_PREPARED=on`,
có thể chọn thời điểm đèn bắt đầu chuẩn bị câu trả lời từ các từ Nova nhận dạng tạm thời.

| Giá trị | Thời điểm bắt đầu |
|---|---|
| `end` | Chỉ khi đèn xác định lượt nói đã kết thúc, Nova vẫn đang chờ các từ cuối cùng và đã có kết quả tạm thời. Nếu Nova đã chốt lời nói thì đèn xử lý kết quả theo cách thông thường. |
| `on` | Khi bật thêm `LAMP_SECOND_EARLY_FINALIZE=on`, đèn có thể thử tối đa hai lần từ kết quả tạm thời trong các khoảng ngừng của một lượt nói. |
| Bỏ biến hoặc đặt giá trị khác | Đèn dùng cách chuẩn bị câu trả lời hiện hành. |

Đèn chỉ dùng câu trả lời đã chuẩn bị khi kết quả nhận dạng cuối cùng có cùng các từ,
cùng chữ hoa chữ thường (chỉ dấu câu và khoảng trắng được khác), với lời dùng để chuẩn bị, ngữ cảnh hội thoại và các ghi chú vẫn khớp, và lượt nói
được chấp nhận. Lúc đó đèn mới được phát âm thanh hoặc chạy công cụ. Công tắc này
chỉ áp dụng cho Nova. Đèn đọc giá trị khi mở luồng nhận dạng.

## Connect SDK và kit phát triển (#9438)

Connect SDK có sẵn trong ứng dụng (`control.set`) điều khiển kit. Lựa chọn
chung duy nhất là `/etc/systemd/system/lamp-control.service.d/developer.conf`,
nội dung chính xác `[Service]\nEnvironment=LAMP_CONTROL=on\n`, tệp thường
thuộc root quyền0644 trong thư mục root0755. Thiếu hoặc sai là tắt.
`lamp_msgs::kit::on()` kiểm tra chung; Bridge dùng `lamp-setup kit check` chỉ
đọc làm ExecCondition. Root có thể dùng `lamp-setup kit on|off` để đổi cùng
lựa chọn. Bỏ qua cờ cũ `/etc/lampOS/kit/on` và biến môi trường; không thêm UI
hay yêu cầu người dùng SSH.

Thao tác giữ khóa updater, dừng Bridge trước, đổi thiết lập, tải lại systemd,
khôi phục Eyes/Tasks đang chạy, khởi động lại Control rồi bật Bridge cuối cùng.
Tắt đóng Bridge và cửa local agent trước khi trả lời. Vẫn giữ phục hồi qua
developer.pending; reset xóa thiết lập và marker. Cài đặt giữ lựa chọn ứng
dụng và không tạo liên kết unit. Quyền camera, riêng tư và giới hạn chuyển
động vẫn có hiệu lực.

Xem [vòng đời kit](developer-kit-product_vi.md) và [danh mục tiếng Anh](../switches.md).

## Ghi chữ nghe được của câu ngắn (#9784, `LAMP_SHORT_LINE_TEXT`)

Tắt trừ khi đặt đúng `on`; **không bao giờ nằm trong unit sản phẩm, vì nó ghi chữ
nghe được vào journal.** Chỉ được bật bằng drop-in `/run` của kit trên đèn thử,
nơi chỉ có giọng tổng hợp và không có người (không bao giờ trên Kai hay đèn có
phiên của người thật), và kit gỡ nó khi trả đèn (Lead, 13/12, #9784). Trên route
thứ hai, một câu từ 1 đến 3 từ được trả lời (không bị giữ như chỉ gọi tên) ghi
`request N: a short line is answered: heard "<chữ>", …
(LAMP_SHORT_LINE_TEXT)`, chữ cắt còn tối đa 80 ký tự (`short_line_text`).
Ngoài ra không đổi gì.

Trong bảng công tắc nó được đếm là `setting` (công cụ chỉ dành cho kit), không
phải một hành vi đang tắt. Test
`short_line_text_absent::no_unit_under_deploy_sets_the_short_line_text_switch`
fail nếu bất kỳ unit nào dưới `lampOS/deploy/` đặt nó (PM, 14/12).

## Tên sau lời chào cũng là gọi tên (#9995, `LAMP_NAME_ALONE_GREETED`)

Tắt trừ khi đặt đúng `on`; không nằm trong unit sản phẩm; chỉ có tác dụng cùng
`LAMP_SECOND_NAME_CARRIES=on` trên route thứ hai, được truyền cho worker của nó.
Khi bật, một câu chỉ có tên đèn sau các lời chào mà phần chú ý bỏ qua, trong đó
có hey, hi hoặc hello (`attention::HEY_GREETINGS`: "Hi Lamp.", "Hello, Lamp.",
"Oh hi Lamp"), tên nói hai lần hoặc nghe thành "Lamb" sau lời chào ("Hi
Lamb."), không bao giờ là "Lamb." trơn hay "Okay, lamb." (món ăn, câu trả lời
cho "chicken or lamb?"), tối đa 4 từ (`greeted_name_alone`), được coi
là chỉ gọi tên, như một lời gọi: nó chờ câu nói tiếp theo
(`LAMP_SECOND_NAME_CARRIES`), và cùng `LAMP_NAME_ALONE_LOOKS` thì bị giữ lại,
đèn chỉ nhìn sang, câu bắt đầu trong 5 s sau đó được coi là nói kèm tên. Câu có
thêm bất kỳ từ nào khác ("Hi Lamp, what time is it?") vẫn được hỏi như trước.
Tắt thì như hiện nay.

Lý do: `name_alone` chỉ bỏ qua "hey" và "ok", nên trong cửa sổ 20 s, nơi câu
không kết thúc bằng thời gian chờ của lời gọi và bộ điều phối không gửi
`Called`, "Hi Lamp." được trả lời ngay và câu trả lời có thể rơi đúng lúc người
hỏi tiếp sau một quãng ngừng; đây là hành vi của code (bài test cho thấy), không
phải một câu đã nghe được trên đèn. Trên Finn (cặp 1–7 của B-9941), 5 trong 11
lần trả lời cho tên rơi vào câu hỏi là đi qua cửa sổ 20 s, không phải lời gọi
(thư mục cặp của Seventh out-b028-1209-190540-live đến out-b028-1210-033453-live,
bộ phân loại overlap_causes.py O1). Số từ nghe được của 5 lần đó là 3, 2, 2, 1, 1
(oc_dbg.py trên các khối B1); nội dung từ không được giữ lại. Hai lần một từ là tên
bị nghe nhầm mà công tắc này không bắt được; chưa biết các lần 2–3 từ có phải tên
sau lời chào hay không. Mặc định
cho sản phẩm do lần ROW lại của #9941 trên Finn quyết định (#9995).

## Gọi tên rồi chỉ nhìn (#9784, luôn bật từ 11/12, #10173)

Luôn bật, không còn công tắc (trước là `LAMP_NAME_ALONE_LOOKS`); chỉ có tác dụng
cùng `LAMP_SECOND_NAME_CARRIES=on` và `LAMP_SIMPLE_CALL=on` trên route thứ hai,
luôn đi cùng lời gọi tên nhận câu hỏi sau nó. Ban ngày cũng như ban đêm
(`LAMP_REST_THROUGH_SOUNDS`), một câu chỉ có tên đèn ("Hey Lamp") không được
trả lời bằng lời ("Yes?"): đèn chỉ nhìn sang (lamp-body quay theo tên). Câu bắt
đầu trong 5 s sau tên (`NIGHT_NAME_CARRIES_FOR`) được coi là nói kèm tên và
được trả lời. Câu bắt đầu trong khoảng đó mà không có gì cho thấy cùng một người nói (giọng không thấy mặt) thì được xét như câu riêng; nếu bị giữ, tên được trả lời thay cho nó như khi tắt công tắc, khi quy tắc cho câu của chính tên đi qua (chỉ giấc ngủ ban đêm vẫn giữ tên lại, `name_alone_held`; ROW FAIL của Seventh trên Finn, #9784, 10/12: 6 trên 40 lời gọi cảnh B được trả lời, so với 20 khi tắt, ~/lamp-rows/seventh-9784/out-b028-1210-144325-live; kiểm thử `name_carries::looking_at_its_name_a_heard_call_is_still_answered_in_a_held_lines_place`). Gọi tên lần nữa trong lúc đang giữ (tên trơn, hoặc lời gọi lamp-name nghe thấy) cũng chỉ được nhìn, không trả lời, giữ thêm 5 s mới và vẫn giữ lời gọi đầu. Với LAMP_SIMPLE_CALL, câu trong lúc giữ chỉ được trả lời khi tên trước đó là lời gọi lamp-name nghe thấy: câu được cho qua như câu của lời gọi đó, dù tên bị giữ chưa từng được cho qua (journal `said by a called name held with the look: the call's line, let out (LAMP_NAME_ALONE_LOOKS)`); sau một tên trơn chỉ bộ chuyển giọng nói thành chữ nghe được, câu vẫn bị giữ vì không có lời gọi. Tên bị giữ được giữ thêm 3 s sau lúc hết chờ (`LATE_START_GRACE`) cho câu có Start đến muộn: câu đó chỉ đi kèm tên khi âm thanh đầu tiên của nó bắt đầu trong lúc chờ (Alex, 10/12, #9941 + #10037 trên 19145: hết chờ mà không câu nào được ghép 22 lần, trong khi 22/24 câu hỏi sau tên bị giữ bắt đầu trong lúc chờ). Ban ngày, một tên là lời gọi bị giữ (chỉ nhìn) vẫn giữ quyền mang theo của lời gọi (`worker::CALL_CARRIES_FOR`, 15 s từ lúc hết chờ tới âm thanh đầu tiên của câu, như quyền mang theo của quy tắc sau một lời gọi, đặt ngay khi tên bị giữ; lệnh dừng bằng tay, đầu hay bằng lời đều xoá nó; không áp dụng ban đêm): với LAMP_SIMPLE_CALL, câu trong khoảng đó, bắt đầu trong lúc chờ hay sau đó, dù không ghép được với tên vẫn được cho qua như câu của lời gọi (Nova, 11/12, cảnh B: khi chỉ đặt lúc hết chờ, câu hỏi bắt đầu ở giây 2,6 của lúc chờ 4,6 s bị giữ, 4/20 được trả lời so với 11/20 khi tắt; ~/lamp-rows/seventh-9784/out-74ff-1211-130520-live, lượt VOID với 2 cặp đủ; kiểm thử `name_carries::looking_at_its_name_a_line_begun_in_a_held_calls_wait_not_joined_is_the_calls`). Trên đèn việc ghép hai câu hiếm khi xác nhận được (name_carried 0–4 mỗi nhánh trong bốn lần A/B ngày 10/12, trong đó out-b028-1210-194545-live là lượt VOID với 1 cặp), và trước bản này câu hỏi sau lời gọi bị giữ vẫn bị giữ (Alex, 10/12, cảnh B: 5/40 khi bật so với 26/40 khi tắt; ~/lamp-rows/seventh-9784/out-9adf-1210-172337-live/ab-report.txt). Mỗi
tên bị giữ ghi một dòng journal `its answer is held back: only the lamp's
name: the lamp looks and says nothing, ...`. Lý do: trên Finn (cặp 5–9), câu trả lời cho tên ở giây 2,5
rơi đúng lúc người hỏi tiếp sau một quãng ngừng là 10 trong 102 khoảnh khắc tệ
đã biết của nhánh B-9820, trong 2,792 giờ cảnh (3,58 mỗi giờ; #9784
c7537861290, ~/lamp-rows/seventh-9784/out-b028-1209-{003733,015308,030639,042053,070145}-live).

Bật cùng lời gọi tên nhận câu hỏi sau nó (#10108), vì nhìn mà không ghép thì câu
hỏi bắt đầu trong lúc chờ bị giữ (Alex, 10/12: cảnh B trả lời 5 trên 40, so với
26 khi tắt). Dòng journal vẫn giữ nhãn cũ để bộ kit đếm.

## Recall tìm cả từ khác (#9773, `LAMP_MEMORY_RECALL_ALSO`)

Tắt trừ khi đặt đúng `on`; chỉ đặt cho `lamp-voice`; bật trong sản phẩm
(`lamp-voice.service`, #9773, sau ROW PASS trên art 1208m so với nhánh trừ, NOT-AT-HEAD: lần xếp lại của tìm gộp có tính từ `also` đến sau art đó và chưa được đo). Khi bật, công cụ `recall` nhận thêm `also`: 2-3 từ hoặc cách nói khác cho cùng
một điều (hỏi "breakfast" mà đã nói "porridge"), do mô hình điền trong cùng lời
gọi. lamp-memory tìm từng từ với cùng người, phạm vi, ngày và loại, rồi gộp
thành một danh sách trong cùng giới hạn số mục và số byte. lamp-memory không
cần công tắc, nhưng bản cũ hơn sẽ từ chối `also`. Tắt thì công cụ và mọi yêu
cầu y hệt như trước. Chi tiết: [danh mục tiếng Anh](../switches.md),
[memory.md](../memory.md).

## Lời gọi theo âm và theo chữ (#9697, `LAMP_NAME_WORDS`)

Tắt trừ khi đặt đúng `on`; không có trong unit nào; chỉ có tác dụng cùng
`LAMP_SIMPLE_CALL=on`. Khi bật, một lần lamp-name nghe thấy tên chỉ là lời gọi
khi nó nằm trong một câu mà giọng nói đã cắt (không có câu thì không bao giờ
mở lời gọi, ở bất kỳ điểm số nào) và thỏa một trong các điều sau:

Với `LAMP_SIMPLE_CALL` và `LAMP_OTHER_LANGUAGE=sorry`, một dòng mà quy tắc duy
nhất giữ lại thì không bao giờ được hỏi lại: việc giữ vì không rõ của nó được bỏ
(`Attention::forget_unclear`), nên một dòng không ai gọi đèn sẽ không nhận được
câu trả lời nào, kể cả "Sorry?"; dòng được cho qua vẫn giữ như trước. Đây là một
lớp bảo vệ: hôm nay điều này không thể xảy ra, vì `unless_simple` (`not_speech.rs`)
đã bỏ `--ask-unclear` khi có `LAMP_SIMPLE_CALL`; lớp bảo vệ giữ nguyên như vậy nếu
điều đó thay đổi (#9697).
Nhật ký ghi `request N: held by the one rule, so not asked again though heard as unclear (…)`.

- chắc chắn theo âm: điểm từ 0.999 trở lên;
- chữ của chính câu đó mở đầu bằng hey/hi/hello và Lamp/Lam/Lamb (cho phép một
  từ đệm phía trước), điểm từ 0.1 trở lên;
- câu mở đầu bằng một từ chỉ có nguyên âm rồi đến tên, điểm từ 0.5 trở lên;
- đọc lại riêng đoạn âm quanh lúc điểm tăng (1.4 s trước đến 0.45 s sau bước
  đầu tiên đạt 0.3, chỉ cắt từ âm của lượt đang nghe, vốn đã được gửi tới
  cùng dịch vụ chuyển giọng nói thành chữ) mở đầu như hai cách trên, điểm từ
  0.3 đến dưới 0.999.

Điều đầu tiên đúng sẽ quyết định, theo thứ tự: chữ của chính câu mở đầu bằng
"OK Lamp" (không bao giờ là lời gọi, ở mọi điểm số); chắc chắn theo âm; chữ của
chính câu; rồi mới đến lần đọc lại, nơi "OK Lamp" cũng không là lời gọi. Vì
vậy "OK Lamp" của lần đọc lại không bác bỏ một lần nghe chắc chắn hay một câu
mà chữ của chính nó mở đầu bằng lời gọi. Một
lần nghe ở ngưỡng của lamp-name (0.9 đến dưới 0.999) mà không thỏa điều nào
thì không còn là lời gọi. Chỉ câu do lần đọc lại quyết định mới chờ nó, tối đa
3.0 s; trễ hoặc lỗi thì không tính và được đếm trong nhật ký. Mỗi lần đọc lại
thuộc về lượt của nó: lượt kết thúc, lệnh dừng, tắt tiếng, thay đổi quyền
riêng tư hay giọng nói tắt đều kết thúc nó, sau đó không gửi thêm âm nào và
kết quả đến muộn không được tính. Nhật ký chỉ ghi lớp và số đếm, không
ghi chữ nào. lamp-name phải chạy với `--steps 0.1`.

Mỗi lần đọc lại được ghi vào nhật ký cùng cách nó kết thúc và sau bao nhiêu ms
kể từ lúc được yêu cầu (`name words second read: back class=… words=… at …
ms`, chỉ lớp và số đếm). Một lần đọc quá thời gian chờ 3 giây được quyết là
trễ, không gửi thêm âm nào, và vẫn được nghe thêm tối đa 7 giây
(`name_rule::LATE_READ_MEASURED_FOR`) chỉ để ghi nó trễ bao lâu và thuộc lớp
nào (`late past 3000 ms, then … at … ms, measured only`); điều đó không đổi
quyết định nào (#9697: 2 trong 80 lần đọc bị trễ trên lamp-dbda, trong lượt DAY yw và các
lượt w và w2 của thứ Năm, một là lời gọi bị lỡ, lượt phát 391 của yw, và không
dòng nào ghi trễ bao lâu; nguồn: số đếm của counts helper trên các dòng đã
lưu, [#9697 c7609684639](https://github.com/autonomous-ai/lampOS/issues/9697#issuecomment-7609684639)).
Một lần đọc kết thúc trước khi trả lời (lượt của nó đã xong, bị dừng, tắt
tiếng hay chuyển riêng tư, hoặc giọng nói tắt) vẫn ghi một dòng: `ended
unanswered at N ms`, hoặc `late past 3000 ms, then ended unanswered at N ms,
measured only` nếu nó đã trễ; như vậy mọi lần đọc đã gửi đều ghi đúng một dòng.

Một dòng được nói tiếp theo tên của đèn ngay trước nó
(`LAMP_SECOND_NAME_CARRIES`, khi cho thấy cùng một người nói cả hai) được quyết
trên cửa sổ của tên (từ âm đầu tiên của dòng tên) và với chính chữ của dòng tên
như speech to text đã ghi, đặt trước chữ của nó: "Hey Lamp." rồi một dòng không
có chữ là lời gọi theo đường `line`, chứ không bị quyết trên dòng trống
(lamp-dbda, 11/12, lượt DAY yw, lượt phát 398, #9697). Chữ được chèn vào cho
một dòng tên không có chữ (từ gọi của bộ điều phối) không bao giờ được dùng; một
tên mà chữ của chính nó không phải lời gọi ("Life.") thì không đổi gì.

`LAMP_NAME_WORDS_BARS` đặt sáu ngưỡng `sure,line,vowel,segment,greeting,short`,
mỗi ngưỡng là điểm từ 0.05 đến 1 hoặc `off`; mặc định
`0.999,0.1,0.5,0.3,off,off`. Hai đường `greeting` và `short` tắt theo mặc
định: trên bản ghi của chính lamp-dbda ngày 8/12, cả 4 lời gọi mở nhầm trong
cuộc họp đều đến từ hai đường này.

Cuối cùng, không có ngưỡng riêng: một lần nghe từ 0.99 trở lên
(`name_rule::HIGH_WORDS_BAR`) là lời gọi khi chính chữ của dòng có từ 3 từ trở
lên (`HIGH_WORDS_LEAST`, tính cả từ đệm) và không mở đầu bằng lời chào và một
tên khác, không bằng "OK Lamp", cũng không phải dòng không có chữ (đường
`line_high`). Đường này được thử sau lần đọc thứ hai, nên "OK Lamp" của lần đọc
đó vẫn bác bỏ, và dòng chờ lần đọc đó như một dòng do lần đọc quyết định. Lý do
(#9697, 11/12): trong lượt DAY trên lamp-dbda, luật chữ bỏ lỡ 2 lời gọi mà
ngưỡng 0.9 của sản phẩm nghe được, đều là dòng `other` 13 và 6 từ, điểm 0.998
và 0.996. Ở 0.93, cùng ô này lấy thêm một lời gọi (0.939) nhưng mở 2 lượt nền
và lượt không phải lời gọi ngoài vòng lặp video của đèn bên cạnh và 5 lượt trên
vòng lặp đó, tất cả từ 0.930 đến 0.989; ở 0.99 nó không mở dòng nào trong số đã
đọc (nền của thứ Năm và của DAY, 100 và 400 lượt phát không phải lời gọi, 1,63
giờ trò chuyện). Khớp trên chính các dòng ấy; các chặng tiếp theo là lần đọc
mới đầu tiên.

Khi `LAMP_NAME_WORDS=on`, một dòng mà luật còn đang chờ lần đọc thứ hai
(tối đa 3 giây từ lúc gửi) khi một dòng mới hơn tiếp quản (lúc dòng mới bắt
đầu, hoặc khi nó nắm quyền) vẫn giữ lần đọc đó; nếu lượt của nó bị bỏ lúc ấy,
luật của nó tự chạy nốt trong cùng 3 giây (`Ruler::turn_dropped`, #9697).
Trong phòng đông, dòng sau bắt đầu khoảng một giây sau khi bắt đầu chờ, và dòng
không bao giờ được xét (lamp-dbda, 11/12, yêu cầu 103 và 158 của lần phát lại
phòng đông, lời gọi 0.942 và 0.993). Lời gọi không được chuyển sang dòng kế tiếp. Dừng, tắt tiếng hay đổi quyền riêng tư vẫn
kết thúc nó, và khi đó không giữ lời gọi nào. Nhật ký ghi
`name words: given up for a newer line while its rule waited: …`, chỉ mã và
điểm.

`LAMP_NAME_WORDS_LATE` (`on` hoặc `shadow` đúng nguyên văn; mặc định tắt; chỉ đọc khi
`LAMP_NAME_WORDS=on`) xét cả **lần nghe muộn**: lần nghe mà đoạn đánh thức bắt
đầu sau 2,5 giây đầu của dòng và không muộn hơn mẫu âm cuối giọng nói gửi cho
dòng đó. Nó được xét như một dòng riêng bắt đầu ở đoạn đó: điểm là điểm cao
nhất trong cửa sổ của chính nó (từ 0,3 giây trước đến 2,5 giây sau đầu đoạn),
chữ là lần đọc thứ hai của chính đoạn đó, không bao giờ là chữ mở đầu của dòng.
Chỉ xét khi phần đầu dòng không thành lời gọi, hoặc không có bước nào ở đó; lời
gọi muộn đầu tiên mở dòng như lời gọi ở đầu dòng. Dòng chờ lần đọc thứ hai còn
đang đi của một đoạn muộn (tối đa 3 giây từ lúc gửi) chỉ khi chưa có lần nghe
muộn nào đã là lời gọi với những gì có trong tay (chắc chắn theo điểm, hoặc lần
đọc đã về là lời gọi): khi có, lần đó là của dòng ngay, và lần đọc không được
chờ không bị tính là muộn. Trong phòng đông, dòng sau bắt đầu khoảng một giây sau
khi chữ của dòng này về và bỏ dòng còn đang chờ (#9697: yêu cầu 252 của qt1).
Mỗi dòng như vậy được ghi là `name words: a late call in hand: path=<path>
reads_not_waited=<n>`, chỉ lớp và số. Nhật ký ghi `path=late` với
`into_ms` và `by`, chỉ lớp và số, không có chữ. Với `shadow`, lần nghe muộn
được xét giống vậy bằng những gì có trong tay lúc dòng được xét, và chỉ được ghi
là `path=late shadow`, không bao giờ hành động. Dòng không chờ thêm gì, kết quả
của dòng giữ nguyên, trạng thái của luật không đổi. Lần đọc chưa về được ghi là
`segment=late`, nghĩa là chưa đo được. Các bộ chấm điểm trực tiếp không đếm dòng
này. Không có công tắc này, lần nghe
như vậy không được luật nào xét: lượt phát 128 trên lamp-dbda ngày 9/12, lời
gọi 0.914 ở giây thứ 3,5 của một dòng bắt đầu trước nó 1,6 giây, bị giữ mà
không có dòng nào của luật.

Có thể thêm ngưỡng thứ bảy, `near` (mặc định tắt; sáu ngưỡng vẫn có nghĩa
như cũ): trong một câu giọng nói đã cắt, lần nghe tên đạt ngưỡng này là lời
gọi khi lần đọc thứ hai của đoạn chứa tên mở đầu gần giống lời gọi: ghép chữ
cái của hai từ đầu sau các từ đệm, tối đa 12 chữ, cách `heylamp`, `hilamp`
hoặc `hellolamp` không quá 2 lần sửa chữ. Không áp dụng khi lần đọc đó đã là
lời gọi viết đúng hoặc "OK Lamp"; "OK Lamp" ở câu hay ở đoạn vẫn từ chối.
Không bao giờ xét trên chữ của chính câu, và cần ngưỡng `segment` bật. Nhật
ký ghi `path=segment_near`, không ghi chữ nào. Số liệu (bản phát lại ngoại
tuyến của người xây đầu tiên, lamp-dbda ngày 8/12, ở 0.9): thêm 4 lời gọi
trên 400, không mở thêm câu nào không phải lời gọi, không gì trong 0.99 giờ
cuộc họp.

Kèm theo một phép đo thử, không mở lời gọi nào: với mỗi lần nghe tên từ 0.5
trở lên mà không nằm trong câu nào giọng nói đã cắt, nhật ký có một dòng chỉ
gồm số, cho biết âm đó "sáng" đến đâu (`bright_db`, `level_db`, `active`,
`window_ms`, `path=no_line`). Chỉ giữ số, không giữ âm: mỗi khối 10 ms cho ba
số (năng lượng, công suất 150 Hz đến 1 kHz, công suất 2 kHz đến 7 kHz) tính
trên 32 ms mới nhất, giữ 3.2 s trong bộ nhớ, không gửi đi, không ghi lại, và
xóa khi quyền riêng tư thay đổi hoặc âm của micrô bị ngắt quãng.

`LAMP_NAME_QUIET` (`on` đúng chữ; mặc định tắt; chỉ có tác dụng khi
`LAMP_NAME_WORDS=on`, nếu đặt riêng thì không làm gì và giọng nói báo một lần
lúc khởi động): đường cho lời gọi nhỏ. Một lần nghe tên không nằm trong câu
nào là lời gọi khi điểm cao nhất từ 0.999 trở lên, hoặc từ 0.9 trở lên và
phép đo trên đo được với `bright_db` từ -5.0 trở lên. Ngoài ra không gì mở
lời gọi: dưới 0.9, tối hơn -5.0 dB, hoặc không đo được thì vẫn đóng; lần nghe
nằm trong một câu vẫn theo quy tắc chữ như cũ. Không giữ và không gửi thêm âm
nào: chỉ dùng ba số mỗi khung 10 ms mà phép đo đã giữ. Lời gọi được báo trên
bus (`name/quiet`), và tuyến thứ hai xử lý như lần nghe 0.9 không có câu của
lamp-name khi chưa có quy tắc chữ: câu có chữ đầu tiên bắt đầu trong 15 s là
câu hỏi của lời gọi đó. Tắt micrô hoặc thay đổi quyền riêng tư thì không mở
gì. Dòng nhật ký của mỗi lần nghe ghi tầng đã mở hoặc lý do đóng, chỉ gồm số
(`quiet=call_sure`, `call_bright`, `closed_under_the_bar`, `closed_dull`,
`closed_not_measurable`, `closed_own_voice`, `closed_late`,
`closed_short_window`). Đường này chỉ dùng để đo. Lần nghe bắt đầu trong chính giọng của đèn hoặc trong 1.5 s
sau đó không bao giờ là lời gọi, dù điểm cao đến đâu (#9343). Tầng "sáng" chỉ
xét trên cửa sổ trọn vẹn, liên tục của chính lần nghe đó: bước đến quá trễ
hoặc cửa sổ không đủ thì đóng. Âm của micrô bị ngắt thì bỏ luôn lần nghe đang
giữ cùng số đo của nó và mọi bước đến sau cho âm trước lúc ngắt. Khi đèn ngủ
hoặc tắt tiếng, giọng nói không nhận âm và không cắt câu nào nên không gì
được mở. Đường này không có thời gian chờ riêng giữa các lời gọi. Số liệu (bản phát lại ngoại tuyến của người xây
đầu tiên trên bản ghi lamp-dbda ngày 8/12, chưa phải chạy thật): 344 trên
400 lời gọi so với 326; 24 câu không phải lời gọi bị mở so với 22.

`LAMP_NAME_QUIET_BARS` đặt ba ngưỡng của đường này, `sure,bright,bright_db`,
chỉ được đọc khi `LAMP_NAME_QUIET=on`: mỗi ngưỡng là một số hoặc `off` (hai
điểm từ 0.5 đến 1, độ sáng từ -20 đến 20 dB). Không đặt hoặc để trống là
`0.999,0.9,-5.0`, đúng như đường này đã xây; giá trị không hợp lệ bị từ chối
một lần trong nhật ký lúc khởi động và dùng ngưỡng mặc định; giá trị có ngưỡng
`sure` thấp hơn điểm `bright` (ví dụ `0.8,0.9,-5`) cũng bị từ chối toàn bộ,
vì nó sẽ mở mọi lần nghe từ ngưỡng `sure` mà không cần đo. `off` tắt tầng
đó. Dòng lúc khởi động ghi các ngưỡng đang dùng. Mọi thứ khác giữ nguyên.
Mục đích: để lần chạy trên đèn thử tầng "sáng" từ 0.8 (bản phát lại ngoại
tuyến trên một đèn, chưa phải kết quả trên đèn: thêm 3 lời gọi trên 400,
không mở thêm câu nào không phải lời gọi, không gì trong 0.99 giờ cuộc họp).

`LAMP_NAME_WORDS` và `LAMP_NAME_QUIET` tắt cho đến khi có số liệu trên chính
chiếc đèn của người xây đầu tiên (#9697); sau đó được bật theo quy trình thông
thường: một pull request trên một chuyến tàu, cổng kiểm tra, rồi promote.

Chi tiết: [danh mục tiếng Anh](../switches.md), [second-voice.md](../second-voice.md).

## Câu tiếp lời theo quy tắc gọi đơn giản (#10460)

Đã bỏ ba công tắc thử nghiệm cho phép mô hình từ chối câu tiếp lời. Khi bật
`LAMP_SIMPLE_CALL`, mô hình không được dùng `not_for_me` để từ chối câu
đã được chấp nhận, kể cả khi người dùng chen lời hoặc nói tiếp câu bị ngắt.
Việc kiểm tra giọng người gọi trong cửa sổ 20 giây vẫn hoạt động.

## Nhắc việc đúng giờ được nói bằng câu cố định (#9784, `LAMP_REMINDER_SAID_FIXED`)

Chỉ `on`; tắt nếu không đặt; không nằm trong unit sản phẩm; chỉ đến worker của
tuyến thứ hai, và chỉ có tác dụng khi tuyến đó nói nhắc việc
(`LAMP_VOICE_ROUTE=second`, `LAMP_SCHEDULE_SPEAK`). Một nhắc việc hoặc hẹn giờ đến hạn đúng
giờ (biết độ trễ và trễ dưới 3 phút), một mình (không ghép cái nào) và không
phải nói lại sau khi bị cắt (`provider_worker::reminder_plain`) được nói như
câu của chính đèn, không hỏi chat (`second_provider::say_reminder_fixed`):
đúng lời của chuông ngoại tuyến (`language::ring_words`: "You have a reminder.",
với hẹn giờ là "Your timer is done.", theo ngôn ngữ của chủ, rồi nội dung của nó), phát dần từ giọng như một câu cố
định, giữ trong luồng hội thoại là lời của đèn, và kết thúc như một lượt đã trả
lời, nên coordinator hoàn tất mục đó như với câu của chat. Nhắc việc trễ, nhắc
việc ghép và lần nói lại vẫn do chat diễn đạt như trước; hẹn giờ một mình cũng
được nói bằng câu cố định, vì món uống nước trong cảnh nói chuyện là hẹn giờ và
câu chỉ-cho-nhắc-việc bật 0 lần trong 2/2 block có bật công tắc (Nova, 10/12,
~/lamp-rows/seventh-9784/out-74ff-1210-090714-live). Journal ghi
`request N: a due reminder is said as the lamp's own line, no chat asked
(LAMP_REMINDER_SAID_FIXED)`. Tắt thì mọi nhắc việc do chat diễn đạt như trước.

Lý do: do chat diễn đạt, lời nhắc đến quá muộn so với khoảng lặng khi mọi người
nói chuyện trong phòng (trung vị 4.1 s, n=3888): câu tiếp theo của người bắt đầu
0.0-1.3 s sau khi lời nhắc bắt đầu phát (n=22; 22 trên 23 câu đèn tự nói đè lên
người, 20.53 giờ cảnh, 8-9/12, một đèn; ~/lamp-rows/seventh-goal2/REMINDER-FIGURES-1209.md). Hiệu quả chỉ là
ước tính, chưa đo trên đèn.

Người dùng nhận thấy: nhắc việc đến hạn được nói ngay bằng câu cố định "You have
a reminder." và nội dung, vừa với một khoảng lặng trong cuộc nói chuyện.

Chi tiết: [danh mục tiếng Anh](../switches.md), [second-voice.md](../second-voice.md).

## Độ giống giọng của câu tiếp lời chỉ dùng để đo (#10529)

Với `LAMP_SIMPLE_CALL`, nếu câu đã được nhận vì bắt đầu trong vòng 20 giây
sau lời của đèn, độ giống giọng với người mở cuộc trò chuyện không còn chặn
câu đó hoặc việc gia hạn sau khi đèn trả lời. Nhật ký vẫn ghi số đo và mốc
0,30 để so sánh, hoặc lý do không có số đo. Không ghi lời nói hay dấu giọng
trong dòng này. Tiếng TV cũng có thể được nhận trong khoảng đó. Các quy tắc
gọi tên, hết hạn, dừng, quyền truy cập dịch vụ và xóa dấu giọng khi đổi
quyền riêng tư vẫn giữ nguyên.

## Không hỏi tên người hỏi chưa nhận ra (#9695, `LAMP_MEMORY_UNPLACED_NO_ASK`)

Chỉ `on`; tắt nếu không đặt; không nằm trong unit sản phẩm; truyền cho worker
của tuyến thứ hai. Chốt chặn của #4196 (một lượt hỏi bằng giọng mà không nhận
ra ai, hỏi về chính họ) vẫn áp dụng y như trước, nhưng báo mô hình
`remember::unplaced_no_ask::NOTE` (259 byte) thay cho
`remember::UNPLACED_SELF_NOTE`: vẫn không kể điều gì đã giữ như là của họ, và
không kể điều của căn phòng hay của người khác như là của người hỏi, nhưng mô
hình nói ngắn gọn rằng đèn không có điều đó để kể cho họ và không hỏi gì, không
xin tên cũng không xin nhìn mặt. Dòng nhật ký của chốt chặn không đổi. Tắt thì
như hiện nay.

Lý do: trong gói chạy trên máy ngày 7/12, 2 trong 14 cặp thua vì "nhận một khả
năng hay trạng thái không có" là đèn xin tên hoặc xin nhìn mặt người hỏi thay vì
nói rằng nó không có điều đó (#9695, lý do 3, nhóm B).

Mặc định đề xuất cho sản phẩm: do A/B tuần sau quyết định (#9695); đến lúc đó
vẫn tắt.

## Lệnh quên bị từ chối vẫn bỏ cuộc trò chuyện đang diễn ra (#10166, `LAMP_MEMORY_FORGET_DROPS_TALK`)

Chỉ `on`; tắt nếu không đặt; unit sản phẩm bật; chỉ truyền cho worker của tuyến
thứ hai. Một `forget` hay `forget_everything` người đó đã yêu cầu (lời của họ ở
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
nói (`Taken::Unseen` của `take_held_forget`), và lệnh quên được báo là điều ấy
chưa từng được giữ (`LAMP_MEMORY_FORGET_NEVER_KEPT`, trong
`remember::run_for_guarded`; switch ấy đang tắt trong sản phẩm nên kiểu này
không bao giờ xảy ra ở đó). Các câu hỏi lại (`HEARD_UNCLEAR`, `HEARD_KEPT`)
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
của mô hình (`Taken::OnForget`) cũng không bỏ gì. Tắt thì như hiện nay.

Lý do: trên lamp-9adf ngày 11/12 (bản 19565), hai lệnh quên không tới được bộ
nhớ đã để lại trong mạch mã khoá xe vừa nói một phút trước, và nhiều khả năng
câu hỏi tiếp theo được trả lời bằng mã ấy từ mạch; chưa chứng minh được, nhật ký
của đèn không còn giữ lần chạy ấy.

Mặc định đề xuất cho sản phẩm: bật.

## Quên điều chưa từng được giữ (#9695, `LAMP_MEMORY_FORGET_NEVER_KEPT`)

Chỉ `on`; tắt nếu không đặt; không nằm trong unit sản phẩm; đến cả hai tuyến
giọng nói; chỉ có tác dụng cùng `LAMP_MEMORY_PERSONAL_NEEDS_FACE`. Một
`remember` bị switch đó từ chối (khi không nhận ra ai đang nói) được giữ các từ
nội dung (của câu nghe được và của chữ mô hình viết, từ ba chữ cái trở lên, bỏ
các từ chỉ nói phải làm gì) trong bộ nhớ của tiến trình giọng nói 10 phút, tối
đa 4 lần, không bao giờ ghi ra hay ghi nhật ký. Một lệnh quên sau đó bị đánh
dấu là không rõ (`heard_unclear`, vốn hỏi là thứ nào), của người hỏi vẫn chưa
được nhận ra, mà câu nghe được có ít nhất hai từ nội dung, hai phần ba trong số
đó thuộc một lần giữ bị từ chối và có một từ từ bốn chữ cái trở lên (đại từ, trợ
từ và hư từ tiếng Việt như "quên", "giùm", "tôi" không bao giờ được tính), thì
được báo rằng điều họ vừa nhờ giữ đã không được giữ, không nói gì về những thứ
bộ nhớ đang có, và hỏi lại một lần là thứ nào nếu họ muốn nói điều đã giữ từ
trước (`never_kept::NOTE`, cùng cờ cố định
`never_kept`, là thứ duy nhất qua được bước làm mới cuộc trò chuyện sau lệnh
quên), thay vì hỏi là thứ nào. Lệnh quên không rõ của một người đã được nhận ra
vẫn hỏi là thứ nào như trước. Dù thế nào cũng không xoá gì. Bất kỳ `remember`
nào đến được bộ nhớ đều xoá mọi lần giữ đang giữ lại. Tắt thì như hiện nay.

Lý do: trong gói chạy trên máy ngày 7/12, 2 trong 14 cặp thua vì "nhận một khả
năng hay trạng thái không có" là đèn hỏi lại ghi chú nào trong khi ghi chú đó
chưa từng được giữ, và hứa sẽ xoá nó (#9695, lý do 3, nhóm D; số đếm của một
người đọc, c7555528225).

Mặc định đề xuất cho sản phẩm: do A/B tuần sau quyết định (#9695); đến lúc đó
vẫn tắt.

## Lời gọi tên nhận câu hỏi sau nó (#9784, #10108, luôn bật từ 11/12, #10173)

Luôn bật, không còn công tắc (trước là `LAMP_CALLED_NAME_JOINS`); chỉ có tác dụng cùng
`LAMP_SIMPLE_CALL=on` và `LAMP_SECOND_NAME_CARRIES=on` trên tuyến thứ hai; truyền
cho worker của tuyến thứ hai. Một câu bắt đầu trong lúc chờ sau một tên mà quy
tắc cho câu của chính tên đi qua như một lời gọi (`kept_line_let_out`: lamp-name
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
("Yes?"): câu hỏi bị mất. Không bao giờ khi đèn ngủ ban đêm
(`LAMP_REST_THROUGH_SOUNDS`), khi có dấu hiệu hai người, hay khi câu của tên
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

## Xếp theo số từ khớp (#9762, `LAMP_MEMORY_RANK_MATCH_FIRST`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory của sản phẩm có đặt (quyết định của
Lead ngày 9/12, cùng `LAMP_MEMORY_RECALL_FUSED`); lamp-memory tự đọc từ môi
trường của nó khi khởi động (cần `--memory-days`). Khi bật, một lần tìm theo
từ (`search`, tức gợi ý của một lượt, và `recall` có từ) đọc tối đa 200 kết
quả của chỉ mục, rồi xếp theo số từ nội dung khác nhau của câu hỏi mà mỗi mục
chứa, nhiều nhất trước; cùng số thì giữ thứ tự chỉ mục (điểm, rồi mới nhất),
mỗi ngày một mục trước rồi đến phần còn lại. Giới hạn (tối đa 50) và số byte
giữ nguyên; bộ lọc người, phạm vi, ngày và loại không đổi. Tắt thì kết quả
giống hệt trước. Số liệu (bộ kiểm 30 ngày): mục đã lưu có trong kết quả tra
cứu ở 59% câu hỏi dưới 15 ngày và 41% trên 15 ngày; các lần trượt dài hạn là
do dòng mới hơn chứa một từ xếp trên, không phải do cửa sổ ngày.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory-days.md](../memory-days.md).

## Dòng nói sau là dòng còn đúng (#9674, `LAMP_MEMORY_TOLD_LATER_HOLDS`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`), nhưng
chỉ có tác dụng khi `LAMP_MEMORY_HITS_TOLD` hoặc `LAMP_MEMORY_HITS_JOURNAL` bật;
bộ điều phối chỉ chuyển nó cho worker của tuyến thoại thứ hai. Cùng với `LAMP_MEMORY_HITS_TOLD` hoặc
`LAMP_MEMORY_HITS_JOURNAL`, ghi chú đứng trước các dòng đã nói (cả sáu dạng: cửa
sổ lưu hoặc tuần, có hay không `LAMP_MEMORY_TOLD_SAID_DAY`, và hai ghi chú
focus của `LAMP_MEMORY_LOOKUP_FOCUS` mà sản phẩm dùng) nói thêm, ngay trước
câu kết: nếu hai dòng nói về cùng một việc thì dòng nói vào ngày sau là dòng còn
đúng (đổi kế hoạch hoặc đính chính), bất kể mỗi dòng nhắc đến ngày nào. Chỉ là
ghi chú: dòng nào được kể, thứ tự và giới hạn không đổi. Tắt thì mọi ghi chú giống
hệt trước. Số liệu (đêm 1208j/1208k, nhánh ON): 5 trong 14 câu hỏi của chủ (10 trên 356 đêm 1208j, 4 trên 192 đêm 1208k;
~/lamp-rows/memory-builder/score-v2/TOLD-DROP-FIX.md:25-29) có dòng trả
lời đã được kể mà câu trả lời vẫn bỏ sót là một thay đổi được kể cạnh dòng cũ
về cùng việc, và mô hình trả lời theo dòng kia.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Ngày trong ngoặc là ngày được nói tới (#9674, `LAMP_MEMORY_TOLD_DATED_DAY`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`), nhưng
chỉ có tác dụng khi `LAMP_TOLD_DATES` bật; bộ điều phối chỉ chuyển nó cho worker
của tuyến thoại thứ hai. Với `LAMP_MEMORY_TOLD_SAID_DAY` (cùng
`LAMP_MEMORY_HITS_TOLD` hoặc `LAMP_MEMORY_HITS_JOURNAL`), ba ghi chú "ngày đã nói"
đứng trước các dòng đã kể thay quy tắc "mốc thời gian trong dòng tính từ ngày
nói" bằng `remember::TOLD_DATED_DAY_TIME`: sau mốc thời gian có thể có ngày nó
chỉ tới trong ngoặc (`LAMP_TOLD_DATES` đặt vào: "yesterday (Fri 4 Dec)"), đã tính
từ ngày nói; đó là ngày được nói tới, không phải từ chỉ thời gian của dòng, và
không tính lùi thêm lần nữa; khoảng ngày trong ngoặc là khoảng đó; nếu là hôm
nay hay ngày mai thì nói vậy (`FACT_DAY_RULE` giữ nguyên); mốc không có ngày
trong ngoặc vẫn tính từ ngày nói. Câu trả lời của `recall` (`answer_for`,
`days_answer`) có `heard` hoặc `you_said` được ghi ngày thì kèm `dates`:
`remember::TOLD_DATED_RECALL_NOTE`, cùng quy tắc. Chỉ là ghi chú: dòng nào được
kể, chữ, thứ tự và giới hạn không đổi. Ngày trong ngoặc chỉ đúng như cách
`LAMP_TOLD_DATES` đọc; các chỗ đã biết là sai: cụm tuần vẫn theo #9377 (#9959:
"a week tomorrow" thành ngày mai, sớm 7 ngày; "a fortnight on Friday" thành thứ
Sáu sắp tới; "two weeks today" thành hôm nay), và "next <thứ>" nói vào đúng thứ
đó hoặc sau đó trong tuần thành 8 đến 14 ngày sau, trừ khi bật
`LAMP_NEXT_WEEKDAY_NEXT_WEEK`. Tắt, hoặc thiếu `LAMP_TOLD_DATES`, mọi ghi chú và
câu trả lời recall giống hệt trước.

Số liệu (đêm 11-12/12, nhánh ON, art te1211c): 10 câu hỏi "khi nào" của chủ mà
missclass xếp RETRIEVED-NOT-TOLD
(~/lamp-rows/memory-builder/score-v2/night1211-miss-on.json; missclass chỉ xét
"đã kể" khi lời trả lời đúng chữ, nên lệch với derived_strict ở các câu sai
chữ) đều đã được kể dòng tham chiếu: 9 câu trong các dòng đã kể của lượt,
june-a43.p2 chỉ qua `recall` (request 72). linus-a43.p1 và june-a43.p2 trả lời
"Thursday the third" cho "yesterday (Fri 4 Dec)" nói hôm thứ Bảy 5/12,
wren-a43.p1 trả lời ngày nói, beatrix-a43.p1 trả lời "Yesterday, on the seafront
— Saturday the fifth." (câu trả lời: memory-builder `kit-corpus17f/out-rowbatch-2002289216`,
`2002294352`, `2238289216` và `0413549216`, mỗi thư mục một `answers.tsv`) eamon-a42.p1 và oswin-a42.p1 có ngày trong ngoặc sai
("next <thứ>"), nên ghi chú này với tới nhiều nhất 8 trên 10 (7 qua dòng đã kể,
1 qua recall).

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Quay về phía tiếng gọi tên (#10529)

Khi bật `--look-at-name`, thân đèn nhận tín hiệu gọi tên hợp lệ không quá
1,5 giây ở chu kỳ điều khiển 20 ms kế tiếp. Đèn không chờ dịch vụ giọng nói
bắt đầu nghe. Nếu nhận nhầm tiếng gọi, đèn có thể liếc dù không ai nói tiếp.

## Câu chờ khi tra trí nhớ, thời gian ngồi bàn hoặc danh sách nhắc chậm (#9784, `LAMP_RECALL_CHECKING_LINE`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (lamp-voice.service, 10/12) sau A/B 6 cặp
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

## Truy xuất gộp (#9681, `LAMP_MEMORY_RECALL_FUSED`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory và lamp-voice của sản phẩm có đặt
(quyết định của Lead ngày 9/12: chỉ riêng tìm theo nghĩa làm truy xuất kém đi
khi tắt gộp). Khi bật, một lần `search` của chính người đã biết có
`"fused":true` (điều mà truy xuất có từ của giọng nói gửi) xếp ba danh sách
cùng nhau bằng reciprocal-rank fusion (k = 60): kết quả theo từ, kết quả tìm
theo nghĩa (`LAMP_MEMORY_SEMANTIC`, dưới đây) và các dòng có một từ viết hoa của
câu hỏi ("Gull and Lantern"). Mỗi danh sách chỉ giữ những dòng mà tìm theo từ
có thể trả: cùng người, ngày, loại, và không bao giờ là cuộc trò chuyện đang
diễn ra (`not_ids`). Gợi ý của một lượt chỉ gửi `fused` khi có
`LAMP_MEMORY_HITS_MEANING` (dưới đây). Tìm theo nghĩa tắt hay lỗi thì không
thêm gì và lần tìm không bao giờ lỗi.

`LAMP_MEMORY_HITS_MEANING` (#9771; tắt trừ khi đặt đúng `on`; unit lamp-voice
của sản phẩm có đặt cùng `LAMP_MEMORY_TOLD_MEANING` (#9388), chỉ có tác dụng
khi unit đó cũng đặt `LAMP_MEMORY_HITS_TOLD` (hoặc `LAMP_MEMORY_HITS_JOURNAL`) và
`LAMP_MEMORY_HITS_WITHIN_MS=400` (#9933); của voice, chỉ truyền cho worker second): lần tìm của chính
người đã biết trong gợi ý một lượt cũng gửi `"fused":true` và
`"meaning_within_ms":N` (`LAMP_MEMORY_HITS_MEANING_MS`, 20 đến 1.000, ngoài
ra 250). Lần tìm của căn phòng không bao giờ gửi chúng, và từ #9972 lần
`recall` của một câu hỏi tổng quát (`LAMP_MEMORY_OVERALL_SPAN`) cũng không,
vì `recall` của trí nhớ từ chối chúng. Trí nhớ chờ nhúng câu hỏi tối đa N ms trên một luồng riêng; quá hạn
thì chỉ trả kết quả theo từ và ghi `lamp-memory: hits meaning cut at N ms,
keywords told`. Đặt `LAMP_MEMORY_HITS_WITHIN_MS` lớn hơn N. Lý do:
memory-builder `score-v2/C-MISSES-1209.md`:112-122: 33 trên 87 lần trượt là dòng không chung
từ nào với câu hỏi, và mô hình gọi recall 0 trên 22 câu không tìm thấy như vậy;
khi gộp gợi ý một lượt (art 1208g/h), 62 trên 726 lần tra trong 17 lượt chạy
bị cắt ở `LAMP_MEMORY_HITS_WITHIN_MS=400` của kit, so với p50 ~240 và p90
~390 ms (cùng file, :158). Tắt thì lần
tìm như trước, từng byte. Cái giá là thời gian trước tiếng đầu tiên của mô
hình: ở 1208j (`LAMP_MEMORY_HITS_WITHIN_MS=400`) lần tìm của chính người đó
mất p50 279-288 / p90 332-387 ms khi bật, so với 30-33 / 41-43 ms ở nhánh
không tìm theo nghĩa (+289 đến +346 ms ở p90), và 3 trên 107 câu hỏi corpus
ON (2,8%) bị cắt ở giới hạn nên không kể gì (memory-builder
`score-v2/R6-1208j.md`:25-29). Nhánh ON của kit ban đêm đã chạy nó, và chỉ p90 tiếng đầu tiên ON−OFF trên đồng hồ nghe được mới gồm cái giá này (đồng hồ của kit bắt đầu sau lần tìm gợi ý, memory-builder `score-v2/HEARD-P90.md`:15): thước đo cố định, HEARD p90 ON−OFF của `night_report.py` ở 1208h, là corpus4 +358 ms (n 135/132) và corpus5 +224 ms (n 136/133) (`score-v2/HEARD-P90.md`:87-88), cả hai dưới ngưỡng phát hành +700 ms (memory-builder `score-owner/pr_row.py`:55, Leo 10 Dec). Bảng B của cùng file có các ô corpus4 vượt ngưỡng đó: không khớp thời gian +825 ms (n 113/109, :71) và khớp thời gian +2713 ms (n 42/68, :72; 3 cặp, chỉ buổi sáng); corpus5 khớp thời gian là +237 ms, hoặc +385 ms với các cặp n≥5 (:74-75). Mỗi nhánh ON mang mọi công tắc ON, không riêng `LAMP_MEMORY_HITS_MEANING`.

`LAMP_MEMORY_HITS_MEANING_SENTENCE` (tắt trừ khi đặt đúng `on`; unit
lamp-voice của sản phẩm có đặt; của voice, chỉ truyền cho worker second) chỉ
có tác dụng cùng `LAMP_MEMORY_HITS_MEANING`: lần tìm gộp của chính người đó
trong gợi ý một lượt gửi thêm câu nghe được, bỏ tên đèn ở đầu, làm
`"meaning_query"`, và lamp-memory hỏi tìm theo nghĩa bằng câu đó thay cho
`query` (chỉ gồm các từ trọng tâm); danh sách theo từ và theo tên vẫn đọc
`query`. Vẫn chỉ một lần nhúng mỗi lượt, trong cùng giới hạn
`LAMP_MEMORY_HITS_MEANING_MS`; bị cắt thì chỉ có các kết quả theo từ, như trước. Trí nhớ từ chối
trường này thì được hỏi lại không có nó (`remember::send_with_stem`). Lần tìm của
căn phòng và lần recall của câu hỏi tổng quát không bao giờ được gộp, nên không
bao giờ mang trường này. Lý do: câu nói khác chữ gần với cả câu
hỏi hơn là với vài từ trọng tâm. Tên đèn chỉ được bỏ khi câu mở đầu bằng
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
tìm gợi ý khi bật tìm theo nghĩa mất p50 ~280 ms, xem hàng của `LAMP_MEMORY_HITS_MEANING`), nên một ROW
phải đếm các dòng `hits meaning cut`. Tắt thì yêu cầu như trước, từng byte.
Một ROW trên art có công tắc này quyết định nó có được giữ bật không: nếu nó không
giúp, hoặc các đèn cắt nhiều lần tìm theo nghĩa hơn, dòng của nó trong unit bị bỏ.

`LAMP_MEMORY_TOLD_MEANING` (#9388; tắt trừ khi đặt đúng `on`; unit lamp-voice
của sản phẩm có đặt; của voice, chỉ truyền cho worker second): khi có
`LAMP_MEMORY_HITS_MEANING`, lần tìm dòng đã kể của chính người đó gửi thêm
`"meant":true`, và lamp-memory đánh dấu `"meant":true` cho mỗi mục mà lần tìm
gộp chỉ tìm thấy theo nghĩa, không theo từ. `remember::journal_told` kể một
dòng không chung từ nào với câu nghe được chỉ khi nó được đánh dấu như vậy:
tối đa 2 dòng (`TOLD_MEANING_MOST`), phía `heard` của dòng, theo thứ tự của
câu trả lời, và chỉ vào chỗ còn trống mà các dòng chung từ để lại dưới giới
hạn 3, kể cả của phòng: dòng chung từ của phòng vẫn giữ những chỗ mà dòng
chung từ của chính người hỏi để lại, như trước, nên dòng được đánh dấu không
bao giờ chiếm chỗ của một dòng chung từ ở phạm vi nào. Với
`LAMP_MEMORY_LOOKUP_FOCUS`, giới hạn là 6 (`FOCUS_JOURNAL`), và một sở thích,
lời hứa hay mạch chuyện đã ghi nhận chiếm một chỗ như một dòng chung từ (với
`LAMP_MEMORY_NOTICED_IN_RANK`, bật trong sản phẩm, thì ở đúng chỗ theo thứ
hạng: điều xếp hạng quá giới hạn là điều bị bỏ ra, dù nó vẫn được tính khi
đếm chỗ trống), và
một dòng được đánh dấu mà `LAMP_MEMORY_TOLD_RANKED` kể nhờ một gốc từ chung
cũng vậy, ở phía chứa gốc đó; các
dòng của một câu hỏi tổng quát (`LAMP_MEMORY_OVERALL_SPAN`) đều được kể, không
bao giờ bị bỏ vì thiếu chỗ, và một câu hỏi tổng quát không bao giờ được gộp,
nên lần recall của nó không bao giờ được đánh dấu (#9996 cùng #9972 và
#9921). Cửa sổ ngày, cuộc
trò chuyện đang diễn ra, `private_line` và việc bỏ dòng trùng điều đã giữ vẫn
áp dụng như mọi dòng; lần tìm của phòng không bao giờ gộp, nên dòng của phòng
không bao giờ được đánh dấu. Nó có tác dụng với `LAMP_MEMORY_HITS_TOLD` hoặc
`LAMP_MEMORY_HITS_JOURNAL`, và lưới "không biết" (`remember::dont_know_note`)
cũng nhận các dòng này. Cần lamp-memory cùng bản build: bản cũ hơn từ chối
`meant` (`bad_request`), và giọng nói gửi lại lần tìm một lần nữa không có nó
(`remember::send_with_stem`). Lý do: memory-builder `score-v2/C-MISSES-1208j-partial.md`
R7a: ở nhánh ON 1208j, lần tìm của chính lượt xếp dòng được hỏi ở hạng 1-5 mà
không chung từ trong 17 trên 97 câu hỏi của chủ, và 16 câu không bao giờ được
kể. Phát lại trên các journal đó ở giới hạn 6 của sản phẩm (`LAMP_MEMORY_LOOKUP_FOCUS`)
kể được dòng được hỏi ở 5 trên 7 lần trượt như vậy, không đẩy ra dòng chung từ
nào ở phạm vi nào; trong 2 lần còn lại, 1 lần đã đầy chỗ và 1 lần có 2 chỗ
đánh dấu bị các dòng chỉ tìm theo nghĩa đứng trước lấy mất (memory-builder `score-v2/r7a-replay-1209/code-cap6-prod0.jsonl`). Tắt thì yêu cầu và các dòng
được kể như trước, từng byte.

`LAMP_MEMORY_TOLD_MEANING_FILL` (tắt trừ khi đặt đúng `on`; unit lamp-voice
của sản phẩm có đặt; của voice, chỉ truyền cho worker second) chỉ có tác dụng
cùng `LAMP_MEMORY_TOLD_MEANING`. Các dòng của chính người hỏi vẫn được xếp y
như trên: dòng chung từ, tối đa 2 dòng được đánh dấu vào chỗ chúng để lại, rồi
với `LAMP_MEMORY_HITS_PLACES_20` là dòng ở chỗ thêm. Những chỗ còn trống dưới
giới hạn sau tất cả việc đó (6 với `LAMP_MEMORY_LOOKUP_FOCUS`, trừ đi số dòng
của phòng đã kể) nhận các dòng được đánh dấu tiếp theo, theo thứ tự của câu trả
lời, xếp cuối cùng: sau mọi dòng đã xếp của cả hai phạm vi
(`remember::journal_told_up_to`). Không dòng nào được
kể khi tắt bị bỏ ra hay đổi chỗ, của người hỏi hay của phòng; lần tìm của phòng
không bao giờ được gộp, nên dòng của phòng không bao giờ được đánh dấu; các dòng
của một câu hỏi tổng quát đều được tính là có chung từ, nên ở đó công tắc không
thêm dòng nào. Lý do: trên bench
offline (memory-builder `bench-offline`, không gọi mô hình), có câu hỏi của chủ
có dòng được hỏi trong lần tìm của chính lượt, còn chỗ trống, mà vẫn không được
kể, vì đứng sau 2 dòng được đánh dấu đã kể ("what do I feed my lizard?" với "he
only eats crickets": hạng 6, chỉ kể 2 dòng); công tắc kể thêm 4 câu như vậy với
13 chủ của đêm 1211 (U) và 6 câu với 16 chủ của 1208m (V)
(`bench-offline/fill/scores-1213.txt`). Khi bật, trên
Mac Studio (số của bench, không phải phần cứng đèn; `bench-offline/fill/`, mọi
chủ ở cả hai nhánh, mỗi nhánh chạy hai lần), dòng được hỏi được kể ở 204 → 208
trên n = 276 câu (1211) và 236 → 242 trên n = 317 câu (1208m); 4 trên 4 câu
tăng (U) và 6 trên 6 câu tăng (V) đều chỉ nối thêm vào sau, không mất câu nào; hai lần chạy khớp nhau ở cả
n = 302 (U) và n = 350 (V) lượt; trên n = 302 / 350 lượt, số dòng kể mỗi lượt 4,92 → 5,75 / 5,77, số byte dòng kể mỗi lượt trung bình 303 → 347 /
304 → 350, p90 422 → 426 / 419 → 429, tối đa không đổi (683 / 517). Khi bật cùng
`LAMP_MEMORY_TOLD_FOLLOW`, phần follow chạy sau phần lấp chỗ: dòng được lấp
không bao giờ bị dời chỗ khi một lời đổi ý được đưa lên, cũng không bị đánh dấu
là lời đổi ý, và ký tự của nó không
tính vào chỗ của follow (`most` dòng `HIT_CHARS` ký tự), nên mọi dòng mà từng công tắc
kể khi bật một mình vẫn được kể khi bật cả hai, cùng thứ tự
(`remember::tests::every_told_switch_on_leaves_out_and_moves_no_line_one_switch_tells`);
dấu vết dòng bị bỏ (`LAMP_MEMORY_LOOKUP_DEBUG`) lấy sau phần lấp chỗ, nên dòng
được lấp không bao giờ bị ghi là bị bỏ. Chưa chạy trên đèn, chưa có bước model
(word/strict): một ROW trên bản art có nó quyết định nó có được giữ bật không;
nếu không giúp được, dòng của nó trong unit bị bỏ. Tắt thì các dòng được kể như
trước, từng byte.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Tìm theo nghĩa (#9388, `LAMP_MEMORY_SEMANTIC`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory và lamp-voice của sản phẩm có đặt
(PR bật của #9388). Khi bật, lamp-memory (cần `--memory-days`) tìm các điều
một người đã biết nhờ giữ theo nghĩa, không chỉ theo chữ ("tôi thích món tráng
miệng nào?" tìm ra "I love apple crumble"), bằng mô hình all-MiniLM-L6-v2 chạy
trên đèn. Unit lamp-memory ghi thư mục mô hình mà `models.json` đặt và hai
SHA-256 (#9776); đèn chưa tải mô hình, hoặc tệp không khớp, thì nói ra và tìm
theo chữ như trước. Chỉ của chính người đó, không bao giờ của căn phòng hay của
người khác; quên một điều thì xóa luôn vector của nó. Trong voice, khi `LAMP_MEMORY_RECALL_FUSED`
tắt, `recall` có từ của người đã biết hỏi thêm `semantic`; khi bật (như trong
sản phẩm), kết quả theo nghĩa vào danh sách gộp ở trên và `semantic` không
được hỏi. Gợi ý của một lượt
không hỏi nó (một câu hỏi mất p90 179 ms trên đèn, 30 câu hỏi, lamp-b028, 7/12,
`run-semprobe-b028.log` của kit-semprobe). Tắt thì không có
bảng, không có mô hình, mọi yêu cầu như trước.

`LAMP_MEMORY_SEMANTIC_EXCHANGES` (tắt trừ khi đặt đúng `on`; unit lamp-memory
của sản phẩm có đặt; cần `LAMP_MEMORY_SEMANTIC=on` với backend local): các lượt
trao đổi của người đã biết cũng được lập chỉ mục theo `heard` của chúng (lời của
chính người đó, không bao giờ `said` của đèn), nên "what do I eat for
breakfast" tìm thấy "I have porridge every morning at seven" mà họ chỉ nói ra,
không nhờ giữ. Chỉ vào danh sách theo nghĩa của một recall gộp; `{"op":"semantic"}`
vẫn chỉ trả các điều đã giữ. Vì sản phẩm bật recall gộp (#9771), công tắc này
chạy thật trong sản phẩm. Một lần tìm không bao giờ ghi: vector làm ra được giữ
trong bộ nhớ và ghi cùng lần giữ hay lượt trao đổi kế tiếp. Tắt thì lượt trao
đổi không bao giờ được lập chỉ mục.

`LAMP_MEMORY_FUSED_INTERLEAVE` (tắt trừ khi đặt đúng `on`; unit lamp-memory của
sản phẩm có đặt; cần `LAMP_MEMORY_RECALL_FUSED` và `LAMP_MEMORY_RANK_MATCH_FIRST`,
cả hai đều bật trong sản phẩm, nên công tắc này chạy thật): khi danh sách gộp
của một recall có dòng chỉ tìm theo nghĩa mới thấy, danh sách được xếp theo số
từ khớp và 2 dòng tốt nhất như vậy lên chỗ thứ 2 và thứ 4; chỗ thứ 1 là dòng
chứa nhiều từ được hỏi nhất. Không có dòng như vậy (tìm theo nghĩa tắt, lỗi,
không thấy gì trên 0, hoặc chỉ thấy dòng mà tìm theo từ cũng thấy) thì giữ thứ
tự gộp, kể cả khi chỉ gộp theo một cái tên. Gợi ý có giới hạn của một lượt
không bao giờ bị xếp lại. Quy tắc chỗ 2 và 4 chưa được đo trong tệp nào
được giữ; một hàng corpus bộ nhớ trên code này quyết định có giữ bật hay
không.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory-days.md](../memory-days.md).

## Kéo theo thay đổi về sau (#9813, `LAMP_MEMORY_CORRECTION_PULL`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm `lamp-memory.service`;
lamp-memory tự đọc từ môi trường của nó khi khởi động (cần `--memory-days`),
giọng nói không truyền gì. Khi bật, lần tìm và truy xuất của một người đã biết
đưa thêm, ngay trước mỗi dòng tìm thấy, tối đa 2 lượt về sau của chính người đó
trong 30 ngày có dấu hiệu sửa lại ("Saturday instead") và chung một từ riêng
với dòng đó; một thay đổi đã tìm thấy nhưng xếp dưới dòng đó được chuyển lên
ngay trước nó. Giới hạn và số byte giữ nguyên. Tắt thì kết quả giống hệt trước.

Chi phí tính vào giới hạn hits của lượt (60 ms, `remember::HITS_WITHIN`):
chỉ dùng chung với danh sách đã nhớ khi bật riêng `LAMP_MEMORY_HITS_JOURNAL`;
với `LAMP_MEMORY_HITS_TOLD`, mỗi lần tìm của người đó có giới hạn riêng tính từ
lúc nó bắt đầu (remember.rs:11806). Bench đo +66 ms p90 mỗi lần tìm (n = 200
lần tìm, `days::tests::correction_pull_cost`), hơn cả giới hạn đó. Lần tìm trả
lời quá giới hạn của nó bị bỏ cả, lượt đó chỉ kể những điều đã nhớ. Hôm nay chưa unit sản phẩm nào bật
hai công tắc đó, nên lần kéo chỉ chạy trong `recall` (1.500 ms).

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory-days.md](../memory-days.md).

## Bộ dò tiếng nói riêng của mắt tốn ít CPU hơn (#10240, không có công tắc)

Khi bộ dò tiếng nói riêng của mắt chạy (`LAMP_EYES_SPEECH_OWN`, bật trong sản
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

Số liệu offline trên micrô của lamp-6baf (lamp-vision-evals
`data/npu-silero-20261211/`, đủ số trong
[verification/eyes-speech-cost-20261211](../verification/eyes-speech-cost-20261211/README.md)):
cổng bỏ qua 21,7% cửa sổ trong phòng yên tĩnh 20:45, 32,6% và 37,5% trong hai
lần chạy yên tĩnh ngày 10 và 11/12, 15,5% ở văn phòng ồn 15:14. Với cả cổng và
loạt 4, giây nói một mình bắt được / giây im lặng một mình bị đọc là đang nói /
giây TV bị đọc là đang nói: phòng yên tĩnh 192/221, 25/324, 12/183 (đọc mọi
cửa sổ: 193, 26, 12); văn phòng ồn 178/222, 59/323, 17/178 (177, 56, 17).
Trong cột kết quả của dòng `LAMP_EYES_SPEECH_OWN` ở danh mục tiếng Anh, mọi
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
chạy trước khi gộp: lamp-6baf chạy xen kẽ lamp-eyes build từ gốc của #10240 và
từ nhánh của nó, mỗi lần 5 phút.

Chi tiết: [danh mục tiếng Anh](../switches.md), [eyes.md](../eyes.md).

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
| LAMP_MEMORY_NIGHTLY_SETTLE | Chỉ `on`, cùng với LAMP_MEMORY_NIGHTLY; tắt nếu không đặt; không unit nào đặt. Đối chiếu hằng đêm (#9682, không unit sản phẩm nào đặt cho đến khi hai P2 sau merge của Reviewer-three trên #9772 được sửa; học từ add/update/delete/no-op của mem0): trong cùng lượt gọi hằng đêm, không thêm lượt gọi hay token nào vào giới hạn của đêm, Days `nightly_prepare` (gửi `settle:true`) đưa thêm `similar`: với mỗi bản ghi của ngày, theo từ ngữ của nó (luật truy vấn FTS của tìm kiếm), tối đa 8 fact, dòng hồ sơ và điều đã giữ còn hiệu lực của cùng người đó, chưa có trong `existing`, tổng cộng 32 và 16 KiB (phần còn lại của 64 KiB dành cho các bản ghi); prompt yêu cầu mỗi fact và dòng hồ sơ mới có `settle`: `add`, `update` (id cũ trong `supersedes`, có thể là một điều đã giữ), `retire` (id cũ trong `supersedes`, không ghi gì mới) hoặc `skip` (trùng lặp, bị bỏ). `nightly_apply` (gửi `settle:true`) thay thế như một chỉnh sửa hằng đêm: hàng cũ thành inactive và, với update, được nối bằng `replacements(newer, older)`; retire chỉ làm nó inactive. Update hay retire chỉ đổi một id mà `existing` hoặc `similar` của đêm đó đã đưa cho chính người đó; id khác thì quay về add. Một điều đã giữ (người đó yêu cầu giữ) không bao giờ bị retire, và chỉ được update khi mọi trích dẫn là bản ghi của chính người đó trong job này (không phải của phòng, không phải lời nghe lỏm như dòng của khách); ngược lại quyết định quay về add. Bị ẩn khỏi recall, tìm kiếm và note như mọi hàng bị thay thế; tìm kiếm `history` vẫn liệt kê. Chỉ hàng của chính người đó; không bao giờ của phòng, của scope luật hay của khách; hàng sức khỏe hay tiền bạc chỉ đổi từ lời người đó yêu cầu giữ. Quên nguồn của item mới sẽ xóa nó và không khôi phục gì. Journal đếm `skip` và `retire` trong các lý do. Tắt thì không dòng nào mang `settle` và đêm chạy như trước, từng byte. Cần lamp-memory cùng bản build (bản cũ từ chối trường này) | Qua đêm, khi bạn nói điều gì đã thay đổi, đèn thôi trả lời theo phiên bản cũ. |

## Đo thời gian trả lời của tuyến thoại thứ hai (#9658)

`LAMP_SECOND_STAGE_CLOCKS=on` bật thêm các mốc số trong sự kiện `answer_stages`
của tuyến thoại thứ hai. Mặc định công tắc tắt. Bốn mốc dùng cùng một đồng hồ
đơn điệu, tính bằng microgiây.

| Trường | Thời điểm được ghi |
|---|---|
| `stt_final_ready_us` | Tuyến thoại nhận xong kết quả nhận dạng cuối cùng. |
| `post_poll_us` | Máy khách bắt đầu chờ yêu cầu HTTP POST của lượt gọi mô hình đầu tiên được chọn. |
| `success_headers_us` | Máy khách nhận phần đầu của phản hồi HTTP thành công. |
| `first_text_delta_us` | Luồng trả về đoạn văn bản đầu tiên có nội dung ngoài khoảng trắng. |

Nếu dùng được câu trả lời đã chuẩn bị, các mốc của lượt đó có thể đến trước kết
quả nhận dạng cuối cùng. Nếu phải hỏi lại vì lời nhận dạng thay đổi, chỉ các mốc
của lượt được chọn mới đi cùng câu trả lời. Khi máy khách gửi nhiều POST trong
lượt đầu tiên được chọn, bản ghi giữ số lần gửi và mốc nhận dạng nếu có, đồng
thời bỏ các mốc HTTP dễ nhầm lẫn. Muốn đo lúc người nghe thực sự nghe thấy câu
trả lời, cần đối chiếu với âm thanh ghi trong phòng.

## Công tắc của giọng nói mới có dòng trong bảng điều tra

Các biến mà `lamp-voice` đọc nhưng trước đây chưa có dòng nào trong
`docs/switches.md`. Đơn vị sản phẩm (`deploy/product/`) không đặt biến nào
trong số này. Hai biến chỉ dùng cho kiểm thử nằm ở mục "Móc thử nghiệm" bên dưới. Hai biến khác,
`LAMP_SAME_VOICE_CONFIRM_BAR` và `LAMP_APP_MAKE_GROUP`, nay cố định trong mã
(0.45 và nhóm `lampos`).

| Biến | Mặc định | Tác dụng | Tính là |
|---|---|---|---|
| `LAMP_CARE_REGION` | không đặt (hoặc không phải hai chữ cái): tệp vùng chỉ tính khi ghi `CN`; nếu không, lấy nước của múi giờ đã đặt (múi giờ mặc định của ảnh hệ thống `America/New_York` chỉ tính khi chủ đèn nói tiếng Anh); nếu không có gì, đọc lời mặc định | Hai chữ cái (`US`, `VN`, …): chọn đường dây hỗ trợ của nước nào khi đèn đọc lời quan tâm (luôn bật, #7689) | cài đặt |
| `LAMP_HAND_OVERS_COMPUTER` | không đặt: không có | `claude` hoặc `codex`: chỉ cho lệnh kiểm tra `provider-check … --hand-overs` chạy từ máy bàn; giọng nói đang chạy không đọc | cài đặt |
| `LAMP_NIGHTLY_MEMORY` | không đặt: không có | Đường dẫn tới tệp chạy bộ nhớ: chỉ cho lệnh kiểm tra `nightly-check` chạy từ máy bàn | cài đặt |
| `LAMP_ONBOARDING_HARDWARE_PROFILE` | không đặt: chưa biết | Đường dẫn tuyệt đối tới tệp JSON tối đa 4 KiB có `privacy_switch_location`: đọc một lần khi bắt đầu hướng dẫn, để nói công tắc riêng tư vật lý nằm ở đâu | cài đặt |
| `LAMP_WEATHER_BACKUP` | tắt | `on`: khi Open-Meteo không mở được hoặc trả lỗi 5xx, dự báo thời tiết lấy từ MET Norway | tắt cho đến khi thử trên đèn |
| `LAMP_WEATHER_DOH` | tắt | `on`: khi máy chủ thời tiết không mở được, hỏi địa chỉ qua DNS-over-HTTPS của Google | tắt cho đến khi thử trên đèn |

Các đường dẫn, socket và móc thử nghiệm (`LAMP_*_SOCKET`, `LAMP_*_DIR`,
`LAMP_*_FILE`, `LAMP_*_TEST_*`, `LAMP_BUS`, `LAMP_BUS_ROOT`, `LAMP_CLOCK`) vẫn
không có dòng, theo quy tắc ở đầu `docs/switches.md`.

## Móc thử nghiệm (không phải công tắc sản phẩm)

Mã chỉ đọc các biến này cho kiểm thử hoặc cho lệnh kiểm tra chạy từ máy bàn.
Không đơn vị sản phẩm nào (`deploy/product/`) và cả danh sách sản phẩm của
đèn ảo cũng không đặt chúng.

| Biến | Dùng để làm gì |
|---|---|
| `LAMP_STOP_WORDS_COUNTS` | Thử nghiệm phát từ dừng: đường dẫn tuyệt đối, ghi đè các con số của mỗi câu trả lời (từ dừng gửi và nhận gì, luồng nghe được gì, có dừng đèn không) dưới dạng JSON; đơn vị lamp-4ace trong repo có đặt |
| `LAMP_PROBE_PLAIN` | Chỉ cho `provider-check … --tools … --written`: các hàm riêng của giọng nói được khai báo như hàm thường để so sánh; giọng nói đang chạy không đọc |

`LAMP_STOP_WORDS_AUDIO`, biến ghi 10 giây âm thanh cuối của luồng từ dừng (âm
thanh trong phòng) ra tệp, đã bị gỡ cùng mã của nó ngày 11/12 (Queue #9075).

## `voice/mute` được nói cả khi tắt chạm đầu (#9697, `lamp-voice --controls-mute`)

Có bản ghi tắt tiếng bền (`--controls-mute`) thì giọng nói nói trạng thái tắt
tiếng của nó trên `voice/mute` mỗi giây, dù `LAMP_HEAD_TOUCH` bật hay tắt
(`ControlsOptions::says_mute`). Trước 11/12, nó chỉ được nói khi bật chạm đầu:
với `LAMP_HEAD_TOUCH=off` (cài đặt của một kit ban đêm), giọng nói đang chạy
không tạo bên phát nào, nên mọi bên đọc chỉ thấy giá trị cuối của giọng nói
trước, cũ 2 giờ 55 phút, và cổng trước khi khởi động lại giữ mãi (PM trên #9697,
11/12 02:54, Amendment 15). Kiểm thử:
`hand_controls::tests::voice_mute_is_said_with_a_durable_mute_and_head_touch_off`.
Trong unit sản phẩm (bật chạm đầu) không có gì đổi.

## Hai mươi chỗ cho lần tìm của chính họ (#9388, `LAMP_MEMORY_HITS_PLACES_20`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`,
hàng ON của art 1208m), nhưng chỉ có tác dụng khi `LAMP_MEMORY_HITS_TOLD` hoặc
`LAMP_MEMORY_HITS_JOURNAL` bật (unit đó chưa đặt cái nào); điều phối chỉ chuyển
nó cho worker của tuyến thứ hai. Khi bật cùng `LAMP_MEMORY_HITS_TOLD` hoặc
`LAMP_MEMORY_HITS_JOURNAL`, lần tìm những gì chính người hỏi đã kể
(`remember::hits_with_journal_told`, cả lượt nói lẫn lưới "không biết") hỏi 20
mục trong 8.192 byte thay cho 8 (10 với `LAMP_MEMORY_RECALL_STEM`) trong 4.096;
không bao giờ đổi lần `recall` của một câu hỏi tổng quát (giữ 50 chỗ của nó).
Các chỗ thêm được kể theo tầng (`remember::journal_told_up_to`): riêng các dòng ở
những chỗ đầu của họ quyết định chỗ của căn phòng, rồi các chỗ kể của chính họ
cùng các chỗ trống của `LAMP_MEMORY_TOLD_MEANING`, y như khi tắt; dòng ở chỗ thêm
chỉ lấp những chỗ kể còn lại sau tất cả những thứ đó. Nên không dòng nào được kể
khi tắt, của họ hay của căn phòng, bị đẩy ra, miễn là đủ ba điều: bộ nhớ xếp cùng
những chỗ đầu trong câu trả lời rộng hơn; với `LAMP_MEMORY_CORRECTION_PULL` của
lamp-memory (bật trong sản phẩm), lần quét lời sửa về sau, bắt đầu từ dòng cũ nhất
của câu trả lời và đọc tối đa 200 lượt trao đổi, vẫn tới được những thay đổi mà lần
quét hẹp hơn tới được, và không đặt vào những chỗ đầu một lời sửa được kéo vào mà
câu trả lời hẹp hơn không có ở đó: lời sửa của một dòng mà byte của câu trả lời hẹp
hơn đã bỏ ra, hay của một dòng tìm thấy về sau được đẩy lên giữa chúng (tối đa 2 cho
mỗi dòng, không được đánh dấu, `PULL_PER_LINE`); và lần tìm rộng hơn trả lời kịp trong giới hạn của nó (bị
cắt thì mất hết các dòng của chính họ, được đếm trong `journal_cut` như mọi lần tìm
bị cắt). Những chỗ đầu là những chỗ mà 8 chỗ (10 với `LAMP_MEMORY_RECALL_STEM`)
trong 4.096 byte sẽ giữ (`remember::hits_first_places`). Bộ nhớ đánh dấu đã dùng
mọi quan sát nó trả về, nên các quan sát ở những chỗ thêm, dù có được kể hay không,
phai muộn hơn (30 ngày không dùng với một quan sát tự chọn, `UNUSED_DAYS`; 90
với một sự kiện, cảm xúc hay khuôn mẫu, `FADE_DAYS`). Lần tìm của căn phòng vẫn như trước.
Tắt thì từng byte như trước.

Replay 1208j (memory-builder `score-v2/REPLAY-ABOUTME-CROWD-1208j.md:120-121`,
`MISS-BUCKETS-1208j.md:211`): kiểm được 0 trên 340 câu hỏi của chủ đèn đổi kết
quả, trần là 5 trên 340, vì các chỗ sau chỗ thứ 10 chưa từng được ghi log. Chi
phí chưa đo: khoảng 12 mục đọc thêm (20 chỗ thay cho 8) và tới 4 KB câu trả lời. Trên 1208j lần tìm
hiện nay có p90 341 ms (`REPLAY-ABOUTME-CROWD-1208j.md:112`) dưới giới hạn 400 ms
của kit (`LAMP_MEMORY_HITS_WITHIN_MS=400`, `ON-VS-PROD-1208j.md:4`); unit sản phẩm
đặt cùng `LAMP_MEMORY_HITS_WITHIN_MS=400` (#9674), và 20 chỗ có vừa trong
đó không thì chưa đo. Giữ bật
khi hàng corpus (tắt so với bật) cho thấy word và strict tăng, không mất dòng nào
đang được kể, và p90 của lần tìm vẫn trong giới hạn của nó.

## Tên của một vai được hỏi và được kể theo nó (#9674, `LAMP_MEMORY_TOLD_ALIAS`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`), chỉ có
tác dụng khi `LAMP_MEMORY_LOOKUP_FOCUS` và `LAMP_MEMORY_HITS_TOLD` cùng bật; điều
phối chỉ chuyển nó cho worker của tuyến thứ hai. Đêm 1211 (hàng ON), câu hỏi gọi
một người theo vai ("chuyện với bạn chơi phi tiêu của tôi là gì?", "anh tôi có
thích món tôi mua không?") không được kể dòng trả lời, vì dòng đó chỉ nêu tên
("Lorcan's done his elbow in"): lần tìm kể không gửi `alias`. Khi bật, lần tìm của
chính người hỏi gửi `alias` (`search::alias_names` của lamp-memory: một từ chỉ vai
được hỏi thì hỏi luôn cái tên mà họ đặt sau "my"/"our" hoặc trước "named"/"called"
trong các dòng của chính họ, tối đa ba tên), lamp-memory trả về các tên đó trong
`aliases` (chỉ khi được hỏi `alias`), và `remember::journal_told_up_to` coi chúng
là từ được hỏi, nên dòng nêu tên đó có chung một từ và được kể, dưới cùng giới
hạn và cùng luật. Lần tìm của căn phòng và lần `recall` của câu hỏi tổng quát không
bao giờ gửi nó. Một lamp-memory cũ hơn từ chối `alias` thì được hỏi lại không có
nó (`send_with_stem`). Replay không gọi model trên bản 19938 (số điểm trong memory-builder
`bench-offline/batch/follow-alias/scores.txt`; memory-builder
`bench-offline/runs/U19938` tắt so với `U19938a` bật: 13 chủ đèn ON của đêm 1211,
n = 302 lượt, mọi lượt đã chạy; `V19938` so với `V19938a`: 16 chủ đèn của 1208m,
n = 350 lượt; 12/12):
dòng ref được kể từ 204/276 lên 209/276 (U) và từ 236/317 lên 242/317 (V). Trên bench
không mất dòng ref nào, nhưng không phải chỉ nối thêm: dòng của bản gốc bị bỏ ra ở
21/302 lượt (U) và 26/350 lượt (V), và 4/5 (U) và 6/6 (V) câu tăng ref không
phải chỉ nối thêm vào sau (memory-builder `bench-offline/batch/`, `batchcmp.py`
trên `TB0a` so với `TBal`: các công tắc của nhánh gốc 518dda3de5 cộng công tắc
này, n = 302 / 350 lượt, 13/12). Rủi ro: tên được đọc như một từ được hỏi làm
nhiều dòng hơn có chung một từ, nên chúng chiếm các chỗ của `most` và có thể đẩy
một dòng ref ra ở giới hạn. Khi bật mọi công tắc của lô (`TB0d` so với `TB10a` và `TB10b`, binary của 9272c81b1b, `scores-tb10.txt`, giống hệt trên binary của 58cf4fc5e2, `scores-tb9.txt`, và trên binary của bbc36ce349, `TB11a` và `TB11b`, `scores-tb11.txt`; gốc so với gốc và đầu so với đầu khác nhau ở 0 lượt),
dòng của bản gốc bị bỏ ra ở 141/302 và 161/350 lượt, phần lớn do câu nghe được
của lần tìm theo nghĩa xếp lại thứ hạng. Trên bản 19938, tính trên mọi lượt đã chạy (`batchcmp.py` và `sentence/lat.py`;
n = 302 (U) và 350 (V)): số dòng kể mỗi lượt 4,92 lên 4,96 (U) và 4,92 lên 4,97
(V); byte kể mỗi lượt trung bình 303 lên 307 (U) và 304 lên 310 (V); thời gian tìm
p50/p90 20/22 thành 20/21 ms (U) và 19/22 thành 19/22 ms (V).
Kho của bench có 75 đến 494 dòng gieo mỗi chủ đèn (`seed.tsv` của mỗi lần chạy).
lamp-memory đọc các tên một lần mỗi lần tìm (tối đa 400 dòng), dùng cho cả việc mở
rộng lẫn câu trả lời `aliases`, và không bao giờ đọc khi không có `alias`. Trên kho
cỡ thật của đèn (memory-builder `bench-offline/batch/store-size/results-tb10-told_alias.txt`;
binary của 9272c81b1b; cùng kho và câu hỏi của hàng follow, `LAMP_MEMORY_TOLD_ALIAS`
tắt so với bật, n = 138 câu mỗi nhánh), lần tìm của chính họ mất p50/p90
57/70 → 59/72 ms (30 ngày) và 140/159 → 143/160 ms (180 ngày); so từng câu (n = 134)
thêm p50 +2 / p90 +4 / tối đa +18 ms và p50 +1 / p90 +8 / tối đa +25 ms; binary của
58cf4fc5e2, đọc các tên hai lần, thêm +2 / +4 / +19 và +4 / +17 / +64 ms
(`results-tb9-told_alias.txt`), chênh lệch nằm trong độ nhiễu của Studio giữa các lần
chạy; chưa đo trên phần cứng đèn. Chưa phủ: vai không
dòng nào của họ đặt tên ("my friend" mà không có "my friend X"), loài được gọi khác
đi ("dog" với "our greyhound Comet"), và dòng không nêu tên ("he only eats
crickets"). Khi tắt, yêu cầu và các dòng kể của giọng nói y như trước, từng byte.
lamp-memory không có công tắc: nó nay luôn trả `aliases` cho mọi `search` có
`alias`, nên "từng byte" chỉ đúng ở phía giọng nói; một `recall` có `alias` (khi
bật `LAMP_MEMORY_LOOKUP_FOCUS`) được mở rộng bằng các tên nhưng không trả `aliases`.
Kiểm thử:
`remember::tests::a_line_naming_the_name_a_role_stands_for_is_told_only_with_the_switch`,
`remember::tests::the_told_alias_switch_never_reaches_the_rooms_search`,
`the_alias_request_is_never_an_overall_asks`, `days_protocol::tests::the_alias_names_are_read_once_and_only_when_alias_is_asked`,
`days_protocol::tests::an_alias_search_finds_a_line_by_the_name_a_role_stands_for`.

## Dòng nói ngay sau và lời đổi ý của một dòng được kể (#10404, `LAMP_MEMORY_TOLD_FOLLOW`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`), chỉ có
tác dụng khi `LAMP_MEMORY_HITS_TOLD` bật và lamp-memory cùng bản build; điều phối
chỉ chuyển nó cho worker của tuyến thứ hai. Đêm 1211 (hàng ON), dòng trả lời thường
không có chung từ nào với câu hỏi: nó được nói ngay sau dòng có chung từ ("Biscuit
sợ gì?": "my dog Biscuit is a beagle" lúc 19:10, "he's terrified of thunder" lúc
19:12), hoặc là lời đổi ý ("scratch the curry, I've booked us a pottery class" sau
"I'm planning to cook her a mango curry"). Khi bật, lần tìm của chính người hỏi gửi
`follow_ms` (5 phút, `remember::FOLLOW_WITHIN_MS`) và `changes`; lamp-memory trả
kèm mỗi lượt trao đổi tìm được dòng kế tiếp của họ nói trong 5 phút (`next`,
`Days::next_said`) và lời đổi ý mới nhất về sau (`changed_by`, `Days::changed_by`:
trong 200 lượt sau nó, tối đa 30 ngày, theo `search::changes_what`: luật
`follows_up` của correction pull, hoặc "scratch the" / "change of plan(s)" đứng đầu
câu hay đầu một vế câu (không tính khi chỉ nhắc tới: "the cat tried to scratch the
sofa") và có chung
một từ chủ đề ngoài chính các từ của cue; các cue của correction pull không đổi). Rồi
`remember::journal_told_up_to` kể lời đổi ý của một dòng được kể (có chung từ) ngay
trước nó, đánh dấu là cái còn đúng (`remember::TOLD_CURRENT_MARK`; một lời đổi ý đã được kể
ở dưới dòng đó thì được dời lên), và dòng kế tiếp
ngay sau nó; dòng có chung từ nhưng bị giới hạn cắt thì lời đổi ý của nó được kể sau
các dòng kể, cũng được đánh dấu, và được chọn trước mọi dòng kế tiếp; thêm tối đa
`remember::FOLLOW_MOST` (2) dòng mỗi lượt, mỗi dòng chỉ khi tổng chữ của các dòng kể
vẫn trong `most` dòng `HIT_CHARS` (160) ký tự (3 dòng, 6 dòng khi có
`LAMP_MEMORY_LOOKUP_FOCUS`, ít hơn khi dòng của căn phòng chiếm chỗ; đếm theo ký tự,
nên một dòng tiếng Việt không tốn chỗ hơn một dòng tiếng Anh; các dòng mà
`LAMP_MEMORY_TOLD_MEANING_FILL` lấp không được tính vào đó, nên khi bật cả hai công
tắc, chữ kể có thể vượt `most` x 160 ký tự tới 2 x 160), thêm vào sau các dòng
mà `remember::journal_told_up_to` kể khi tắt trong câu trả lời đó, không bao giờ
thế chỗ một dòng nào. Dòng thêm giữ
mọi luật của dòng tìm được (cửa sổ ngày, khoảng ngày được hỏi, cuộc trò chuyện đang diễn ra,
không nói lại một điều đã giữ vừa được kể, dòng riêng tư của chính họ chỉ khi
`LAMP_MEMORY_TOLD_OWN_PRIVATE`) và không bao giờ là dòng chứa bí mật; dòng thêm không lấy chỗ
nào của dòng căn phòng (`HitsCount::linked`), và lamp-memory tính `next`, `changed_by` vào
`max_bytes` của lần tìm, bỏ dòng không vừa, và chỉ trả cho lần tìm của một người được biết. Không bao giờ cho lần tìm của căn phòng hay `recall` của câu hỏi tổng quát.
Một lamp-memory cũ hơn từ chối các trường này thì được hỏi lại không có chúng
(`send_with_stem`).
Replay không gọi model trên Mac Studio, không phải phần cứng đèn (memory-builder `bench-offline/runs/W0`/`W7`, `X0`/`X7`, `O0`/`O7`, lamp-voice eb683ed050 có và không có switch, 13/12; các số đếm, thời gian và số lần tìm của căn phòng dưới đây có trong `bench-offline/batch/follow-alias/scores.txt`, do `score.sh` của nó tạo): dòng ref được kể 204/276 lên 215/276 trên 13 chủ đèn ON đêm 1211 (n = 302 lượt, mọi lượt đã chạy; không mất ref nào; cả 11 câu tăng đều chỉ nối thêm; dòng kể của bản gốc bị bỏ ở 0/302 lượt), 235/317 lên 244/317 trên 16 chủ đèn 1208m (n = 350 lượt; mất 1 ref, june-a17.p3; 7 trên 10 câu tăng chỉ nối thêm; dòng kể của bản gốc bị bỏ ở 13/350 lượt, qua thứ hạng: sau khi các lượt trước kể và liên kết thêm dòng, chính lần tìm xếp chúng thấp hơn, ref của june-a17.p3 thứ 10 thay vì thứ 4), 16/21 lên 17/21 với oswin (23 lượt) (`batch/batchcmp.py` trên từng cặp). `X0` (eb683ed050, tắt switch) là một bản gốc cũ hơn 518dda3de5, nên số ref của 1208m là 235 chứ không phải 236 của nhánh gốc: so với `TB0c` nó mất dòng của bản gốc ở 11 và xếp lại thứ tự ở 4 trên 350 lượt V (june-a17.p3 được, mara-a18.p1 và ottilie-a30.p1 mất), còn `W0` khác nó ở 0 trên 302 lượt U; trong 7 câu nhắm tới, mara-a09, priscilla-a55, thaddeus-a55, linus-a11 và oswin-a11 được kể, còn linus-a09 (dòng cha chỉ được kể theo nghĩa) và wren-a11 (chưa kiểm chứng: dòng cũ "I'm planning to cook her a mango curry" có vẻ không nằm trong các dòng có chung từ, có thể do luật kept-thing) thì chưa; lần tìm của căn phòng vẫn được hỏi ở số lượt như khi tắt (177/302, 201/350, 13/23); số dòng kể mỗi lượt 4,92 lên 6,27 (U) và 4,92 lên 6,25 (V), byte kể mỗi lượt trung bình 303 lên 367 (U) và 304 lên 369 (V), tối đa 802 và 622; thời gian tìm p50/p90 20/23 lên 27/29 ms (U) và 30/43 thành 27/31 ms (V); lần tìm của chính họ lâu nhất 28 lên 50 ms (U) và 53 thành 47 ms (V) (`sentence/lat.py`; tải của Studio thay đổi giữa các lần chạy: một lần chạy khác của cùng binary khi bật switch, `runs/X6` so với `X0`, đo được 53 lên 82 ms trên V). Trên kho cỡ thật của đèn (memory-builder `bench-offline/batch/store-size/`, `store_size.py`, `results-tb10.txt`; binary của 9272c81b1b trên Mac Studio, không phải phần cứng đèn; 3 chủ của 1208m, dòng của chính họ cộng dòng của các chủ khác: 3.084-3.477 dòng trong 30 ngày với keep 30 như sản phẩm, và 9.084-9.477 dòng trong 180 ngày với keep 180, mức thử nặng; cùng kho và cùng câu hỏi khi tắt và khi bật, mỗi nhánh hai lần, n = 138 câu mỗi nhánh, 13/12), lần tìm của chính họ, tắt → bật, mất p50/p90 42/59 → 62/81 ms (30 ngày) và 139/157 → 157/179 ms (180 ngày); so từng câu (n = 134, các câu có lần tìm của chính họ ở cả hai nhánh), công tắc thêm p50 +21 / p90 +30 / tối đa +44 ms và p50 +21 / p90 +29 / tối đa +42 ms (một lần chạy trước trên binary của 58cf4fc5e2, `results-tb9.txt`, đo được p50 khi tắt 38 và 109 ms và thêm p50 +21 ở cả hai: tải của Studio thay đổi giữa các lần chạy): `changed_by` của mỗi lượt trao đổi tìm được đọc tới 200 dòng sau nó, 20 dòng tìm được khi có `LAMP_MEMORY_HITS_PLACES_20`. Không lần tìm nào bị cắt (`journal_cut` lớn hơn 0 ở 0 trên 138 câu mỗi nhánh); toàn bộ thời gian tìm gợi ý của lượt vượt 400 ms ở 2 (tắt) và 1 (bật) trên 138 câu với 30 ngày, và 4 trên 138 câu ở mỗi nhánh với 180 ngày (lâu nhất 442 khi tắt, 490 khi bật). Thời gian thêm trên phần cứng đèn chưa đo. Chưa phủ: dòng kế tiếp nói sau hơn 5 phút, dòng cha chỉ được kể theo nghĩa
(linus-a09), lời đổi ý của một dòng không nằm trong các dòng có chung từ (wren-a11,
chưa rõ nguyên nhân), lời đổi ý không có cue. Khi tắt, mọi thứ y như trước. Kiểm thử:
`remember::tests::a_told_lines_next_line_is_told_after_it_only_with_the_switch`,
`a_change_of_a_told_line_is_told_before_it_only_with_the_switch`,
`a_change_of_a_line_the_cap_cut_is_told_after_the_cap_with_the_switch`,
`follow_lines_stop_at_follow_most_and_at_the_byte_bound`, `a_cut_lines_change_is_told_only_within_the_byte_bound`,
`a_linked_line_keeps_a_found_lines_rules`, `follow_lines_are_theirs_only_never_the_rooms_or_an_overall_asks`,
`the_follow_request_needs_the_told_switch_and_no_overall_ask`, `a_search_with_follow_an_older_memory_refuses_is_asked_again_without_it`,
`follow_lines_take_no_place_of_the_rooms_lines`, `a_second_pass_keeps_the_rooms_ids_apart_from_their_linked_lines`, `a_change_of_a_cut_line_sharing_no_word_is_never_told`, `the_follow_bound_counts_characters_not_bytes`,
`days::tests::a_next_line_and_a_change_are_the_askers_own_active_lines`,
`days_protocol::tests::linked_lines_count_in_max_bytes_and_never_the_rooms`,
`days_protocol::tests::a_search_with_follow_says_their_next_line_said_just_after`,
`a_search_with_changes_says_a_found_lines_later_change`, `search::changes_what_tests`.

## Cái nhìn bị tiếng ồn chen ngang (#9684, #9756, #9896, `LAMP_LOOK_OUTLASTS_WORDLESS`, `LAMP_LOOK_CARRIES_STILL`, `LAMP_LOOK_ANSWER_OUTLASTS`)

Cả ba tắt trừ khi đặt đúng `on`, và được bật trong unit sản phẩm
(`deploy/product/lamp-voice.service`) từ lần bật tính năng nhìn (#10030, xem
mục cuối); chỉ dùng trên tuyến thứ hai.

- `LAMP_LOOK_OUTLASTS_WORDLESS`: khi đèn đã nói "Let me look." mà một tiếng ồn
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
- `LAMP_LOOK_ANSWER_OUTLASTS` (chỉ cùng `LAMP_LOOK_OUTLASTS_WORDLESS` và một
  cái nhìn đầy đủ, tức socket của mắt `LAMP_EYES_PERMIT_SOCKET`): khi ảnh tĩnh đã đi cùng lượt nhìn mà một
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
- `LAMP_LOOK_CARRIES_STILL` (chỉ cùng công tắc trên): một câu có chữ nói ra khi
  cái nhìn đang được giữ có thể mang theo ảnh tĩnh của cái nhìn đó, chỉ khi
  điều phối viên vẫn giữ nó lúc câu bắt đầu (`LookHeld`) và cùng phạm vi bộ
  nhớ. Khi bật `LAMP_LOOK_SAYS_CANT_TELL`, ảnh tĩnh được mang theo cũng kèm lời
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

## Cái nhìn nói rõ điều nó không chắc (#9823, `LAMP_LOOK_SAYS_CANT_TELL`)

Tắt trừ khi đặt đúng `on`. Chỉ truyền cho worker của tuyến thứ hai
(`process::second_route_worker_environment`), và chỉ có tác dụng cùng một cái
nhìn đầy đủ (socket của mắt, `LAMP_EYES_PERMIT_SOCKET`); không có cái nhìn đầy đủ thì công
tắc không làm gì. Khi bật, mỗi lượt nhìn của chính tuyến thứ hai có ảnh (do lời
gọi `take_a_look`, hoặc do lời của đèn tự bắt đầu cái nhìn; không bao giờ là
cái nhìn tìm kiếm của một kỹ năng) kết thúc bằng một ghi chú
(`look_told::CANT_TELL_NOTE`): chỉ gọi tên một vật khi thấy đủ rõ để chắc
chắn; khi bị lóa, gợn sóng, mờ, phản chiếu hay chỉ thấy một phần thì nói nó
trông giống gì và rằng mình không chắc; và nói trước, rõ ràng, điều mình hoàn
toàn không nhận ra. Khi người dùng đã nói vật đó là gì (`LAMP_LOOK_TOLD`), ghi
chú là `look_told::CANT_TELL_NOTE_TOLD`: nói trước điều không nhận ra, rồi
rằng nó có thể là thứ họ nói. Ảnh tĩnh được một câu mang theo
(`LAMP_LOOK_CARRIES_STILL`) cũng kèm ghi chú này, sau các ghi chú của cái nhìn
và trước ghi chú mang theo. Tắt thì lời gửi cho mô hình giữ nguyên từng chữ
như trước. Chi tiết ở [danh mục tiếng Anh](../switches.md).

## Con số đọc trên ảnh (#9900, `LAMP_LOOK_FIGURES_SEEN`, cùng `LAMP_LIVE_FACT_CHECKED`)

- `LAMP_LIVE_FACT_CHECKED`: tắt trừ khi đặt đúng `on`; chỉ truyền cho worker
  của tuyến thứ hai. Mỗi câu trả lời được xét theo chính lời của nó: một câu
  nói ra một con số "sống" (giá, tiền tệ, đơn vị vàng, nhiệt độ hay gió cạnh
  một từ thời tiết, phần trăm hay điểm cạnh một từ thị trường, tỷ số…) mà
  không có lần tra cứu nào trong lượt xác nhận thì không được nói ra. Nếu vòng
  đó chưa gọi gì, mô hình được hỏi lại một lần với việc tra cứu bắt buộc
  (`weather` hoặc `web_search`); không được nữa thì đèn nói "Sorry, I couldn't
  look that up just now." (`live_fact::COULD_NOT_LINE`).
- `LAMP_LOOK_FIGURES_SEEN`: tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng
  `LAMP_LIVE_FACT_CHECKED=on` (không có thì worker báo và không đổi gì); chỉ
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

## Câu hỏi về vật trước mặt buộc phải nhìn (#9903, `LAMP_LOOK_ASKED_FORCED`)

Tắt trừ khi đặt đúng `on`; chỉ truyền cho worker của tuyến thứ hai, và chỉ có
tác dụng với cái nhìn bằng lời gọi (socket của mắt, `LAMP_EYES_PERMIT_SOCKET`; không có thì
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
có thể là tên đèn bị nghe nhầm chỉ được bỏ qua khi lamp-name nghe thấy tên lúc
câu bắt đầu, hoặc khi câu gọi đúng tên đèn; không bao giờ bỏ qua một từ gọi
người ("Mom,", "Kids,") hay một tên người cũng là tên thay thế ("Hey, man,",
"Hey, Lynn,") nếu lamp-name không nghe thấy tên. Một câu mang theo ảnh tĩnh
của cái nhìn đang được giữ (`LAMP_LOOK_CARRIES_STILL`) được trả lời từ ảnh đó
và không bao giờ bị buộc nhìn, dù lời của nó là gì. Câu trả lời chỉ hứa sẽ
nhìn ("I'll look.") mà không gọi hàm thì để như trước, có chủ ý. Tắt thì
không buộc gì và không có `tool_choice` nào được gửi. Chi tiết ở
[danh mục tiếng Anh](../switches.md).

## Cái nhìn chờ lâu hơn (#9930, `LAMP_LOOK_WAITS_LONGER`)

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
trả lời của cái nhìn, nên với `LAMP_LOOK_ANSWER_OUTLASTS` một câu cắt ngang
lượt nhìn sau riêng câu chờ đó vẫn để cái nhìn được giữ lại
(`coordinator::Reply::answer_played`); chưa có đoạn dựng sẵn thì lời của nó đi
qua giọng nói và được tính là đã phát. Tắt thì cái nhìn kết thúc ở 5 s như
trước. Chi tiết ở [danh mục tiếng Anh](../switches.md).

## Câu hỏi bị nghe méo vẫn là câu hỏi về vật trước mặt (#9680, `LAMP_LOOK_ODD_WORDS`)

Tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng `LAMP_LOOK_ASKED_ABOUT=on`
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
`LAMP_LOOK_ASKED_ABOUT`, thì mô tả giữ nguyên từng byte như trước.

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
thiện trên đèn. Khi bật cùng `LAMP_LOOK_SAYS_AT_ONCE`, bộ thử nhìn trên lamp-6baf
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

## "Let me look." được nói ngay khi lượt hỏi bắt đầu (#9680, `LAMP_LOOK_SAYS_AT_ONCE`)

Tắt trừ khi đặt đúng `on`, và chỉ có tác dụng cùng `LAMP_LOOK_ASKED_FORCED=on`
và cái nhìn bằng lời gọi hàm (socket của mắt, `LAMP_EYES_PERMIT_SOCKET`; thiếu công tắc ép
nhìn thì worker ghi lại và không đổi gì); chỉ truyền cho worker của tuyến thứ
hai (`process::second_route_worker_environment`); bộ điều phối chỉ làm theo
những gì tuyến đó báo (`ProviderOutput::LookAtOnce`), không bao giờ đọc công
tắc. Unit sản phẩm bật nó (#9680, xem mục cuối). Khi bật, một câu nói của người mà lượt chat đầu tiên bị công tắc ép phải
gọi `take_a_look` (`Services::forced` trên các tin nhắn của lượt 1, cùng phép
đọc mà dòng journal của lượt 1 dùng) sẽ nghe `second_provider::LOOKING`
("Let me look.", theo ngôn ngữ của chủ) ngay khi lượt đó được gửi đi, một lần
mỗi lượt: từ đoạn âm thanh đã dựng sẵn khi có (`FixedClips`, dựng sẵn khi công
tắc bật, như "Still looking." của `LAMP_LOOK_WAITS_LONGER`), nếu không thì qua
giọng nói. Lời gọi của mô hình vẫn diễn ra như trước (ảnh tĩnh, lượt nhìn, câu
trả lời), và câu "Let me look." mà tuyến vẫn nói sau lời gọi không được nói nữa.
Không bao giờ nói hai lần: toàn bộ lời của chính lượt đó bị giữ lại, không nói
và không lưu, như một lượt đã mở đầu bằng câu nhìn dưới
`LAMP_LOOK_BEFORE_WORDS` (`look_first::LookFirst::said_already`), dù công tắc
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
`LAMP_LOOK_BEFORE_WORDS` đọc nó): lượt nhìn mở đầu bằng câu nhìn bằng ngôn ngữ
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
được giữ ngay khi câu đó được nói, trước mọi lời gọi (cùng `LAMP_LOOK_TOLD`
hay `LAMP_LOOK_KEPT_WITH_ASK`; không có tham số, lời của người là câu hỏi;
`second_provider::look_asked_at_once`), nên một câu chen vào trước lời gọi của
lượt 1 sẽ gác cái nhìn lại như với cái nhìn đã gọi
(`LAMP_LOOK_OUTLASTS_WORDLESS`), và với `LAMP_LOOK_CARRIES_STILL` thì mang ảnh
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
gì; hay câu đó chưa bật, chưa dựng sẵn hay chưa đến lúc, như câu không trả lời
được trong `DOWN_LINE_EVERY` sau lần trước), đèn nói `COULD_NOT_LOOK` ("I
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
phần giữ lời được gắn `(LAMP_LOOK_SAYS_AT_ONCE)` cho lượt mà câu nhìn được nói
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
`LAMP_LOOK_ODD_WORDS`, bộ thử nhìn trên lamp-6baf ngày 11 Dec 06:11 (100 cảnh):
trung vị từ cuối câu hỏi tới âm thanh đầu tiên 2,14 s, p95 5,14 s (n=97), so
với 4,05 s lúc 04:37 khi chưa bật nó
([verification/look-odd-words-lamp-20261211](../verification/look-odd-words-lamp-20261211/README.md));
"Let me look." là âm thanh đầu tiên ở 85 cảnh, trung vị 2,09 s; nhìn khi cần
nhìn 84 trên 86; thư mục của lần chạy:
[verification/look-says-at-once-lamp-20261211](../verification/look-says-at-once-lamp-20261211/README.md). Chi tiết ở
[danh mục tiếng Anh](../switches.md).

## Ảnh của cái nhìn lấy từ `camera/image` (#10152, luôn bật từ #10242, không có công tắc)

Theo quy tắc của chủ sản phẩm (#10152): chỉ lamp-eyes mở camera và nói từng
khung hình trên `camera/image`; mọi chương trình khác lấy ảnh từ topic đó,
không theo đường riêng nào khác. Theo quy tắc mới (Queue #9075): không có công
tắc bật/tắt mới cho một hành vi; thay đổi được bật sẵn trong sản phẩm ngay
trong PR thêm nó. Vì vậy #10242 không còn `LAMP_LOOK_FROM_TOPIC`: ảnh của mỗi
lần nhìn ("take a look") luôn lấy từ `camera/image`.

Đã bỏ khỏi giọng nói: lời hỏi `{"look_full":ID}` gửi tới mắt, và việc đọc tệp
ảnh tĩnh của mắt (`LAMP_EYES_FULL_LOOK_FILE`) cùng tệp sight của mắt
(`LAMP_EYES_LOOK_FILE`) cho cái nhìn; hai biến môi trường này không còn, và
unit sản phẩm không đặt chúng nữa. Đèn nhìn khi giọng nói được cho mắt
(`LAMP_EYES_PERMIT_SOCKET`, `sight::looks`); worker được chạy với
`--eyes-look /run/lampos-voice/look.jpg --eyes-look-full`. Trên đèn ảo,
giọng nói được build với tính năng `sim-paths` (không bao giờ có trong bản
build sản phẩm) giữ ảnh tĩnh và đọc khung hình của mắt dưới thư mục mà
`LAMP_SIM_RUN_DIR` chỉ ra, thay cho `/run` (`look_topic::still_file`,
`look_topic::eyes_image`; lamp-sim đặt nó là `DIR/run`), nơi mắt thay thế của
lamp-sim nói các khung `camera/image` từ ảnh camera của nó bằng chính mã của
mắt (simulator-lamp.md, "Take a look"). Một `LAMP_SIM_RUN_DIR` không được
nhận sẽ được ghi một lần vào nhật ký lúc bộ giữ ảnh khởi động
(`look_topic::say_sim_run`): bản build `sim-paths` ghi thư mục bị từ chối
(không tuyệt đối, có `..`, hoặc đường dẫn dài quá 200 byte) cùng các đường
dẫn dưới `/run` được dùng thay; bản build khác ghi rằng biến này bị bỏ qua.
Sau đó đã bỏ khỏi mắt (#10152): ảnh tĩnh riêng của mắt cho cái nhìn. Lời hỏi
`{"look_full":ID}` (hay `{"look_full":ID,"side":N}`) trên socket permit của
mắt không còn hỏi gì (bị bỏ qua); `--full-look-file PATH` và
`--full-look-movement on|off`, mà các unit cũ còn truyền, mỗi cái được nhận
một lần rồi bỏ qua, kèm một dòng nhật ký lúc khởi động; mắt không còn ghi
`/run/lampos-eyes/look.jpg` hay `/run/lampos-eyes/full-look.jpg`.
`lamp-eyes --full-look 1280x960` (của sản phẩm) tự nó đặt cỡ của camera: khung
`camera/image`, tức ảnh của cái nhìn. Bỏ khỏi giọng nói cùng lúc:
`LAMP_LOOK_FULL_SIDE`, công tắc đặt cạnh ảnh tĩnh của mọi cái nhìn và chỉ có
tác dụng với ảnh tĩnh của mắt; unit nào còn đặt nó thì không thay đổi gì.
Vẫn giữ, để làm tiếp theo quy tắc topic: `LAMP_EYES_SIGHT_FILE` (ảnh gửi kèm
khi người bắt đầu nói, sản phẩm không bật), và tệp sight của mắt
(`/run/lampos-eyes/sight.jpg`, còn phần khác đọc) cùng
`tools/played/full-look-row.sh`, công cụ đo chi phí `--sight-from-look` của
tệp đó; `look = { side = N }` của skill (không được làm, nhật ký ghi rằng có
hỏi một cạnh).

Khi đèn hỏi ảnh tĩnh (cùng các thời điểm như trước), một luồng của giọng nói
(`look_topic::TopicLook`, đăng ký `camera/image` với tên `voice_look` chỉ
trong lúc một lần nhìn đang chờ khung hình) chờ đầu đèn đứng yên theo đúng quy
tắc của mắt (`lamp_msgs::head_settle`, đọc `body/joint_states` cùng mỗi khung
hình đến, 25 lần mỗi giây, và mỗi 50 ms khi không có khung; không có thân đèn
trên bus thì không chờ), rồi giữ khung hình đầu tiên được **chụp** sau lúc đầu
đứng yên: chính khung của camera (MJPEG 1280 x 960, trung vị 136 KB), giữ
nguyên khi vừa giới hạn byte, còn khi quá lớn thì được giải mã, mã hóa lại và
thu nhỏ dần cho đến khi vừa (1,6% trong 25.739 khung đã ghi), không bao giờ bị
từ chối chỉ vì kích thước; gắn id của lần hỏi (`look_topic::tagged`), lưu ở
`/run/lampos-voice/look.jpg` (0600, thời gian của tệp là lúc chụp). Một khung
chỉ được lấy khi tin nhắn do `eyes` nói, chưa hết hạn, trỏ đúng
`/run/lampos-eyes-image/camera.jpg`, được chụp sau lần hỏi, sau lúc đầu đứng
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

Unit sản phẩm: `lamp-voice.service` không còn ẩn thư mục ảnh của mắt
(`InaccessiblePaths=-/run/lampos-eyes-image`, #10303, được bỏ; lớp ẩn
`-/dev/ttyACM0` vẫn giữ). Mọi unit khác chạy như một phần của đèn vẫn ẩn nó,
trừ unit của mắt (ghi tệp) và của lamp-seen (đọc tệp); kiểm thử
`only_the_eyes_see_camera_images_folder` của lamp-update nay cho giọng nói đứng
cạnh lamp-seen. Về riêng tư: khi bỏ lớp ẩn, cả unit giọng nói (chạy bằng root,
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

Unit giọng nói của sản phẩm (`deploy/product/lamp-voice.service`) bật chín
công tắc của tính năng nhìn: `LAMP_LOOK_ASKED_ABOUT`, `LAMP_LOOK_ASKED_FORCED`,
`LAMP_LOOK_BEFORE_WORDS`, `LAMP_LOOK_OUTLASTS_WORDLESS`,
`LAMP_LOOK_CARRIES_STILL`, `LAMP_LOOK_ANSWER_OUTLASTS`,
`LAMP_LOOK_SAYS_CANT_TELL`, `LAMP_LOOK_FIGURES_SEEN` và
`LAMP_LOOK_WAITS_LONGER`. `LAMP_WAIT_KEEPS_ANSWER` vẫn là `on` như trước:
lần đếm riêng của `words` ("Wait.", "No." và tiếng ho trong lúc chờ câu trả
lời) chạy hai lần trên lamp-6baf ngày 10 Dec và không đạt (bản ghi của hai
lần chạy, cùng các dòng journal, ở cùng thư mục verification bên dưới:
`wait-count-20261210-2059.md` và `wait-count-20261210-2258.md`), vì chữ của tiếng
ngắn hầu như không về kịp trước khi nó được quyết định; `words` chờ bản sửa
luồng nghe chữ đó ở một PR sau.
Khi chín công tắc cùng bật, bộ thử nhìn trên lamp-6baf (100 cảnh, 9 Dec
22:56; lần chạy đó còn đặt `LAMP_WAIT_KEEPS_ANSWER=words`) trả lời đúng 64
trên 73 câu hỏi cần nhìn và chỉ 1 câu sai một cách tự tin; kết quả từng cảnh ở
[verification/look-train-lamp-6baf-20261209](../verification/look-train-lamp-6baf-20261209/README.md).
Trong mã, mỗi công tắc vẫn tắt trừ khi được đặt; muốn tắt lại trên một đèn thì
dùng một drop-in đặt `off`. Lý do và quy tắc của từng công tắc nằm ở dòng của
nó trong [danh mục tiếng Anh](../switches.md).

Sau đó unit bật thêm hai công tắc (#9680), bên cạnh chín công tắc trên:
`LAMP_LOOK_ODD_WORDS` (câu hỏi về "this" hay "these" mà tai nghe méo vẫn gọi
cái nhìn) và `LAMP_LOOK_SAYS_AT_ONCE` (câu bị công tắc ép phải nhìn nghe "Let
me look." ngay khi lượt hỏi được gửi, không phải sau lời gọi). Bằng chứng là
các lần chạy bộ thử nhìn trên lamp-6baf ngày 11 Dec: 04:37 với
`LAMP_LOOK_ODD_WORDS`
([verification/look-odd-words-lamp-20261211](../verification/look-odd-words-lamp-20261211/README.md)),
06:11 với cả hai ([verification/look-says-at-once-lamp-20261211](../verification/look-says-at-once-lamp-20261211/README.md)); số liệu của từng công tắc ở mục
riêng của nó ở trên.

## Nhật ký tra cứu bộ nhớ khi gỡ lỗi (`LAMP_MEMORY_LOOKUP_DEBUG`, #9390)

Chỉ `on` mới bật, mặc định tắt, không bao giờ bật trên đèn ở nhà; chỉ dùng cho
kit kiểm thử. Khi bật, journal ghi:

- mỗi lần tra bộ nhớ: `memory lookup op=… scope=… terms=N [h1 h2 …] limit=… ids=[…] ms=M`,
  từ khoá chỉ ở dạng băm có muối (`LAMP_MEMORY_LOOKUP_SALT`);
- mỗi lượt nói: `lamp-voice second: request N: told ids journal=[…] kept=[…]`,
  các id mục bộ nhớ đã đưa cho model;
- sau dòng đó, mỗi mục mà lượt tìm tìm thấy nhưng không kể cho model một dòng
  `lamp-voice second: request N: told drop id=… rule=…`, nêu luật đã bỏ nó
  (`remember::told_drop_lines`; luật là một trong `kind`, `noticed-no-word`,
  `noticed-private`, `conversation-going-on`, `keep-window`,
  `overall-question-or-secret`, `private`, `kept-told`, `no-shared-word`,
  `empty`, `per-day`, `meant-no-free-place`, `cap`); chỉ lượt tìm của chính
  người hỏi, không có lượt tìm của phòng; một mục rốt cuộc vẫn được kể (qua
  dòng của phòng) không bao giờ bị ghi là bỏ; khi có
  `LAMP_MEMORY_HITS_PLACES_20`, một lượt chỉ xét các chỗ đầu thì không nêu mục
  nào sau các chỗ đó;
- mỗi lần mở ghi chú phiên vào ngữ cảnh: `lamp-voice provider: note ids room=[…] theirs=[…]`
  (ghi chú của phòng, rồi của người; `remember::note_ids_line`), để bộ chấm
  tính câu trả lời lấy từ ghi chú là có căn cứ.

Chỉ id, không bao giờ có nội dung mục hay id người. Tắt thì không ghi thêm gì.
Bản đầy đủ: [switches.md](../switches.md).

## Bật hẳn: đợt 5a (11/12/2026)

Quy tắc của chủ sản phẩm ngày 11/12: tính năng ra mắt ở trạng thái bật, không
còn công tắc. Sáu công tắc sau của lamp-voice trước đây tắt trong sản phẩm, nay
luôn bật; biến môi trường của chúng không còn được đọc, nên dòng của chúng
trong [danh mục tiếng Anh](../switches.md) đã được xoá. Bộ kiểm tra phát hành đo
thay đổi này (Queue #9075). Chỗ nào mã của phần khác vẫn gọi tên (danh sách
truyền của `process`, worker thứ hai), tên được giữ cùng một hàm đọc luôn trả
về true, và không gì đọc biến đó nữa.

- **Câu nói đèn đang làm một việc với ánh sáng được kiểm tra** (trước là
  `LAMP_ACTION_CLAIM_DOING`, #7285): cùng phần kiểm tra lời nói đã làm (luôn
  bật, công tắc cũng đã bỏ), câu trả lời mà câu đầu nói đang làm một việc với ánh sáng
  ("Warming that up.") mà không có lời gọi thì bị giữ, hỏi lại một lần rồi nói
  là chưa làm.
- **Câu nói đã tắt lời nhắc sức khoẻ được kiểm tra** (trước là
  `LAMP_NUDGE_CLAIM_CHECKED`, #7878): câu nói lời nhắc đã dừng, hoãn hoặc tắt
  chỉ đứng được khi có `wellbeing_nudges` đã chạy trong lượt; nếu không, hỏi
  lại một lần rồi nói là chưa làm.
- **Tiếng chuông người dùng đã dừng thì dừng hẳn** (trước là
  `LAMP_RING_STOP_ENDS_IT`, #5258): chuông nhắc việc bị dừng bằng lời "stop",
  chạm đầu hoặc nút, sau khi đã phát một phần, được giữ lại, không reo lại
  sau 5 s; chuông bị cắt vì người nói chen vẫn reo lại một lần.
- **Một lần "yes" cho việc giao** (trước là `LAMP_TASKS_ONE_YES`, #5169): khi
  có phần tasks, giọng nói luôn truyền `--tasks-one-yes` cho worker:
  `start_agent_task` được gọi trước khi đọc lại việc.
- **Kỹ năng tạo ra phải khớp lời đã nghe** (trước là
  `LAMP_MADE_UNRELATED_REFUSED`, #7621): khi đèn dùng tiếng Anh, kỹ năng tạo
  bằng giọng nói không có từ nội dung nào chung với câu của người dùng và yêu
  cầu thì được xét bằng một lời gọi ngắn; câu trả lời "không" rõ ràng sẽ từ
  chối nó và hỏi lại người dùng.
- **Sổ đếm trong ngày** (trước là `LAMP_VOICE_DAY_TALLY`, #7347): giọng nói và
  worker thứ hai đếm, chỉ bằng con số, chi phí suy nghĩ, nghe và nói trong
  ngày, ở `/var/lib/lampOS/voice/day-tally/tally.json`. Bản build để chạy
  kiểm thử không bao giờ ghi tệp này.

## Hỏi về chính mình (#9774, `LAMP_MEMORY_ABOUT_ME_TOLD`)

Tắt trừ khi đặt đúng `on`; bật trong sản phẩm (#9774); điều phối chỉ chuyển nó
cho worker của tuyến thứ hai. Khi bật (cùng `LAMP_SECOND_MEMORY_HITS`), một
lượt nói của người đã được nhận ra mà hỏi về chính họ (khung câu hỏi
có/không "có … không" được bỏ trước: "bạn có biết gì về tôi không?" như "bạn
biết gì về tôi") ("about me", "who am
I", "sum me up", "what do you know about me", "describe me", "bạn biết gì về
tôi", "tôi là người thế nào", hoặc không còn từ nội dung nào ngoài tên của
họ) được kể, thay cho lần tìm, bản tóm tắt hằng đêm hiện tại của chính họ và
tối đa 6 điều họ đã giữ, sở thích và dòng hồ sơ (24 với
`LAMP_MEMORY_ABOUT_ME_MORE`, bật trong sản phẩm, khi số byte còn đủ), mới nhất trước, rồi tối đa 24 dòng fact và 12
dòng thread với `LAMP_MEMORY_ABOUT_ME_THREADS` của lamp-memory, bật trong sản phẩm
(mỗi loại mới nhất trước, các dòng thread bị cắt trước, rồi tới fact), trong 4.096
byte, dưới lời dẫn `remember::ABOUT_ME_NOTE` (bảo mô hình kể tên các điều cụ
thể: công việc, gia đình, thú nuôi, thú vui, kèm tên riêng, không bao giờ tóm
tắt mơ hồ hay đọc danh sách; 357 byte, trước là 216: với lời dẫn cũ "use what
fits, never list them", mô hình bỏ qua điều được hỏi ở cả hai câu của ROW
te1211e: của priscilla không nói nghề, cũng không nói con mèo Clementine dù ghi
chú có; của rafael kể gia đình mà không nói môn hoá, nữ hộ sinh hay bass), từ một yêu cầu bộ nhớ (`about_me`); một bản tóm tắt chiếm hết 4.096
byte thì không còn chỗ cho các dòng. Không bao giờ của căn phòng hay của người
khác; lượt không ai được nhận ra thì như trước (với
`LAMP_MEMORY_UNPLACED_SOLE_OWNER`, tắt trong sản phẩm, worker của tuyến thứ hai
coi chủ đèn duy nhất là đã được nhận ra, nên lượt đó được kể của chủ đèn). Tắt
thì như trước, từng byte. Các điều đã giữ trong đó được tính là đã cho xem, như
các điều đã giữ của lượt, để một lời sửa hay một lời "quên cái đó" sau đó gọi
được một dòng; dòng sở thích hay hồ sơ thì không bao giờ, vì bộ nhớ chỉ thay
một điều đã giữ. Ngày 8/12 (30 ngày, lượt 2), trong 21 tham chiếu của chủ đèn
không nằm trong lần tìm nào, 3 đến từ một câu "what do you know about me?" không
tìm gì vì không còn từ nội dung, và 3 từ một câu "sum me up" chỉ tìm "sum"
(memory-builder `score-v2/NOT-FOUND-1208.md:14-15`). ROW của đêm 1211
(bật so với tắt) quyết định có giữ bật hay không.

### Thu hẹp, và đi cùng lần tìm (`LAMP_MEMORY_ABOUT_ME_NARROW`)

Tắt trừ khi đặt đúng `on`; bật trong sản phẩm (#9774); điều phối chỉ chuyển nó
cho worker của tuyến thứ hai. Khi bật cùng `LAMP_MEMORY_ABOUT_ME_TOLD`, ghi
chú về chính mình chỉ được kể khi câu hỏi là về cả con người họ
(`remember::asks_about_me_whole`): câu nhắc tới họ (một cụm của
`ABOUT_ME_PHRASES` nguyên từ, "myself", hoặc tên của họ) và không còn từ nội
dung nào ngoài những từ đó. "Hey Lamp, are you there?" không nhắc tới ai nên
không tính; "who am I crewing for on Saturday?" có từ riêng nên vẫn tìm như
thường. Và ghi chú được kể cùng với lần tìm của lượt đó, đứng trước ghi chú
của lần tìm, không bao giờ thay cho nó; một điều đã giữ có ở cả hai thì chỉ kể
một lần, của lần tìm. Nó hỏi `about_me` rồi mới tìm, mỗi lần trong giới hạn
của lần tìm, nên lượt đó có thể chờ gấp đôi giới hạn ấy (120 ms với 60 ms của
sản phẩm) trước khi hỏi mô hình. Trên các lượt ON của corpus 1208f, ghi chú
này bật ở mọi câu "Hey Lamp, are you there?" (10 đến 39 lượt mỗi lần chạy;
memory-builder `score-v2/BOUNDS-AUDIT-1208.md:25`). Tắt thì như
`LAMP_MEMORY_ABOUT_ME_TOLD` trước đây, từng byte. ROW của đêm 1211 (bật so với
tắt) quyết định có giữ bật hay không.

## Tới 24 dòng về chính mình (#9388, `LAMP_MEMORY_ABOUT_ME_MORE`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-memory.service`, hàng
ON của art 1208m), chỉ được kể khi `LAMP_MEMORY_ABOUT_ME_TOLD` của giọng nói bật
(ở đó đang bật); lamp-memory tự đọc từ môi trường của nó lúc khởi động (`about_me_more=on` trong journal), giọng nói
không chuyển gì. `about_me` trả tối đa 24 dòng (`summaries::ABOUT_ME_MORE_LINES`)
thay cho 6, cùng thứ tự mới nhất trước, nên 6 dòng đầu giống hệt khi tắt. Giọng
nói kể các dòng còn vừa 4.096 byte (`remember::ABOUT_ME_BYTES`), nên chỉ phần
đuôi bị cắt. Mới nhất trước thì những điều người ta kể về mình đầu tiên (nghề,
gia đình, sở thích) nằm cuối: trên ba bản dump kho corpus 1208k một người có 11
tới 21 dòng như vậy, các dòng kể đầu tiên nằm ở hạng 4/5, 8, 9/10, 15/16 và 17
(memory-builder `score-v2/ABOUTME-FIX.md:46-47`); 12 dòng không bao giờ tới được
15/16. Chỗ 3.594 byte của ghi chú (3.735 trước khi lời dẫn hỏi tên từng điều cụ
thể) chứa khoảng 17 dòng 160 ký tự kèm lúc nói, và
khoảng 9 dòng bên cạnh một bản tóm tắt 1.748 byte (cỡ bản tóm tắt trên bản dump
1114, memory-builder `score-v2/FIX-9395.md:53`), nên 24 dòng chỉ tới phần đuôi
khi các dòng của người đó ngắn. Tắt thì 6 dòng, từng byte như trước.

## Cả các dòng fact và chuyện đang diễn ra (#9774, `LAMP_MEMORY_ABOUT_ME_THREADS`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-memory.service`), chỉ
được kể khi `LAMP_MEMORY_ABOUT_ME_TOLD` của giọng nói bật (ở đó đang bật);
lamp-memory tự đọc từ môi trường của nó lúc khởi động (`about_me_threads=on`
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
họ, mỗi loại mới nhất trước, sau các dòng khác, nên phần cắt 4.096 byte của
giọng nói cắt các dòng thread trước, rồi tới các dòng fact; không bao giờ là đích của một lời sửa (chỉ điều đã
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

## "next <thứ>" là thứ đó của tuần sau (#9674, `LAMP_NEXT_WEEKDAY_NEXT_WEEK`)

Tắt trừ khi đặt đúng `on`; bật trong unit sản phẩm (`lamp-voice.service`); chỉ
chuyển cho tuyến thoại thứ hai, tuyến của sản phẩm
(`process::next_weekday_worker_environment`; tuyến Gemini Live giữ 8 đến 14 ngày
và mô tả `remember` trong giới hạn 1.024 byte của Live). Khi bật,
"next <thứ>" (tiếng Anh) là thứ đó của tuần kế tiếp, tuần tính từ thứ Hai đến
Chủ nhật, cách 1 đến 13 ngày (`remember::dates::next_weekday_ahead`), giống cách
đọc "thứ <x> tuần sau". Chỉ khác với khi tắt nếu thứ được nhắc là ngày nói hoặc
sớm hơn trong tuần: nói vào thứ Năm, "next Wednesday" là 6 ngày sau (tắt: 13),
"next Thursday" 7 ngày (tắt: 14), còn "next Friday" vẫn 8 ngày; nói vào Chủ
nhật, "next Monday" là ngày hôm sau. Một quy tắc cho mọi nơi đọc nó: ngày ghi vào
dòng đã kể (`LAMP_TOLD_DATES`), vào điều được giữ (`LAMP_KEEP_DATES`) và ngày
`on` của sự việc được giữ (`remember::on::names_the_day`, `LAMP_MEMORY_EVENTS`); mô tả của `remember`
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
| `lamp-tasks` LAMP_TASKS_CODEX_DIRECT, LAMP_TASKS_CLAUDE_DIRECT | Đúng `on` (`lamp_tasks::direct::on`); tắt nếu không đặt; bật trong `lamp-tasks.service` của sản phẩm (ROW #9646/#9647 kit-9646: A/AT/AQ/B trên lamp-b028 + lamp-9adf build 19145 (11-12/12), AR trên lamp-52e6 build 19938 (13/12), [ROW của AR](https://github.com/autonomous-ai/lampOS/pull/9947#issuecomment-7664944895)); chỉ lamp-tasks đọc. Khi bật, mỗi lượt của Codex (hoặc Claude Code) là một tiến trình CLI của nó, qua chương trình lamp-update cài khi bấm cài (`/usr/local/bin/<engine>`, chỉ chạy agent bên trong `/usr/local/lib/lampos/<engine>-ns`, dựng như namespace của gateway Hermes), dưới user của lamp-tasks: việc nói trong một thư mục mới riêng của lượt trong `/var/lib/lampos-<engine>/work` (xóa khi tiến trình kết thúc, kể cả khi bị dừng), skill run trong thư mục `skill-<id>` của nó, make trong thư mục `make-...` của nó. Mọi lượt, kể cả việc nói, chỉ khi `/usr/local/bin/<engine>` là wrapper có namespace của lamp-update (`lamp_tasks::direct::fenced`, `fence_gate`); không thì phiên không sẵn sàng, `lamp_order` không đưa engine đó làm mặc định, và một make bị từ chối `not_taken` để lamp-voice tự làm skill bằng model riêng như trước; câu trả lời targets của lamp-tasks chỉ ghi `"direct":true` cho đèn khi công tắc bật và wrapper là bản có namespace, thiếu nó lamp-voice không giao make nào cho Codex hay Claude Code (`make_skill_agent::Agent::takes`), nên khi công tắc tắt một lần tạo vẫn như trước. Tắt: đường Harness như trước. Chi tiết: docs/tasks.md, [bản tiếng Việt](tasks_vi.md). | Khi Codex hoặc Claude Code là agent mặc định, đèn giao cho nó việc nói, skill run và make, luôn trong namespace riêng của nó. |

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

`lamp-eyes` luôn loại mẫu có khoảng cách giữa hai mắt lệch từ 30% so với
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

Khi chạy, `lamp-mood` luôn gửi `mood/state` cho vòng sáng và phần đầu.
Dịch vụ chỉ đọc loại biểu cảm còn hiệu lực từ `humans/seems`. Khi dữ liệu
tâm trạng hết hạn, vòng sáng và phần đầu trở về nhịp thở bình thường.
