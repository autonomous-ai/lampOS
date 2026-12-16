# Bảng điểm trải nghiệm Lamp

Dashboard tĩnh chạy cục bộ cho tám kết quả trải nghiệm của chủ sản phẩm. Toàn
bộ đội đèn và từng đèn dùng cùng tám dòng. Không cần bước build, thư viện ngoài,
thông tin đăng nhập, triển khai, truy cập đèn hay tải dữ liệu lên mạng.

Các dòng và mục tiêu được duyệt tại
[#8793](https://github.com/autonomous-ai/physical-ai/issues/8793#issuecomment-7253832078)
và [#7570](https://github.com/autonomous-ai/physical-ai/issues/7570#issuecomment-7254130351).
Xem [bản tiếng Anh](README.md).

| Kết quả | Mục tiêu | Cách đo |
|---|---|---|
| Gọi “Hey Lamp” có tác dụng | ≥95% | Số lần bắt được / 300 lời gọi đã gán nhãn, phát qua đèn |
| Im lặng khi không được gọi | ≤1 lần kích hoạt nhầm/giờ | Ít nhất một giờ quan sát hội thoại không hướng đến đèn |
| Trả lời đúng yêu cầu | ≥95% | Hành vi trong bộ kiểm thử phát hành khớp kết quả tham chiếu |
| Trả lời nhanh | Trung vị ≤1,5 giây | Kết thúc lời nói đến âm thanh đầu tiên quan sát được từ đèn |
| Nhận ra bạn | ≥90% ngày 1; ≥85% ngày 7 | Các lượt kiểm tra theo quy tắc bàn làm việc tạm thời |
| Thiết lập thành công | 100% | Xác minh hoàn tất trong năm phút, không lỗi âm thầm |
| Không nhận nhầm người | 0 đợt/12 giờ quan sát | Phát hiện hiện diện trong khoảng đã gán nhãn phòng trống |
| Phát hành | Mỗi ngày làm việc | Đã promote thành công bản stable hôm nay theo múi giờ nguồn |

Trang chính hiển thị kết quả hiện hành mới nhất, mục tiêu, ngày đo và xu hướng
có thể so sánh. Bấm một dòng để xem số đếm, thời gian, hash nguồn, phương pháp,
bản thử nghiệm và các đánh giá tính năng liên quan. Danh mục 12 nhóm với 1.733
đánh giá vẫn là **hợp đồng đánh giá dạng nháp**, không phải 1.733 tính năng đã
được đo hoặc đã đạt. Một dòng đạt không xác nhận toàn bộ tính năng bên dưới,
quyền riêng tư hay an toàn. Mỗi hợp đồng có mốc mã nguồn; cần rà soát khi tính
năng thay đổi. Công cụ này chưa cài bộ tự động theo dõi mã nguồn.

Luồng thiết lập sáu bước, mặc định tắt, có thêm 16 ca đánh giá dạng nháp, rà soát
theo [#9013 tại `2c1447d3a`](https://github.com/autonomous-ai/physical-ai/commit/2c1447d3ad368692498674722544259eb8d69233).
Các ca gồm tên tùy chọn, lời hướng dẫn phát trọn vẹn, tác dụng thực tế của kỹ
năng, xác minh khuôn mặt, khôi phục, quyền riêng tư và thời gian. Chúng bổ sung
vào hợp đồng hiện có; tám dòng, mục tiêu và 1.730 mã KR đã có không đổi. Biên nhận
phần mềm và điều kiện hình học khi thiết lập không tạo kết quả đo mới. Bản cũ
và cấu hình thử nghiệm cũ giữ nhóm đánh giá riêng; hiện diện và nhận dạng vẫn
cần quan sát tham chiếu độc lập.

Rà soát mã nguồn ngày 29 tháng 11 tại
[`fb20984dbd`](https://github.com/autonomous-ai/physical-ai/commit/fb20984dbdf39c09da929e8504a102028ddff125)
là mốc đối chiếu cho danh mục hiện tại. Sau khi bỏ `action.ask_agent`,
`app_operation.skills.write` và hai thao tác chia sẻ thông tin ghé thăm, còn
417 tính năng đăng ký, bên cạnh danh mục riêng gồm 64 mục phần cứng.
Tín hiệu mới duy nhất, `voice/turn_accounting`, thêm ba KR nháp về độ bao phủ,
độ chính xác của bằng chứng và cách ly; chưa có mục tiêu hay kết quả đo. Hai mươi
ca có phiên bản bao quát TurnRecord v2, TurnAccounting v1 và phép chiếu v1 cho app
không đổi. Các đánh giá app/bộ chấm trước đây và toàn bộ mã KR, mục tiêu đã có
được giữ nguyên. Dấu vân tay nguồn mới mô tả mốc danh mục, không xác nhận mọi
hành vi đã thay đổi kể từ mốc cũ đều đạt yêu cầu.

Hai công tắc Doctor vẫn không có trong unit sản phẩm. Bộ phát accounting lên lịch
snapshot Latest mỗi 600 giây và khi dừng có thứ tự; không bảo đảm thời hạn giao
hay lịch sử lưu giữ. Giới hạn chờ dừng một giây áp dụng cho bên gọi, không phải
thời hạn bộ phát xử lý hết hàng đợi. Thiếu snapshot, mất bản ghi, bão hòa, nhảy
đồng hồ và việc còn chờ khiến độ bao phủ chưa xác định. Hoàn tất phần mềm khác
với nội dung đúng hay âm thanh thực tế; thời gian từ quyết định kết thúc lời nói
đến ghi vào loa không điền vào dòng độ trễ âm thanh. App nhận 17 trường dữ liệu cũ
cùng `ev` (tổng cộng 18), không nhận định danh v2 hay accounting. Danh mục không thêm
bộ đọc bus, bộ lưu, bộ nhập, công tắc thu thập hoặc chức năng tải lên.

## Mở cục bộ

```sh
cd os/tools/fleet-health
python3 -m http.server 8766 --bind 127.0.0.1
```

Mở `http://127.0.0.1:8766/`. Trang đọc `data/local/dashboard.json` nếu có.
Checkout chưa có dữ liệu vẫn hiển thị tám dòng và các mục tiêu. Có thể mở
`index.html` bằng `file://`, chọn **Open health JSON** hoặc **Data → Open health
JSON**. Tệp chỉ được đọc trên máy, không tải lên mạng. Có giao diện sáng, tối
và bố cục xếp dọc trên màn hình hẹp.

Yêu cầu mở tệp mới nhất quyết định kết quả và thông báo tải tiếp theo, kể cả
khi tải ban đầu hoặc tệp trước đó hoàn tất muộn hơn. Tệp bị từ chối giữ nguyên
dữ liệu đang hiển thị; không khôi phục một lần tải cũ còn đang chờ.

`data/local/` và `local-review.html` được git bỏ qua. Không commit dữ liệu đèn
thật, phản hồi API, khóa, journal, bản ghi hội thoại hoặc ảnh riêng tư. Chỉ bind
loopback khi duyệt cục bộ. Mã nguồn không có khóa backend hay adapter API trực
tiếp. Tích hợp backend, lịch thu thập và hosting là phần việc riêng; trang này
không tự tạo bộ ghi ban đêm trên đèn.

## Nhập số liệu tổng hợp

```sh
node import_measurements.mjs /private/path/measurements.json /private/path/dashboard.json
node import_measurements.mjs /private/path/next-measurements.json
```

Dashboard tùy chọn cung cấp danh sách đèn và bằng chứng đã được lọc. Những lần
sau mặc định dùng bản cục bộ hiện có. CLI chỉ ghi `data/local/dashboard.json`,
thay tệp nguyên tử với quyền `0600`. Hai tệp đầu vào và kết quả đều tối đa
24 MiB. Không truy cập mạng hoặc SSH. Nhập lại cùng bản đo không tạo bản sao;
cùng metric/đèn/ID nhưng dữ kiện khác nhau sẽ từ chối toàn bộ lần nhập, giữ
nguyên tệp trước đó. Thông báo từ chối nhập không in nội dung bị từ chối hay
đường dẫn riêng tư, kể cả JSON sai cú pháp. Gọi CLI qua liên kết tệp vẫn thực
hiện cùng kiểm tra và trả cùng mã lỗi. Xem [DATA_FORMAT_vi.md](DATA_FORMAT_vi.md).

Nhà sản xuất dữ liệu phải rút journal/hội thoại riêng tư thành số và enum tại
nguồn được phép trước khi truyền đi. Bộ kiểm tra trên trình duyệt là lớp bảo vệ
bổ sung, không chứng minh nhãn tham chiếu đúng, đồng hồ đáng tin hoặc quan sát
liên tục. ID đèn, build và cohort cố định là metadata cục bộ, không phải danh
tính người.

## Đọc journal thiết lập và hiện diện

Hai công cụ tạo dữ liệu cục bộ đọc các bản xuất `journalctl -o short-iso-precise`
hoặc JSON-lines đã được lưu, gồm cả định dạng `posttrial/journal-*` của bộ thử
thiết lập:

```sh
node collect_setup_journal.mjs JOURNAL CONTEXT.json
# Với receipt đã niêm phong của Tests và setupReceiptSha256 trong context:
node collect_setup_journal.mjs JOURNAL CONTEXT.json RUN_RECORDS.json
node collect_ghosts_journal.mjs JOURNAL CONTEXT.json
# Import the generated measurements.json with the existing importer:
node import_measurements.mjs data/local/journals/GENERATED/measurements.json
```

Context đóng trong [DATA_FORMAT_vi.md](DATA_FORMAT_vi.md) gắn với đúng một
SHA-256 của journal, đèn/build/cohort, đồng hồ nguồn và cửa sổ UTC được yêu cầu.
Chọn một bản xuất đầy đủ; không nối các bản sao chồng lấn của bộ thử.
Chỉ chạy trên tệp cục bộ đã lưu mà bạn được phép đọc, hoặc tại nguồn được phép.
Không sao chép journal, lời nói, hostname, PID, chiều cao khuôn mặt, chi tiết
lỗi hay đường dẫn đầu vào riêng tư vào đầu ra. Cả hai công cụ đều không thực
hiện thao tác SSH, mạng, dịch vụ, camera hay dashboard.

Khi không có bằng chứng bổ sung, đây là **dữ liệu chẩn đoán journal, không
phải điểm kết quả đủ điều kiện**. Journal thiết lập thiếu danh sách đầy đủ
mọi lần đã bắt đầu và ranh giới hoàn tất đã xác minh; `noted`, chuyển cho
client và broker xác nhận không phải là thành công. Số cơ hội *đã biết*
bằng không và bản ghi vẫn chưa hoàn tất; không khẳng định chưa ai thử.

Bộ đọc hiện diện gộp các dấu mốc chuyển sang có người liên tiếp cách nhau
không quá 60 giây, tính cả nguyên nhân mặt và giọng nói, đếm riêng nguyên
nhân chưa rõ. Log từng khung hình có mặt và welcome-back không phải đợt mới.
Journal im lặng đơn thuần có thời lượng null và không thể đạt mục tiêu.
Đối tượng `evidence` đóng, không bắt buộc, bổ sung cửa sổ phòng trống được
người vận hành xác nhận, ánh sáng và bằng chứng phạm vi camera/dịch vụ/journal.
Chỉ tính giờ trọn vẹn có phòng trống, đủ sáng và được quan sát đầy đủ. Mỗi
giờ bắt đầu từ đầu cửa sổ có nhãn; phần giờ lẻ, tối, ánh sáng chưa rõ và
khoảng trống vẫn là chẩn đoán. Khởi động lại dịch vụ, gián đoạn camera hoặc
đổi PID loại các giờ bị ảnh hưởng. Các cửa sổ hợp lệ riêng biệt có thể cộng
đủ chín giờ; không gộp đợt qua khoảng không quan sát. Bản đo giữ chính xác
`exposureWindows`, nên các đèn có thời gian thực quan sát khác nhau không
được gộp dù cùng ngày bắt đầu/kết thúc bên ngoài.

Receipt là xác nhận của người vận hành được gắn bằng SHA-256; công cụ không
kiểm chứng độc lập nội dung receipt. Không suy phạm vi quan sát từ im lặng,
mốc đầu/cuối journal hoặc đồng hồ máy nhập. Hash nguồn không khớp bị từ chối.
Dòng không phân tích được hoặc thiếu xuống dòng cuối, đồng hồ đi lùi, đổi
boot, thông báo mất dòng journal và bản xuất không có sẵn đều ngăn đủ điều kiện.
ID boot JSON chỉ được so sánh tạm thời; chỉ giữ số lần thay đổi. Nhập vào
dashboard vẫn là thao tác riêng, có chủ ý.

Với thiết lập, đối số thứ ba không bắt buộc nhận receipt thử có người quan sát
đã niêm phong của Tests; context phải có đúng `setupReceiptSha256` của tệp.
Bộ nhập kiểm tra schema đóng, đếm lại mọi lần đã bắt đầu, kiểm tra census và
tổng số, giữ lỗi/unknown trong mẫu số. Không đánh giá lại từng bước. Ranh giới
năm phút là 300.000.000 micro giây trên đồng hồ đo thời lượng của evaluator;
mốc lịch chỉ gắn cửa sổ quan sát. Thiếu bằng chứng đồng hồ nguồn, census,
hoàn tất hoặc kiểm tra lỗi âm thầm không thể đạt. SHA-256 nguồn bản đo là hash
toàn bộ receipt. Hash của ID lần thử ngẫu nhiên ngăn nhập lặp nguồn hoặc các
receipt trùng lần thử dưới ID/đèn khác; không xuất ID gốc hoặc ghi chú người
quan sát. Nhập lại hoàn toàn giống nhau vẫn idempotent. Dùng cohort riêng cho
lần có người quan sát/theo kịch bản và lần đầu/lặp lại.

Tệp nguồn ghi số đếm, giới hạn, hash đầu vào/context/mã nguồn và ngày đo được
yêu cầu. Mốc thời gian thực tế đầu/cuối journal là thông tin chẩn đoán, không
phải thời lượng quan sát. Chọn cửa sổ theo `[start, end)`; thời gian đi lùi
làm mất độ tin cậy đồng hồ dù context đã khai báo là đáng tin. Nếu đầu ra
journal không phân tích được hoặc không có sẵn, các số đếm còn lại vẫn được
ghi rõ là chưa đủ điều kiện. Metadata là thông tin do người vận hành khai
báo, không phải dữ kiện thực tế đã được kiểm chứng độc lập.

Đầu vào được giới hạn ở 128 MiB mỗi journal, 256 KiB mỗi dòng, hai triệu dòng,
30 giây xử lý journal, 64 KiB context và 4 MiB mỗi receipt thiết lập. Tệp phải là tệp thông thường, không thay đổi
trong lúc đọc và không phải liên kết tượng trưng; pipe không thể chặn bộ đọc.
Bộ đọc xử lý luồng theo khối 64 KiB và giữ trạng thái bộ rút gọn có giới hạn.
Đầu ra chỉ là JSON đã rút gọn, trong một gói mới tại `data/local/journals/`
được git bỏ qua: thư mục có quyền `0700`, tệp có quyền `0600`; cả hai tệp được
công bố cùng lúc bằng đổi tên sau khi ghi xong. Lặp lại cùng dữ liệu sẽ dùng
lại gói đó; đầu ra thay đổi/xung đột bị từ chối, không thay thế. SHA nguồn của chẩn đoán journal/bằng chứng ghosts
được tính trên đúng byte `source.json`, kể cả xuống dòng cuối. Với receipt
thiết lập, giữ hash toàn bộ receipt gốc; gói rút gọn giữ liên kết đó.
Dashboard hiện có chỉ thay đổi qua công cụ nhập riêng.

## Cập nhật Ships từ nguồn công khai

Dùng Node và phiên đăng nhập GitHub CLI (`gh`) có sẵn, chạy trong thư mục này:

```sh
node collect_ships.mjs
# Ngày nghỉ do chủ sản phẩm xác nhận: truyền ngày rõ ràng; có thể lặp cờ:
node collect_ships.mjs --holiday 2026-12-25
# Nhập đường dẫn measurements.json mà trình thu thập in ra:
node import_measurements.mjs data/local/ships/DATE-HASH/measurements.json
```

Ngày trên chỉ minh họa cách ghi đè, không phải thông báo ngày nghỉ. Trình thu
thập dùng lịch thứ Hai–thứ Sáu, GMT+7 đã xác nhận. Nó chỉ gửi GET qua `gh` tới
workflow quảng bá stable công khai trong hôm nay. Nó không chạy trên đèn, không
tự lên lịch, không khởi chạy workflow và không thay dashboard. Giới hạn là
120 giây/100 lượt đọc, timeout 15 giây mỗi yêu cầu và phản hồi tối đa 4 MiB.
Đường xử lý thao tác đến hiển thị trên trình duyệt không đổi; việc thu thập
không chạy trong đường đó.

Hai lần liệt kê đầy đủ phải khớp, với dưới 1.000 dispatch đã lọc. Mọi run phải
kết thúc; hỗ trợ tối đa 20 run được cập nhật hôm nay, mỗi run tối đa 10 attempt.
Nguồn receipt/workflow của từng run đó phải khớp hợp đồng đã ghim. Bước quảng bá
có tên cố định cung cấp receipt với các trường số/hash đóng: `promoted` được đếm
một lần; `unchanged` và quảng bá bị bỏ qua được đếm là không. Job lỗi sau đó
không xóa một bước quảng bá đã thành công. Thiếu log, bước quảng bá lỗi, receipt
mơ hồ, nguồn thay đổi chưa biết, stable asset đổi trong lúc quét hoặc phân trang không ổn định
đều khiến quan sát bị từ chối. Xem
[API workflow GitHub](https://docs.github.com/en/rest/actions/workflow-runs) và
[API log từng bước](https://docs.github.com/en/rest/actions/workflow-jobs).

Quan sát cộng dồn từ nửa đêm địa phương tới thời điểm phản hồi API sớm nhất,
không phán đoán phần còn lại của ngày. Nó mô tả nguồn workflow công khai còn
được giữ, không chứng minh độc lập việc bao phủ các run đã xóa, cơ chế phát hành
khác, giao qua CDN hoặc cài lên đèn. Receipt cuối phải khớp stable asset; thay
đổi asset không giải thích được không thể chứng minh số không. Chính sách
quảng bá 07:00–21:00 được ghi riêng với số đếm: không che một lần quảng bá đã
quan sát chỉ vì nó nằm ngoài khung đó.

Chỉ các số, enum, mốc thời gian và hash được chọn mới được lưu vào thư mục mới
`data/local/ships/DATE-HASH/` đã bỏ qua trong git; `source.json` và
`measurements.json` có quyền `0600`. Không lưu hoặc in phản hồi API thô, log bước,
tên tài khoản hay thông tin xác thực. Giữ nguyên các quan sát cũ. Dùng trình
nhập hiện có để kiểm tra và thay dashboard nguyên tử; thu thập bị từ chối không
đổi dashboard hiện có. Hash nguồn là SHA-256 của đúng byte `source.json`, kể cả
ký tự xuống dòng cuối.

## Đọc kết quả

- Quá bảy ngày là cũ, tính từ **thời gian đo và đồng hồ lúc xem**. Thời gian nhập
  không làm mới phép đo. Thời gian không rõ hoặc ở tương lai không đủ điều kiện.
  Không dùng thời gian sửa tệp làm đồng hồ đo.
- Bản candidate chỉ ở phần chi tiết, không thay kết quả hiện hành. Lần chạy mới
  chưa hoàn tất che kết quả đạt cũ. Các bản mới nhất cùng thời điểm nhưng khác
  dữ kiện không đủ điều kiện. Bản không có ngày vẫn lưu trong lịch sử,
  nhưng không thể xếp thứ tự thời gian và không đủ điều kiện.
- Chỉ cộng tử số/mẫu số khi phương pháp, cohort, trạng thái mẫu và cửa sổ quan
  sát đã biết khớp nhau. So sánh đầu/cuối cửa sổ theo thời điểm thực, nên các
  cách viết UTC tương đương vẫn khớp. Thiếu cửa sổ vẫn giữ kết quả số đếm của
  từng đèn nhưng không xác lập được kỳ chung của cả đội. Thiếu đèn thì hiện rõ,
  không đánh dấu cả đội đạt. Không lấy trung bình các trung vị. Khác bộ kiểm
  thử thì không có xu hướng cải thiện;
  có thể đổi build trong cùng cohort kiểm thử đã cố định. Cohort phải khóa
  ngưỡng và quy tắc chấm. Xu hướng dùng thời điểm khác gần nhất trước đó.
  Nếu thời điểm so sánh có dữ kiện xung đột, không tính xu hướng và không chọn
  kết quả cũ hơn thuận lợi hơn. Các bản trùng dữ kiện cùng thời điểm là một phép đo.
- Nguồn wake được duyệt còn có hai giao thức replay bản ghi qua mic đèn, luôn
  ghi rõ là replay: `offline_replay_10w_bar0.9_v1` cho 300 lời gọi và
  `simple_call_detector_lines_bar0.9_v1` cho hội thoại cắt dòng như voice. Không
  trộn chúng với lần chạy live khi tính xu hướng; chúng không chứng minh toàn
  bộ đường gọi rồi trả lời. Điểm offline-detector chung vẫn không vào dòng chính.
- “Answers right” là **hành vi khớp kỳ vọng trong bộ kiểm thử phát hành**, không
  phải độ đúng ngữ nghĩa. Thời gian từ quyết định kết thúc lời nói hoặc từ cuối
  clip đến lần ghi loa đầu tiên là các ranh giới phần mềm riêng; không thay cho
  âm thanh thực sự phát ra.
- Quy tắc bàn làm việc tạm coi lượt YuNet ≥0,85 trong giờ làm là người quen,
  trừ người lạ đã gán nhãn. Cần chốt bàn đèn, giờ/múi giờ, ngoại lệ và mốc đăng
  ký ngày 1/ngày 7. Giá trị làm tròn ngay ngưỡng và kết quả không rõ phải để
  unknown. Tuổi hồ sơ khác chưa có mục tiêu được duyệt.
- Gộp dấu mốc chuyển sang có người liên tiếp cách nhau không quá 60 giây
  trong phạm vi đã quan sát. [Quy tắc nguồn đã xác nhận](https://github.com/autonomous-ai/physical-ai/issues/8971#issuecomment-7259068867)
  yêu cầu tổng ít nhất chín giờ qua các cửa sổ phòng trống, đủ sáng đã xác
  nhận, rồi chuẩn hóa thành tỷ lệ 12 giờ. Mỗi giờ cần eyes/camera hoạt động
  đầy đủ; giờ tối, ánh sáng chưa rõ và giờ gián đoạn bị loại rõ ràng.
  Thời lượng null giữ số đợt nhưng không thành tỷ lệ hoặc kết quả không lỗi.
  Các cửa sổ thực quan sát nằm trong gói nguồn và bản đo.
- “Ships” là bằng chứng phát hành toàn đội dù xem một đèn; không chứng minh đèn
  đó đã cài bản phát hành. Nếu chưa biết lịch ngày làm việc, số 0 chỉ là
  “Measured”; ngày được xác nhận không làm việc và không có promotion là
  “Not a working day”. Promotion thành công cuối tuần vẫn đạt dòng này.
  [Lịch nguồn](https://github.com/autonomous-ai/physical-ai/issues/8793#issuecomment-7255983035)
  dùng thứ Hai–thứ Sáu theo GMT+7, promote trong 07:00–21:00, và ngoại lệ ngày
  lễ do chủ sản phẩm quyết định. Bản kiểm tra từ ngày khác trong múi giờ nguồn
  không đạt dòng hôm nay.

## Kiểm tra mã nguồn

Node.js 20 trở lên chỉ cần cho CLI và kiểm thử; website không cần Node. Chạy
trong thư mục này:

```sh
node test_experience.js
node test_import_measurements.mjs
node test_collect_ships.mjs
node test_journal_source.mjs
node test_setup_journal.mjs
node test_ghost_journal.mjs
node --test test_ghost_evidence.mjs
node --test test_setup_evidence.mjs
node test_ui.js
node test_okr.js
node test_health_reports.js
node test_crash_reports.js
```

Kiểm thử UI chạy đúng các script khai báo trong HTML với DOM mô phỏng. Nó kiểm
tra khởi động, điều hướng, chi tiết, theme, riêng tư và tám dòng; không chứng
minh bố cục trình duyệt, khả năng truy cập, paint hay console. Mục tiêu scripting
với 7.000 bản đo: tải đầu dưới hai giây, đổi phạm vi sau đó dưới 200 ms trên
máy duyệt; không gồm mạng, layout và paint. Chạy phép đo khi không có tác vụ
nặng cạnh tranh, báo rõ thời gian và tranh chấp tài nguyên thay vì tăng mục
tiêu để làm test đạt. Cần xem trình duyệt ở sáng, tối, màn hình hẹp, kiểm tra
tràn ngang và lỗi console. Tệp health-report cũ lớn có thể xác thực chậm hơn
fixture chỉ có tám dòng; đây không phải phép đo độ trễ trên đèn.

Fixture báo cáo được đóng băng từ **dữ liệu tổng hợp giả** của prototype trước,
không phải bản ghi backend/đèn. Health: 8 hợp lệ / 45 từ chối, SHA-256
`f4c85fe254b5cb016cca9ea954e13fa82b83a923a5190dccf49572db77e6377d`.
Crash: 8 hợp lệ / 32 từ chối, SHA-256
`fe92f66aa334a9bca25498b0aacd70becbd4314ec1761cd03bae12b272a68f8f`.
Không cần hoặc commit mã kiểm thử Python.
