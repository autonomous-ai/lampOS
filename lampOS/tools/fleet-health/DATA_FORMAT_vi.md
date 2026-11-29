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
`https://github.com/autonomous-ai/lampOS/`; issue/pull có thể có anchor comment
bằng số. Không cho query string hay host khác. `sha256` gồm 64 chữ số hex thường.
Hash tệp riêng tư không cho phép công bố nội dung tệp đó.

| Metric | Phương pháp chính | Loại nguồn | Trường riêng |
|---|---|---|---|
| `hey_lamp` | `through_lamp_calls_300` | `wake_test` | `passed`, `opportunities`, `unknown` |
| `quiet` | `through_lamp_room_talk_1h` | `wake_test` | `events`, `durationSeconds`, `unknown` |
| `answers_right` | `release_suite_behavior` | `release_gate` | `passed`, `opportunities`, `unknown` |
| `answers_fast` | `speech_end_to_first_sound` | `release_gate` | `medianMs`, `sampleCount`, `unknown` |
| `knows_you` | `expected_known_desk_v1` | `nightly_export` | Trường tỷ lệ và `ageBand` |
| `setup` | `verified_setup_5m` | `setup_export` | `passed`, `opportunities`, `unknown` |
| `ghosts` | `labelled_empty_room_episodes_v1` | `nightly_export` | `events`, `durationSeconds`, `unknown` |
| `ships` | `stable_promotion` | `promotion_workflow` | `events`, `day`, `timezone`, `workingDay` |

Số đếm là số nguyên từ 0 đến 1.000.000.000. Với tỷ lệ,
`passed + unknown <= opportunities`; phần còn lại là thất bại. Unknown được
giữ nguyên và làm dòng chính chưa đủ điều kiện, không âm thầm bỏ khỏi mẫu số.
Mẫu số rỗng không phải tính năng chưa dùng nhưng đạt. Trung vị mili giây là số
hữu hạn 0–3.600.000 và cần số mẫu dương.

`durationSeconds` là số hữu hạn 0–2.678.400, hoặc **null** khi không rõ thời
lượng quan sát. Không được vượt quá cửa sổ đã cho. Null giữ được số đợt dương
mà không tạo tỷ lệ. Quiet cần ít nhất 3.600 giây thực quan sát. Điều kiện phòng
trống đã xác nhận cần ít nhất 32.400 giây và thời lượng bằng toàn bộ cửa sổ
đã gán nhãn; có khoảng trống thì không đủ điều kiện. Đêm chín giờ được chuẩn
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
số 0 trong ngày đó là **Not a working day**. [Lịch nguồn hiện tại](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7255983035)
là thứ Hai–thứ Sáu theo GMT+7, cho phép promote trong 07:00–21:00. Chủ sản phẩm
quyết định ngoại lệ ngày lễ. Bên tạo dữ liệu khai báo `workingDay` theo lịch;
trình duyệt vẫn yêu cầu trường rõ ràng, không suy ra từ ngày nhập, việc thiếu
promotion hay múi giờ người xem. Khung giờ promote là quy tắc vận hành, không
phải bằng chứng đã phát hành thành công.

Nguồn bản ghi qua đèn được duyệt còn cho phép `offline_replay_10w_bar0.9_v1`
cho `hey_lamp` và `simple_call_detector_lines_bar0.9_v1` cho `quiet`, loại nguồn
`wake_test`. Dòng chính ghi rõ **Recorded audio replay**. Đây là giao thức cố
định từ [chủ nguồn](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7254475406),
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
