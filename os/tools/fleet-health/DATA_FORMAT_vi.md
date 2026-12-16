# Hợp đồng số liệu cho bảng điểm

`experience.js` kiểm tra `measurements` trong tài liệu
`lamp-health-dashboard/1` hiện có. `loader.js` là nơi đọc chung cho tệp được
chọn, HTTP cục bộ và JSON nhúng. `import_measurements.mjs` dùng cùng bộ kiểm
tra trước khi thay tệp nguyên tử. JSON sai cú pháp có lỗi cố định không chứa
nội dung tệp; thông báo CLI không in đoạn dữ liệu bị từ chối hay đường dẫn riêng tư. Metric đã lọc, đánh giá có kiểm soát và
sidecar health/crash trước đây vẫn nằm trong phần chi tiết.

Envelope `lamp-scorecard-measurements/1` chỉ có `schema` và `records`, tối đa
8.000 bản đo. Các trường dưới đây đều bắt buộc trừ nhóm riêng theo metric.
Trường lạ, ngày sai, số không an toàn, thuộc tính thêm trên mảng, getter và dữ
kiện xung đột cùng ID bị từ chối. Đây là hợp đồng trao đổi cục bộ, không khẳng
định backend đã triển khai nó. Xem [bản tiếng Anh](DATA_FORMAT.md).

| Trường chung | Ý nghĩa |
|---|---|
| `id` | ID phép đo bất biến, token an toàn tối đa 160 ký tự |
| `metric` | Một trong tám ID bên dưới |
| `lampId` | ID đã có trong danh sách đèn; chỉ `ships` dùng null |
| `sample` | Boolean; số liệu giả phải là true |
| `channel` | `current` hoặc `candidate`; chỉ current vào dòng chính |
| `measuredAt` | Thời điểm đo UTC ISO chính xác hoặc null; không dùng thời gian nhập |
| `windowStart`, `windowEnd` | Cùng có thời điểm UTC ISO hoặc cùng null |
| `clockTrusted` | Boolean có bằng chứng từ nguồn; true cần thời điểm đo |
| `complete` | Boolean; đã tính đủ cơ hội và khoảng mất dữ liệu liên quan |
| `build` | Token build/model hoặc `unknown`, không suy từ tên tệp |
| `cohort` | Token phiên bản quần thể/bộ kiểm thử/phương pháp đã khóa, gồm cách chấm và ngưỡng |
| `method` | Enum ranh giới đo bên dưới |
| `source` | `{kind,sha256,reference}`: hash tệp nguồn và URL repository tùy chọn |

Ngày UTC có dạng `YYYY-MM-DDTHH:mm:ss[.sss]Z`, hợp lệ trong năm 2000–2099.
Thời điểm đo không trước cuối cửa sổ. Phép đo tỷ lệ theo số đếm có thể có thời
điểm chính xác nhưng cửa sổ null nếu không ghi nhận lúc bắt đầu. Null không
phải 0 hay nửa đêm tự đặt. Không suy độ tin cậy đồng hồ từ ngày máy tải tệp.
Thời điểm ở tương lai được giữ nhưng không đủ điều kiện.

`source.reference` chỉ chấp nhận URL issue, pull, commit hoặc actions run dưới
`https://github.com/autonomous-ai/physical-ai/`; issue/pull có thể có anchor comment
bằng số. Không cho query string hay host khác. `sha256` gồm 64 chữ số hex thường.
Hash tệp riêng tư không cho phép công bố nội dung tệp đó.

| Metric | Phương pháp chính | Loại nguồn | Trường riêng |
|---|---|---|---|
| `hey_lamp` | `through_lamp_calls_300` | `wake_test` | `passed`, `opportunities`, `unknown` |
| `quiet` | `through_lamp_room_talk_1h` | `wake_test` | `events`, `durationSeconds`, `unknown` |
| `answers_right` | `release_suite_behavior` | `release_gate` | `passed`, `opportunities`, `unknown` |
| `answers_fast` | `speech_end_to_first_sound` | `release_gate` | `medianMs`, `sampleCount`, `unknown` |
| `knows_you` | `expected_known_desk_v1` | `nightly_export` | Trường tỷ lệ và `ageBand` |
| `setup` | `verified_setup_5m` | `setup_export` | `passed`, `opportunities`, `unknown`; `attemptHashes` tùy chọn cho receipt |
| `ghosts` | `labelled_empty_room_episodes_v1` | `nightly_export` | `events`, `durationSeconds`, `unknown`; `exposureWindows` tùy chọn |
| `ships` | `stable_promotion` | `promotion_workflow` | `events`, `day`, `timezone`, `workingDay` |

Số đếm là số nguyên từ 0 đến 1.000.000.000. Với tỷ lệ,
`passed + unknown <= opportunities`; phần còn lại là thất bại. Unknown được
giữ nguyên và làm dòng chính chưa đủ điều kiện, không âm thầm bỏ khỏi mẫu số.
Mẫu số rỗng không phải tính năng chưa dùng nhưng đạt. Trung vị mili giây là số
hữu hạn 0–3.600.000 và cần số mẫu dương.

`durationSeconds` là số hữu hạn 0–2.678.400, hoặc **null** khi không rõ thời
lượng quan sát. Không được vượt quá cửa sổ đã cho. Null giữ được số đợt dương
mà không tạo tỷ lệ. Quiet cần ít nhất 3.600 giây thực quan sát. Điều kiện phòng
trống đã xác nhận cần tổng ít nhất 32.400 giây thực quan sát qua các cửa sổ
phòng trống, đủ sáng. Khi không có `exposureWindows`, thời lượng phải phủ toàn
bộ cửa sổ bên ngoài; không tự coi khoảng trống là có quan sát. Chín giờ được chuẩn
hóa bằng `events * 43200 / durationSeconds`, không ghi thành số đếm 12 giờ.

`ageBand` là `day1`, `day7`, `other` hoặc `unknown`, theo mốc đăng ký đã thống
nhất, không phải số ngày từ khi nhập. Hai giá trị sau vẫn giữ phép đo nhưng
không chấm đạt do chưa có ngưỡng được duyệt. Quy tắc bàn làm việc không chứng
minh danh tính thật. Cohort phải chốt giờ làm, múi giờ, ngoại lệ người lạ và
cách xử lý điểm ngay ngưỡng.

`day` của promotion là ngày lịch trong IANA `timezone` chỉ định và phải khớp
thời điểm đo. `workingDay` là true, false hoặc null; không tự đoán lịch nghỉ
hay cuối tuần. `events` đếm promotion thành công, không đếm build, lần thử
workflow hay đèn cài đặt. Dữ kiện này chỉ có phạm vi toàn đội.
Promotion thành công vẫn đạt dòng này vào ngày được khai báo không làm việc;
số 0 trong ngày đó là **Not a working day**. [Lịch nguồn hiện tại](https://github.com/autonomous-ai/physical-ai/issues/8793#issuecomment-7255983035)
là thứ Hai–thứ Sáu theo GMT+7, cho phép promote trong 07:00–21:00. Chủ sản phẩm
quyết định ngoại lệ ngày lễ. Bên tạo dữ liệu khai báo `workingDay` theo lịch;
trình duyệt vẫn yêu cầu trường rõ ràng, không suy ra từ ngày nhập, việc thiếu
promotion hay múi giờ người xem. Khung giờ promote là quy tắc vận hành, không
phải bằng chứng đã phát hành thành công.

Nguồn bản ghi qua đèn được duyệt còn cho phép `offline_replay_10w_bar0.9_v1`
cho `hey_lamp` và `simple_call_detector_lines_bar0.9_v1` cho `quiet`, loại nguồn
`wake_test`. Dòng chính ghi rõ **Recorded audio replay**. Đây là giao thức cố
định từ [chủ nguồn](https://github.com/autonomous-ai/physical-ai/issues/8793#issuecomment-7254475406),
không phải điểm offline chung; không trộn replay/live trong tổng hợp hay xu
hướng. Quiet vẫn cần ít nhất một giờ quan sát.

Các phương pháp sau được giữ làm bằng chứng nhưng **không đủ điều kiện cho
dòng chính**: `endpoint_decision_to_speaker_write`,
`played_clip_end_to_speaker_write`, `offline_detector`, `offline_person_gate`,
`recognition_prediction_only`. Có loại nguồn `offline_eval` cho bằng chứng
này. Không đổi nhãn ranh giới phần mềm/offline để ép dòng chính đạt.

Candidate không vào lựa chọn current. Với mỗi đèn, bản current có ngày mới
nhất được chọn ngay cả khi chưa hoàn tất. Cùng thời điểm mới nhất nhưng khác
dữ kiện thì không đủ điều kiện, không chọn theo thứ tự ID. Xu hướng dùng thời
điểm khác gần nhất trước đó; có dữ kiện xung đột ở mốc này thì không tính, không
lấy kết quả cũ hơn thay thế. Các bản trùng dữ kiện cùng mốc là một phép đo.
Bản không ngày vẫn lưu nhưng không
thay lịch sử có ngày. Chỉ tổng hợp đội đèn khi cohort và cửa sổ đã biết tương
thích. Đầu/cuối null không xác lập kỳ chung, nhưng kết quả số đếm từng đèn vẫn
dùng được. So sánh mốc đã biết theo thời điểm thực: `Z`, `.0Z`, `.00Z` và
`.000Z` của cùng một giây là tương đương.
Xu hướng cần cùng quần thể đèn và phương pháp; không lấy trung bình trung vị.
Không có một phần trăm chất lượng tổng hợp duy nhất.

Trình nguồn tùy chọn `collect_ships.mjs` phát cùng schema số đo này, với
`cohort: github_stable_promotions_receipts_v1`, ID đèn null, lịch GMT+7 đã duyệt
và cửa sổ cộng dồn từ nửa đêm đến lúc quan sát. Receipt riêng
`lamp-ships-source/1` chỉ là bằng chứng kiểm tra cục bộ, không phải payload
dashboard: nó giữ danh sách run có giới hạn, receipt attempt được chọn, stable
asset, giờ API, ngoại lệ lịch và hash hợp đồng đã ghim. `source.sha256` khớp
đúng byte UTF-8, kể cả xuống dòng cuối. Không giữ log hay phản hồi API thô.
Trạng thái workflow thành công riêng lẻ không chứng minh quảng bá; quét nguồn
còn được giữ không chứng minh bao phủ run đã xóa hoặc cài lên đèn. Thu thập và
nhập vẫn là hai lệnh riêng.

Ví dụ **giả**, không tự được UI tải: xem JSON đầy đủ trong
[DATA_FORMAT.md](DATA_FORMAT.md), với `lampId:synthetic-lamp`, `sample:true`,
285/300 lượt trong cohort `synthetic-suite-v1`. Các lệnh nhập, mục tiêu, giới
hạn riêng tư và kiểm thử nằm ở [README_vi.md](README_vi.md).

## Context của journal

Các công cụ tạo dữ liệu từ journal cục bộ cần một context JSON đóng riêng.
Context này không được tải lên dưới dạng telemetry của đội đèn và không thể
chứng nhận kết quả hoặc kỳ quan sát. Mọi trường dưới đây đều bắt buộc; các
trường không được hỗ trợ sẽ bị từ chối. Chỉ được thêm `evidence` (ghosts) hoặc
`setupReceiptSha256` (setup), đều không bắt buộc và được mô tả bên dưới.

```json
{
  "schema": "lamp-scorecard-journal-context/1",
  "metric": "setup",
  "id": "synthetic-run-1",
  "lampId": "synthetic-lamp",
  "build": "unknown",
  "cohort": "synthetic-journal-v1",
  "sample": true,
  "channel": "candidate",
  "windowStart": "2026-01-01T00:00:00.000Z",
  "windowEnd": "2026-01-01T00:10:00.000Z",
  "clockTrusted": false,
  "sourceReference": null,
  "journalSha256": "REPLACE_WITH_EXACT_64_LOWERCASE_HEX_DIGITS"
}
```

Ví dụ này là dữ liệu giả và phải thay chuỗi giữ chỗ của hash. `metric` là
`setup` hoặc `ghosts`, khớp với CLI đã chọn. ID/build/cohort và tham chiếu
repository tuân theo quy tắc bảng điểm ở trên; dùng `unknown` khi chưa xác
lập được build. `sample` và `channel` phải được khai báo rõ: không âm thầm
đổi nhãn một lần thử thành bằng chứng sản phẩm hiện hành. Mốc đầu/cuối cửa
sổ UTC phải có độ chính xác mili giây, tăng dần và cách nhau không quá 31
ngày. Chúng dùng để chọn bản ghi; không chứng minh phạm vi camera quan sát,
phòng trống, một lần bắt đầu thiết lập hay mẫu số cơ hội đầy đủ. Không suy
`clockTrusted` từ ngày trên máy tính nhập dữ liệu.

Tệp `lamp-scorecard-journal-source/1` được tạo chỉ chứa context đã rút gọn,
hash nguồn, số đếm của bộ phân tích và các số đếm/enum chẩn đoán cố định.
Không giữ journal thô. Hash của tệp là định danh nguồn cho chẩn đoán journal
và ghosts; bản đo dùng receipt thiết lập giữ hash toàn bộ receipt đã niêm
phong, cũng được gắn trong context đã rút gọn.

| Phương pháp journal | Trường của bản ghi | Vì sao vẫn chưa đủ điều kiện |
|---|---|---|
| `journal_setup_diagnostics_v1` | `passed:0`, `opportunities:0`, `unknown:0`, `complete:false` | Chẩn đoán công cụ/chuyển giao trong journal không xác lập mọi lần đã bắt đầu hoặc việc hoàn tất đã được xác minh |
| `journal_presence_markers_v1` | Các cụm dấu mốc đã quan sát trong `events`, `durationSeconds:null`, `unknown:1`, `complete:false` | Một cửa sổ quan sát chưa đủ điều kiện; không có các khoảng hiện diện đầy đủ hoặc thời lượng quan sát có nhãn |

Với chẩn đoán hiện diện, các bản lặp chính xác cùng mốc thời gian/nguyên
nhân/chiều cao đã làm tròn được loại trùng bằng trạng thái có giới hạn.
Các dấu mốc liên tiếp cách nhau ≤60 s tạo thành một cụm theo tính bắc cầu;
0/50/100 s là một cụm. Mốc thời gian đi lùi bắt đầu một đoạn chẩn đoán mới
và làm mất độ tin cậy đồng hồ. Đây không phải gộp các khoảng có người:
log chỉ ghi lúc bắt đầu không có thời điểm kết thúc. Nó không thể chứng
minh dữ liệu đã được giao qua bus, không có hiện diện giả, phòng thực sự
trống hoặc camera hoạt động liên tục. Không gộp các phương pháp này với
`verified_setup_5m` hoặc `labelled_empty_room_episodes_v1`.


### Bằng chứng hiện diện giả không bắt buộc

Với `metric:ghosts`, `evidence` là null/vắng mặt khi chỉ chẩn đoán, hoặc gồm đúng:

- `schema`: `lamp-scorecard-ghost-evidence/1` và `journalSha256` khớp context.
- `windows`: các bản ghi `{start,end,operatorConfirmedEmpty,lighting,
  emptyReceiptSha256,lightingReceiptSha256,coverage}` tăng dần, không chồng lấn.
  `lighting` là `lit`, `dark` hoặc `unknown`; xác nhận là boolean. Mốc UTC
  chính xác đến mili giây, nằm trong cửa sổ context. Hai hash gắn receipt của
  người vận hành cho toàn cửa sổ, không chỉ quan sát tại một đầu mốc.
- `coverage`: các bản ghi `{start,end,eyesActive,cameraActive,journalComplete,
  receiptSha256}` tăng dần, không chồng lấn, nằm trong cửa sổ có nhãn.
  Các cờ đều là boolean; khoảng bị bỏ hoặc cờ false không phải thời gian
  quan sát đầy đủ.

Hash gồm 64 chữ số hex thường. Tối đa 744 cửa sổ có nhãn và 1.488 đoạn phủ
trong 31 ngày; giới hạn context 64 KiB vẫn áp dụng. Tệp receipt ở cục bộ và
không được công cụ này đọc. Hash gắn lời xác nhận của người vận hành, không
kiểm chứng độc lập lời xác nhận đó.

Phương pháp đủ điều kiện vẫn là `labelled_empty_room_episodes_v1`; First đã
làm rõ đợt là cụm dấu mốc chuyển sang có người. Chỉ giờ trọn vẹn tính từ đầu
mỗi cửa sổ có nhãn mới đủ điều kiện, cần phòng trống được xác nhận, đủ sáng
và camera/dịch vụ được quan sát đầy đủ. Thay đổi trạng thái trong journal
loại giờ bị ảnh hưởng; dòng lỗi/thiếu xuống dòng, khởi động/đồng hồ không rõ,
thông báo mất dòng hoặc bản xuất không có sẵn ngăn đủ điều kiện toàn bộ. Chẩn đoán giữ số giờ
bị loại và số dấu mốc. `exposureWindows` là trường không bắt buộc chỉ dành
cho bản đo ghosts: mảng `{start,end}` tăng dần, không chồng lấn, tổng đúng
`durationSeconds`, tối đa 744 phần tử. Khoảng kề nhau được chuẩn hóa thành
một. Có thể cộng đủ chín giờ hợp lệ qua các cửa sổ. Khi thiếu trường này,
hợp đồng cũ vẫn yêu cầu thời lượng phủ toàn bộ cửa sổ bên ngoài. So sánh đội
đèn yêu cầu cùng thời điểm thực quan sát, ngoài các điều kiện cohort, phương
pháp và kỳ ngoài hiện có. Metric khác không nhận `exposureWindows`.


### Receipt thiết lập không bắt buộc

Đặt `setupReceiptSha256` trong context bằng đúng SHA-256 gồm 64 ký tự hex thường
của đầu ra CLI riêng tư `lamp-setup-run-records/1`, rồi truyền tệp ở đối số thứ
ba. Khai báo hash mà thiếu tệp, hoặc tệp thiếu hash đã khai báo, đều bị từ chối.
Receipt phải là tệp JSON UTF-8 thông thường, ổn định, không symlink, tối đa
4 MiB, khớp cửa sổ đã chọn và hợp đồng nguồn hỗ trợ, có hash manifest, ledger,
evaluator và mã producer.

Bộ nhập kiểm tra mọi trường cố định, đếm lại tối đa 1.000 lần đã bắt đầu có
ID riêng, đối chiếu kết quả/lý do và bảo toàn tổng pass/fail/unknown. `complete`
theo census đầy đủ; lần bắt đầu thiếu/chưa rõ không thành số mất hữu hạn tự
đoán. Cờ đồng hồ là kết hợp kiểm tra context, receipt và journal. Lần hoàn tất
đã xác minh trong tối đa 300.000.000 micro giây, kiểm tra lỗi âm thầm pass,
được tính pass. Không trừ mốc lịch để thay thời lượng đó. Không được chọn
riêng các lần pass để loại khoảng trống hoặc ca chưa được hạch toán.

Bản đo giữ `attemptHashes` tăng dần: SHA-256 của từng ID lần thử ngẫu nhiên,
đúng một hash mỗi cơ hội. Trường này tùy chọn cho tổng hợp thiết lập cũ nhưng
bắt buộc trong đầu ra receipt của producer này. Giới hạn 1.000 mỗi bản ghi và
100.000 trong envelope. Lặp lại bản ghi hoàn toàn giống nhau là idempotent;
nguồn thiết lập lặp bị từ chối cả với bản ghi cũ thiếu hash lần thử;
nguồn receipt hoặc lần thử lặp dưới định danh khác bị từ chối, kể cả xuất lại
với hash receipt khác. Không thể khôi phục ID lần thử bị thiếu trong tổng hợp cũ.

`source.sha256` là hash toàn bộ receipt đã niêm phong. `source.json` bên cạnh
chỉ giữ số đếm rút gọn, provenance và digest receipt đã chọn, không có ID
lần thử gốc, ghi chú, bản ghi từng ca hoặc đường dẫn. Tên gói dùng hash bản
rút gọn này, không thay thế định danh receipt. Hash gắn bằng chứng, không
kiểm chứng độc lập xác nhận của người quan sát.
